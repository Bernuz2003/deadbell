use deadbell::{
    compare::{Change, Comparison, MIN_ROUNDS, change, compare},
    verdict::{Judgement, Rate, Verdict},
};

const N: usize = MIN_ROUNDS;

fn rate(rang: usize, rounds: usize) -> Rate {
    Rate { rang, rounds }
}

fn judgement(verdict: Verdict, rang: usize, others: &[(&str, usize)]) -> Judgement {
    let others = others.iter().map(|(rule, rang)| ((*rule).to_owned(), rate(*rang, N))).collect();
    Judgement { verdict, expected: rate(rang, N), others }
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
fn an_invalid_side_is_inconclusive() {
    let good = judgement(Verdict::Detected, N, &[]);
    let bad = judgement(Verdict::Invalid("setup failed".into()), 0, &[]);
    assert_eq!(compare(&good, &bad), Comparison::Invalid("after: setup failed".into()));
    assert_eq!(compare(&bad, &good), Comparison::Invalid("before: setup failed".into()));
}

#[test]
fn unexpected_alarms_are_compared_one_by_one() {
    let before = judgement(Verdict::Detected, N, &[("gone", N), ("kept", N), ("shaky", 1)]);
    let after = judgement(Verdict::Detected, N, &[("kept", N), ("new", N)]);
    let others = [
        ("gone", Change::Lost),
        ("kept", Change::Same),
        ("new", Change::Gained),
        ("shaky", Change::Unstable),
    ]
    .map(|(rule, change)| (rule.to_owned(), change));
    assert_eq!(compare(&before, &after), Comparison::Valid { expected: Change::Same, others: others.into() });
}
