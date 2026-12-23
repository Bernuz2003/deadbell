use std::{fs, path::Path};

use deadbell::sensor::{self, Alert, Event};

#[test]
fn reads_only_threats_from_the_log() {
    let log = r#"[2026-12-23T17:58:02Z INFO  pulsar] Starting module rules-engine
{"header":{"image":"/usr/bin/bash","pid":7,"threat":null},"payload":{}}
{"header":{"image":"/usr/bin/bash","pid":8,"threat":{"source":"rules-engine","description":"Base64 execution","extra":null}},"payload":{}}"#;
    let log = sensor::parse_log(sensor::by_name("pulsar").unwrap(), log);
    assert_eq!(log.alerts, [Alert { pid: 8, rule: "Base64 execution".into() }]);
}

#[test]
fn reads_rule_names_in_both_formats() {
    let formats = [
        ("toml", "[[rules]]\nname = \"A (b)\"\ntype = \"Exec\"\n"),
        ("yaml", "- name: A (b)\n  type: Exec\n"),
    ];
    for (extension, text) in formats {
        let files = Path::new(env!("CARGO_TARGET_TMPDIR")).join(extension);
        fs::create_dir_all(files.join("rules/nested")).unwrap();
        fs::write(files.join(format!("rules/nested/file.{extension}")), text).unwrap();
        let names = sensor::by_name("pulsar").unwrap().rules(&files).unwrap();
        assert_eq!(names, ["A (b)".to_owned()].into(), "{extension}");
    }
}

#[test]
fn the_observer_reports_events_and_not_alarms() {
    let log = r#"{"header":{"image":"/usr/bin/bash","pid":7,"threat":{"description":"Seen by Deadbell"}},"payload":{"type":"Exec","content":{"filename":"/usr/bin/true","argc":1,"argv":["true"]}}}"#;
    let log = sensor::parse_log(sensor::by_name("pulsar").unwrap(), log);
    let event = |field: &str, value: &str| Event { pid: 7, field: field.into(), value: value.into() };
    let expected = [
        event("Exec header.image", "/usr/bin/bash"),
        event("Exec payload.argv", r#"["true"]"#),
        event("Exec payload.filename", "/usr/bin/true"),
    ];
    assert_eq!(log.events, expected);
    assert!(log.alerts.is_empty());
}

#[test]
fn an_unexpected_payload_does_not_hide_an_alarm() {
    for payload in ["null", r#"{"type":"New","content":null}"#, r#"{"type":"New","content":[1]}"#] {
        let line = format!(r#"{{"header":{{"pid":8,"threat":{{"description":"A"}}}},"payload":{payload}}}"#);
        let log = sensor::parse_log(sensor::by_name("pulsar").unwrap(), &line);
        assert_eq!(log.alerts, [Alert { pid: 8, rule: "A".into() }], "{payload}");
    }
}
