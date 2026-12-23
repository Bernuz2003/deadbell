use std::{fs, path::PathBuf};

use deadbell::report::compare;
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
    let plan = json!({"sensor": "pulsar", "release": name, "rounds": rounds, "actions": [action]});
    let executions: Vec<_> = (0..rounds)
        .map(|round| json!({"action": "a", "case": 0, "round": round, "pid": round, "outcome": "proven"}))
        .collect();
    let seen = json!({"kernel": "k", "final_canary": CANARY, "executions": executions});
    let full: String = (0..rounds).map(|pid| alarm(pid, "wanted")).collect();
    let log = log.map_or_else(|| full + &alarm(CANARY, "Base64 execution"), str::to_owned);
    fs::write(run.join("plan.json"), plan.to_string()).unwrap();
    fs::write(run.join("results/observations.json"), seen.to_string()).unwrap();
    fs::write(run.join("results/sensor.log"), log).unwrap();
    run
}

#[test]
fn a_lost_log_is_not_silence() {
    let good = finished("good", 5, None);
    let lost = finished("lost", 5, Some(""));
    compare(&good, &good).unwrap();
    assert!(compare(&good, &lost).unwrap_err().to_string().contains("last known alarm is missing"));
}

#[test]
fn too_few_rounds_cannot_be_compared() {
    let short = finished("short", 4, None);
    assert!(compare(&short, &short).unwrap_err().to_string().contains("at least 5 rounds"));
}
