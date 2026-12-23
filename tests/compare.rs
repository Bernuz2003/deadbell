use deadbell::{
    Outcome,
    compare::{Change, MIN_ROUNDS, change, compare},
    report::{CaseReport, Report, SCHEMA},
    verdict::{Judgement, Rate, Verdict},
};

const N: usize = MIN_ROUNDS;

fn rate(times: usize, rounds: usize) -> Rate {
    Rate { times, rounds }
}

fn report(verdict: Verdict, times: usize, others: &[(&str, usize)]) -> Report {
    let others = others.iter().map(|(rule, times)| ((*rule).to_owned(), rate(*times, N))).collect();
    let judgement = Judgement { verdict, expected: rate(times, N), others, seen: [].into() };
    let [sensor, release, files, image, scenarios, kernel] = ["s", "r", "f", "i", "a", "k"].map(String::from);
    let cases = vec![CaseReport { action: "a".into(), goal: "g".into(), command: "c".into(), judgement }];
    Report {
        schema: SCHEMA,
        sensor,
        release,
        files,
        image,
        scenarios,
        kernel,
        rounds: N,
        trusted: true,
        cases,
    }
}

#[test]
fn only_a_stable_alarm_can_be_lost_or_gained() {
    assert_eq!(change(rate(N, N), rate(0, N)), Change::Lost);
    assert_eq!(change(rate(0, N), rate(N, N)), Change::Gained);
    assert_eq!(change(rate(N, N), rate(N, N)), Change::Same);
    assert_eq!(change(rate(0, N), rate(0, N)), Change::Same);
}

#[test]
fn an_unstable_alarm_is_never_a_regression() {
    for unstable in 1..N {
        for other in 0..N {
            assert_eq!(change(rate(other, N), rate(unstable, N)), Change::Unstable);
            assert_eq!(change(rate(unstable, N), rate(other, N)), Change::Unstable);
        }
        assert_eq!(change(rate(unstable, N), rate(N, N)), Change::Unstable);
        assert_eq!(change(rate(N, N), rate(unstable, N)), Change::Weakened);
    }
}

#[test]
fn the_outcome_tells_a_regression_from_no_answer() {
    let good = report(Verdict::Detected, N, &[]);
    let outcome = |after: &Report| compare(&good, after).unwrap().outcome;
    assert_eq!(outcome(&good), Outcome::Success);
    assert_eq!(outcome(&report(Verdict::Silent, 0, &[])), Outcome::Regression);
    let quiet = report(Verdict::Quiet, N, &[]);
    let noisy = report(Verdict::Noisy, 0, &[("false alarm", N)]);
    assert_eq!(compare(&quiet, &noisy).unwrap().outcome, Outcome::Regression);
    assert_eq!(outcome(&report(Verdict::Flaky, 1, &[])), Outcome::Inconclusive);
    assert_eq!(outcome(&report(Verdict::Invalid("setup failed".into()), 0, &[])), Outcome::Inconclusive);
}

#[test]
fn a_new_false_alarm_counts_even_where_something_rang() {
    let noisy = |alarms| report(Verdict::Noisy, 0, alarms);
    let before = noisy(&[("known", N)]);
    let worse = compare(&before, &noisy(&[("known", N), ("new", N)])).unwrap();
    assert_eq!(worse.outcome, Outcome::Regression);
    assert!(worse.to_string().contains("Unchanged: 0 of 1"));
    // The answer does not depend on the noise that was there before.
    let quiet = report(Verdict::Quiet, N, &[]);
    let sometimes = report(Verdict::Noisy, N - 3, &[("new", 3)]);
    assert_eq!(compare(&quiet, &sometimes).unwrap().outcome, Outcome::Inconclusive);
    let sometimes = noisy(&[("known", N), ("new", 3)]);
    assert_eq!(compare(&before, &sometimes).unwrap().outcome, Outcome::Inconclusive);
    assert_eq!(compare(&before, &before).unwrap().outcome, Outcome::Success);
    // On a real attack another alarm is not an error.
    let attack = |alarms| report(Verdict::Detected, N, alarms);
    assert_eq!(compare(&attack(&[]), &attack(&[("new", N)])).unwrap().outcome, Outcome::Success);
}

#[test]
fn unexpected_alarms_are_compared_one_by_one() {
    let before = report(Verdict::Detected, N, &[("gone", N), ("kept", N), ("shaky", 1)]);
    let after = report(Verdict::Detected, N, &[("kept", N), ("new", N)]);
    let expected = [
        ("gone", Change::Lost),
        ("kept", Change::Same),
        ("new", Change::Gained),
        ("shaky", Change::Unstable),
    ]
    .map(|(rule, change)| (rule.to_owned(), change));
    let case = &compare(&before, &after).unwrap().cases[0];
    assert_eq!((case.change, &case.others), (Change::Same, &expected.into()));
}

#[test]
fn different_experiments_cannot_be_compared() {
    let base = report(Verdict::Detected, N, &[]);
    let edits: [fn(&mut Report); 6] = [
        |r| r.sensor = "x".into(),
        |r| r.scenarios = "x".into(),
        |r| r.image = "x".into(),
        |r| r.cases.clear(),
        |r| r.cases[0].judgement.expected.rounds = N - 1,
        |r| r.trusted = false,
    ];
    for edit in edits {
        let mut other = base.clone();
        edit(&mut other);
        assert!(compare(&base, &other).is_err());
    }
}

#[test]
fn two_empty_reports_are_not_a_success() {
    let mut empty = report(Verdict::Detected, N, &[]);
    empty.cases.clear();
    assert!(compare(&empty, &empty).is_err());
}
