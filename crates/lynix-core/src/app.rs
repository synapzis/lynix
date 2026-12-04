use crate::config::{self, AppConfig};
use crate::Result;
use serde::{Deserialize, Serialize};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppEntry {
    pub name: String,
    pub exe_path: PathBuf,
    pub prefix_path: PathBuf,
    pub args: Vec<String>,
    pub use_gamescope: bool,
    pub force_grab_cursor: bool,
    pub roblox_fix: bool,
    pub proton_version: Option<String>,
}

impl AppEntry {
    pub fn new(name: String, exe_path: PathBuf) -> Self {
        Self {
            name,
            exe_path,
            prefix_path: config::prefixes_dir().join("default"),
            args: Vec::new(),
            use_gamescope: true,
            force_grab_cursor: true,
            roblox_fix: false,
            proton_version: None,
        }
    }
}

pub fn apps_db_path() -> PathBuf {
    config::data_dir().join("apps.json")
}

pub fn load_apps() -> Result<Vec<AppEntry>> {
    config::ensure_layout()?;
    let path = apps_db_path();
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(path)?;
    let apps = serde_json::from_str(&text)?;
    Ok(apps)
}

pub fn save_apps(apps: &[AppEntry]) -> Result<()> {
    config::ensure_layout()?;
    let text = serde_json::to_string_pretty(apps)?;
    fs::write(apps_db_path(), text)?;
    Ok(())
}

pub fn install_self_from_appimage() -> Result<PathBuf> {
    // The .AppImage is treated as an installer. When run, it copies the bundled GUI binary
    // (or the AppImage itself) into the user's data dir and creates a desktop entry.
    config::ensure_layout()?;
    let target_dir = config::install_target_dir();
    fs::create_dir_all(&target_dir)?;

    // Prefer the actual AppImage file when running as AppImage.
    let source = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .or_else(|| std::env::current_exe().ok())
        .ok_or_else(|| crate::LynixError::Other("Could not determine installer source path".into()))?;
    let target_exe = target_dir.join("lynix-gui");
    fs::copy(&source, &target_exe)?;
    let mut perms = fs::metadata(&target_exe)?.permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&target_exe, perms)?;

    // Install icon and desktop file from embedded assets written at build/package time fallback.
    let icon_dst = config::icon_path();
    config::ensure_parent(&icon_dst)?;
    let icon_svg = include_str!("../../../assets/lynix.svg");
    fs::write(&icon_dst, icon_svg)?;

    let desktop_dst = config::desktop_entry_path();
    config::ensure_parent(&desktop_dst)?;
    let desktop = format!(
        "[Desktop Entry]\nType=Application\nName=Lynix\nComment=Run Windows apps on Linux with GE-Proton\nExec={}\nIcon=lynix\nTerminal=false\nCategories=Game;Utility;\nStartupWMClass=lynix\n",
        target_exe.display()
    );
    fs::write(&desktop_dst, desktop)?;

    // Mark config as installed.
    let mut cfg = config::load_config().unwrap_or_default();
    cfg.installed = true;
    config::save_config(&cfg)?;

    // Best-effort desktop database refresh (ignored on failure).
    let _ = Command::new("update-desktop-database")
        .arg(desktop_dst.parent().unwrap_or(Path::new(".")))
        .status();

    Ok(target_exe)
}

pub fn launch_installed() -> Result<()> {
    let target = config::install_target_dir().join("lynix-gui");
    if !target.exists() {
        return Err(crate::LynixError::InvalidPath(
            "Installed app not found. Run the AppImage installer first.".into(),
        ));
    }
    Command::new(target).spawn()?;
    Ok(())
}

pub fn should_run_installer_mode() -> bool {
    // If running from an AppImage (APPIMAGE env set) and not already installed to target, act as installer.
    let in_appimage = std::env::var_os("APPIMAGE").is_some();
    let installed = config::is_installed_marker();
    in_appimage && !installed
}

pub fn ensure_default_config() -> Result<AppConfig> {
    config::ensure_layout()?;
    config::load_config()
}
