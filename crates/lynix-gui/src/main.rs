use iced::widget::{
    button, checkbox, column, container, horizontal_rule, pick_list, row, scrollable, text,
    text_input,
};
use iced::{Alignment, Element, Length, Task, Theme};
use lynix_core::app::{self, AppEntry};
use lynix_core::config;
use lynix_core::launch::{self, LaunchOptions};
use lynix_core::proton;
use std::path::PathBuf;

pub fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    // Installer mode: when running as AppImage and not installed yet, install then exit.
    if app::should_run_installer_mode() {
        match app::install_self_from_appimage() {
            Ok(path) => {
                eprintln!("Lynix installed to {}", path.display());
                // Try to launch the installed app for convenience.
                let _ = app::launch_installed();
                std::process::exit(0);
            }
            Err(e) => {
                eprintln!("Install failed: {e}");
                // Fall through to GUI so user can see error if launched in terminal.
            }
        }
    }

    iced::application("Lynix", LynixApp::update, LynixApp::view)
        .theme(|_| Theme::Dark)
        .window_size(iced::Size::new(980.0, 680.0))
        .run_with(LynixApp::new)
}

#[derive(Debug, Clone)]
struct LynixApp {
    exe_path: String,
    args: String,
    prefix_path: String,
    proton_version: Option<String>,
    installed_protons: Vec<String>,
    status: String,
    log: String,
    use_gamescope: bool,
    force_grab_cursor: bool,
    roblox_fix: bool,
    prefer_wayland: bool,
    busy: bool,
    apps: Vec<AppEntry>,
    selected_app: Option<String>,
}

#[derive(Debug, Clone)]
enum Message {
    ExeChanged(String),
    ArgsChanged(String),
    PrefixChanged(String),
    BrowseExe,
    ExePicked(Option<PathBuf>),
    BrowsePrefix,
    PrefixPicked(Option<PathBuf>),
    RefreshProtons,
    ProtonsLoaded(Result<Vec<String>, String>),
    ProtonSelected(String),
    InstallLatestProton,
    ProtonInstalled(Result<String, String>),
    ToggleGamescope(bool),
    ToggleForceGrab(bool),
    ToggleRobloxFix(bool),
    ToggleWayland(bool),
    Launch,
    LaunchFinished(Result<String, String>),
    ApplyRobloxFix,
    RobloxFixFinished(Result<String, String>),
    SaveApp,
    AppsLoaded(Result<Vec<AppEntry>, String>),
    AppSelected(String),
    LoadSelectedApp,
}

impl LynixApp {
    fn new() -> (Self, Task<Message>) {
        let cfg = config::load_config().unwrap_or_default();
        let default_prefix = cfg.default_prefix.to_string_lossy().to_string();
        let app = Self {
            exe_path: String::new(),
            args: String::new(),
            prefix_path: default_prefix,
            proton_version: cfg.proton_version,
            installed_protons: Vec::new(),
            status: "Ready. GE-Proton downloads on demand. Wayland-first; gamescope gives best cursor grab.".into(),
            log: String::new(),
            use_gamescope: true,
            force_grab_cursor: true,
            roblox_fix: false,
            prefer_wayland: true,
            busy: false,
            apps: Vec::new(),
            selected_app: None,
        };
        (
            app,
            Task::batch([
                Task::perform(load_protons(), Message::ProtonsLoaded),
                Task::perform(load_apps(), Message::AppsLoaded),
            ]),
        )
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::ExeChanged(v) => self.exe_path = v,
            Message::ArgsChanged(v) => self.args = v,
            Message::PrefixChanged(v) => self.prefix_path = v,
            Message::BrowseExe => {
                return Task::perform(pick_exe(), Message::ExePicked);
            }
            Message::ExePicked(Some(p)) => {
                self.exe_path = p.display().to_string();
                if self.selected_name().is_none() {
                    // leave name alone; derived from exe on save
                }
            }
            Message::ExePicked(None) => {}
            Message::BrowsePrefix => return Task::perform(pick_folder(), Message::PrefixPicked),
            Message::PrefixPicked(Some(p)) => self.prefix_path = p.display().to_string(),
            Message::PrefixPicked(None) => {}
            Message::RefreshProtons => {
                self.status = "Refreshing Proton list...".into();
                return Task::perform(load_protons(), Message::ProtonsLoaded);
            }
            Message::ProtonsLoaded(Ok(list)) => {
                self.installed_protons = list;
                if self.proton_version.is_none() {
                    self.proton_version = self.installed_protons.first().cloned();
                }
                self.status = if self.installed_protons.is_empty() {
                    "No GE-Proton installed yet. Click 'Download latest GE-Proton'.".into()
                } else {
                    "Proton list updated.".into()
                };
            }
            Message::ProtonsLoaded(Err(e)) => self.status = format!("Failed to list Proton: {e}"),
            Message::ProtonSelected(v) => self.proton_version = Some(v),
            Message::InstallLatestProton => {
                if self.busy {
                    return Task::none();
                }
                self.busy = true;
                self.status = "Downloading/installing latest GE-Proton...".into();
                return Task::perform(install_latest_proton(), Message::ProtonInstalled);
            }
            Message::ProtonInstalled(Ok(v)) => {
                self.busy = false;
                self.status = format!("Installed {v}");
                self.proton_version = Some(v.clone());
                if !self.installed_protons.contains(&v) {
                    self.installed_protons.insert(0, v.clone());
                }
                // persist selection
                let mut cfg = config::load_config().unwrap_or_default();
                cfg.proton_version = Some(v);
                let _ = config::save_config(&cfg);
            }
            Message::ProtonInstalled(Err(e)) => {
                self.busy = false;
                self.status = format!("Proton install failed: {e}");
            }
            Message::ToggleGamescope(v) => self.use_gamescope = v,
            Message::ToggleForceGrab(v) => self.force_grab_cursor = v,
            Message::ToggleRobloxFix(v) => self.roblox_fix = v,
            Message::ToggleWayland(v) => self.prefer_wayland = v,
            Message::Launch => {
                if self.busy {
                    return Task::none();
                }
                if self.exe_path.trim().is_empty() {
                    self.status = "Select a Windows .exe first.".into();
                    return Task::none();
                }
                if self.installed_protons.is_empty() && self.proton_version.is_none() {
                    self.status = "No GE-Proton installed. Download it first.".into();
                    return Task::none();
                }
                self.busy = true;
                self.status = "Launching...".into();
                let opts = self.current_launch_options();
                return Task::perform(do_launch(opts), Message::LaunchFinished);
            }
            Message::LaunchFinished(Ok(msg)) => {
                self.busy = false;
                self.status = "Launched.".into();
                self.log = msg;
                // Re-apply cursor reg tweak after first launch created prefix (best effort).
                if self.force_grab_cursor {
                    let prefix = PathBuf::from(&self.prefix_path);
                    let _ = lynix_core::cursor::apply_force_grab(&prefix);
                }
            }
            Message::LaunchFinished(Err(e)) => {
                self.busy = false;
                self.status = format!("Launch failed: {e}");
                self.log.push_str(&format!("\nError: {e}\n"));
            }
            Message::ApplyRobloxFix => {
                if self.busy {
                    return Task::none();
                }
                self.busy = true;
                self.status = "Applying local Roblox compression compatibility fix...".into();
                let prefix = PathBuf::from(&self.prefix_path);
                return Task::perform(apply_roblox_fix(prefix), Message::RobloxFixFinished);
            }
            Message::RobloxFixFinished(Ok(msg)) => {
                self.busy = false;
                self.status = "Roblox fix applied.".into();
                self.log = msg;
            }
            Message::RobloxFixFinished(Err(e)) => {
                self.busy = false;
                self.status = format!("Roblox fix failed: {e}");
            }
            Message::SaveApp => {
                let name = self
                    .selected_name()
                    .unwrap_or_else(|| derive_name(&self.exe_path));
                if name.trim().is_empty() || self.exe_path.trim().is_empty() {
                    self.status = "Cannot save: missing name/exe.".into();
                    return Task::none();
                }
                let entry = AppEntry {
                    name: name.clone(),
                    exe_path: PathBuf::from(&self.exe_path),
                    prefix_path: PathBuf::from(&self.prefix_path),
                    args: split_args(&self.args),
                    use_gamescope: self.use_gamescope,
                    force_grab_cursor: self.force_grab_cursor,
                    roblox_fix: self.roblox_fix,
                    proton_version: self.proton_version.clone(),
                };
                let mut apps = self.apps.clone();
                if let Some(pos) = apps.iter().position(|a| a.name == name) {
                    apps[pos] = entry;
                } else {
                    apps.push(entry);
                }
                self.apps = apps.clone();
                self.selected_app = Some(name);
                return Task::perform(save_apps(apps), |r| match r {
                    Ok(_) => Message::AppsLoaded(Ok(Vec::new())), // trigger refresh
                    Err(e) => Message::AppsLoaded(Err(e)),
                });
            }
            Message::AppsLoaded(Ok(list)) => {
                if !list.is_empty() {
                    self.apps = list;
                } else {
                    // refresh from disk after save
                    if let Ok(apps) = app::load_apps() {
                        self.apps = apps;
                    }
                }
                if self.selected_app.is_none() {
                    self.selected_app = self.apps.first().map(|a| a.name.clone());
                }
            }
            Message::AppsLoaded(Err(e)) => self.status = format!("Failed to load apps: {e}"),
            Message::AppSelected(name) => {
                self.selected_app = Some(name);
            }
            Message::LoadSelectedApp => {
                if let Some(name) = &self.selected_app {
                    if let Some(a) = self.apps.iter().find(|x| &x.name == name).cloned() {
                        self.exe_path = a.exe_path.display().to_string();
                        self.prefix_path = a.prefix_path.display().to_string();
                        self.args = a.args.join(" ");
                        self.use_gamescope = a.use_gamescope;
                        self.force_grab_cursor = a.force_grab_cursor;
                        self.roblox_fix = a.roblox_fix;
                        if a.proton_version.is_some() {
                            self.proton_version = a.proton_version;
                        }
                        self.status = format!("Loaded profile '{name}'.");
                    }
                }
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let title = text("Lynix").size(34);
        let subtitle =
            text("Windows app compatibility for Linux (GE-Proton, Wayland-first)").size(14);

        let exe_row = row![
            text_input("Path to Windows .exe", &self.exe_path)
                .on_input(Message::ExeChanged)
                .padding(10)
                .width(Length::Fill),
            button("Browse").on_press(Message::BrowseExe).padding(10),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        let args_row = row![
            text("Args:").width(Length::Fixed(60.0)),
            text_input("Optional arguments", &self.args)
                .on_input(Message::ArgsChanged)
                .padding(10)
                .width(Length::Fill),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        let prefix_row = row![
            text("Prefix:").width(Length::Fixed(60.0)),
            text_input("Prefix directory", &self.prefix_path)
                .on_input(Message::PrefixChanged)
                .padding(10)
                .width(Length::Fill),
            button("Browse").on_press(Message::BrowsePrefix).padding(10),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        let proton_pick = pick_list(
            self.installed_protons.clone(),
            self.proton_version.clone(),
            Message::ProtonSelected,
        )
        .placeholder("No GE-Proton installed")
        .padding(10)
        .width(Length::Fill);

        let proton_row = row![
            text("GE-Proton:").width(Length::Fixed(90.0)),
            proton_pick,
            button("Refresh")
                .on_press(Message::RefreshProtons)
                .padding(10),
            button("Download latest GE-Proton")
                .on_press(Message::InstallLatestProton)
                .padding(10),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        let toggles = row![
            checkbox("Prefer Wayland", self.prefer_wayland).on_toggle(Message::ToggleWayland),
            checkbox("Force cursor grab (gamescope)", self.use_gamescope)
                .on_toggle(Message::ToggleGamescope),
            checkbox("Wine cursor warp override", self.force_grab_cursor)
                .on_toggle(Message::ToggleForceGrab),
            checkbox("Local Roblox compression fix", self.roblox_fix)
                .on_toggle(Message::ToggleRobloxFix),
        ]
        .spacing(20)
        .align_y(Alignment::Center);

        let app_names: Vec<String> = self.apps.iter().map(|a| a.name.clone()).collect();
        let profiles = row![
            text("Profile:").width(Length::Fixed(60.0)),
            pick_list(app_names, self.selected_app.clone(), Message::AppSelected)
                .placeholder("Saved apps")
                .padding(10)
                .width(Length::Fill),
            button("Load")
                .on_press(Message::LoadSelectedApp)
                .padding(10),
            button("Save").on_press(Message::SaveApp).padding(10),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        let actions = row![
            button(if self.busy {
                "Working..."
            } else {
                "Run with GE-Proton"
            })
            .on_press(Message::Launch)
            .padding(12),
            button("Apply Roblox compression fix now")
                .on_press(Message::ApplyRobloxFix)
                .padding(12),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        let status = text(&self.status);
        let log_box = container(
            scrollable(text(if self.log.is_empty() {
                "Logs will appear here after launch or fix actions.".to_string()
            } else {
                self.log.clone()
            }))
            .height(Length::Fill),
        )
        .padding(10)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(container::rounded_box);

        let content = column![
            title,
            subtitle,
            horizontal_rule(1),
            profiles,
            exe_row,
            args_row,
            prefix_row,
            proton_row,
            toggles,
            actions,
            status,
            horizontal_rule(1),
            text("Output / logs").size(16),
            log_box,
        ]
        .spacing(14)
        .padding(20)
        .width(Length::Fill);

        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn current_launch_options(&self) -> LaunchOptions {
        LaunchOptions {
            exe_path: PathBuf::from(self.exe_path.trim()),
            args: split_args(&self.args),
            prefix_path: PathBuf::from(self.prefix_path.trim()),
            proton_version: self.proton_version.clone(),
            use_gamescope: self.use_gamescope,
            force_grab_cursor: self.force_grab_cursor,
            roblox_fix: self.roblox_fix,
            prefer_wayland: self.prefer_wayland,
            enable_logging: true,
        }
    }

    fn selected_name(&self) -> Option<String> {
        self.selected_app.clone()
    }
}

fn split_args(s: &str) -> Vec<String> {
    // simple split; good enough for common args
    s.split_whitespace().map(|x| x.to_string()).collect()
}

fn derive_name(exe: &str) -> String {
    std::path::Path::new(exe)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("app")
        .to_string()
}

async fn pick_exe() -> Option<PathBuf> {
    rfd::AsyncFileDialog::new()
        .add_filter("Windows executable", &["exe", "msi", "bat"])
        .set_title("Select Windows executable")
        .pick_file()
        .await
        .map(|f| f.path().to_path_buf())
}

async fn pick_folder() -> Option<PathBuf> {
    rfd::AsyncFileDialog::new()
        .set_title("Select prefix folder")
        .pick_folder()
        .await
        .map(|f| f.path().to_path_buf())
}

async fn load_protons() -> Result<Vec<String>, String> {
    tokio_task(move || {
        let list = proton::list_installed().map_err(|e| e.to_string())?;
        Ok(list.into_iter().map(|p| p.version).collect())
    })
    .await
}

async fn install_latest_proton() -> Result<String, String> {
    tokio_task(move || {
        let installed = proton::ensure_latest_installed().map_err(|e| e.to_string())?;
        Ok(installed.version)
    })
    .await
}

async fn do_launch(opts: LaunchOptions) -> Result<String, String> {
    tokio_task(move || {
        let res = launch::launch(&opts).map_err(|e| e.to_string())?;
        Ok(format!(
            "Command: {}\nLog: {}\n\nNote: If this was the first run, the prefix may still be initializing. If cursor grab fails on Wayland, enable gamescope and ensure 'gamescope' is installed.",
            res.command_line,
            res.log_path.display()
        ))
    })
    .await
}

async fn apply_roblox_fix(prefix: PathBuf) -> Result<String, String> {
    tokio_task(move || {
        let report = lynix_core::roblox::apply_local_compression_fix(&prefix).map_err(|e| e.to_string())?;
        let mut out = String::new();
        out.push_str("Local Roblox compression compatibility fix report\n");
        out.push_str(&format!("Prefix: {}\n\n", prefix.display()));
        out.push_str("Cleaned cache dirs:\n");
        for (p, n) in &report.cleaned_cache_dirs {
            out.push_str(&format!("- {} ({} entries removed)\n", p.display(), n));
        }
        out.push_str("\nDecompressed/normalized files:\n");
        for p in &report.decompressed_files {
            out.push_str(&format!("- {}\n", p.display()));
        }
        if report.cleaned_cache_dirs.is_empty() && report.decompressed_files.is_empty() {
            out.push_str("- No matching Roblox cache/compressed files were found. Cache cleanup targets may not exist yet.\n");
        }
        if !report.errors.is_empty() {
            out.push_str("\nErrors (non-fatal):\n");
            for e in &report.errors {
                out.push_str(&format!("- {e}\n"));
            }
        }
        Ok(out)
    })
    .await
}

async fn load_apps() -> Result<Vec<AppEntry>, String> {
    tokio_task(move || app::load_apps().map_err(|e| e.to_string())).await
}

async fn save_apps(apps: Vec<AppEntry>) -> Result<(), String> {
    tokio_task(move || app::save_apps(&apps).map_err(|e| e.to_string())).await
}

async fn tokio_task<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    // iced 0.13 uses tokio executor; block_in_place isn't available in all runtimes.
    // spawn_blocking keeps the UI responsive.
    match tokio::task::spawn_blocking(f).await {
        Ok(r) => r,
        Err(e) => Err(format!("task join error: {e}")),
    }
}
