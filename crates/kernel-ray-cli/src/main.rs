use std::fs::File;
use std::io::BufWriter;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use kernel_ray_cli::cli::{Cli, Command, ExportArgs, ExportFormat, InspectArgs, UiArgs};
use kernel_ray_cli::render::{print_correlated_summary, print_inspect_session, print_preflight};
use kernel_ray_cli::server::serve_session_ui;
use kernel_ray_cli::theme::{paint, paint_bold, palette};
use kernel_ray_core::correlator::{correlate_session, CorrelatedSession};
use kernel_ray_core::storage::{write_perfetto_json, write_ui_json, SessionStore};
use kernel_ray_core::{CoreError, ObservationRequest, Result, TraceBackend};
use kernel_ray_strace::StraceBackend;

fn main() -> ExitCode {
    let cli = Cli::parse();
    match execute(&cli) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("{} {err}", paint_bold("error:", palette::ERROR_CORAL));
            ExitCode::FAILURE
        }
    }
}

fn execute(cli: &Cli) -> Result<ExitCode> {
    let backend = StraceBackend::new();

    match &cli.command {
        Command::Doctor { target } => {
            let report = backend.preflight(target.as_deref());
            print_preflight(&report);
            if report.has_failures() {
                Ok(ExitCode::FAILURE)
            } else {
                Ok(ExitCode::SUCCESS)
            }
        }
        Command::Inspect(args) => handle_inspect(args),
        Command::Export(args) => handle_export(args),
        Command::Ui(args) => handle_ui(args),
        Command::Run { argv } | Command::External(argv) => handle_observe(cli, backend, argv),
    }
}

fn handle_observe(cli: &Cli, backend: StraceBackend, cmdline: &[String]) -> Result<ExitCode> {
    let Some((program, args)) = cmdline.split_first() else {
        return Err(CoreError::Backend(
            "no command provided to observe".to_string(),
        ));
    };

    let mut request = ObservationRequest::new(program, args.to_vec());
    request.string_limit = cli.string_limit;

    let bundle = backend.observe(&request)?;
    let correlated = correlate_session(bundle);

    let db_path = cli.out.clone().unwrap_or_else(|| {
        PathBuf::from(format!(
            ".kernel-ray/sessions/{}.kray.db",
            correlated.bundle.metadata.session_id
        ))
    });

    let mut store = SessionStore::open(&db_path)?;
    store.save_correlated(&correlated)?;

    print_correlated_summary(
        &correlated,
        Some(&db_path),
        false,
        None,
        cli.limit,
        cli.view,
        false,
    );

    let exit_u8 = correlated
        .bundle
        .metadata
        .command
        .exit_code
        .and_then(|c| u8::try_from(c).ok())
        .unwrap_or(1);
    Ok(ExitCode::from(exit_u8))
}

fn handle_inspect(args: &InspectArgs) -> Result<ExitCode> {
    let (_, session) = load_session(&args.session_db, args.session_id.as_deref())?;
    print_inspect_session(&session, &args.session_db, args);
    Ok(ExitCode::SUCCESS)
}

fn handle_export(args: &ExportArgs) -> Result<ExitCode> {
    let (session_id, session) = load_session(&args.session_db, args.session_id.as_deref())?;

    if let Some(parent) = args.output.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let file = File::create(&args.output)?;
    let writer = BufWriter::new(file);

    match args.format {
        ExportFormat::Perfetto => write_perfetto_json(&session, writer)?,
        ExportFormat::Json => write_ui_json(&session, writer)?,
    }

    println!(
        "{} exported {} events for session {} to {}",
        paint_bold("ok:", palette::OBSERVED_GREEN),
        session.bundle.events.len(),
        paint(&session_id, palette::BRAND_CYAN),
        paint(&args.output.display().to_string(), palette::FILE_TEAL),
    );
    Ok(ExitCode::SUCCESS)
}

fn handle_ui(args: &UiArgs) -> Result<ExitCode> {
    let (_, session) = load_session(&args.session_db, args.session_id.as_deref())?;
    serve_session_ui(&session, args.port, args.assets_dir.as_deref())?;
    Ok(ExitCode::SUCCESS)
}

fn load_session(
    db_path: &std::path::Path,
    explicit_id: Option<&str>,
) -> Result<(String, CorrelatedSession)> {
    let store = SessionStore::open_existing(db_path)?;
    let session_id = match explicit_id {
        Some(id) => id.to_string(),
        None => store.latest_session_id()?.ok_or_else(|| {
            CoreError::Storage("session database contains no sessions".to_string())
        })?,
    };

    let session = store
        .load_correlated(&session_id)?
        .ok_or_else(|| CoreError::Storage(format!("session `{session_id}` not found")))?;
    Ok((session_id, session))
}
