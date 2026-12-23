use deadbell::{
    observation::{Execution, Outcome},
    sensor::Alert,
    verdict::{Judgement, Rate, Verdict, judge},
};

const EXPECTED: &str = "expected";

fn round(round: u32, pid: u32) -> Execution {
    Execution { action: "a".into(), case: 0, round, pid: Some(pid), outcome: Outcome::Proven }
}

fn alert(pid: u32, rule: &str) -> Alert {
    Alert { pid, rule: rule.into() }
}

fn judgement(executions: &[Execution], alerts: &[Alert]) -> Judgement {
    judge(&executions.iter().collect::<Vec<_>>(), alerts, &[EXPECTED.into()])
}

fn verdict(executions: &[Execution], alerts: &[Alert]) -> Verdict {
    judgement(executions, alerts).verdict
}

#[test]
fn detected_when_the_expected_alarm_always_rings() {
    let alerts = [alert(1, EXPECTED), alert(2, "noise"), alert(2, EXPECTED)];
    assert_eq!(verdict(&[round(0, 1), round(1, 2)], &alerts), Verdict::Detected);
}

#[test]
fn flaky_when_it_rings_only_sometimes() {
    let result = judgement(&[round(0, 1), round(1, 2)], &[alert(1, EXPECTED)]);
    assert_eq!((result.verdict, result.expected), (Verdict::Flaky, Rate { rang: 1, rounds: 2 }));
}

#[test]
fn another_alarm_is_not_silence() {
    let result = judgement(&[round(0, 1)], &[alert(1, "other")]);
    assert_eq!(result.verdict, Verdict::OtherAlarm);
    assert_eq!(result.other("other"), Rate { rang: 1, rounds: 1 });
}

#[test]
fn unexpected_alarms_survive_a_detection() {
    let result = judgement(&[round(0, 1)], &[alert(1, EXPECTED), alert(1, "other")]);
    assert_eq!(result.verdict, Verdict::Detected);
    assert_eq!(result.other("other"), Rate { rang: 1, rounds: 1 });
}

#[test]
fn alarms_of_other_processes_do_not_count() {
    assert_eq!(verdict(&[round(0, 1)], &[alert(9, EXPECTED)]), Verdict::Silent);
}

#[test]
fn an_unproven_action_is_never_a_finding() {
    let mut failed = round(1, 2);
    failed.outcome = Outcome::Unproven("no effect observed".into());
    let expected = Verdict::Invalid("no effect observed".into());
    assert_eq!(verdict(&[round(0, 1), failed], &[]), expected);
    assert_eq!(verdict(&[], &[]), Verdict::Invalid("never executed".into()));
}

#[test]
fn an_alarm_repeated_in_a_round_counts_once() {
    let alerts = [alert(1, EXPECTED), alert(1, EXPECTED), alert(1, "other"), alert(1, "other")];
    let result = judgement(&[round(0, 1), round(1, 2)], &alerts);
    assert_eq!((result.expected.rang, result.other("other").rang), (1, 1));
}
