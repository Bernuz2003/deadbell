//! Tells what really changed between two judgements of the same case from an unstable alarm.

use std::collections::BTreeSet;

use crate::verdict::{Judgement, Rate, Verdict};

/// Fewer rounds than this cannot tell a stable alarm from a lucky one. Even these can be fooled: from
/// the rounds we saw, a rough estimate for the worst alarm is twice in a thousand comparisons.
pub const MIN_ROUNDS: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// It always rang, now it never does.
    Lost,
    /// It never rang, now it always does.
    Gained,
    /// It always rang, now only sometimes: a new race, or an old one that was lucky before.
    Weakened,
    /// It rings only sometimes: no conclusion about the version.
    Unstable,
    Same,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Comparison {
    /// At least one side proves nothing.
    Invalid(String),
    Valid {
        expected: Change,
        others: Vec<(String, Change)>,
    },
}

pub fn compare(before: &Judgement, after: &Judgement) -> Comparison {
    for (side, judgement) in [("before", before), ("after", after)] {
        if let Verdict::Invalid(reason) = &judgement.verdict {
            return Comparison::Invalid(format!("{side}: {reason}"));
        }
    }
    let rules: BTreeSet<_> = before.others.keys().chain(after.others.keys()).collect();
    let others = rules.into_iter().map(|rule| (rule.clone(), change(before.other(rule), after.other(rule))));
    Comparison::Valid { expected: change(before.expected, after.expected), others: others.collect() }
}

/// Both sides need [`MIN_ROUNDS`]. Deliberately not a statistical test. The odds of a race depend on what else is running and its
/// rounds are not independent: the same release rang 29/120 times in one plan and 22/38 in another.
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
