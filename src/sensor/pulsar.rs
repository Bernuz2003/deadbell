//! Exein Pulsar: `files` holds the `pulsard` binary and its `rules` folder.
//! After 0.10 both the rules and the configuration changed format and place.

use std::{
    collections::BTreeSet,
    fs::{self, File},
    path::{Path, PathBuf},
    process::{Child, Command},
};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use super::{Alert, Canary, Sensor};
use crate::disk;

struct Format {
    rules: &'static str,
    root: &'static str,
    config: (&'static str, &'static str),
}

const TOML: Format = Format {
    rules: "toml",
    root: "/etc/pulsar",
    config: ("pulsar.toml", "[module.threat-logger]\noutput_format = \"json\"\n"),
};

const YAML: Format = Format {
    rules: "yaml",
    root: "/var/lib/pulsar",
    config: ("pulsar.ini", "[threat-logger]\noutput_format=json\n"),
};

const BINARY: &str = "/usr/bin/pulsard";

pub struct Pulsar;

#[derive(Deserialize)]
struct Event {
    header: Header,
}

#[derive(Deserialize)]
struct Header {
    pid: u32,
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
        fs::write(root.join(config), settings)?;
        fs::copy(files.join("pulsard"), BINARY)?;
        Command::new(BINARY).stderr(log.try_clone()?).stdout(log).spawn().context("cannot start pulsard")
    }

    fn canary(&self) -> Canary {
        Canary { argv: &["base64", "/etc/hostname"], rule: "Base64 execution" }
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
        let header = serde_json::from_str::<Event>(line).ok()?.header;
        Some(Alert { pid: header.pid, rule: header.threat?.description })
    }
}

/// Every rule file, with the format they are written in.
fn rule_files(files: &Path) -> Result<(&'static Format, Vec<PathBuf>)> {
    let mut found = Vec::new();
    let mut folders = vec![files.join("rules")];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).with_context(|| format!("cannot read {}", folder.display()))? {
            let path = entry?.path();
            if path.is_dir() { folders.push(path) } else { found.push(path) }
        }
    }
    for format in [&TOML, &YAML] {
        let rules: Vec<_> =
            found.iter().filter(|p| p.extension().is_some_and(|e| e == format.rules)).cloned().collect();
        if !rules.is_empty() {
            return Ok((format, rules));
        }
    }
    bail!("no Pulsar rule in {}", files.display())
}
