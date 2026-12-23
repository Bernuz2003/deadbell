//! Host side of a run: check the plan, pack it, boot the VM, collect the results.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process,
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

pub struct Request<'a> {
    pub sensor: &'a str,
    pub release: &'a str,
    /// Files that replace the ones of the release, or join them.
    pub overlay: Option<&'a Path>,
    pub scenarios: &'a Path,
    pub assets: &'a Path,
    pub out: &'a Path,
    pub rounds: u32,
}

/// Returns the folder with the results.
pub fn run(request: &Request) -> Result<PathBuf> {
    let Request { sensor: name, assets, out, rounds, .. } = *request;
    let sensor = sensor::by_name(name)?;
    let files = assets.join(name).join(request.release);
    let base = assets.join(IMAGE);
    for needed in [&files, &base] {
        ensure!(needed.exists(), "{} is missing: try `deadbell fetch`", needed.display());
    }
    let changes = request.overlay.map(disk::files).transpose()?.unwrap_or_default();
    ensure!(request.overlay.is_none() || !changes.is_empty(), "the overlay is empty");
    let mut actions = scenario::load_dir(request.scenarios)?;
    actions.retain(|action| action.expect.contains_key(name));
    ensure!(!actions.is_empty(), "no scenario has an expectation for {name}");

    let release = match request.overlay {
        Some(overlay) => {
            let folder = overlay.file_name().context("the overlay needs a folder name")?;
            format!("{}+{}", request.release, folder.to_string_lossy())
        }
        None => request.release.to_owned(),
    };
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
    // Two runs can start together, for example to compare two releases.
    let run = out.join(format!("{name}-{release}-{stamp}-{}", process::id()));
    let staging = run.join("payload");
    let staged = staging.join(layout::SENSOR_DIR);
    fs::create_dir_all(out)?;
    fs::create_dir(&run).with_context(|| format!("cannot create {}", run.display()))?;
    disk::copy_dir(&files, &staged)?;
    if let Some(overlay) = request.overlay {
        // Every file is shown: one in the wrong place would join the old one instead of replacing it.
        for file in changes {
            let name = file.strip_prefix(overlay)?;
            let action = if files.join(name).exists() { "replaces" } else { "adds" };
            eprintln!("overlay {action} {}", name.display());
        }
        disk::copy_dir(overlay, &staged)?;
    }

    // A typo in an expected rule would look like a silent alarm.
    let known = sensor.rules(&staged)?;
    for action in &actions {
        for case in &action.cases {
            let expected = action.expected(case, name);
            let expected = expected.with_context(|| {
                format!("action `{}` has a case without expectation for {name}", action.id)
            })?;
            for rule in expected {
                ensure!(
                    known.contains(rule),
                    "action `{}` expects `{rule}`, which {name} does not have",
                    action.id
                );
            }
        }
    }

    fs::create_dir_all(staging.join(layout::RESULTS_DIR))?;
    let plan = Plan {
        sensor: name.to_owned(),
        release,
        files: digest(&staged)?,
        image: digest(&base)?,
        rounds,
        actions,
    };
    let plan = serde_json::to_vec_pretty(&plan)?;
    fs::write(run.join(layout::PLAN), &plan)?;
    fs::write(staging.join(layout::PLAN), &plan)?;
    fs::copy(env::current_exe()?, staging.join("deadbell"))?;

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
