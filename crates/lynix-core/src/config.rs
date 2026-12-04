use crate::Result;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub proton_version: Option<String>,
    pub default_prefix: PathBuf,
    pub installed: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            proton_version: None,
            default_prefix: data_dir().join("prefixes").join("default"),
            installed: false,
        }
    }
}

pub fn data_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("lynix")
}

pub fn config_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("lynix")
        .join("config.json")
}

pub fn ensure_layout() -> Result<()> {
    let base = data_dir();
    fs::create_dir_all(base.join("proton"))?;
    fs::create_dir_all(base.join("prefixes"))?;
    fs::create_dir_all(base.join("logs"))?;
    fs::create_dir_all(base.join("cache"))?;
    if let Some(parent) = config_path().parent() {
        fs::create_dir_all(parent)?;
    }
    Ok(())
}

pub fn load_config() -> Result<AppConfig> {
    ensure_layout()?;
    let path = config_path();
    if !path.exists() {
        let cfg = AppConfig::default();
        save_config(&cfg)?;
        return Ok(cfg);
    }
    let text = fs::read_to_string(path)?;
    let cfg = serde_json::from_str(&text)?;
    Ok(cfg)
}

pub fn save_config(cfg: &AppConfig) -> Result<()> {
    ensure_layout()?;
    let path = config_path();
    let text = serde_json::to_string_pretty(cfg)?;
    fs::write(path, text)?;
    Ok(())
}

pub fn logs_dir() -> PathBuf {
    data_dir().join("logs")
}

pub fn proton_dir() -> PathBuf {
    data_dir().join("proton")
}

pub fn prefixes_dir() -> PathBuf {
    data_dir().join("prefixes")
}

pub fn is_installed_marker() -> bool {
    // "Installed" means the AppImage installer has copied the app into the user data dir.
    data_dir().join("app").join("lynix-gui").exists()
}

pub fn install_target_dir() -> PathBuf {
    data_dir().join("app")
}

pub fn desktop_entry_path() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("applications")
        .join("lynix.desktop")
}

pub fn icon_path() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("icons")
        .join("hicolor")
        .join("scalable")
        .join("apps")
        .join("lynix.svg")
}

pub fn ensure_parent(path: &Path) -> Result<()> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p)?;
    }
    Ok(())
}
