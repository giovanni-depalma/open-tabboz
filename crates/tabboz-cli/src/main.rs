//! `tabboz`: command-line adapter around `tabboz-core`.

mod balance;
mod fmt;
mod play;
mod validate;

use std::fs;
use std::io::{self, IsTerminal};
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use clap::{Parser, Subcommand};

/// Play, replay, validate, format, and balance open-tabboz scenarios.
#[derive(Debug, Parser)]
#[command(name = "tabboz", version = tabboz_core::version())]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Play a scenario in the terminal.
    ///
    /// Each turn shows the stats, the actions (unavailable ones with the
    /// reason; ones blocked only by hidden requirements are left out, and
    /// every action keeps its number), and reads a choice: an action number,
    /// an action id, or `q` to quit. The file is validated like `tabboz
    /// validate` first. Exits with 1 if it fails, or if the input closes
    /// before the game ends.
    Play {
        /// Scenario file.
        file: PathBuf,
        /// Seed of the episode (default: derived from the clock, and printed).
        #[arg(long)]
        seed: Option<u64>,
        /// Write the seed, the actions taken, and the final state to this
        /// file when the game stops, for `tabboz replay`.
        #[arg(long)]
        record: Option<PathBuf>,
    },
    /// Replay a game recorded with `tabboz play --record`.
    ///
    /// Prints each step and the end screen, then checks that the final state
    /// equals the recorded one. Exits with 1 if the scenario fails
    /// validation, the record does not fit it, or the final state differs.
    Replay {
        /// Scenario file the game was recorded on.
        file: PathBuf,
        /// Record file written by `tabboz play --record`.
        record: PathBuf,
    },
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
    ///
    /// Each `--witness` is a record written by `tabboz play --record`,
    /// checked like `tabboz replay`; one that ends in victory makes the game
    /// winnable even when no policy wins. Exits with 1 if a witness can't be
    /// read, doesn't fit the scenario, or doesn't reach its recorded final
    /// state.
    ///
    /// Each `--policy rollout:<samples>x<depth>` adds an informational
    /// policy that plays `--rollout-episodes` episodes. Before each step it
    /// tries every legal action on a copy of the engine, plays `samples`
    /// random continuations of up to `depth` steps after it, and takes the
    /// action with the most summed scenario reward (ties broken at random).
    /// No check judges it. The copy shares the engine's future random draws
    /// for that seed, so a win it finds is a real game, but its rates are
    /// optimistic.
    ///
    /// Each `--policy max:<stat id>` (or `min:<stat id>`) adds an
    /// informational policy that plays `--episodes` episodes. Before each
    /// step it takes the legal action that declares the largest (smallest)
    /// change of the stat: its `effects`, minus the price of the item it
    /// buys (ties broken at random). Outcomes and status `action_scaling`
    /// are not counted. No check judges it. Exits with 2 if the scenario
    /// declares no such stat.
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
        /// Record of a game on this scenario, as evidence that it can be
        /// won (repeatable).
        #[arg(long = "witness", value_name = "PATH")]
        witnesses: Vec<PathBuf>,
        /// Extra informational policy (repeatable):
        /// `rollout:<samples>x<depth>`, e.g. `rollout:4x10`, or
        /// `max:<stat id>` / `min:<stat id>`, e.g. `max:gold`.
        #[arg(long = "policy", value_name = "POLICY")]
        policies: Vec<balance::PolicySpec>,
        /// Episodes per rollout policy [default: 20]; needs a
        /// `rollout:<samples>x<depth>` policy.
        #[arg(long, requires = "policies")]
        rollout_episodes: Option<NonZeroU64>,
    },
}

/// Episodes per rollout policy when `--rollout-episodes` is not given.
const DEFAULT_ROLLOUT_EPISODES: NonZeroU64 = NonZeroU64::new(20).unwrap();

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::Play { file, seed, record } => run_play(&file, seed, record.as_deref()),
        Command::Replay { file, record } => run_replay(&file, &record),
        Command::Validate { files } => run_validate(&files),
        Command::Fmt { files, check } => run_fmt(&files, check),
        Command::Balance {
            file,
            episodes,
            seed,
            json,
            witnesses,
            policies,
            rollout_episodes,
        } => {
            // A repeated spec would add a second row with the same name.
            let mut unique = Vec::new();
            for policy in policies {
                if !unique.contains(&policy) {
                    unique.push(policy);
                }
            }
            let has_rollout = unique
                .iter()
                .any(|p| matches!(p, balance::PolicySpec::Rollout(_)));
            if rollout_episodes.is_some() && !has_rollout {
                eprintln!("tabboz: --rollout-episodes needs a rollout:<samples>x<depth> policy");
                return ExitCode::from(2);
            }
            let extra = balance::ExtraPolicies {
                policies: unique,
                rollout_episodes: rollout_episodes.unwrap_or(DEFAULT_ROLLOUT_EPISODES),
            };
            run_balance(&file, episodes, seed, json, &witnesses, &extra)
        }
    }
}

/// Validates and loads `file` like `tabboz validate`, reporting errors.
fn load_scenario(file: &Path) -> Option<tabboz_core::Scenario> {
    let validator = match validate::schema_validator() {
        Ok(validator) => validator,
        Err(message) => {
            eprintln!("tabboz: {message}");
            return None;
        }
    };
    match validate::load(&validator, file) {
        Ok(scenario) => Some(scenario),
        Err(errors) => {
            for error in errors {
                eprintln!("{}: {error}", file.display());
            }
            None
        }
    }
}

fn run_play(file: &Path, seed: Option<u64>, record: Option<&Path>) -> ExitCode {
    let Some(scenario) = load_scenario(file) else {
        return ExitCode::FAILURE;
    };
    // The clock only picks a default seed; the engine never reads it.
    let seed = seed.unwrap_or_else(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| {
                elapsed.as_secs() ^ u64::from(elapsed.subsec_nanos())
            })
    });
    let mut game = play::Game::new(scenario, seed);
    let style = play::Style {
        color: io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none(),
    };
    let stop = game.play(&mut io::stdin().lock(), &mut io::stdout().lock(), style);
    let mut failed = false;
    if let Some(path) = record {
        // Through `Value`, whose object keys are sorted, so the file layout
        // stays the one `--record` has always written.
        let written = serde_json::to_value(game.record())
            .map_err(io::Error::other)
            .and_then(|value| fs::write(path, format!("{value:#}\n")));
        if let Err(error) = written {
            failed = true;
            eprintln!("{}: cannot write record: {error}", path.display());
        }
    }
    match stop {
        Ok(play::Stop::Ended | play::Stop::Quit) => {}
        Ok(play::Stop::InputClosed) => {
            failed = true;
            eprintln!("tabboz: input closed before the game ended");
        }
        Err(error) => {
            failed = true;
            eprintln!("tabboz: {error}");
        }
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// Reads and parses a record file.
fn read_record(record: &Path) -> Result<serde_json::Value, String> {
    let text = fs::read_to_string(record).map_err(|error| format!("cannot read file: {error}"))?;
    serde_json::from_str(&text).map_err(|error| format!("invalid JSON: {error}"))
}

fn run_replay(file: &Path, record: &Path) -> ExitCode {
    let Some(scenario) = load_scenario(file) else {
        return ExitCode::FAILURE;
    };
    let result = read_record(record)
        .and_then(|value| play::replay(scenario, &value, &mut io::stdout().lock()));
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => {
            eprintln!(
                "{}: final state differs from the recording",
                record.display()
            );
            ExitCode::FAILURE
        }
        Err(message) => {
            eprintln!("{}: {message}", record.display());
            ExitCode::FAILURE
        }
    }
}

fn run_balance(
    file: &Path,
    episodes: NonZeroU64,
    seed: u64,
    json: bool,
    witness_paths: &[PathBuf],
    extra: &balance::ExtraPolicies,
) -> ExitCode {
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
    // A usage error comes before the witnesses are replayed.
    if let Err(error) = extra.check(&scenario) {
        eprintln!("{}: {error}", file.display());
        return ExitCode::from(2);
    }
    let mut witnesses = Vec::new();
    let mut failed = false;
    for path in witness_paths {
        let verified = read_record(path).and_then(|record| play::verify(scenario.clone(), &record));
        match verified {
            Ok(verified) => witnesses.push(balance::Witness {
                path: path.display().to_string(),
                seed: verified.seed,
                steps: verified.state.step(),
                status: verified.state.status(),
            }),
            Err(message) => {
                failed = true;
                eprintln!("{}: {message}", path.display());
            }
        }
    }
    if failed {
        return ExitCode::FAILURE;
    }
    match balance::run(scenario, episodes, seed, witnesses, extra) {
        Ok(report) if json => println!("{:#}", report.to_json()),
        Ok(report) => print!("{}", report.to_markdown()),
        Err(balance::RunError::InvalidPolicy(message)) => {
            eprintln!("{}: {message}", file.display());
            return ExitCode::from(2);
        }
        Err(balance::RunError::Engine(message)) => {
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
        let checked = validate::load(&validator, file)
            .and_then(|scenario| validate::check_images(&scenario, file));
        match checked {
            Ok(()) => println!("{}: OK", file.display()),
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
