//! Turns executions and alarms into one judgement per case.

use std::collections::BTreeSet;

use crate::{
    observation::{Execution, Outcome},
    sensor::Alert,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judgement {
    pub verdict: Verdict,
    /// Unexpected alarms about the same process, whatever the verdict.
    pub others: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Verdict {
    /// The expected alarm rang every time.
    Detected,
    /// The expected alarm rang only in some rounds.
    Flaky { rang: usize, rounds: usize },
    /// Something rang, but never the expected alarm.
    OtherAlarm,
    /// The action happened and nothing rang.
    Silent,
    /// At least one round proves nothing, so neither does the case.
    Invalid(String),
}

/// `executions` are the rounds of a single case.
pub fn judge(executions: &[&Execution], alerts: &[Alert], expected: &[String]) -> Judgement {
    let mut rang = 0;
    let mut others = BTreeSet::new();
    let mut unproven = executions.is_empty().then(|| "never executed".to_owned());
    for execution in executions {
        if let Outcome::Unproven(reason) = &execution.outcome {
            unproven.get_or_insert_with(|| reason.clone());
        }
        let (wanted, unwanted): (Vec<_>, Vec<_>) = alerts
            .iter()
            .filter(|alert| Some(alert.pid) == execution.pid)
            .map(|alert| &alert.rule)
            .partition(|rule| expected.contains(rule));
        rang += usize::from(!wanted.is_empty());
        others.extend(unwanted.into_iter().cloned());
    }
    let rounds = executions.len();
    let verdict = match (unproven, rang) {
        (Some(reason), _) => Verdict::Invalid(reason),
        (None, 0) if others.is_empty() => Verdict::Silent,
        (None, 0) => Verdict::OtherAlarm,
        (None, _) if rang == rounds => Verdict::Detected,
        (None, _) => Verdict::Flaky { rang, rounds },
    };
    Judgement { verdict, others }
}
