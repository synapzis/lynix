use crate::prefix;
use crate::Result;
use std::fs;
use std::path::Path;

/// Applies a simple Wine/Proton cursor grabbing compatibility tweak.
/// This sets MouseWarpOverride=force in user.reg (creates the key if missing).
/// It's safe and works as a baseline; Wayland/gamescope options are handled at launch.
pub fn apply_force_grab(prefix: &Path) -> Result<()> {
    let reg_path = prefix::user_reg_path(prefix);
    if !reg_path.exists() {
        // Nothing to patch yet; prefix will be created on first run.
        return Ok(());
    }
    let mut content = fs::read_to_string(&reg_path)?;
    let section = "[Software\\\\Wine\\\\X11 Driver]";
    let key = "\"MouseWarpOverride\"=\"force\"";

    if content.contains("MouseWarpOverride") {
        // Replace existing value crudely but safely.
        let mut out = String::new();
        let mut replaced = false;
        for line in content.lines() {
            if line.trim_start().starts_with("\"MouseWarpOverride\"=") {
                out.push_str(key);
                out.push('\n');
                replaced = true;
            } else {
                out.push_str(line);
                out.push('\n');
            }
        }
        if replaced {
            content = out;
        }
    } else if content.contains(section) {
        content = content.replacen(section, &format!("{section}\n{key}"), 1);
    } else {
        content.push_str("\n");
        content.push_str(section);
        content.push('\n');
        content.push_str(key);
        content.push('\n');
    }

    fs::write(reg_path, content)?;
    Ok(())
}

pub fn gamescope_available() -> bool {
    std::process::Command::new("sh")
        .arg("-lc")
        .arg("command -v gamescope >/dev/null 2>&1")
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}
