use crate::config;
use crate::cursor;
use crate::proton;
use crate::roblox;
use crate::{LynixError, Result};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaunchOptions {
    pub exe_path: PathBuf,
    pub args: Vec<String>,
    pub prefix_path: PathBuf,
    pub proton_version: Option<String>,
    pub use_gamescope: bool,
    pub force_grab_cursor: bool,
    pub roblox_fix: bool,
    pub prefer_wayland: bool,
    pub enable_logging: bool,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            exe_path: PathBuf::new(),
            args: Vec::new(),
            prefix_path: config::prefixes_dir().join("default"),
            proton_version: None,
            use_gamescope: true,
            force_grab_cursor: true,
            roblox_fix: false,
            prefer_wayland: true,
            enable_logging: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LaunchResult {
    pub log_path: PathBuf,
    pub command_line: String,
}

pub fn launch(opts: &LaunchOptions) -> Result<LaunchResult> {
    if !opts.exe_path.exists() {
        return Err(LynixError::InvalidPath(format!(
            "EXE not found: {}",
            opts.exe_path.display()
        )));
    }

    config::ensure_layout()?;
    fs::create_dir_all(&opts.prefix_path)?;

    let proton_path = proton::resolve_proton_path(opts.proton_version.as_deref())?;

    // Apply fixes before launch (best effort; some require initialized prefix).
    if opts.roblox_fix {
        let _ = roblox::apply_local_compression_fix(&opts.prefix_path);
    }
    // Cursor reg tweak (only works after prefix exists; also safe to retry after first run).
    if opts.force_grab_cursor {
        let _ = cursor::apply_force_grab(&opts.prefix_path);
    }

    let log_path = config::logs_dir().join(format!(
        "launch-{}.log",
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    ));
    let mut log_file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)?;

    let (program, program_args) = build_command(&proton_path, opts);

    let mut cmd = Command::new(&program);
    cmd.args(&program_args)
        .env("STEAM_COMPAT_DATA_PATH", &opts.prefix_path)
        .env("STEAM_COMPAT_CLIENT_INSTALL_PATH", config::data_dir())
        .env("PROTON_LOG", if opts.enable_logging { "1" } else { "0" })
        // better desktop integration for cursor/input
        .env("SDL_VIDEO_MINIMIZE_ON_FOCUS_LOSS", "0")
        .env("WINE_DISABLE_SFN", "1");

    // Prefer Wayland when requested. Proton/SDL behavior depends on session and build.
    if opts.prefer_wayland {
        cmd.env("PROTON_ENABLE_WAYLAND", "1");
        // Help SDL/SDL2 apps pick Wayland when available (harmless on X11 fallback).
        cmd.env("SDL_VIDEODRIVER", "wayland,x11");
    }

    // Cursor grabbing hints
    if opts.force_grab_cursor {
        cmd.env("SDL_MOUSE_FOCUS_CLICKTHROUGH", "1");
    }

    // Keep logs in our dir too by writing command line.
    let command_line = format_command(&program, &program_args);
    writeln!(log_file, "Lynix launch")?;
    writeln!(log_file, "command: {}", command_line)?;
    writeln!(log_file, "prefix: {}", opts.prefix_path.display())?;
    writeln!(log_file, "proton: {}", proton_path.display())?;
    writeln!(log_file, "exe: {}", opts.exe_path.display())?;
    writeln!(log_file)?;

    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| LynixError::Command(format!("failed to spawn: {e}")))?;

    // Stream output to log in background threads.
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let log_path_clone = log_path.clone();
    if let Some(mut out) = stdout {
        let lp = log_path_clone.clone();
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            if std::io::Read::read_to_end(&mut out, &mut buf).is_ok() {
                if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(lp) {
                    let _ = f.write_all(b"\n[stdout]\n");
                    let _ = f.write_all(&buf);
                }
            }
        });
    }
    if let Some(mut err) = stderr {
        let lp = log_path.clone();
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            if std::io::Read::read_to_end(&mut err, &mut buf).is_ok() {
                if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(lp) {
                    let _ = f.write_all(b"\n[stderr]\n");
                    let _ = f.write_all(&buf);
                }
            }
        });
    }

    // We don't block the GUI; detach by not joining. But we do reap in a thread to avoid zombies.
    std::thread::spawn(move || {
        let _ = child.wait();
    });

    Ok(LaunchResult {
        log_path,
        command_line,
    })
}

fn build_command(proton_path: &Path, opts: &LaunchOptions) -> (String, Vec<String>) {
    let mut proton_args: Vec<String> = vec!["run".into(), opts.exe_path.display().to_string()];
    proton_args.extend(opts.args.clone());

    let gamescope_ok = opts.use_gamescope && cursor::gamescope_available();
    if gamescope_ok {
        let mut args = vec![
            "-f".into(), // fullscreen
            "--force-grab-cursor".into(),
            "--".into(),
            proton_path.display().to_string(),
        ];
        args.extend(proton_args);
        ("gamescope".into(), args)
    } else {
        let args = proton_args;
        // proton path is the program
        (proton_path.display().to_string(), {
            // when using proton directly, first arg must be "run" (we built it that way)
            args
        })
    }
}

fn format_command(program: &str, args: &[String]) -> String {
    let mut s = String::new();
    s.push_str(program);
    for a in args {
        s.push(' ');
        if a.contains(' ') {
            s.push('"');
            s.push_str(a);
            s.push('"');
        } else {
            s.push_str(a);
        }
    }
    s
}
