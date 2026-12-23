use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use deadbell::assets::{digest, fetch};

fn folder(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

/// An archive with `top/rules/a/b.txt`, and the manifest that takes `rules` out of it.
fn archive(work: &Path, sha256: &str) -> PathBuf {
    fs::create_dir_all(work.join("top/rules/a")).unwrap();
    fs::write(work.join("top/rules/a/b.txt"), "x").unwrap();
    let tar = Command::new("tar").current_dir(work).args(["-czf", "top.tar.gz", "top"]).status().unwrap();
    assert!(tar.success());
    let url = format!("file://{}/top.tar.gz", work.display());
    let manifest = work.join("assets.toml");
    let text = format!(
        "[[asset]]\npath = \"s/rules\"\nurl = \"{url}\"\nfolder = \"top/rules\"\nsha256 = \"{sha256}\"\n"
    );
    fs::write(&manifest, text).unwrap();
    manifest
}

#[test]
fn fetches_a_folder_and_never_replaces_it() {
    let work = folder("fetch");
    archive(&work, "");
    let manifest = archive(&work, &digest(&work.join("top/rules")).unwrap());
    let assets = work.join("assets");
    fetch(&manifest, &assets).unwrap();
    assert_eq!(fs::read_to_string(assets.join("s/rules/a/b.txt")).unwrap(), "x");
    fetch(&manifest, &assets).unwrap();

    fs::write(assets.join("s/rules/a/b.txt"), "edited").unwrap();
    assert!(fetch(&manifest, &assets).is_err());
    assert_eq!(fs::read_to_string(assets.join("s/rules/a/b.txt")).unwrap(), "edited");
}

#[test]
fn an_unexpected_download_is_not_installed() {
    let work = folder("changed");
    let manifest = archive(&work, "0000");
    let error = fetch(&manifest, &work.join("assets")).unwrap_err().to_string();
    assert!(error.contains("has changed"), "{error}");
    assert!(!work.join("assets/s/rules").exists());
}

#[test]
fn a_manifest_cannot_write_outside_the_assets() {
    let work = folder("outside");
    let manifest = archive(&work, "");
    let text = fs::read_to_string(&manifest).unwrap().replace("s/rules", "../escaped");
    fs::write(&manifest, text).unwrap();
    assert!(fetch(&manifest, &work.join("assets")).unwrap_err().to_string().contains("not below"));
}
