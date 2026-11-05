//! `tabboz`: command-line adapter around `tabboz-core`.

mod balance;
mod fmt;
mod validate;

use std::fs;
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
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
    /// Rewrite scenario files in the canonical layout.
    ///
    /// Each file is validated like `tabboz validate` first; a file that fails
    /// is reported and left untouched. Files whose layout changes are
    /// rewritten and listed as `<file>: formatted`; files already canonical
    /// are not written. With `--check`, nothing is written and each
    /// non-canonical file is reported as `<file>: not formatted`. Exits with 1
    /// if any file fails validation, cannot be written, or (with `--check`)
    /// is not formatted.
    Fmt {
        /// Scenario files to format.
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// Only check that the files are formatted.
        #[arg(long)]
        check: bool,
    },
    /// Run seeded rollouts and check the scenario-validator balance thresholds.
    ///
    /// Policies: `random` (uniform over legal actions) and, per action,
    /// `greedy:<id>` (that action when legal, otherwise random). Episode `e`
    /// uses seed `seed + e` for the engine and, on a separate PRNG stream,
    /// for the policy. Prints a Markdown report, or JSON with `--json`. The
    /// file is validated like `tabboz validate` first; exits with 1 if it
    /// fails. Failed thresholds are reported, not turned into an exit code.
    Balance {
        /// Scenario file.
        file: PathBuf,
        /// Episodes per policy.
        #[arg(long, default_value = "1000")]
        episodes: NonZeroU64,
        /// Seed of the first episode.
        #[arg(long, default_value_t = 0)]
        seed: u64,
        /// Print the report as JSON instead of Markdown.
        #[arg(long)]
        json: bool,
    },
}

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::Validate { files } => run_validate(&files),
        Command::Fmt { files, check } => run_fmt(&files, check),
        Command::Balance {
            file,
            episodes,
            seed,
            json,
        } => run_balance(&file, episodes, seed, json),
    }
}

fn run_balance(file: &Path, episodes: NonZeroU64, seed: u64, json: bool) -> ExitCode {
    let validator = match validate::schema_validator() {
        Ok(validator) => validator,
        Err(message) => {
            eprintln!("tabboz: {message}");
            return ExitCode::FAILURE;
        }
    };
    let scenario = match validate::load(&validator, file) {
        Ok(scenario) => scenario,
        Err(errors) => {
            for error in errors {
                eprintln!("{}: {error}", file.display());
            }
            return ExitCode::FAILURE;
        }
    };
    match balance::run(scenario, episodes, seed) {
        Ok(report) if json => println!("{:#}", report.to_json()),
        Ok(report) => print!("{}", report.to_markdown()),
        Err(message) => {
            eprintln!("{}: {message}", file.display());
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

fn run_fmt(files: &[PathBuf], check: bool) -> ExitCode {
    let validator = match validate::schema_validator() {
        Ok(validator) => validator,
        Err(message) => {
            eprintln!("tabboz: {message}");
            return ExitCode::FAILURE;
        }
    };
    let mut failed = false;
    for file in files {
        let loaded = match validate::load_file(&validator, file) {
            Ok(loaded) => loaded,
            Err(errors) => {
                failed = true;
                for error in errors {
                    eprintln!("{}: {error}", file.display());
                }
                continue;
            }
        };
        let formatted = fmt::canonical(&loaded.document);
        if formatted == loaded.text {
            continue;
        }
        if check {
            failed = true;
            eprintln!("{}: not formatted", file.display());
        } else if let Err(error) = fs::write(file, formatted) {
            failed = true;
            eprintln!("{}: cannot write file: {error}", file.display());
        } else {
            println!("{}: formatted", file.display());
        }
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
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
