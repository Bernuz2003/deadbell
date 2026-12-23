//! Data exchanged between host and guest, and the layout of the disk they share.

use serde::{Deserialize, Serialize};

use crate::scenario::Action;

pub const PLAN: &str = "plan.json";
pub const SENSOR_DIR: &str = "sensor";
pub const RESULTS_DIR: &str = "results";
pub const OBSERVATIONS: &str = "observations.json";
pub const SENSOR_LOG: &str = "sensor.log";

#[derive(Debug, Serialize, Deserialize)]
pub struct Plan {
    pub sensor: String,
    pub release: String,
    /// SHA-256 of the files of the sensor and of the VM image.
    pub files: String,
    pub image: String,
    pub rounds: u32,
    pub actions: Vec<Action>,
}

/// Everything the guest saw. The sensor output is kept aside, untouched.
#[derive(Debug, Serialize, Deserialize)]
pub struct Observations {
    pub kernel: String,
    /// Process that raised the known alarms after the last case. Without it, silence cannot be trusted.
    pub final_canary: Option<u32>,
    pub executions: Vec<Execution>,
}

/// One execution of one case.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Execution {
    pub action: String,
    pub case: usize,
    pub round: u32,
    /// Missing when the command could not start.
    pub pid: Option<u32>,
    pub outcome: Outcome,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The proof holds: the action really happened.
    Proven,
    /// The case says nothing about the sensor, for this reason.
    Unproven(String),
}
