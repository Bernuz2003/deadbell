//! The disk that carries the payload into the VM and the results out, without root on the host.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use anyhow::{Context, Result, ensure};

pub const LABEL: &str = "deadbell";
const SIZE: &str = "256M";

/// Builds an ext4 image with the content of `dir`.
pub fn create(image: &Path, dir: &Path) -> Result<()> {
    let status = Command::new("mke2fs")
        .args(["-q", "-t", "ext4", "-L", LABEL, "-d"])
        .args([dir, image])
        .arg(SIZE)
        .status()
        .context("cannot run mke2fs (package e2fsprogs)")?;
    ensure!(status.success(), "mke2fs failed on {}", image.display());
    Ok(())
}

/// Copies the folder `name` of the image into `dest`.
pub fn extract(image: &Path, name: &str, dest: &Path) -> Result<()> {
    // debugfs exits with 0 on errors too, and complains because it cannot restore the root owner:
    // the caller checks the files it needs.
    Command::new("debugfs")
        .args(["-R", &format!("rdump /{name} \"{}\"", dest.display())])
        .arg(image)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .context("cannot run debugfs (package e2fsprogs)")?;
    Ok(())
}

/// Every file below `dir`, in no particular order.
pub fn files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).with_context(|| format!("cannot read {}", dir.display()))? {
        let path = entry?.path();
        if path.is_dir() { found.extend(files(&path)?) } else { found.push(path) }
    }
    Ok(found)
}

pub fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from).with_context(|| format!("cannot read {}", from.display()))? {
        let entry = entry?;
        let dest = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &dest)?;
        } else {
            fs::copy(entry.path(), dest)?;
        }
    }
    Ok(())
}
