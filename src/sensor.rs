//! What Deadbell needs to know about a sensor. Everything else is shared.

mod pulsar;

use std::{collections::BTreeSet, fs::File, path::Path, process::Child};

use anyhow::{Result, bail};

/// An alarm raised by the sensor about a process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub pid: u32,
    pub rule: String,
}

/// A command that always raises a known alarm, used to tell a silent rule from a dead sensor.
pub struct Canary {
    pub argv: &'static [&'static str],
    pub rule: &'static str,
}

impl Canary {
    /// Whether process `pid`, which ran this command, raised its alarm.
    pub fn heard(&self, pid: u32, alerts: &[Alert]) -> bool {
        alerts.iter().any(|alert| alert.pid == pid && alert.rule == self.rule)
    }
}

pub trait Sensor {
    /// Installs the sensor from `files` and starts it, sending its output to `log`.
    fn start(&self, files: &Path, log: File) -> Result<Child>;

    fn canary(&self) -> Canary;

    /// Names of the rules shipped in `files`.
    fn rules(&self, files: &Path) -> Result<BTreeSet<String>>;

    /// Reads one line of the sensor output. `None` when it is not an alarm.
    fn parse_alert(&self, line: &str) -> Option<Alert>;
}

pub fn by_name(name: &str) -> Result<&'static dyn Sensor> {
    match name {
        "pulsar" => Ok(&pulsar::Pulsar),
        _ => bail!("unknown sensor `{name}`, available: pulsar"),
    }
}

pub fn parse_alerts(sensor: &dyn Sensor, log: &str) -> Vec<Alert> {
    log.lines().filter_map(|line| sensor.parse_alert(line)).collect()
}
