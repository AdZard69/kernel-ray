use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use kernel_ray_core::correlator::CorrelatedSession;
use kernel_ray_core::storage::build_ui_document;
use kernel_ray_core::{CoreError, Result};

use crate::theme::{paint, paint_bold, palette};

/// Serves `/api/session` JSON and static frontend assets over `127.0.0.1:<port>`.
///
/// # Errors
/// Returns [`CoreError::Io`] or [`CoreError::Json`] if binding or encoding fails.
pub fn serve_session_ui(
    session: &CorrelatedSession,
    port: u16,
    assets_dir: Option<&Path>,
) -> Result<()> {
    let doc = build_ui_document(session);
    let raw_json_str = serde_json::to_string(&doc)?;
    let safe_script_json = raw_json_str.replace("</", "<\\/");
    let session_json = Arc::new(raw_json_str.into_bytes());
    let injected_script = Arc::new(format!(
        "<script>window.__KERNEL_RAY_SESSION__={safe_script_json};</script>"
    ));
    let dist_dir = resolve_assets_dir(assets_dir).map(Arc::new);

    let addr = format!("127.0.0.1:{port}");
    let listener = TcpListener::bind(&addr)?;

    println!(
        "\n{}  {} {}",
        paint_bold("KERNEL-RAY UI", palette::BRAND_CYAN),
        paint("serving session", palette::MUTED_SLATE),
        paint_bold(&doc.metadata.session_id, palette::BRAND_PURPLE)
    );
    println!(
        "  {} {}",
        paint("url:", palette::MUTED_SLATE),
        paint_bold(&format!("http://{addr}"), palette::OBSERVED_GREEN)
    );
    if let Some(ref dir) = dist_dir {
        println!(
            "  {} {}",
            paint("assets:", palette::MUTED_SLATE),
            paint(&dir.display().to_string(), palette::FILE_TEAL)
        );
    } else {
        println!(
            "  {} ui/dist not found; serving /api/session JSON endpoint",
            paint("assets:", palette::INFERRED_AMBER)
        );
    }
    println!("  {}", paint("press Ctrl+C to stop", palette::MUTED_SLATE));

    for stream in listener.incoming() {
        match stream {
            Ok(sock) => {
                let json = Arc::clone(&session_json);
                let dir = dist_dir.clone();
                let script = Arc::clone(&injected_script);
                std::thread::spawn(move || {
                    let _ = handle_connection(
                        sock,
                        &json,
                        &script,
                        dir.as_deref().map(PathBuf::as_path),
                    );
                });
            }
            Err(err) => return Err(CoreError::Io(err)),
        }
    }
    Ok(())
}

fn handle_connection(
    mut stream: TcpStream,
    session_json: &[u8],
    injected_script: &str,
    dist_dir: Option<&Path>,
) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line)? == 0 {
        return Ok(());
    }
    let mut header_line = String::new();
    loop {
        header_line.clear();
        if reader.read_line(&mut header_line)? == 0 || header_line == "\r\n" || header_line == "\n"
        {
            break;
        }
    }

    let raw_target = request_line.split_whitespace().nth(1).unwrap_or("/");
    let path_only = raw_target.split('?').next().unwrap_or("/");

    if path_only == "/api/session" {
        return write_response(
            &mut stream,
            "200 OK",
            "application/json; charset=utf-8",
            session_json,
        );
    }

    if let Some(dir) = dist_dir {
        if path_only == "/" {
            let index_path = dir.join("index.html");
            if let Ok(html) = fs::read_to_string(&index_path) {
                let body = inject_session_into_html(&html, injected_script);
                return write_response(
                    &mut stream,
                    "200 OK",
                    "text/html; charset=utf-8",
                    body.as_bytes(),
                );
            }
        }
        if let Some(file_path) = resolve_safe_asset(dir, path_only) {
            if let Ok(bytes) = fs::read(&file_path) {
                let mime = mime_for_path(&file_path);
                return write_response(&mut stream, "200 OK", mime, &bytes);
            }
        }
        let fallback_index = dir.join("index.html");
        if let Ok(html) = fs::read_to_string(&fallback_index) {
            let body = inject_session_into_html(&html, injected_script);
            return write_response(
                &mut stream,
                "200 OK",
                "text/html; charset=utf-8",
                body.as_bytes(),
            );
        }
    }

    let fallback_html = br#"<!doctype html><html><body style="font-family:monospace;background:#0f172a;color:#e2e8f0;padding:2rem"><h2>kernel-ray UI API</h2><p>Session JSON is available at <a style="color:#38bdf8" href="/api/session">/api/session</a>. Build <code>ui/</code> (<code>npm run build</code>) to serve the full interactive visualizer here.</p></body></html>"#;
    write_response(
        &mut stream,
        "200 OK",
        "text/html; charset=utf-8",
        fallback_html,
    )
}

fn write_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

/// Resolves a URL path safely under `dist_dir`, preventing parent directory traversal.
#[must_use]
pub fn resolve_safe_asset(dist_dir: &Path, request_path: &str) -> Option<PathBuf> {
    let rel = if request_path == "/" {
        "index.html"
    } else {
        request_path.trim_start_matches('/')
    };

    let mut clean = PathBuf::new();
    for comp in Path::new(rel).components() {
        match comp {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }

    let candidate = dist_dir.join(clean);
    candidate.is_file().then_some(candidate)
}

fn resolve_assets_dir(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(dir) = explicit {
        return dir.is_dir().then(|| dir.to_path_buf());
    }
    if let Ok(env_dir) = std::env::var("KERNEL_RAY_UI_DIR") {
        let p = PathBuf::from(env_dir);
        if p.is_dir() {
            return Some(p);
        }
    }
    for candidate in ["ui/dist", "../ui/dist", "../../ui/dist"] {
        let p = PathBuf::from(candidate);
        if p.join("index.html").is_file() {
            return Some(p);
        }
    }
    None
}

fn inject_session_into_html(html: &str, script_tag: &str) -> String {
    if let Some(pos) = html.find("</head>") {
        let mut out = String::with_capacity(html.len() + script_tag.len());
        out.push_str(&html[..pos]);
        out.push_str(script_tag);
        out.push_str(&html[pos..]);
        out
    } else {
        format!("{script_tag}{html}")
    }
}

/// Maps static asset extensions to HTTP Content-Type values.
#[must_use]
pub fn mime_for_path(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "application/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("gif") => "image/gif",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::{mime_for_path, resolve_safe_asset};

    #[test]
    fn blocks_path_traversal_and_resolves_mimes() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join("index.html"), b"<h1>ok</h1>").expect("write index");

        assert!(resolve_safe_asset(dir.path(), "/../etc/passwd").is_none());
        assert_eq!(
            resolve_safe_asset(dir.path(), "/"),
            Some(dir.path().join("index.html"))
        );
        assert_eq!(
            mime_for_path(Path::new("app.js")),
            "application/javascript; charset=utf-8"
        );
        assert_eq!(mime_for_path(Path::new("diagram.svg")), "image/svg+xml");
    }
}
