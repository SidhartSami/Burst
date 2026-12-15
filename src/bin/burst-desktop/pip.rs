//! Resolve package metadata with the user's pip, transfer verified files with Burst.
use super::network;
use burst::{
    checksum::Checksum,
    download::{Download, Error},
};
use serde_json::Value;
use std::{collections::HashSet, path::Path, process::Command};

fn python() -> Command {
    let executable = std::env::var_os("BURST_PYTHON").unwrap_or_else(|| {
        if cfg!(windows) {
            "py".into()
        } else {
            "python3".into()
        }
    });
    let mut command = Command::new(executable);
    command.args(["-m", "pip", "--disable-pip-version-check", "--no-input"]);
    command
}
fn local_install(cache: &Path, args: &[String]) -> Result<(), Error> {
    let result = python()
        .args(["install", "--no-index", "--find-links"])
        .arg(cache)
        .args(args)
        .status()?;
    if !result.success() {
        return Err("pip install failed".into());
    }
    Ok(())
}
pub fn install(args: &[String]) -> Result<(), Error> {
    if args.is_empty() {
        return Err("Usage: Burst pip install <packages>".into());
    }
    let cache = tempfile::tempdir()?;
    let report = cache.path().join("resolved.json");
    let result = python()
        .args(["install", "--dry-run", "--ignore-installed", "--report"])
        .arg(&report)
        .args(args)
        .status()?;
    if !result.success() {
        if !python()
            .args(["download", "--dest"])
            .arg(cache.path())
            .args(args)
            .status()?
            .success()
        {
            return Err("Package resolution failed".into());
        }
        return local_install(cache.path(), args);
    }
    let metadata: Value = serde_json::from_reader(std::fs::File::open(report)?)?;
    let mut files = HashSet::new();
    let ips: Vec<std::net::IpAddr> = network::interfaces()?
        .iter()
        .filter_map(|v| v["ip_address"].as_str()?.parse().ok())
        .collect();
    for package in metadata["install"].as_array().ok_or("Missing pip report")? {
        let info = &package["download_info"];
        let url = reqwest::Url::parse(info["url"].as_str().ok_or("Missing package URL")?)?;
        if url.scheme() == "file" {
            continue;
        }
        if !matches!(url.scheme(), "https" | "http") {
            return Err("Unsupported package URL".into());
        }
        let name = network::filename(&url);
        if !name.ends_with(".whl") && !name.ends_with(".tar.gz") && !name.ends_with(".zip") {
            return Err("Unknown package format".into());
        }
        if !files.insert(name.clone()) {
            return Err("Duplicate package filename".into());
        }
        let output_path = cache.path().join(&name);
        println!("Downloading {name}");
        let expected = info["archive_info"]["hashes"]["sha256"]
            .as_str()
            .ok_or("No SHA-256 in pip report")?;
        let n = Download {
            url: url.to_string(),
            output_path: output_path.clone(),
            interface_ips: ips.clone(),
        }
        .run()?;
        if !(Checksum {
            file_path: output_path,
            expected: expected.to_owned(),
            algorithm: Some("sha256".into()),
        })
        .verify()
        .matches
        {
            return Err("Package checksum mismatch".into());
        }
        println!("Verified {n} bytes");
    }
    local_install(cache.path(), args)
}
