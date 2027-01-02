use std::process::ExitCode;

use tracing_subscriber::EnvFilter;

pub mod cli;
pub mod commands;
pub mod config;
pub mod error;
pub mod link;
pub mod os;
pub mod registry;
pub mod style;
mod variables;

pub fn run(cli: cli::Cli) -> ExitCode {
    init_tracing(cli.verbose);

    match commands::dispatch(cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(1)
        }
    }
}

fn init_tracing(verbose: bool) {
    let from_environment =
        || EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("dotfm=warn"));
    let filter = if verbose {
        EnvFilter::new("dotfm=debug")
    } else {
        from_environment()
    };
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .with_target(false)
        .without_time()
        .try_init();
}
