//! Turns executions and alarms into one judgement per case.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{
    observation::{Execution, Outcome},
    sensor::Log,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Judgement {
    pub verdict: Verdict,
    /// In how many rounds the expected alarm rang or, for ordinary activity, nothing rang.
    pub expected: Rate,
    /// Unexpected alarms about the same process, whatever the verdict.
    pub others: BTreeMap<String, Rate>,
    /// What the sensor says it saw, if it can tell: the values of each field.
    pub seen: BTreeMap<String, BTreeMap<String, Rate>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// The expected alarm rang every time.
    Detected,
    /// The expected alarm rang only in some rounds.
    Flaky,
    /// Something times, but never the expected alarm.
    OtherAlarm,
    /// The action happened and nothing rang.
    Silent,
    /// Ordinary activity, and nothing rang.
    Quiet,
    /// Ordinary activity, and in some rounds something rang.
    Noisy,
    /// At least one round proves nothing, so neither does the case.
    Invalid(String),
}

/// In how many rounds something happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rate {
    pub times: usize,
    pub rounds: usize,
}

impl Rate {
    pub fn always(self) -> bool {
        self.times == self.rounds
    }

    pub fn never(self) -> bool {
        self.times == 0
    }
}

impl Judgement {
    /// The case is ordinary activity: every alarm is a false one.
    pub fn ordinary(&self) -> bool {
        matches!(self.verdict, Verdict::Quiet | Verdict::Noisy)
    }

    /// Rate of an unexpected alarm, zero when it never rang.
    pub fn other(&self, rule: &str) -> Rate {
        self.others.get(rule).copied().unwrap_or(Rate { times: 0, ..self.expected })
    }
}

/// `executions` are the rounds of a single case. Without `expected` rules nothing should ring.
pub fn judge(executions: &[&Execution], log: &Log, expected: &[String]) -> Judgement {
    let rounds = executions.len();
    let mut times = 0;
    let mut others = BTreeMap::new();
    let mut seen = BTreeMap::new();
    let mut unproven = executions.is_empty().then(|| "never executed".to_owned());
    for execution in executions {
        if let Outcome::Unproven(reason) = &execution.outcome {
            unproven.get_or_insert_with(|| reason.clone());
        }
        // Sets, because the same alarm can ring twice for one command: a round counts once.
        let (wanted, unwanted): (BTreeSet<_>, BTreeSet<_>) = log
            .alerts
            .iter()
            .filter(|alert| Some(alert.pid) == execution.pid)
            .map(|alert| &alert.rule)
            .partition(|rule| expected.contains(rule));
        let as_expected = if expected.is_empty() { unwanted.is_empty() } else { !wanted.is_empty() };
        times += usize::from(as_expected);
        for rule in unwanted {
            others.entry(rule.clone()).or_insert(Rate { times: 0, rounds }).times += 1;
        }
        let events: BTreeSet<_> = log
            .events
            .iter()
            .filter(|event| Some(event.pid) == execution.pid)
            .map(|event| (&event.field, &event.value))
            .collect();
        for (field, value) in events {
            let values: &mut BTreeMap<_, _> = seen.entry(field.clone()).or_default();
            values.entry(value.clone()).or_insert(Rate { times: 0, rounds }).times += 1;
        }
    }
    let quiet = expected.is_empty();
    let expected = Rate { times, rounds };
    let verdict = match unproven {
        Some(reason) => Verdict::Invalid(reason),
        None if quiet && expected.always() => Verdict::Quiet,
        None if quiet => Verdict::Noisy,
        None if expected.always() => Verdict::Detected,
        None if !expected.never() => Verdict::Flaky,
        None if others.is_empty() => Verdict::Silent,
        None => Verdict::OtherAlarm,
    };
    Judgement { verdict, expected, others, seen }
}
