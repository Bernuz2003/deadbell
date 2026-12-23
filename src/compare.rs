//! Tells what really changed between two runs of the same experiment from an unstable alarm.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::{self, Display, Formatter},
};

use anyhow::{Result, ensure};
use serde::Serialize;

use crate::{
    Outcome,
    report::{CaseReport, Report, SCHEMA, show},
    verdict::{Judgement, Rate, Verdict},
};

/// Fewer rounds than this cannot tell a stable alarm from a lucky one. Even these can be fooled: in 25
/// groups of five rounds the worst alarm rang never twice and always twice, so about 7 comparisons in a
/// thousand would call it a regression. A second pair of runs settles it.
pub const MIN_ROUNDS: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    /// It always rang, now it never does.
    Lost,
    /// It always rang, now only sometimes: a new race, or an old one that was lucky before.
    Weakened,
    /// It never rang, now it always does.
    Gained,
    /// It rings only sometimes: no conclusion about the version.
    Unstable,
    /// In at least one of the two runs the action was not proven.
    Invalid,
    Same,
}

#[derive(Debug, Serialize)]
pub struct Comparison {
    pub schema: u32,
    pub outcome: Outcome,
    /// One line about each run.
    pub before: String,
    pub after: String,
    pub cases: Vec<CaseChange>,
}

#[derive(Debug, Serialize)]
pub struct CaseChange {
    pub action: String,
    pub command: String,
    /// What happened to the expected alarm or, for ordinary activity, to the silence.
    pub change: Change,
    /// What happened to each unexpected alarm.
    pub others: BTreeMap<String, Change>,
    pub before: Judgement,
    pub after: Judgement,
}

impl CaseChange {
    /// Alarms whose silence went through this `change` on ordinary activity. One more false alarm
    /// counts even where something else already rang.
    fn false_alarms(&self, wanted: Change) -> impl Iterator<Item = &String> {
        let silence = |rate: Rate| Rate { times: rate.rounds.saturating_sub(rate.times), ..rate };
        self.others.keys().filter(move |rule| {
            let (before, after) = (self.before.other(rule), self.after.other(rule));
            self.after.ordinary() && change(silence(before), silence(after)) == wanted
        })
    }

    fn unchanged(&self) -> bool {
        self.change == Change::Same && self.others.values().all(|change| *change == Change::Same)
    }
}

pub fn compare(before: &Report, after: &Report) -> Result<Comparison> {
    ensure!(before.sensor == after.sensor, "the two runs used different sensors");
    ensure!(before.scenarios == after.scenarios, "the two runs used different scenarios");
    ensure!(before.image == after.image, "the two runs used different VM images");
    // A saved report may have been edited by hand.
    let commands = |run: &Report| run.cases.iter().map(|case| case.command.clone()).collect::<Vec<_>>();
    ensure!(commands(before) == commands(after), "the two reports list different commands");
    ensure!(!before.cases.is_empty(), "the two reports are empty");
    for run in [before, after] {
        let title = run.summary();
        let enough = run.cases.iter().all(|case| case.judgement.expected.rounds >= MIN_ROUNDS);
        ensure!(enough, "{title}: at least {MIN_ROUNDS} rounds are needed");
        ensure!(run.trusted, "{title}: its last known alarms are missing, repeat the run");
    }
    let cases: Vec<_> = before.cases.iter().zip(&after.cases).map(|(b, a)| compare_case(b, a)).collect();
    let any =
        |change| cases.iter().any(|case| case.change == change || case.false_alarms(change).next().is_some());
    let outcome = if any(Change::Lost) {
        Outcome::Regression
    } else if any(Change::Weakened) || any(Change::Invalid) {
        Outcome::Inconclusive
    } else {
        Outcome::Success
    };
    Ok(Comparison { schema: SCHEMA, outcome, before: before.summary(), after: after.summary(), cases })
}

fn compare_case(case: &CaseReport, after: &CaseReport) -> CaseChange {
    let (before, after) = (&case.judgement, &after.judgement);
    let invalid = |judgement: &Judgement| matches!(judgement.verdict, Verdict::Invalid(_));
    let (expected, others) = if invalid(before) || invalid(after) {
        (Change::Invalid, BTreeMap::new())
    } else {
        let rules: BTreeSet<_> = before.others.keys().chain(after.others.keys()).collect();
        let others = rules.into_iter().map(|r| (r.clone(), change(before.other(r), after.other(r))));
        (change(before.expected, after.expected), others.collect())
    };
    CaseChange {
        action: case.action.clone(),
        command: case.command.clone(),
        change: expected,
        others,
        before: before.clone(),
        after: after.clone(),
    }
}

/// Both sides need [`MIN_ROUNDS`]. Deliberately not a statistical test: the odds of a race depend on
/// what else is running and its rounds are not independent. The same release rang 55/200 times in one
/// plan and 28/58 in another.
pub fn change(before: Rate, after: Rate) -> Change {
    let sometimes = |rate: Rate| !rate.always() && !rate.never();
    match (before, after) {
        _ if before.always() && sometimes(after) => Change::Weakened,
        _ if sometimes(before) || sometimes(after) => Change::Unstable,
        _ if before.always() && after.never() => Change::Lost,
        _ if before.never() && after.always() => Change::Gained,
        _ => Change::Same,
    }
}

impl Display for Comparison {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        writeln!(f, "before  {}\nafter   {}\n", self.before, self.after)?;
        for (change, title) in [
            (Change::Lost, "REGRESSED: it always went as expected, now it never does"),
            (Change::Weakened, "WEAKENED: it always went as expected, now only sometimes"),
            (Change::Gained, "RECOVERED: it never went as expected, now it always does"),
            (Change::Unstable, "UNSTABLE: it goes as expected only sometimes, no conclusion"),
            (Change::Invalid, "INVALID: the action was not proven, no conclusion"),
        ] {
            let cases: Vec<_> = self.cases.iter().filter(|case| case.change == change).collect();
            if cases.is_empty() {
                continue;
            }
            writeln!(f, "{title}")?;
            for CaseChange { command, before, after, .. } in cases {
                let expectation = if before.ordinary() || after.ordinary() { "quiet" } else { "alarm" };
                writeln!(f, "  {command}  {expectation} {} -> {}", before.expected, after.expected)?;
                let fields: BTreeSet<_> = before.seen.keys().chain(after.seen.keys()).collect();
                for field in fields {
                    let (old, new) = (before.seen.get(field), after.seen.get(field));
                    // A value that shows up on both sides is a race, not a difference between releases.
                    let shared =
                        |old: &BTreeMap<_, _>| new.is_some_and(|n| old.keys().any(|v| n.contains_key(v)));
                    if !old.is_some_and(shared) {
                        writeln!(f, "    {field}: {} -> {}", show(old), show(new))?;
                    }
                }
            }
            writeln!(f)?;
        }
        for (change, title) in [
            (Change::Lost, "REGRESSED: new false alarms on ordinary activity"),
            (Change::Weakened, "WEAKENED: new false alarms on ordinary activity, only sometimes"),
        ] {
            let mut lines = Vec::new();
            for case in &self.cases {
                lines.extend(case.false_alarms(change).map(|rule| format!("  {}  {rule}", case.command)));
            }
            if !lines.is_empty() {
                writeln!(f, "{title}\n{}\n", lines.join("\n"))?;
            }
        }
        for (change, title) in [
            (Change::Gained, "NEW unexpected alarms"),
            (Change::Lost, "GONE unexpected alarms"),
            (Change::Weakened, "WEAKENED unexpected alarms"),
            (Change::Unstable, "UNSTABLE unexpected alarms, no conclusion"),
        ] {
            let mut lines = Vec::new();
            for case in &self.cases {
                for (rule, _) in case.others.iter().filter(|(_, c)| **c == change) {
                    let (before, after) = (case.before.other(rule), case.after.other(rule));
                    lines.push(format!("  {}  {before} -> {after}  {rule}", case.command));
                }
            }
            if !lines.is_empty() {
                writeln!(f, "{title}\n{}\n", lines.join("\n"))?;
            }
        }
        let same = self.cases.iter().filter(|case| case.unchanged()).count();
        writeln!(f, "Unchanged: {same} of {} commands.", self.cases.len())?;
        if self.cases.iter().any(|case| !case.unchanged()) {
            writeln!(
                f,
                "Repeat both runs before drawing a conclusion: an unstable alarm can look stable once."
            )?;
        }
        Ok(())
    }
}
