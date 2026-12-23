//! Host side of a run: check the plan, pack it, boot the VM, collect the results.

use std::{
    env, fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, ensure};

use crate::{
    assets::digest,
    disk,
    observation::{self as layout, Plan},
    scenario, sensor, vm,
};

const IMAGE: &str = "images/debian-13-nocloud-amd64.qcow2";
/// Generous: a round takes about 6 seconds.
const BOOT_TIMEOUT: Duration = Duration::from_secs(120);
const ROUND_TIMEOUT: Duration = Duration::from_secs(30);

/// Returns the folder with the results.
pub fn run(
    name: &str,
    release: &str,
    scenarios: &Path,
    assets: &Path,
    out: &Path,
    rounds: u32,
) -> Result<PathBuf> {
    let sensor = sensor::by_name(name)?;
    let files = assets.join(name).join(release);
    for needed in [&files, &assets.join(IMAGE)] {
        ensure!(needed.exists(), "{} is missing: try `deadbell fetch`", needed.display());
    }
    let mut actions = scenario::load_dir(scenarios)?;
    actions.retain(|action| action.expect.contains_key(name));
    ensure!(!actions.is_empty(), "no scenario has an expectation for {name}");

    // A typo in an expected rule would look like a silent alarm.
    let known = sensor.rules(&files)?;
    for action in &actions {
        for case in &action.cases {
            let expected = action.expected(case, name);
            ensure!(!expected.is_empty(), "action `{}` has a case without expectation for {name}", action.id);
            for rule in expected {
                ensure!(
                    known.contains(rule),
                    "action `{}` expects `{rule}`, which {name} does not have",
                    action.id
                );
            }
        }
    }

    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
    let run = out.join(format!("{name}-{release}-{stamp}"));
    let staging = run.join("payload");
    fs::create_dir_all(out)?;
    fs::create_dir(&run).with_context(|| format!("cannot create {}", run.display()))?;
    fs::create_dir_all(staging.join(layout::RESULTS_DIR))?;
    let base = assets.join(IMAGE);
    let plan = Plan {
        sensor: name.to_owned(),
        release: release.to_owned(),
        files: digest(&files)?,
        image: digest(&base)?,
        rounds,
        actions,
    };
    let plan = serde_json::to_vec_pretty(&plan)?;
    fs::write(run.join(layout::PLAN), &plan)?;
    fs::write(staging.join(layout::PLAN), &plan)?;
    fs::copy(env::current_exe()?, staging.join("deadbell"))?;
    disk::copy_dir(&files, &staging.join(layout::SENSOR_DIR))?;

    let image = run.join("payload.img");
    disk::create(&image, &staging)?;
    fs::remove_dir_all(&staging)?;
    let console = run.join("console.log");
    vm::run(&base, &image, &console, BOOT_TIMEOUT + ROUND_TIMEOUT * rounds)?;
    disk::extract(&image, layout::RESULTS_DIR, &run)?;
    fs::remove_file(&image)?;

    let results = run.join(layout::RESULTS_DIR);
    ensure!(
        results.join(layout::OBSERVATIONS).exists(),
        "the guest did not finish, see {}\n{}",
        run.display(),
        fs::read_to_string(results.join("guest.log")).unwrap_or_default()
    );
    Ok(run)
}
