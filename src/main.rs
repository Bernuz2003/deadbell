use std::{
    fmt::Display,
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

use anyhow::Result;
use clap::{Parser, Subcommand};
use deadbell::{Outcome, assets, compare::compare, guest, lab, report};
use serde::Serialize;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Download the VM image and the sensors, and check that they are the expected ones
    Fetch {
        #[arg(long, default_value = "assets.toml")]
        manifest: PathBuf,
        #[arg(long, default_value = "assets")]
        assets: PathBuf,
    },
    /// Run every scenario against a sensor in a disposable offline VM
    Run {
        #[arg(long, default_value = "pulsar")]
        sensor: String,
        /// Release to test: a folder in the assets of the sensor
        #[arg(long, default_value = "0.10.1")]
        release: String,
        /// Folder with the files to change in the release, for example `rules/`: tries a fix
        #[arg(long)]
        overlay: Option<PathBuf>,
        #[arg(long, default_value = "scenarios")]
        scenarios: PathBuf,
        #[arg(long, default_value = "assets")]
        assets: PathBuf,
        #[arg(long, default_value = "runs")]
        out: PathBuf,
        /// Repetitions of each case: `compare` needs at least 5 to call a regression
        #[arg(long, default_value_t = 5, value_parser = clap::value_parser!(u32).range(1..))]
        rounds: u32,
        #[arg(long)]
        json: bool,
    },
    /// Print again the report of a finished run
    Report {
        run: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Show what changed between two runs of the same scenarios. Exits with 1 on a regression
    ///
    /// Each run is a folder, or a report saved with `--json`.
    Compare {
        before: PathBuf,
        after: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Entry point inside the VM
    #[command(hide = true)]
    Guest { payload: PathBuf },
}

fn main() -> ExitCode {
    let outcome = execute(Cli::parse().command).unwrap_or_else(|error| {
        eprintln!("Error: {error:?}");
        Outcome::Inconclusive
    });
    ExitCode::from(outcome as u8)
}

fn execute(command: Command) -> Result<Outcome> {
    match command {
        Command::Fetch { manifest, assets } => assets::fetch(&manifest, &assets)?,
        Command::Run { sensor, release, overlay, scenarios, assets, out, rounds, json } => {
            let run = lab::run(&lab::Request {
                sensor: &sensor,
                release: &release,
                overlay: overlay.as_deref(),
                scenarios: &scenarios,
                assets: &assets,
                out: &out,
                rounds,
            })?;
            eprintln!("Raw data: {}", run.display());
            let report = report::load(&run)?;
            return show(&report, report.outcome(), json);
        }
        Command::Report { run, json } => {
            let report = report::load(&run)?;
            return show(&report, report.outcome(), json);
        }
        Command::Compare { before, after, json } => {
            let comparison = compare(&report::load(&before)?, &report::load(&after)?)?;
            return show(&comparison, comparison.outcome, json);
        }
        Command::Guest { payload } => guest::run(&payload)?,
    }
    Ok(Outcome::Success)
}

fn show<T: Display + Serialize>(answer: &T, outcome: Outcome, json: bool) -> Result<Outcome> {
    let text = if json { serde_json::to_string_pretty(answer)? + "\n" } else { answer.to_string() };
    match io::stdout().write_all(text.as_bytes()) {
        // Whoever reads us may stop early, as `head` does: the answer is still valid.
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => Err(error.into()),
        _ => Ok(outcome),
    }
}
