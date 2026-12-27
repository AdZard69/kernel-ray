use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use kernel_ray_cli::cli::{Cli, Command, InspectArgs};
use kernel_ray_cli::render::{print_inspect_bundle, print_observation_summary, print_preflight};
use kernel_ray_cli::theme::{paint_bold, palette};
use kernel_ray_core::storage::SessionStore;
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
    let db_path = cli.out.clone().unwrap_or_else(|| {
        PathBuf::from(format!(
            ".kernel-ray/sessions/{}.kray.db",
            bundle.metadata.session_id
        ))
    });

    let mut store = SessionStore::open(&db_path)?;
    store.save_observation(&bundle)?;

    print_observation_summary(
        &bundle,
        Some(&db_path),
        false,
        None,
        cli.limit,
        cli.view.show_output,
        false,
    );

    let exit_u8 = bundle
        .metadata
        .command
        .exit_code
        .and_then(|c| u8::try_from(c).ok())
        .unwrap_or(1);
    Ok(ExitCode::from(exit_u8))
}

fn handle_inspect(args: &InspectArgs) -> Result<ExitCode> {
    let store = SessionStore::open(&args.session_db)?;
    let session_id = match &args.session_id {
        Some(id) => id.clone(),
        None => store.latest_session_id()?.ok_or_else(|| {
            CoreError::Storage("session database contains no sessions".to_string())
        })?,
    };

    let bundle = store
        .load_observation(&session_id)?
        .ok_or_else(|| CoreError::Storage(format!("session `{session_id}` not found")))?;

    print_inspect_bundle(&bundle, &args.session_db, args);
    Ok(ExitCode::SUCCESS)
}
