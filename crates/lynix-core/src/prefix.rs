use crate::config;
use crate::Result;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn ensure_prefix(prefix: &Path) -> Result<PathBuf> {
    let pfx = prefix.to_path_buf();
    fs::create_dir_all(&pfx)?;
    fs::create_dir_all(pfx.join("pfx"))?;
    Ok(pfx)
}

pub fn default_prefix() -> PathBuf {
    config::prefixes_dir().join("default")
}

pub fn prefix_pfx_dir(prefix: &Path) -> PathBuf {
    // Proton uses <compatdata>/pfx as WINEPREFIX; we keep compatdata = prefix
    prefix.join("pfx")
}

pub fn user_reg_path(prefix: &Path) -> PathBuf {
    prefix_pfx_dir(prefix).join("user.reg")
}

pub fn ensure_wineboot(proton_path: &Path, prefix: &Path) -> Result<()> {
    // Proton will initialize on first run; but we can do a light init by running "proton run" with cmd /c exit.
    // This is best-effort and may take a moment.
    ensure_prefix(prefix)?;
    let status = Command::new(proton_path)
        .arg("run")
        .arg("cmd")
        .arg("/c")
        .arg("exit")
        .env("STEAM_COMPAT_DATA_PATH", prefix)
        .env("STEAM_COMPAT_CLIENT_INSTALL_PATH", config::data_dir())
        .status();
    match status {
        Ok(_) => Ok(()),
        Err(_) => Ok(()), // best-effort; actual launch will also init
    }
}
