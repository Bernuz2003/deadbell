use deadbell::{
    observation::{Execution, Outcome},
    sensor::Alert,
    verdict::{Judgement, Verdict, judge},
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
    let expected = Verdict::Flaky { rang: 1, rounds: 2 };
    assert_eq!(verdict(&[round(0, 1), round(1, 2)], &[alert(1, EXPECTED)]), expected);
}

#[test]
fn another_alarm_is_not_silence() {
    let result = judgement(&[round(0, 1)], &[alert(1, "other")]);
    assert_eq!(result, Judgement { verdict: Verdict::OtherAlarm, others: ["other".to_owned()].into() });
}

#[test]
fn unexpected_alarms_survive_a_detection() {
    let result = judgement(&[round(0, 1)], &[alert(1, EXPECTED), alert(1, "other")]);
    assert_eq!(result, Judgement { verdict: Verdict::Detected, others: ["other".to_owned()].into() });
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
