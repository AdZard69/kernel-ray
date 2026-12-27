use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

/// Top-level CLI for `kray` (`kernel-ray`).
#[derive(Debug, Parser)]
#[command(
    name = "kray",
    version,
    about = "Universal Linux command execution observer and visualizer",
    long_about = "Observe arbitrary Linux executables, inspect syscalls, process trees, and file descriptors.\n\nExamples:\n  kray ls -la /tmp\n  kray --explain grep -rn \"TODO\" src/\n  kray --out trace.kray.db python3 script.py\n  kray inspect trace.kray.db --explain\n  kray export trace.kray.db --format perfetto -o trace.perfetto.json\n  kray ui trace.kray.db",
    subcommand_precedence_over_arg = true
)]
pub struct Cli {
    /// Path to save the recorded `.kray.db` SQLite session when observing a command.
    #[arg(short, long, value_name = "PATH")]
    pub out: Option<PathBuf>,

    /// Maximum captured bytes per syscall string argument (`strace -s`).
    #[arg(long, default_value_t = 128, value_name = "BYTES")]
    pub string_limit: usize,

    /// Maximum timeline events printed in the terminal summary.
    #[arg(long, default_value_t = 30, value_name = "N")]
    pub limit: usize,

    #[command(flatten)]
    pub view: ViewFlags,

    #[command(subcommand)]
    pub command: Command,
}

/// Shared display flags across `kray <cmd>` and `kray inspect`.
#[derive(Debug, Args, Clone, Copy, Default)]
pub struct ViewFlags {
    /// Expand dynamic linker (`ld.so`) startup syscalls instead of folding them.
    #[arg(long)]
    pub show_startup: bool,

    /// Print educational explanations and kernel subsystem context for observed syscalls.
    #[arg(long)]
    pub explain: bool,

    /// Print full command stdout/stderr captured during observation.
    #[arg(long)]
    pub show_output: bool,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Check host tracing readiness (`strace`, `ptrace_scope`, and optional target binary).
    Doctor {
        /// Optional executable to inspect for existence and SUID/SGID mode bits.
        #[arg(long, value_name = "EXECUTABLE")]
        target: Option<String>,
    },

    /// Inspect a previously saved `.kray.db` execution session.
    Inspect(InspectArgs),

    /// Export a saved `.kray.db` session for Perfetto or UI JSON consumption.
    Export(ExportArgs),

    /// Launch the interactive local web visualizer for a saved `.kray.db` session.
    Ui(UiArgs),

    /// Explicitly run and observe a command (useful when the command name matches a subcommand).
    Run {
        /// Target command and arguments after `--`.
        #[arg(required = true, num_args = 1.., trailing_var_arg = true, allow_hyphen_values = true)]
        argv: Vec<String>,
    },

    /// Observe any Linux command directly via `kray <cmd> [args...]`.
    #[command(external_subcommand)]
    External(Vec<String>),
}

/// Filtering and display options for `kray inspect`.
#[derive(Debug, Args)]
pub struct InspectArgs {
    /// Path to the `.kray.db` SQLite file.
    pub session_db: PathBuf,

    /// Optional session ID if the database holds multiple captures.
    #[arg(long)]
    pub session_id: Option<String>,

    /// Show only failed syscalls (errno != 0).
    #[arg(long)]
    pub errors_only: bool,

    /// Filter events by syscall name substring.
    #[arg(long)]
    pub syscall: Option<String>,

    /// Maximum events to display.
    #[arg(long, default_value_t = 50)]
    pub limit: usize,

    /// Also print raw unparsed `strace` lines.
    #[arg(long)]
    pub raw: bool,

    #[command(flatten)]
    pub view: ViewFlags,
}

/// Supported export formats for `kray export`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ExportFormat {
    Perfetto,
    Json,
}

/// Options for `kray export`.
#[derive(Debug, Args)]
pub struct ExportArgs {
    /// Path to the `.kray.db` SQLite file.
    pub session_db: PathBuf,

    /// Target export format.
    #[arg(long, value_enum, default_value_t = ExportFormat::Perfetto)]
    pub format: ExportFormat,

    /// Optional session ID if the database holds multiple captures.
    #[arg(long)]
    pub session_id: Option<String>,

    /// Output file path.
    #[arg(short, long, value_name = "PATH")]
    pub output: PathBuf,
}

/// Options for `kray ui`.
#[derive(Debug, Args)]
pub struct UiArgs {
    /// Path to the `.kray.db` SQLite file.
    pub session_db: PathBuf,

    /// Optional session ID if the database holds multiple captures.
    #[arg(long)]
    pub session_id: Option<String>,

    /// Localhost TCP port to serve the visualizer on.
    #[arg(long, default_value_t = 7420)]
    pub port: u16,

    /// Optional directory containing built frontend `dist` assets.
    #[arg(long, value_name = "DIR")]
    pub assets_dir: Option<PathBuf>,
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::{Cli, Command, ExportFormat};

    #[test]
    fn parses_direct_external_command_with_flags() {
        let parsed =
            Cli::try_parse_from(["kray", "--explain", "ls", "-la", "/tmp"]).expect("parse kray ls");
        assert!(parsed.out.is_none());
        assert!(parsed.view.explain);
        assert_eq!(
            match parsed.command {
                Command::External(argv) => argv,
                other => panic!("expected external command, got {other:?}"),
            },
            vec!["ls", "-la", "/tmp"]
        );
    }

    #[test]
    fn parses_output_flag_with_direct_command_and_subcommands() {
        let parsed =
            Cli::try_parse_from(["kray", "--out", "my.kray.db", "python3", "-c", "print(1)"])
                .expect("parse kray --out");
        assert_eq!(
            parsed.out.as_deref(),
            Some(std::path::Path::new("my.kray.db"))
        );
        assert!(matches!(parsed.command, Command::External(_)));

        let doc =
            Cli::try_parse_from(["kray", "doctor", "--target", "sudo"]).expect("parse doctor");
        assert!(matches!(
            doc.command,
            Command::Doctor {
                target: Some(ref t)
            } if t == "sudo"
        ));

        let ins =
            Cli::try_parse_from(["kray", "inspect", "s.kray.db", "--errors-only", "--explain"])
                .expect("parse inspect");
        assert!(matches!(
            ins.command,
            Command::Inspect(ref a) if a.errors_only && a.view.explain
        ));

        let exp = Cli::try_parse_from([
            "kray",
            "export",
            "s.kray.db",
            "--format",
            "json",
            "-o",
            "trace.json",
        ])
        .expect("parse export");
        assert!(matches!(exp.command, Command::Export(ref e) if e.format == ExportFormat::Json));

        let ui =
            Cli::try_parse_from(["kray", "ui", "s.kray.db", "--port", "8080"]).expect("parse ui");
        assert!(matches!(ui.command, Command::Ui(ref u) if u.port == 8080));
    }

    #[test]
    fn parses_explicit_run_for_subcommand_name_collision() {
        let parsed = Cli::try_parse_from(["kray", "run", "--", "inspect", "--help"])
            .expect("parse explicit run");
        assert_eq!(
            match parsed.command {
                Command::Run { argv } => argv,
                other => panic!("expected run, got {other:?}"),
            },
            vec!["inspect", "--help"]
        );
    }
}
