//! A disposable VM: no network, no login, and the base image is never written.

use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use base64::prelude::*;

use crate::disk;

/// Runs as root once the system is up, then powers the VM off whatever happens.
/// The binary leaves the payload disk first, so that the disk can be unmounted cleanly.
fn unit() -> String {
    let label = disk::LABEL;
    format!(
        "[Unit]\nAfter=multi-user.target\n\
         [Service]\nType=oneshot\n\
         ExecStart=/bin/sh -c 'mkdir -p /mnt/{label} && mount LABEL={label} /mnt/{label} && \
         cp /mnt/{label}/deadbell /usr/local/bin/ && \
         deadbell guest /mnt/{label} > /mnt/{label}/results/guest.log 2>&1; \
         umount /mnt/{label}; sync; systemctl poweroff -ff'\n"
    )
}

/// Boots `image` with the payload disk attached and waits for it to power off.
pub fn run(image: &Path, payload: &Path, console: &Path, timeout: Duration) -> Result<()> {
    let kvm = File::options().read(true).write(true).open("/dev/kvm");
    kvm.context("KVM is needed, but /dev/kvm cannot be opened")?;
    let image = absolute(image)?;
    let payload = absolute(payload)?;
    let scratch = payload.parent().context("payload disk without folder")?;

    let mut qemu = Command::new("qemu-system-x86_64");
    qemu.args(["-enable-kvm", "-cpu", "host", "-smp", "2", "-m", "2048", "-nic", "none"])
        .args(["-display", "none", "-monitor", "none", "-no-reboot"])
        .arg("-serial")
        .arg(format!("file:{}", console.display()))
        .arg("-drive")
        .arg(format!("file={},if=virtio,format=qcow2,snapshot=on", image.display()))
        .arg("-drive")
        .arg(format!("file={},if=virtio,format=raw", payload.display()))
        // systemd reads these credentials from the firmware: no change to the image is needed.
        .args(credential("systemd.extra-unit.deadbell.service", &unit()))
        .args(credential("systemd.unit-dropin.multi-user.target", "[Unit]\nWants=deadbell.service\n"))
        // The first-boot wizard would wait for a keyboard.
        .args(credential("systemd.unit-dropin.systemd-firstboot.service", "[Unit]\nConditionFirstBoot=no\n"))
        .env("TMPDIR", scratch)
        .stdin(Stdio::null());

    let mut child = qemu.spawn().context("cannot run qemu-system-x86_64")?;
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "qemu failed: {status}");
            return Ok(());
        }
        if Instant::now() > deadline {
            child.kill()?;
            child.wait()?;
            bail!("the VM did not finish in {}s, see {}", timeout.as_secs(), console.display());
        }
        thread::sleep(Duration::from_millis(200));
    }
}

fn credential(name: &str, value: &str) -> [String; 2] {
    let value = BASE64_STANDARD.encode(value);
    ["-smbios".into(), format!("type=11,value=io.systemd.credential.binary:{name}={value}")]
}

fn absolute(path: &Path) -> Result<PathBuf> {
    fs::canonicalize(path).with_context(|| format!("missing file {}", path.display()))
}
