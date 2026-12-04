# Lynix

Lynix is a Linux compatibility launcher for Windows apps/games using **GE-Proton**, written in **Rust** with an **iced** GUI.

## What it does

- Runs Windows `.exe` apps via **GE-Proton** (downloaded on demand from GitHub releases)
- Wayland-first launch defaults (`PROTON_ENABLE_WAYLAND=1`, SDL Wayland preference)
- Proper cursor grabbing options:
  - Gamescope wrapper with `--force-grab-cursor` (recommended when available)
  - Wine `MouseWarpOverride=force` registry tweak in the prefix
- **Local Roblox compression compatibility fix** (per-prefix):
  - Cleans Roblox download/cache/temp folders inside the selected prefix
  - Detects and decompresses `.zst`/`.gz` (and zstd/gzip-magic files) to normalized local copies
  - Writes a JSON report to the Lynix logs folder
- Saves per-app profiles (exe, prefix, args, toggles)
- Produces an **AppImage that acts as an installer** (copies the app into user data and creates a desktop entry)

## Project layout

- `crates/lynix-core` – Proton download/install, prefix/launch, cursor + Roblox fixes
- `crates/lynix-gui` – iced desktop UI
- `assets/lynix.svg` – app icon
- `packaging/appimage/build-appimage.sh` – builds the installer AppImage

## Build (local)

```bash
cargo build --release -p lynix-gui
```

Run the GUI:

```bash
cargo run --release -p lynix-gui
```

## Build installer AppImage

Requirements on the build machine:
- `cargo`
- `curl`
- `appimagetool` (the script auto-downloads it if missing)

Build:

```bash
./packaging/appimage/build-appimage.sh
```

Output:
- `dist/Lynix-<version>-x86_64.AppImage`

## How the AppImage "installer" works

When you run the AppImage:
- it copies itself to `~/.local/share/lynix/app/lynix-gui`
- installs the icon to `~/.local/share/icons/hicolor/scalable/apps/lynix.svg`
- creates `~/.local/share/applications/lynix.desktop`
- then launches the installed app

GE-Proton is **not** bundled. It is downloaded on demand into:
- `~/.local/share/lynix/proton/`

## Runtime notes

- For best cursor grabbing on Wayland, install `gamescope` and keep the gamescope toggle enabled.
- GE-Proton is fetched from the `GloriousEggroll/proton-ge-custom` GitHub releases.
- Logs are written to `~/.local/share/lynix/logs/`.

## Roblox fix button

Use **"Apply Roblox compression fix now"** after selecting the prefix used for Roblox.
This is a local compatibility/cleanup pass (cache reset + zstd/gzip normalization) intended to fix mixed/broken local compressed asset states.

## License

MIT (add a LICENSE file if you plan to distribute).
