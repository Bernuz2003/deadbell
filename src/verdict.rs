//! Turns executions and alarms into one judgement per case.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    observation::{Execution, Outcome},
    sensor::Alert,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judgement {
    pub verdict: Verdict,
    pub expected: Rate,
    /// Unexpected alarms about the same process, whatever the verdict.
    pub others: BTreeMap<String, Rate>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The expected alarm rang every time.
    Detected,
    /// The expected alarm rang only in some rounds.
    Flaky,
    /// Something rang, but never the expected alarm.
    OtherAlarm,
    /// The action happened and nothing rang.
    Silent,
    /// At least one round proves nothing, so neither does the case.
    Invalid(String),
}

/// In how many rounds an alarm rang.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rate {
    pub rang: usize,
    pub rounds: usize,
}

impl Rate {
    pub fn always(self) -> bool {
        self.rang == self.rounds
    }

    pub fn never(self) -> bool {
        self.rang == 0
    }
}

impl Judgement {
    /// Rate of an unexpected alarm, zero when it never rang.
    pub fn other(&self, rule: &str) -> Rate {
        self.others.get(rule).copied().unwrap_or(Rate { rang: 0, ..self.expected })
    }
}

/// `executions` are the rounds of a single case.
pub fn judge(executions: &[&Execution], alerts: &[Alert], expected: &[String]) -> Judgement {
    let rounds = executions.len();
    let mut rang = 0;
    let mut others = BTreeMap::new();
    let mut unproven = executions.is_empty().then(|| "never executed".to_owned());
    for execution in executions {
        if let Outcome::Unproven(reason) = &execution.outcome {
            unproven.get_or_insert_with(|| reason.clone());
        }
        // The same alarm can ring twice for one command: a round counts once.
        let (wanted, unwanted): (BTreeSet<_>, BTreeSet<_>) = alerts
            .iter()
            .filter(|alert| Some(alert.pid) == execution.pid)
            .map(|alert| &alert.rule)
            .partition(|rule| expected.contains(rule));
        rang += usize::from(!wanted.is_empty());
        for rule in unwanted {
            others.entry(rule.clone()).or_insert(Rate { rang: 0, rounds }).rang += 1;
        }
    }
    let expected = Rate { rang, rounds };
    let verdict = match unproven {
        Some(reason) => Verdict::Invalid(reason),
        None if expected.always() => Verdict::Detected,
        None if !expected.never() => Verdict::Flaky,
        None if others.is_empty() => Verdict::Silent,
        None => Verdict::OtherAlarm,
    };
    Judgement { verdict, expected, others }
}
