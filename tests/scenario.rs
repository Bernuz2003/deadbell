use std::path::Path;

use deadbell::{scenario, sensor};

#[test]
fn shipped_scenarios_are_valid() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios");
    let actions = scenario::load_dir(&dir).unwrap();
    for action in &actions {
        for name in action.expect.keys() {
            sensor::by_name(name).unwrap();
        }
    }
}

#[test]
fn misspelled_keys_are_rejected() {
    let text = r#"
        [[action]]
        id = "a"
        goal = "g"
        proof.effect = "true"
        expect.pulsar = ["r"]
        case = [{ argv = ["true"], deamon = true }]
    "#;
    assert!(scenario::parse(text).is_err());
}

#[test]
fn a_case_can_expect_its_own_rule() {
    let text = r#"
        [[action]]
        id = "load"
        goal = "g"
        proof.effect = "true"
        expect.pulsar = ["modprobe rule"]
        case = [{ argv = ["modprobe"] }, { argv = ["insmod"], expect.pulsar = ["insmod rule"] }]
    "#;
    let action = &scenario::parse(text).unwrap()[0];
    assert_eq!(action.expected(&action.cases[0], "pulsar").unwrap(), ["modprobe rule"]);
    assert_eq!(action.expected(&action.cases[1], "pulsar").unwrap(), ["insmod rule"]);
    assert!(action.expected(&action.cases[1], "falco").is_none());
}
