//! Downloads the files a run needs and checks that they are the expected ones.

use std::{
    fs::{self, File},
    io,
    path::{Component, Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::disk;

/// Where downloads wait to be checked, below the assets folder. Emptied every time.
const WORK: &str = ".fetch";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    asset: Vec<Asset>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Asset {
    path: PathBuf,
    url: String,
    /// Folder to take out of a `.tar.gz`. Without it, `url` is the file itself.
    folder: Option<String>,
    sha256: String,
}

/// Downloads what is missing. A file that is already there is checked, never replaced.
pub fn fetch(manifest: &Path, assets: &Path) -> Result<()> {
    let text = fs::read_to_string(manifest).with_context(|| format!("cannot read {}", manifest.display()))?;
    let manifest: Manifest = toml::from_str(&text)?;
    for asset in &manifest.asset {
        let inside = asset.path.components().all(|part| matches!(part, Component::Normal(_)));
        ensure!(inside, "{} is not below the assets folder", asset.path.display());
        let target = assets.join(&asset.path);
        if target.exists() {
            ensure!(
                digest(&target)? == asset.sha256,
                "{} is not the expected one: move it away to download it again",
                target.display()
            );
        } else {
            println!("downloading {}", asset.url);
            let work = assets.join(WORK);
            if work.exists() {
                fs::remove_dir_all(&work)?;
            }
            fs::create_dir_all(&work)?;
            fs::create_dir_all(target.parent().context("asset without folder")?)?;
            download(asset, &work, &target)?;
            fs::remove_dir_all(&work)?;
        }
        println!("ok          {}", target.display());
    }
    Ok(())
}

fn download(asset: &Asset, work: &Path, target: &Path) -> Result<()> {
    let file = work.join("download");
    let curl = ["--fail", "--location", "--retry", "3", "--progress-bar", "--output"];
    run(Command::new("curl").args(curl).arg(&file).args(["--url", &asset.url]))?;

    let ready = match &asset.folder {
        None => file,
        Some(folder) => {
            let unpacked = work.join("unpacked");
            fs::create_dir(&unpacked)?;
            let strip = format!("--strip-components={}", folder.split('/').count());
            let mut tar = Command::new("tar");
            run(tar.arg("-xzf").arg(&file).arg("-C").arg(&unpacked).args([&strip, "--", folder]))?;
            unpacked
        }
    };
    let found = digest(&ready)?;
    ensure!(
        found == asset.sha256,
        "{} has changed: expected sha256 {}, found {found}",
        asset.url,
        asset.sha256
    );
    fs::rename(&ready, target)?;
    Ok(())
}

fn run(command: &mut Command) -> Result<()> {
    let name = command.get_program().to_string_lossy().into_owned();
    let status = command.status().with_context(|| format!("cannot run {name}"))?;
    ensure!(status.success(), "{name} failed: {status}");
    Ok(())
}

/// SHA-256 of a file. For a folder, of the sorted list that `sha256sum` prints for its files.
pub fn digest(path: &Path) -> Result<String> {
    let mut hasher = Sha256::new();
    if path.is_dir() {
        let mut files = disk::files(path)?;
        files.sort();
        for file in files {
            let name = file.strip_prefix(path)?.display();
            hasher.update(format!("{}  {name}\n", digest(&file)?));
        }
    } else {
        let mut file = File::open(path).with_context(|| format!("cannot read {}", path.display()))?;
        io::copy(&mut file, &mut hasher)?;
    }
    Ok(format!("{:x}", hasher.finalize()))
}

pub fn digest_text(text: &[u8]) -> String {
    format!("{:x}", Sha256::digest(text))
}
