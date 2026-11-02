//! `tabboz`: command-line adapter around `tabboz-core`.

use clap::Parser;

/// Play, validate, format, and balance open-tabboz scenarios.
#[derive(Debug, Parser)]
#[command(name = "tabboz", version = tabboz_core::version())]
struct Cli {}

fn main() {
    let _cli = Cli::parse();
}
