use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};
use deadbell::{guest, lab, report};

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run every scenario against a sensor in a disposable offline VM
    Run {
        #[arg(long, default_value = "pulsar")]
        sensor: String,
        /// Release to test: a folder in the assets of the sensor
        #[arg(long, default_value = "dev")]
        release: String,
        #[arg(long, default_value = "scenarios")]
        scenarios: PathBuf,
        #[arg(long, default_value = "assets")]
        assets: PathBuf,
        #[arg(long, default_value = "runs")]
        out: PathBuf,
        /// Repetitions of each case: `compare` needs at least 5 to call a regression
        #[arg(long, default_value_t = 5, value_parser = clap::value_parser!(u32).range(1..))]
        rounds: u32,
    },
    /// Print again the report of a finished run
    Report { run: PathBuf },
    /// Show what changed between two runs of the same scenarios
    Compare { before: PathBuf, after: PathBuf },
    /// Entry point inside the VM
    #[command(hide = true)]
    Guest { payload: PathBuf },
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Run { sensor, release, scenarios, assets, out, rounds } => {
            let run = lab::run(&sensor, &release, &scenarios, &assets, &out, rounds)?;
            report::print(&run)
        }
        Command::Report { run } => report::print(&run),
        Command::Compare { before, after } => report::compare(&before, &after),
        Command::Guest { payload } => guest::run(&payload),
    }
}
