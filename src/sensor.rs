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

/// One detail that the sensor saw about a process, with or without an alarm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub pid: u32,
    /// Named as in the rules of the sensor.
    pub field: String,
    pub value: String,
}

/// What the sensor printed.
#[derive(Debug, Default)]
pub struct Log {
    pub alerts: Vec<Alert>,
    pub events: Vec<Event>,
}

/// A command that always raises known alarms, used to tell a silent rule from a dead sensor.
pub struct Canary {
    pub argv: &'static [&'static str],
    /// One for each source of events that the scenarios need: one can work while another does not.
    pub rules: &'static [&'static str],
}

impl Canary {
    /// Whether process `pid`, which ran this command, raised all its alarms.
    pub fn heard(&self, pid: u32, alerts: &[Alert]) -> bool {
        self.rules.iter().all(|rule| alerts.iter().any(|alert| alert.pid == pid && alert.rule == *rule))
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

    /// Reads the events of one line of the output. They only explain a verdict, so they are optional.
    fn parse_events(&self, _line: &str) -> Vec<Event> {
        vec![]
    }
}

pub fn by_name(name: &str) -> Result<&'static dyn Sensor> {
    match name {
        "pulsar" => Ok(&pulsar::Pulsar),
        _ => bail!("unknown sensor `{name}`, available: pulsar"),
    }
}

pub fn parse_log(sensor: &dyn Sensor, log: &str) -> Log {
    Log {
        alerts: log.lines().filter_map(|line| sensor.parse_alert(line)).collect(),
        events: log.lines().flat_map(|line| sensor.parse_events(line)).collect(),
    }
}
