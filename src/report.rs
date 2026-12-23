//! Human-readable summaries of the runs.

use std::{collections::BTreeMap, fs, path::Path};

use anyhow::{Context, Result, ensure};

use crate::{
    observation::{self as layout, Observations, Plan},
    sensor,
    verdict::{Judgement, Verdict, judge},
};

struct Run {
    title: String,
    kernel: String,
    alive: bool,
    entries: Vec<Entry>,
}

struct Entry {
    goal: String,
    command: String,
    judgement: Judgement,
}

fn load(run: &Path) -> Result<Run> {
    let read = |path: &Path| fs::read(path).with_context(|| format!("cannot read {}", path.display()));
    let results = run.join(layout::RESULTS_DIR);
    let plan: Plan = serde_json::from_slice(&read(&run.join(layout::PLAN))?)?;
    let seen: Observations = serde_json::from_slice(&read(&results.join(layout::OBSERVATIONS))?)?;
    let log = read(&results.join(layout::SENSOR_LOG))?;
    let alerts = sensor::parse_alerts(sensor::by_name(&plan.sensor)?, &String::from_utf8_lossy(&log));

    let mut entries = Vec::new();
    for action in &plan.actions {
        for (index, case) in action.cases.iter().enumerate() {
            let rounds: Vec<_> =
                seen.executions.iter().filter(|e| e.action == action.id && e.case == index).collect();
            entries.push(Entry {
                goal: action.goal.clone(),
                command: case.argv.join(" "),
                judgement: judge(&rounds, &alerts, action.expected(case, &plan.sensor)),
            });
        }
    }
    let title = format!("{} {} on Linux {}, {} rounds", plan.sensor, plan.release, seen.kernel, plan.rounds);
    Ok(Run { title, kernel: seen.kernel, alive: seen.sensor_alive_at_end, entries })
}

impl Run {
    fn print_summary(&self) {
        let mut totals = BTreeMap::new();
        for entry in &self.entries {
            *totals.entry(label(&entry.judgement.verdict)).or_insert(0) += 1;
        }
        let totals: Vec<_> = totals.iter().map(|(label, count)| format!("{count} {label}")).collect();
        println!("{}: {}", self.title, totals.join(", "));
        if !self.alive {
            println!("WARNING: the sensor was no longer ringing at the end, silent cases cannot be trusted.");
        }
    }
}

pub fn print(run: &Path) -> Result<()> {
    let loaded = load(run)?;
    for group in loaded.entries.chunk_by(|a, b| a.goal == b.goal) {
        println!("{}", group[0].goal);
        let width = group.iter().map(|entry| entry.command.len()).max().unwrap_or(0);
        for entry in group {
            println!("  {:<width$}  {}", entry.command, describe(&entry.judgement));
        }
        println!();
    }
    loaded.print_summary();
    println!("These cases are a sample: the totals do not measure the coverage of the sensor.");
    println!("Raw data: {}", run.display());
    Ok(())
}

/// Lists the commands that the two runs judge differently.
pub fn compare(before: &Path, after: &Path) -> Result<()> {
    let (before, after) = (load(before)?, load(after)?);
    let commands = |run: &Run| run.entries.iter().map(|e| e.command.clone()).collect::<Vec<_>>();
    ensure!(commands(&before) == commands(&after), "the two runs do not cover the same commands");
    ensure!(before.kernel == after.kernel, "the two runs used different kernels");

    before.print_summary();
    after.print_summary();
    println!();
    let mut same = 0;
    for (old, new) in before.entries.iter().zip(&after.entries) {
        if old.judgement == new.judgement {
            same += 1;
            continue;
        }
        println!("{}: {}", old.goal, old.command);
        println!("  before  {}", describe(&old.judgement));
        println!("  after   {}", describe(&new.judgement));
    }
    println!("\n{same} of {} commands unchanged.", before.entries.len());
    Ok(())
}

fn label(verdict: &Verdict) -> &'static str {
    match verdict {
        Verdict::Detected => "ok",
        Verdict::Flaky { .. } => "FLAKY",
        Verdict::OtherAlarm => "OTHER",
        Verdict::Silent => "SILENT",
        Verdict::Invalid(_) => "invalid",
    }
}

fn describe(judgement: &Judgement) -> String {
    let mut text = format!("{:<7}", label(&judgement.verdict));
    match &judgement.verdict {
        Verdict::Flaky { rang, rounds } => text += &format!(" {rang}/{rounds}"),
        Verdict::Invalid(reason) => text += &format!(" ({reason})"),
        Verdict::Detected | Verdict::OtherAlarm | Verdict::Silent => {}
    }
    if !judgement.others.is_empty() {
        let others: Vec<_> = judgement.others.iter().map(String::as_str).collect();
        text += &format!(" [other alarms: {}]", others.join(", "));
    }
    text
}
