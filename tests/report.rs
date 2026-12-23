use std::{fs, path::PathBuf};

use deadbell::{Outcome, compare::compare, report::load, verdict::Verdict};
use serde_json::json;

const CANARY: u32 = 1000;

fn alarm(pid: u32, rule: &str) -> String {
    json!({"header": {"pid": pid, "threat": {"description": rule}}, "payload": {}}).to_string() + "\n"
}

/// A finished run of one command, which raises `rule` in every round.
fn finished(name: &str, rounds: u32, log: Option<&str>) -> PathBuf {
    let run = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::create_dir_all(run.join("results")).unwrap();
    let action = json!({
        "id": "a", "goal": "g", "proof": {"output": "x"}, "expect": {"pulsar": ["wanted"]},
        "case": [{"argv": ["true"]}],
    });
    let plan = json!({"sensor": "pulsar", "release": name, "files": "f", "image": "i", "rounds": rounds,
        "actions": [action]});
    let executions: Vec<_> = (0..rounds)
        .map(|round| json!({"action": "a", "case": 0, "round": round, "pid": round, "outcome": "proven"}))
        .collect();
    let seen = json!({"kernel": "k", "final_canary": CANARY, "executions": executions});
    let full: String = (0..rounds).map(|pid| alarm(pid, "wanted")).collect();
    let log = log.map_or_else(
        || full + &alarm(CANARY, "Base64 execution") + &alarm(CANARY, "Open sensitive file"),
        str::to_owned,
    );
    fs::write(run.join("plan.json"), plan.to_string()).unwrap();
    fs::write(run.join("results/observations.json"), seen.to_string()).unwrap();
    fs::write(run.join("results/sensor.log"), log).unwrap();
    run
}

#[test]
fn a_lost_log_is_not_silence() {
    let good = load(&finished("good", 5, None)).unwrap();
    let lost = load(&finished("lost", 5, Some(""))).unwrap();
    assert_eq!((good.outcome(), &good.cases[0].judgement.verdict), (Outcome::Success, &Verdict::Detected));
    assert_eq!(lost.outcome(), Outcome::Inconclusive);
    assert!(compare(&good, &lost).unwrap_err().to_string().contains("last known alarms are missing"));
}

#[test]
fn a_sensor_that_sees_only_programs_is_not_trusted() {
    let log = alarm(0, "wanted") + &alarm(CANARY, "Base64 execution");
    let half_blind = load(&finished("half-blind", 1, Some(&log))).unwrap();
    assert_eq!(half_blind.cases[0].judgement.verdict, Verdict::Detected);
    assert_eq!(half_blind.outcome(), Outcome::Inconclusive);
}

#[test]
fn a_saved_report_replaces_its_run() {
    let run = finished("saved", 5, None);
    let report = load(&run).unwrap();
    let file = run.join("report.json");
    fs::write(&file, serde_json::to_string(&report).unwrap()).unwrap();
    assert_eq!(compare(&report, &load(&file).unwrap()).unwrap().outcome, Outcome::Success);

    let newer = fs::read_to_string(&file).unwrap().replace("\"schema\":2", "\"schema\":3");
    fs::write(&file, newer).unwrap();
    assert!(format!("{:#}", load(&file).unwrap_err()).contains("schema 3"));
}

#[test]
fn a_missing_expectation_is_not_ordinary_activity() {
    let run = finished("no-expectation", 1, None);
    let plan = fs::read_to_string(run.join("plan.json")).unwrap();
    fs::write(run.join("plan.json"), plan.replace(r#"{"pulsar":["wanted"]}"#, "{}")).unwrap();
    assert!(format!("{:#}", load(&run).unwrap_err()).contains("without expectation"));
}
