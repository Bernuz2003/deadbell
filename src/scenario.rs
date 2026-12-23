//! What to do, how to prove it happened, and which alarm should ring.

use std::{collections::BTreeMap, fs, path::Path};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

pub type Expectation = BTreeMap<String, Vec<String>>;

/// A goal that can be reached in several equivalent ways. All of them deserve the same alarm.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub id: String,
    pub goal: String,
    /// Shell script that prepares the system before each case.
    #[serde(default)]
    pub setup: String,
    /// Shell script that restores the system after each case.
    #[serde(default)]
    pub cleanup: String,
    /// How we know the action really happened, independently from the sensor.
    pub proof: Proof,
    /// Acceptable rule names, by sensor. An empty list means that nothing should ring. A case can
    /// replace them with its own.
    pub expect: Expectation,
    #[serde(rename = "case")]
    pub cases: Vec<Case>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum Proof {
    /// Shell test that must fail before the case and succeed after it.
    Effect(String),
    /// Text that the command must print, for actions that only read.
    Output(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub argv: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect: Option<Expectation>,
    /// The command keeps running: check the proof while it is alive, then stop it.
    #[serde(default)]
    pub daemon: bool,
}

impl Action {
    /// Rules that should ring for `case`. `None` when nobody wrote what the sensor should do.
    pub fn expected<'a>(&'a self, case: &'a Case, sensor: &str) -> Option<&'a [String]> {
        let expect = case.expect.as_ref().unwrap_or(&self.expect);
        expect.get(sensor).map(Vec::as_slice)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScenarioFile {
    action: Vec<Action>,
}

/// Loads every `*.toml` of a folder, in name order.
pub fn load_dir(dir: &Path) -> Result<Vec<Action>> {
    let mut files: Vec<_> = fs::read_dir(dir)
        .with_context(|| format!("cannot read scenarios in {}", dir.display()))?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<Result<_, _>>()?;
    files.retain(|path| path.extension().is_some_and(|ext| ext == "toml"));
    files.sort();

    let mut actions = Vec::new();
    for file in files {
        let parsed = parse(&fs::read_to_string(&file)?)
            .with_context(|| format!("invalid scenario {}", file.display()))?;
        actions.extend(parsed);
    }
    validate(&actions)?;
    Ok(actions)
}

pub fn parse(text: &str) -> Result<Vec<Action>> {
    Ok(toml::from_str::<ScenarioFile>(text)?.action)
}

fn validate(actions: &[Action]) -> Result<()> {
    ensure!(!actions.is_empty(), "no scenario found");
    let mut seen = std::collections::BTreeSet::new();
    for action in actions {
        if !seen.insert(&action.id) {
            bail!("duplicate action id `{}`", action.id);
        }
        ensure!(!action.cases.is_empty(), "action `{}` has no case", action.id);
        ensure!(
            action.cases.iter().all(|case| !case.argv.is_empty()),
            "action `{}` has a case without command",
            action.id
        );
    }
    Ok(())
}
