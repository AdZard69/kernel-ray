use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

use kernel_ray_core::correlator::CorrelatedSession;
use kernel_ray_core::explain::{build_session_narrative, explain_syscall};
use kernel_ray_core::model::{
    EpistemicTag, ExecutionPhaseKind, ProcessExitStatus, ProcessNode, SyscallReturn, TraceEvent,
    TraceEventKind,
};
use kernel_ray_core::PreflightReport;

use crate::cli::{InspectArgs, ViewFlags};
use crate::theme::{
    fd_kind_color, format_check_badge, format_epistemic_badge, paint, paint_bold, palette,
};

/// Prints a colorized host readiness report for `kray doctor`.
pub fn print_preflight(report: &PreflightReport) {
    println!(
        "\n{} {} ({})",
        paint_bold("kernel-ray", palette::BRAND_CYAN),
        paint_bold("preflight diagnostics", palette::BRAND_PURPLE),
        paint(&report.backend, palette::MUTED_SLATE)
    );
    println!("{}", paint(&"─".repeat(64), palette::MUTED_SLATE));
    for check in &report.checks {
        println!(
            "  {}  {:<20} {}",
            format_check_badge(check.severity),
            paint_bold(&check.name, palette::BRAND_CYAN),
            check.detail
        );
    }
    println!();
}

/// Prints a rich colorized correlated view (process tree, folded phases, FDs, graph, timeline).
pub fn print_correlated_summary(
    session: &CorrelatedSession,
    saved_path: Option<&Path>,
    errors_only: bool,
    syscall_filter: Option<&str>,
    limit: usize,
    view: ViewFlags,
    show_raw: bool,
) {
    let bundle = &session.bundle;
    print_session_header(session, saved_path);
    print_process_tree(session);
    print_phases(session, view.show_startup);
    print_top_syscalls(&bundle.events);
    print_fd_highlights(session);
    print_graph_edges(session);

    let hidden_ids = if view.show_startup {
        HashSet::new()
    } else {
        folded_startup_event_ids(session)
    };
    print_events_table(
        &bundle.events,
        &hidden_ids,
        errors_only,
        syscall_filter,
        limit,
    );

    if view.explain {
        print_explanations(session);
    }
    if show_raw {
        print_raw_lines(bundle, limit);
    }
    print_warnings_and_stdio(session, view.show_output);
}

fn print_session_header(session: &CorrelatedSession, saved_path: Option<&Path>) {
    let bundle = &session.bundle;
    let meta = &bundle.metadata;
    let total_ns = meta
        .command
        .ended_at_ns
        .map(|end| u64::try_from((end - meta.command.started_at_ns).max(0)).unwrap_or(0));

    println!(
        "\n{}  {} {}",
        paint_bold("KERNEL-RAY", palette::BRAND_CYAN),
        paint_bold(&meta.command.program, palette::BRAND_PURPLE),
        paint(&meta.command.args.join(" "), palette::MUTED_SLATE)
    );
    println!("{}", paint(&"═".repeat(78), palette::MUTED_SLATE));

    let exit_str = match (meta.command.exit_code, &meta.command.terminating_signal) {
        (Some(0), _) => paint_bold("exit 0", palette::OBSERVED_GREEN),
        (Some(code), _) => paint_bold(&format!("exit {code}"), palette::ERROR_CORAL),
        (None, Some(sig)) => paint_bold(&format!("killed ({sig})"), palette::ERROR_CORAL),
        (None, None) => paint("unknown exit", palette::INFERRED_AMBER),
    };

    println!(
        "  {} {}   {} {}   {} {}   {} {}   {} {}",
        paint("session:", palette::MUTED_SLATE),
        paint_bold(&meta.session_id, palette::BRAND_CYAN),
        paint("status:", palette::MUTED_SLATE),
        exit_str,
        paint("events:", palette::MUTED_SLATE),
        paint_bold(&bundle.events.len().to_string(), palette::INFERRED_AMBER),
        paint("procs:", palette::MUTED_SLATE),
        paint_bold(&session.processes.len().to_string(), palette::PROCESS_PINK),
        paint("wall:", palette::MUTED_SLATE),
        paint(
            &total_ns.map_or_else(|| "n/a".to_string(), format_duration_ns),
            palette::FILE_TEAL
        ),
    );
    if let Some(path) = saved_path {
        println!(
            "  {} {}",
            paint("stored:", palette::MUTED_SLATE),
            paint(&path.display().to_string(), palette::FILE_TEAL)
        );
    }
    println!(
        "  {} {}  {}  {}   {}",
        paint("provenance:", palette::MUTED_SLATE),
        format_epistemic_badge(EpistemicTag::Observed),
        format_epistemic_badge(EpistemicTag::Inferred),
        format_epistemic_badge(EpistemicTag::Explained),
        paint(
            &format!("backend={} warnings={}", meta.backend, meta.warnings.len()),
            palette::MUTED_SLATE
        )
    );
}

fn print_warnings_and_stdio(session: &CorrelatedSession, show_output: bool) {
    let meta = &session.bundle.metadata;
    if !meta.warnings.is_empty() {
        println!(
            "\n{}",
            paint_bold("Parse Warnings", palette::INFERRED_AMBER)
        );
        for warn in meta.warnings.iter().take(10) {
            println!(
                "  {} tid={} line={}: {}",
                paint("!", palette::ERROR_CORAL),
                warn.tid,
                warn.line_number,
                warn.reason
            );
        }
    }

    if show_output {
        print_captured_stdio(&meta.command.stdout, &meta.command.stderr);
    } else {
        println!(
            "\n  {} stdout={} B, stderr={} B {}",
            paint("stdio:", palette::MUTED_SLATE),
            meta.command.stdout.len(),
            meta.command.stderr.len(),
            paint("(pass --show-output to print)", palette::MUTED_SLATE)
        );
    }
    println!();
}

/// Convenience wrapper rendering a loaded correlated session for `kray inspect`.
pub fn print_inspect_session(session: &CorrelatedSession, path: &Path, args: &InspectArgs) {
    print_correlated_summary(
        session,
        Some(path),
        args.errors_only,
        args.syscall.as_deref(),
        args.limit,
        args.view,
        args.raw,
    );
}

fn print_process_tree(session: &CorrelatedSession) {
    if session.processes.is_empty() {
        return;
    }
    println!(
        "\n{} {}",
        paint_bold("Process Tree", palette::PROCESS_PINK),
        format_epistemic_badge(EpistemicTag::Observed)
    );

    let mut children: HashMap<Option<u32>, Vec<&ProcessNode>> = HashMap::new();
    let known_pids: HashSet<u32> = session.processes.iter().map(|p| p.pid).collect();
    for proc_node in &session.processes {
        let parent_key = proc_node.ppid.filter(|ppid| known_pids.contains(ppid));
        children.entry(parent_key).or_default().push(proc_node);
    }

    if let Some(roots) = children.get(&None) {
        for (idx, root) in roots.iter().enumerate() {
            let is_last = idx + 1 == roots.len();
            render_process_branch(root, &children, "", is_last, true);
        }
    }
}

fn render_process_branch(
    node: &ProcessNode,
    children: &HashMap<Option<u32>, Vec<&ProcessNode>>,
    prefix: &str,
    is_last: bool,
    is_root: bool,
) {
    let connector = if is_root {
        "  "
    } else if is_last {
        "└─"
    } else {
        "├─"
    };
    let exe = node.executable.as_deref().unwrap_or("<forked>");
    let exit_badge = match &node.exit_status {
        Some(ProcessExitStatus::Exited(0)) => paint("exit 0", palette::OBSERVED_GREEN),
        Some(ProcessExitStatus::Exited(c)) => paint(&format!("exit {c}"), palette::ERROR_CORAL),
        Some(ProcessExitStatus::Killed { signal }) => {
            paint(&format!("killed {signal}"), palette::ERROR_CORAL)
        }
        Some(ProcessExitStatus::Detached) => paint("detached", palette::INFERRED_AMBER),
        None => paint("running/unknown", palette::MUTED_SLATE),
    };
    let tids_info = if node.tids.len() > 1 {
        paint(
            &format!(" [{} threads]", node.tids.len()),
            palette::BRAND_PURPLE,
        )
    } else {
        String::new()
    };

    println!(
        "{prefix}{} {} {}{}  ({})",
        paint(connector, palette::MUTED_SLATE),
        paint_bold(&format!("pid:{}", node.pid), palette::PROCESS_PINK),
        paint_bold(exe, palette::BRAND_CYAN),
        tids_info,
        exit_badge
    );

    if let Some(kids) = children.get(&Some(node.pid)) {
        let next_prefix = if is_root {
            "    ".to_string()
        } else if is_last {
            format!("{prefix}   ")
        } else {
            format!("{prefix}│  ")
        };
        for (idx, kid) in kids.iter().enumerate() {
            render_process_branch(kid, children, &next_prefix, idx + 1 == kids.len(), false);
        }
    }
}

fn print_phases(session: &CorrelatedSession, show_startup: bool) {
    if session.phases.is_empty() {
        return;
    }
    println!(
        "\n{} {}",
        paint_bold("Execution Phases", palette::INFERRED_AMBER),
        format_epistemic_badge(EpistemicTag::Inferred)
    );
    for phase in &session.phases {
        let color = match phase.kind {
            ExecutionPhaseKind::SpawnAndElfLoading => palette::MUTED_SLATE,
            ExecutionPhaseKind::RuntimeInit => palette::BRAND_PURPLE,
            ExecutionPhaseKind::CoreExecution => palette::OBSERVED_GREEN,
            ExecutionPhaseKind::Teardown => palette::PIPE_GOLD,
        };
        let folded_note = if phase.kind == ExecutionPhaseKind::SpawnAndElfLoading && !show_startup {
            " [folded in timeline; --show-startup to expand]"
        } else {
            ""
        };
        println!(
            "  {}  {:<22} {:>4} syscalls{}",
            paint(&format!("pid:{:<6}", phase.pid), palette::PROCESS_PINK),
            paint_bold(phase.kind.label(), color),
            phase.event_count,
            paint(folded_note, palette::MUTED_SLATE)
        );
    }
}

fn folded_startup_event_ids(session: &CorrelatedSession) -> HashSet<u64> {
    let mut hidden = HashSet::new();
    for phase in &session.phases {
        if phase.kind == ExecutionPhaseKind::SpawnAndElfLoading {
            for event in &session.bundle.events {
                if event.pid == Some(phase.pid)
                    && event.id >= phase.start_event_id
                    && event.id <= phase.end_event_id
                {
                    hidden.insert(event.id);
                }
            }
        }
    }
    hidden
}

fn print_top_syscalls(events: &[TraceEvent]) {
    let mut counts: HashMap<&str, (u64, u64, u64)> = HashMap::new();
    for ev in events {
        if let TraceEventKind::Syscall {
            name, return_value, ..
        } = &ev.kind
        {
            let entry = counts.entry(name.as_str()).or_insert((0, 0, 0));
            entry.0 += 1;
            entry.1 += ev.duration_ns.unwrap_or(0);
            if return_value.is_error() {
                entry.2 += 1;
            }
        }
    }
    if counts.is_empty() {
        return;
    }

    let mut ranked: Vec<(&str, (u64, u64, u64))> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then_with(|| a.0.cmp(b.0)));

    let max_count = ranked.first().map_or(1, |(_, (c, _, _))| *c).max(1);
    println!(
        "\n{}",
        paint_bold("Syscall Breakdown", palette::BRAND_PURPLE)
    );
    for (name, (count, dur_ns, errs)) in ranked.into_iter().take(8) {
        let bar_len = usize::try_from((count * 20).div_ceil(max_count))
            .unwrap_or(1)
            .clamp(1, 20);
        let bar = "█".repeat(bar_len);
        let track = "░".repeat(20 - bar_len);
        let err_tag = if errs > 0 {
            paint(&format!(" ({errs} err)"), palette::ERROR_CORAL)
        } else {
            String::new()
        };
        println!(
            "  {:<16} {}{} {:>5}  {}{}",
            paint_bold(name, palette::BRAND_CYAN),
            paint(&bar, palette::OBSERVED_GREEN),
            paint(&track, palette::MUTED_SLATE),
            count,
            paint(&format_duration_ns(dur_ns), palette::MUTED_SLATE),
            err_tag
        );
    }
}

fn print_fd_highlights(session: &CorrelatedSession) {
    let mut non_stdio: Vec<_> = session
        .fds
        .iter()
        .filter(|fd| fd.fd > 2 || fd.opened_at_event_id.is_some())
        .collect();
    if non_stdio.is_empty() {
        return;
    }
    non_stdio.dedup_by(|a, b| a.pid == b.pid && a.fd == b.fd && a.target == b.target);

    println!(
        "\n{} {}",
        paint_bold("Tracked File Descriptors", palette::FILE_TEAL),
        format_epistemic_badge(EpistemicTag::Inferred)
    );
    for entry in non_stdio.into_iter().take(10) {
        let color = fd_kind_color(entry.kind);
        let flags = if entry.close_on_exec {
            " [CLOEXEC]"
        } else {
            ""
        };
        let state = if entry.closed_at_event_id.is_some() {
            "closed"
        } else {
            "open"
        };
        println!(
            "  {}  fd:{:<3}  {:<10}  {}{}",
            paint(&format!("pid:{}", entry.pid), palette::PROCESS_PINK),
            entry.fd,
            paint(&format!("{:?}", entry.kind).to_lowercase(), color),
            paint(&truncate(&entry.target, 48), color),
            paint(&format!("{flags} ({state})"), palette::MUTED_SLATE)
        );
    }
}

fn print_graph_edges(session: &CorrelatedSession) {
    if session.edges.is_empty() {
        return;
    }
    let mut sorted: Vec<_> = session.edges.iter().collect();
    sorted.sort_by_key(|a| std::cmp::Reverse(a.syscall_count));

    println!(
        "\n{} {}",
        paint_bold(
            "Entity Interactions (Aggregated Graph)",
            palette::SOCKET_BLUE
        ),
        format_epistemic_badge(EpistemicTag::Inferred)
    );
    for edge in sorted.into_iter().take(10) {
        let err_suffix = if edge.error_count > 0 {
            paint(
                &format!(" [{} err]", edge.error_count),
                palette::ERROR_CORAL,
            )
        } else {
            String::new()
        };
        println!(
            "  {} {} {} ({}x){}",
            paint(&edge.source, palette::PROCESS_PINK),
            paint(
                &format!("──{:?}──▶", edge.relation).to_lowercase(),
                palette::INFERRED_AMBER
            ),
            paint(&truncate(&edge.target, 44), palette::FILE_TEAL),
            edge.syscall_count,
            err_suffix
        );
    }
}

fn print_events_table(
    events: &[TraceEvent],
    hidden_ids: &HashSet<u64>,
    errors_only: bool,
    syscall_filter: Option<&str>,
    limit: usize,
) {
    let base_ts = events.first().map_or(0, |e| e.timestamp_ns);
    let filtered: Vec<&TraceEvent> = events
        .iter()
        .filter(|ev| {
            if hidden_ids.contains(&ev.id) && !errors_only && syscall_filter.is_none() {
                return false;
            }
            match &ev.kind {
                TraceEventKind::Syscall {
                    name, return_value, ..
                } => {
                    let err_ok = !errors_only || return_value.is_error();
                    let name_ok = syscall_filter.is_none_or(|f| name.contains(f));
                    err_ok && name_ok
                }
                _ => !errors_only && syscall_filter.is_none(),
            }
        })
        .collect();

    println!(
        "\n{} ({} shown of {} matching)",
        paint_bold("Timeline Events", palette::BRAND_CYAN),
        filtered.len().min(limit),
        filtered.len()
    );

    for ev in filtered.into_iter().take(limit) {
        let rel_ns = u64::try_from((ev.timestamp_ns - base_ts).max(0)).unwrap_or(0);
        let offset_str = format!("+{:>9}", format_duration_ns(rel_ns));
        let pid_str = paint(
            &format!("pid:{}", ev.pid.unwrap_or(ev.tid)),
            palette::PROCESS_PINK,
        );

        match &ev.kind {
            TraceEventKind::Syscall {
                name,
                raw_args,
                return_value,
                ..
            } => {
                let args_preview = truncate(raw_args, 44);
                let return_text = format_return(return_value);
                let dur_str = ev
                    .duration_ns
                    .map_or_else(String::new, |d| format!("<{}>", format_duration_ns(d)));
                println!(
                    "  {}  {:<10} {}({}) = {} {}",
                    paint(&offset_str, palette::MUTED_SLATE),
                    pid_str,
                    paint_bold(name, palette::BRAND_CYAN),
                    paint(&args_preview, palette::MUTED_SLATE),
                    return_text,
                    paint(&dur_str, palette::MUTED_SLATE)
                );
            }
            TraceEventKind::Signal { signal, detail } => {
                println!(
                    "  {}  {:<10} {} {}",
                    paint(&offset_str, palette::MUTED_SLATE),
                    pid_str,
                    paint_bold(signal, palette::BRAND_PURPLE),
                    paint(&truncate(detail, 54), palette::MUTED_SLATE)
                );
            }
            TraceEventKind::ProcessExit { status } => {
                println!(
                    "  {}  {:<10} {}",
                    paint(&offset_str, palette::MUTED_SLATE),
                    pid_str,
                    paint_bold(&format!("{status:?}"), palette::INFERRED_AMBER)
                );
            }
            TraceEventKind::Unparsed { raw, reason } => {
                println!(
                    "  {}  {:<10} {} ({})",
                    paint(&offset_str, palette::MUTED_SLATE),
                    pid_str,
                    paint_bold("UNPARSED", palette::ERROR_CORAL),
                    truncate(&format!("{reason}: {raw}"), 54)
                );
            }
        }
    }
}

fn print_explanations(session: &CorrelatedSession) {
    println!(
        "\n{} {}",
        paint_bold(
            "Execution Walkthrough & Kernel Context",
            palette::EXPLAINED_VIOLET
        ),
        format_epistemic_badge(EpistemicTag::Explained)
    );
    for (tag, note) in build_session_narrative(session) {
        println!("  {} {}", format_epistemic_badge(tag), note);
    }

    let mut unique_calls = BTreeSet::new();
    for ev in &session.bundle.events {
        if let Some(name) = ev.syscall_name() {
            unique_calls.insert(name);
        }
    }

    println!(
        "\n{}",
        paint_bold("Key Syscalls Explained", palette::EXPLAINED_VIOLET)
    );
    for name in unique_calls.into_iter().take(12) {
        let info = explain_syscall(name);
        println!(
            "  {:<15} [{}] {}",
            paint_bold(&info.syscall, palette::BRAND_CYAN),
            paint(info.subsystem.label(), palette::EXPLAINED_VIOLET),
            info.summary
        );
    }
}

fn print_raw_lines(bundle: &kernel_ray_core::ObservationBundle, limit: usize) {
    println!("\n{}", paint_bold("Raw Trace Lines", palette::MUTED_SLATE));
    for line in bundle.raw_lines.iter().take(limit) {
        println!(
            "  {} {}",
            paint(
                &format!("[{}:{}]", line.tid, line.line_number),
                palette::PROCESS_PINK
            ),
            truncate(&line.raw, 96)
        );
    }
}

fn print_captured_stdio(stdout: &[u8], stderr: &[u8]) {
    if !stdout.is_empty() {
        println!(
            "\n{}",
            paint_bold("Captured stdout", palette::OBSERVED_GREEN)
        );
        println!("{}", String::from_utf8_lossy(stdout).trim_end());
    }
    if !stderr.is_empty() {
        println!("\n{}", paint_bold("Captured stderr", palette::ERROR_CORAL));
        println!("{}", String::from_utf8_lossy(stderr).trim_end());
    }
}

fn format_return(ret: &SyscallReturn) -> String {
    match ret {
        SyscallReturn::Signed(v) => paint(&v.to_string(), palette::OBSERVED_GREEN),
        SyscallReturn::Address(addr) => paint(&format!("0x{addr:x}"), palette::BRAND_PURPLE),
        SyscallReturn::Fd(ann) => paint(
            &format!("{}<{}>", ann.fd.unwrap_or(-1), truncate(&ann.target, 28)),
            fd_kind_color(ann.kind),
        ),
        SyscallReturn::Error { code, errno, .. } => {
            paint_bold(&format!("{code} {errno}"), palette::ERROR_CORAL)
        }
        SyscallReturn::Unfinished => paint("unfinished", palette::INFERRED_AMBER),
        SyscallReturn::Detached => paint("detached", palette::INFERRED_AMBER),
        SyscallReturn::Other(text) => paint(&truncate(text, 24), palette::MUTED_SLATE),
    }
}

fn format_duration_ns(ns: u64) -> String {
    if ns < 1_000 {
        format!("{ns}ns")
    } else if ns < 1_000_000 {
        let tenths = ns / 100;
        format!("{}.{}us", tenths / 10, tenths % 10)
    } else if ns < 1_000_000_000 {
        let hundredths = ns / 10_000;
        format!("{}.{:02}ms", hundredths / 100, hundredths % 100)
    } else {
        let hundredths = ns / 10_000_000;
        format!("{}.{:02}s", hundredths / 100, hundredths % 100)
    }
}

fn truncate(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        collected
    }
}

#[cfg(test)]
mod tests {
    use super::format_duration_ns;

    #[test]
    fn formats_nanoseconds_across_human_scales() {
        assert_eq!(format_duration_ns(450), "450ns");
        assert_eq!(format_duration_ns(39_000), "39.0us");
        assert_eq!(format_duration_ns(2_500_000), "2.50ms");
        assert_eq!(format_duration_ns(1_250_000_000), "1.25s");
    }
}
