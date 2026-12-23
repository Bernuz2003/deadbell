//! Pulsar: `files` holds the `pulsard` binary and its `rules` folder.
//! After 0.10 both the rules and the configuration changed format and place.

use std::{
    collections::BTreeSet,
    fs::{self, File, Permissions},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, Command},
};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use super::{Alert, Canary, Event, Sensor};
use crate::disk;

struct Format {
    rules: &'static str,
    root: &'static str,
    config: (&'static str, &'static str),
    /// Adds a rule of type `{type}` that matches every event of that type.
    observer: &'static str,
}

const TOML: Format = Format {
    rules: "toml",
    root: "/etc/pulsar",
    config: ("pulsar.toml", "[module.threat-logger]\noutput_format = \"json\"\n"),
    observer: "[[rules]]\nname = \"{name}\"\ntype = \"{type}\"\ncategory = \"discovery\"\nseverity = \"low\"\n\
               description = \"\"\ncondition = 'payload.filename STARTS_WITH \"/\"'\n",
};

const YAML: Format = Format {
    rules: "yaml",
    root: "/var/lib/pulsar",
    config: ("pulsar.ini", "[threat-logger]\noutput_format=json\n"),
    observer: "- name: {name}\n  type: {type}\n  category: discovery\n  severity: low\n  \
               description: observer\n  condition: payload.filename STARTS_WITH \"/\"\n",
};

const BINARY: &str = "/usr/bin/pulsard";

/// Pulsar only logs events that match a rule: this one matches them all, to show what it saw.
const OBSERVER: &str = "Seen by Deadbell";
const OBSERVED: [&str; 2] = ["Exec", "FileCreated"];

pub struct Pulsar;

#[derive(Deserialize)]
struct Line {
    header: Header,
    /// Free form: it only explains, so a surprise here must not hide an alarm.
    #[serde(default)]
    payload: serde_json::Value,
}

#[derive(Deserialize)]
struct Header {
    pid: u32,
    #[serde(default)]
    image: String,
    threat: Option<Threat>,
}

#[derive(Deserialize)]
struct Threat {
    description: String,
}

impl Sensor for Pulsar {
    fn start(&self, files: &Path, log: File) -> Result<Child> {
        let (format, _) = rule_files(files)?;
        let root = Path::new(format.root);
        let (config, settings) = format.config;
        disk::copy_dir(&files.join("rules"), &root.join("rules"))?;
        for kind in OBSERVED {
            let rule = format.observer.replace("{name}", OBSERVER).replace("{type}", kind);
            fs::write(root.join(format!("rules/deadbell-{kind}.{}", format.rules)), rule)?;
        }
        fs::write(root.join(config), settings)?;
        fs::copy(files.join("pulsard"), BINARY)?;
        // A downloaded file is not executable.
        fs::set_permissions(BINARY, Permissions::from_mode(0o755))?;
        Command::new(BINARY).stderr(log.try_clone()?).stdout(log).spawn().context("cannot start pulsard")
    }

    fn canary(&self) -> Canary {
        // Processes and files come from two modules: one alarm for each.
        Canary { argv: &["base64", "/etc/shadow"], rules: &["Base64 execution", "Open sensitive file"] }
    }

    fn rules(&self, files: &Path) -> Result<BTreeSet<String>> {
        // Both formats open a rule with its name, on one line: no need for two parsers.
        let (_, paths) = rule_files(files)?;
        let mut names = BTreeSet::new();
        for path in paths {
            let text = fs::read_to_string(path)?;
            let declared = text.lines().filter_map(|line| {
                line.strip_prefix("name = ").or_else(|| line.trim_start().strip_prefix("- name: "))
            });
            names.extend(declared.map(|name| name.trim().trim_matches(['"', '\'']).to_owned()));
        }
        Ok(names)
    }

    fn parse_alert(&self, line: &str) -> Option<Alert> {
        let header = serde_json::from_str::<Line>(line).ok()?.header;
        let rule = header.threat?.description;
        (rule != OBSERVER).then_some(Alert { pid: header.pid, rule })
    }

    fn parse_events(&self, line: &str) -> Vec<Event> {
        let Ok(Line { header, payload }) = serde_json::from_str(line) else { return vec![] };
        if header.threat.is_none_or(|threat| threat.description != OBSERVER) {
            return vec![];
        }
        let kind = payload["type"].as_str().unwrap_or("Event");
        let event = |name: &str, value| Event { pid: header.pid, field: format!("{kind} {name}"), value };
        let mut events = vec![event("header.image", header.image)];
        for (name, value) in payload["content"].as_object().into_iter().flatten() {
            if name == "argc" {
                continue; // Only the length of `argv`.
            }
            let value = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
            events.push(event(&format!("payload.{name}"), value));
        }
        events
    }
}

/// Every rule file, with the format they are written in.
fn rule_files(files: &Path) -> Result<(&'static Format, Vec<PathBuf>)> {
    let found = disk::files(&files.join("rules"))?;
    for format in [&TOML, &YAML] {
        let rules: Vec<_> =
            found.iter().filter(|p| p.extension().is_some_and(|e| e == format.rules)).cloned().collect();
        if !rules.is_empty() {
            return Ok((format, rules));
        }
    }
    bail!("no Pulsar rule in {}", files.display())
}
