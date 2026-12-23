//! Inside the VM: start the sensor, perform the actions, prove that they happened.

use std::{
    fs::{self, File},
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};

use crate::{
    observation::{self as layout, Execution, Observations, Outcome, Plan},
    scenario::{Action, Case, Proof},
    sensor::{self, Sensor},
};

const POLL: Duration = Duration::from_millis(50);
const STARTUP: Duration = Duration::from_secs(20);
const CASE_TIMEOUT: Duration = Duration::from_secs(10);
/// How long the effect of a command may take to show up.
const EFFECT_TIMEOUT: Duration = Duration::from_secs(2);
const DRAIN: Duration = Duration::from_secs(3);
const STDOUT: &str = "/run/deadbell.stdout";

pub fn run(payload: &Path) -> Result<()> {
    let plan: Plan = serde_json::from_str(&fs::read_to_string(payload.join(layout::PLAN))?)?;
    let results = payload.join(layout::RESULTS_DIR);
    let log = results.join(layout::SENSOR_LOG);

    let sensor = sensor::by_name(&plan.sensor)?;
    let mut daemon = sensor.start(&payload.join(layout::SENSOR_DIR), File::create(&log)?)?;
    ensure!(
        rings(sensor, &log, STARTUP)?.is_some(),
        "the sensor started blind: it never raised all its known alarms"
    );

    let mut executions = Vec::new();
    for round in 0..plan.rounds {
        for action in &plan.actions {
            for (case, spec) in action.cases.iter().enumerate() {
                let (pid, outcome) = execute(action, spec)?;
                executions.push(Execution { action: action.id.clone(), case, round, pid, outcome });
            }
        }
    }

    // Nothing guarantees that alarms are delivered in order: leave the last ones time to arrive.
    thread::sleep(DRAIN);
    let final_canary = rings(sensor, &log, STARTUP)?;
    stop(&mut daemon)?;

    let kernel = fs::read_to_string("/proc/sys/kernel/osrelease")?.trim().to_owned();
    let observations = Observations { kernel, final_canary, executions };
    fs::write(results.join(layout::OBSERVATIONS), serde_json::to_vec_pretty(&observations)?)?;
    Ok(())
}

/// Repeats the canary until the sensor reports it, and returns the process that was heard.
fn rings(sensor: &dyn Sensor, log: &Path, timeout: Duration) -> Result<Option<u32>> {
    let canary = sensor.canary();
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        let mut child = Command::new(canary.argv[0])
            .args(&canary.argv[1..])
            .stdout(Stdio::null())
            .spawn()
            .context("cannot run the canary")?;
        let pid = child.id();
        child.wait()?;
        let heard = wait_until(Duration::from_secs(1), || {
            let text = String::from_utf8_lossy(&fs::read(log)?).into_owned();
            Ok(canary.heard(pid, &sensor::parse_log(sensor, &text).alerts))
        })?;
        if heard {
            return Ok(Some(pid));
        }
    }
    Ok(None)
}

fn execute(action: &Action, case: &Case) -> Result<(Option<u32>, Outcome)> {
    if !shell(&format!("set -e\n{}", action.setup))? {
        return Ok((None, Outcome::Unproven("setup failed".into())));
    }
    let result = attempt(action, case);
    // Its failure says nothing about this case, and the next one is guarded by its own setup and proof.
    shell(&action.cleanup)?;
    result
}

fn attempt(action: &Action, case: &Case) -> Result<(Option<u32>, Outcome)> {
    if let Proof::Effect(test) = &action.proof
        && shell(test)?
    {
        return Ok((None, Outcome::Unproven("the effect was already there".into())));
    }

    let spawned = Command::new(&case.argv[0])
        .args(&case.argv[1..])
        .stdin(Stdio::null())
        .stdout(File::create(STDOUT)?)
        .stderr(Stdio::null())
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(error) => return Ok((None, Outcome::Unproven(format!("cannot start: {error}")))),
    };
    let pid = child.id();

    if !case.daemon && !wait_until(CASE_TIMEOUT, || Ok(child.try_wait()?.is_some()))? {
        stop(&mut child)?;
        return Ok((Some(pid), Outcome::Unproven("timed out".into())));
    }
    let proven = wait_until(EFFECT_TIMEOUT, || match &action.proof {
        Proof::Effect(test) => shell(test),
        Proof::Output(text) => Ok(String::from_utf8_lossy(&fs::read(STDOUT)?).contains(text)),
    })?;
    if case.daemon {
        stop(&mut child)?;
    }
    let outcome = if proven { Outcome::Proven } else { Outcome::Unproven("no effect observed".into()) };
    Ok((Some(pid), outcome))
}

/// Runs a script and tells whether it succeeded. An empty script does.
fn shell(script: &str) -> Result<bool> {
    let status = Command::new("sh")
        .args(["-c", script])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    Ok(status.success())
}

fn stop(child: &mut Child) -> Result<()> {
    child.kill()?;
    child.wait()?;
    Ok(())
}

fn wait_until(timeout: Duration, mut done: impl FnMut() -> Result<bool>) -> Result<bool> {
    let deadline = Instant::now() + timeout;
    loop {
        if done()? {
            return Ok(true);
        }
        if Instant::now() > deadline {
            return Ok(false);
        }
        thread::sleep(POLL);
    }
}
