//! Human-readable summaries of the runs.

use std::{collections::BTreeMap, fs, path::Path};

use anyhow::{Context, Result, ensure};

use crate::{
    compare::{Change, Comparison, MIN_ROUNDS, compare as compare_case},
    observation::{self as layout, Observations, Plan},
    scenario::Action,
    sensor,
    verdict::{Judgement, Rate, Verdict, judge},
};

struct Run {
    title: String,
    sensor: String,
    actions: Vec<Action>,
    kernel: String,
    rounds: usize,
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
    let sensor = sensor::by_name(&plan.sensor)?;
    let alerts = sensor::parse_alerts(sensor, &String::from_utf8_lossy(&log));
    let alive = seen.final_canary.is_some_and(|pid| sensor.canary().heard(pid, &alerts));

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
    Ok(Run {
        title,
        sensor: plan.sensor,
        actions: plan.actions,
        kernel: seen.kernel,
        rounds: plan.rounds as usize,
        alive,
        entries,
    })
}

impl Run {
    fn summary(&self) -> String {
        let mut totals = BTreeMap::new();
        for entry in &self.entries {
            *totals.entry(label(&entry.judgement.verdict)).or_insert(0) += 1;
        }
        let totals: Vec<_> = totals.iter().map(|(label, count)| format!("{count} {label}")).collect();
        format!("{}: {}", self.title, totals.join(", "))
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
    println!("{}", loaded.summary());
    if !loaded.alive {
        println!("WARNING: the last known alarm is missing, silent cases cannot be trusted.");
    }
    println!("These cases are a sample: the totals do not measure the coverage of the sensor.");
    println!("Raw data: {}", run.display());
    Ok(())
}

/// Shows which alarms changed between two runs of the same experiment.
pub fn compare(before: &Path, after: &Path) -> Result<()> {
    let (before, after) = (load(before)?, load(after)?);
    ensure!(before.sensor == after.sensor, "the two runs used different sensors");
    ensure!(before.actions == after.actions, "the two runs used different scenarios");
    ensure!(before.kernel == after.kernel, "the two runs used different kernels");
    for run in [&before, &after] {
        ensure!(run.rounds >= MIN_ROUNDS, "{}: at least {MIN_ROUNDS} rounds are needed", run.title);
        ensure!(run.alive, "{}: its last known alarm is missing, repeat the run", run.title);
    }

    let mut sections = [
        ("REGRESSED: the expected alarm always rang, now it never does", vec![]),
        ("WEAKENED: the expected alarm always rang, now only sometimes: try more rounds", vec![]),
        ("RECOVERED: the expected alarm never rang, now it always does", vec![]),
        ("UNSTABLE: the expected alarm rings only sometimes, no conclusion", vec![]),
        ("INVALID: the action was not proven", vec![]),
        ("NEW unexpected alarms", vec![]),
        ("GONE unexpected alarms", vec![]),
        ("UNSTABLE unexpected alarms, no conclusion", vec![]),
    ];
    let mut same = 0;
    for (old, new) in before.entries.iter().zip(&after.entries) {
        let command = &old.command;
        let (old, new) = (&old.judgement, &new.judgement);
        let (expected, others) = match compare_case(old, new) {
            Comparison::Invalid(reason) => {
                sections[4].1.push(format!("{command}  ({reason})"));
                continue;
            }
            Comparison::Valid { expected, others } => (expected, others),
        };
        let section = match expected {
            Change::Lost => Some(0),
            Change::Weakened => Some(1),
            Change::Gained => Some(2),
            Change::Unstable => Some(3),
            Change::Same => None,
        };
        match section {
            Some(index) => {
                sections[index].1.push(format!(
                    "{command}  {} -> {}",
                    rate(old.expected),
                    rate(new.expected)
                ));
            }
            None => same += 1,
        }
        for (rule, change) in others {
            let index = match change {
                Change::Gained => 5,
                Change::Lost => 6,
                Change::Weakened | Change::Unstable => 7,
                Change::Same => continue,
            };
            let rates = format!("{} -> {}", rate(old.other(&rule)), rate(new.other(&rule)));
            sections[index].1.push(format!("{command}  {rates}  {rule}"));
        }
    }

    println!("before  {}\nafter   {}\n", before.summary(), after.summary());
    for (title, lines) in sections.iter().filter(|(_, lines)| !lines.is_empty()) {
        println!("{title}\n  {}\n", lines.join("\n  "));
    }
    println!("Expected alarm unchanged in {same} of {} commands.", before.entries.len());
    if !sections[0].1.is_empty() {
        println!("Before reporting a regression, confirm it with more rounds.");
    }
    Ok(())
}

fn rate(rate: Rate) -> String {
    format!("{}/{}", rate.rang, rate.rounds)
}

fn label(verdict: &Verdict) -> &'static str {
    match verdict {
        Verdict::Detected => "ok",
        Verdict::Flaky => "FLAKY",
        Verdict::OtherAlarm => "OTHER",
        Verdict::Silent => "SILENT",
        Verdict::Invalid(_) => "invalid",
    }
}

fn describe(judgement: &Judgement) -> String {
    let mut text = format!("{:<7}", label(&judgement.verdict));
    match &judgement.verdict {
        Verdict::Flaky => text += &format!(" {}", rate(judgement.expected)),
        Verdict::Invalid(reason) => text += &format!(" ({reason})"),
        Verdict::Detected | Verdict::OtherAlarm | Verdict::Silent => {}
    }
    if !judgement.others.is_empty() {
        let others: Vec<_> = judgement
            .others
            .iter()
            .map(|(rule, r)| if r.always() { rule.clone() } else { format!("{rule} {}", rate(*r)) })
            .collect();
        text += &format!(" [other alarms: {}]", others.join(", "));
    }
    text
}
