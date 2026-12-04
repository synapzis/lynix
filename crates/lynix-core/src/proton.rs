use crate::config;
use crate::{LynixError, Result};
use flate2::read::GzDecoder;
use reqwest::blocking::Client;
use serde::Deserialize;
use std::fs;
use std::io;
use std::path::PathBuf;
use tar::Archive;

const GE_RELEASES_API: &str =
    "https://api.github.com/repos/GloriousEggroll/proton-ge-custom/releases/latest";
const GE_RELEASES_ALL: &str =
    "https://api.github.com/repos/GloriousEggroll/proton-ge-custom/releases?per_page=10";
const USER_AGENT: &str = "lynix/0.1";

#[derive(Debug, Clone, Deserialize)]
pub struct GithubRelease {
    pub tag_name: String,
    pub assets: Vec<GithubAsset>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GithubAsset {
    pub name: String,
    pub browser_download_url: String,
    pub size: u64,
}

#[derive(Debug, Clone)]
pub struct InstalledProton {
    pub version: String,
    pub path: PathBuf,
}

pub fn list_installed() -> Result<Vec<InstalledProton>> {
    let dir = config::proton_dir();
    fs::create_dir_all(&dir)?;
    let mut out = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        // GE-Proton directories usually contain a "proton" script
        if path.join("proton").exists() && name.to_lowercase().contains("ge-proton") {
            out.push(InstalledProton {
                version: name,
                path,
            });
        }
    }
    out.sort_by(|a, b| b.version.cmp(&a.version));
    Ok(out)
}

pub fn find_installed(version: &str) -> Result<Option<InstalledProton>> {
    let all = list_installed()?;
    Ok(all.into_iter().find(|p| p.version == version))
}

pub fn proton_script_path(version: &str) -> Result<PathBuf> {
    let p = config::proton_dir().join(version).join("proton");
    if p.exists() {
        Ok(p)
    } else {
        Err(LynixError::ProtonNotInstalled)
    }
}

pub fn fetch_latest_release() -> Result<GithubRelease> {
    let client = Client::builder().user_agent(USER_AGENT).build()?;
    let rel: GithubRelease = client
        .get(GE_RELEASES_API)
        .send()?
        .error_for_status()?
        .json()?;
    Ok(rel)
}

pub fn fetch_releases() -> Result<Vec<GithubRelease>> {
    let client = Client::builder().user_agent(USER_AGENT).build()?;
    let rels: Vec<GithubRelease> = client
        .get(GE_RELEASES_ALL)
        .send()?
        .error_for_status()?
        .json()?;
    Ok(rels)
}

fn host_arch_token() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" | "amd64" => "x86_64",
        "aarch64" | "arm64" => "aarch64",
        other => other,
    }
}

fn pick_tarball_asset(release: &GithubRelease) -> Result<&GithubAsset> {
    let arch = host_arch_token();
    let arch_l = arch.to_ascii_lowercase();

    // Prefer exact arch match (GE releases name assets like GE-ProtonX-Y-x86_64.tar.gz).
    if let Some(asset) = release.assets.iter().find(|a| {
        let name = a.name.to_ascii_lowercase();
        name.ends_with(".tar.gz") && name.contains("ge-proton") && name.contains(&arch_l)
    }) {
        return Ok(asset);
    }

    // Fallback for older naming schemes: only when there is a single unambiguous tarball.
    let tarballs: Vec<&GithubAsset> = release
        .assets
        .iter()
        .filter(|a| {
            let name = a.name.to_ascii_lowercase();
            name.ends_with(".tar.gz") && name.contains("ge-proton")
        })
        .collect();

    if tarballs.len() == 1 {
        return Ok(tarballs[0]);
    }

    Err(LynixError::Archive(format!(
        "No GE-Proton .tar.gz asset found for arch '{}' in release {} (found: {})",
        arch,
        release.tag_name,
        if tarballs.is_empty() {
            "none".to_string()
        } else {
            tarballs.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ")
        }
    )))
}

pub fn install_release(release: &GithubRelease) -> Result<InstalledProton> {
    let asset = pick_tarball_asset(release)?;
    let target_dir = config::proton_dir();
    fs::create_dir_all(&target_dir)?;

    // If already installed, return it.
    let version_name = release.tag_name.clone();
    // GE tarballs usually extract to a folder named like GE-Proton9-xx; detect after extraction.
    // But we also check by tag.
    if let Some(existing) = find_installed_by_prefix(&version_name)? {
        return Ok(existing);
    }

    let client = Client::builder().user_agent(USER_AGENT).build()?;
    let mut resp = client
        .get(&asset.browser_download_url)
        .send()?
        .error_for_status()?;

    let tmp_path = target_dir.join(format!("{}.download", asset.name));
    {
        let mut f = fs::File::create(&tmp_path)?;
        io::copy(&mut resp, &mut f)?;
    }

    // Extract
    let tar_gz = fs::File::open(&tmp_path)?;
    let decompressed = GzDecoder::new(tar_gz);
    let mut archive = Archive::new(decompressed);
    archive
        .unpack(&target_dir)
        .map_err(|e| LynixError::Archive(e.to_string()))?;

    let _ = fs::remove_file(&tmp_path);

    // Find extracted folder
    let installed = find_installed_by_prefix(&version_name)?
        .or_else(|| list_installed().ok().and_then(|mut v| v.pop()))
        .ok_or(LynixError::ProtonNotInstalled)?;

    // Ensure proton script is executable
    let proton = installed.path.join("proton");
    if proton.exists() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&proton)?.permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&proton, perms)?;
        }
    }

    Ok(installed)
}

fn find_installed_by_prefix(tag: &str) -> Result<Option<InstalledProton>> {
    // tag is like "GE-Proton9-20" and folder often matches
    let all = list_installed()?;
    if let Some(p) = all
        .iter()
        .find(|p| p.version == tag || p.version.contains(tag))
        .cloned()
    {
        return Ok(Some(p));
    }
    // Sometimes folder name differs slightly; look for directory containing tag
    let dir = config::proton_dir();
    if dir.exists() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
                if name.contains("GE-Proton")
                    && (name == tag
                        || tag.contains(name)
                        || name.contains(tag.trim_start_matches("GE-Proton")))
                {
                    if path.join("proton").exists() {
                        return Ok(Some(InstalledProton {
                            version: name.to_string(),
                            path,
                        }));
                    }
                }
            }
        }
    }
    Ok(None)
}

pub fn ensure_latest_installed() -> Result<InstalledProton> {
    let release = fetch_latest_release()?;
    install_release(&release)
}

pub fn resolve_proton_path(version: Option<&str>) -> Result<PathBuf> {
    if let Some(v) = version {
        if let Some(inst) = find_installed(v)? {
            return Ok(inst.path.join("proton"));
        }
        // try prefix match
        if let Some(inst) = find_installed_by_prefix(v)? {
            return Ok(inst.path.join("proton"));
        }
    }
    // fallback to any installed
    let installed = list_installed()?;
    installed
        .first()
        .map(|p| p.path.join("proton"))
        .ok_or(LynixError::ProtonNotInstalled)
}
