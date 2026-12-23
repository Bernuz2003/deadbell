use std::{fs, path::Path};

use deadbell::sensor::{self, Alert};

#[test]
fn reads_only_threats_from_the_log() {
    let log = r#"[2026-12-23T17:58:02Z INFO  pulsar] Starting module rules-engine
{"header":{"image":"/usr/bin/bash","pid":7,"threat":null},"payload":{}}
{"header":{"image":"/usr/bin/bash","pid":8,"threat":{"source":"rules-engine","description":"Base64 execution","extra":null}},"payload":{}}"#;
    let alerts = sensor::parse_alerts(sensor::by_name("pulsar").unwrap(), log);
    assert_eq!(alerts, [Alert { pid: 8, rule: "Base64 execution".into() }]);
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
