//! `tabboz`: command-line adapter around `tabboz-core`.

mod validate;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

/// Play, validate, format, and balance open-tabboz scenarios.
#[derive(Debug, Parser)]
#[command(name = "tabboz", version = tabboz_core::version())]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Check scenario files against the JSON Schema and the engine's loader.
    ///
    /// Every file is checked. Errors are printed as `<file>: <path>:
    /// <message>`. Exits with 1 if any file fails.
    Validate {
        /// Scenario files to check.
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
}

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::Validate { files } => run_validate(&files),
    }
}

fn run_validate(files: &[PathBuf]) -> ExitCode {
    let validator = match validate::schema_validator() {
        Ok(validator) => validator,
        Err(message) => {
            eprintln!("tabboz: {message}");
            return ExitCode::FAILURE;
        }
    };
    let mut failed = false;
    for file in files {
        match validate::load(&validator, file) {
            Ok(_) => println!("{}: OK", file.display()),
            Err(errors) => {
                failed = true;
                for error in errors {
                    eprintln!("{}: {error}", file.display());
                }
            }
        }
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
