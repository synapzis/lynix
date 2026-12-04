use crate::config;
use crate::{LynixError, Result};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

/// "Local Roblox compression compatibility fix"
///
/// What this does (safe/local, no patching of Roblox binaries):
/// - Scans common Roblox cache/package locations inside the selected Wine prefix.
/// - Detects compressed files (zstd/gzip) and writes a decompressed sibling copy when
///   a plain file is expected but only a compressed variant exists (or vice versa naming mismatches).
/// - Clears known problematic cache folders so Roblox can re-fetch clean assets.
/// - Optionally normalizes *.zst bundles by ensuring a decompressed counterpart is present.
///
/// This targets the common case where local cached/compressed assets become incompatible across
/// runners. It is intentionally conservative: it does not delete the original downloads unless
/// they are inside cache/temp dirs selected for cleanup.
pub fn apply_local_compression_fix(prefix: &Path) -> Result<RobloxFixReport> {
    let mut report = RobloxFixReport::default();
    let roots = candidate_roots(prefix);

    for root in &roots.cache_dirs {
        if root.exists() {
            let removed = remove_dir_contents(root)?;
            report.cleaned_cache_dirs.push((root.clone(), removed));
        }
    }

    for root in &roots.scan_dirs {
        if !root.exists() {
            continue;
        }
        for entry in WalkDir::new(root).into_iter().filter_map(|e| e.ok()) {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
                let ext_l = ext.to_ascii_lowercase();
                if ext_l == "zst" || ext_l == "zstd" {
                    match decompress_zstd_file(path) {
                        Ok(Some(out)) => report.decompressed_files.push(out),
                        Ok(None) => {}
                        Err(e) => report.errors.push(format!("{}: {}", path.display(), e)),
                    }
                } else if ext_l == "gz" {
                    match decompress_gzip_file(path) {
                        Ok(Some(out)) => report.decompressed_files.push(out),
                        Ok(None) => {}
                        Err(e) => report.errors.push(format!("{}: {}", path.display(), e)),
                    }
                }
            }

            // Some Roblox bundles are zstd-compressed without extension; detect by magic.
            if path.extension().is_none() {
                if let Ok(Some(out)) = maybe_decompress_magic(path) {
                    report.decompressed_files.push(out);
                }
            }
        }
    }

    // Write a small marker/log for the GUI to display.
    let report_path = config::logs_dir().join("roblox_fix_last_report.json");
    if let Ok(text) = serde_json::to_string_pretty(&report) {
        let _ = fs::write(report_path, text);
    }

    Ok(report)
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct RobloxFixReport {
    pub cleaned_cache_dirs: Vec<(PathBuf, usize)>,
    pub decompressed_files: Vec<PathBuf>,
    pub errors: Vec<String>,
}

struct RobloxRoots {
    scan_dirs: Vec<PathBuf>,
    cache_dirs: Vec<PathBuf>,
}

fn candidate_roots(prefix: &Path) -> RobloxRoots {
    let pfx = prefix.join("pfx");
    let users = pfx.join("drive_c").join("users");
    let mut scan_dirs = Vec::new();
    let mut cache_dirs = Vec::new();

    // Common locations (Roblox Player / Studio) under Wine prefix.
    let local_app = users
        .join(std::env::var("USER").unwrap_or_else(|_| "steamuser".into()))
        .join("AppData")
        .join("Local");
    // Also scan all users/*/AppData/Local to be robust.
    if users.exists() {
        if let Ok(entries) = fs::read_dir(&users) {
            for e in entries.flatten() {
                let local = e.path().join("AppData").join("Local");
                let roblox = local.join("Roblox");
                let temp = local.join("Temp").join("Roblox");
                if roblox.exists() {
                    scan_dirs.push(roblox.join("Downloads"));
                    scan_dirs.push(roblox.join("Versions"));
                    scan_dirs.push(roblox.join("ClientSettings"));
                    cache_dirs.push(roblox.join("Downloads"));
                    cache_dirs.push(temp.clone());
                }
                let dx_cache = local.join("Temp").join("dxvk-cache");
                if dx_cache.exists() {
                    // not roblox-specific, but harmless to ignore; don't clean
                }
            }
        }
    } else {
        let roblox = local_app.join("Roblox");
        scan_dirs.push(roblox.join("Downloads"));
        scan_dirs.push(roblox.join("Versions"));
        cache_dirs.push(roblox.join("Downloads"));
    }

    // Dedup
    scan_dirs.sort();
    scan_dirs.dedup();
    cache_dirs.sort();
    cache_dirs.dedup();

    RobloxRoots {
        scan_dirs,
        cache_dirs,
    }
}

fn remove_dir_contents(dir: &Path) -> Result<usize> {
    let mut count = 0usize;
    if !dir.exists() {
        return Ok(0);
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let meta = entry.metadata()?;
        if meta.is_dir() {
            fs::remove_dir_all(&path)?;
        } else {
            fs::remove_file(&path)?;
        }
        count += 1;
    }
    Ok(count)
}

fn decompress_zstd_file(path: &Path) -> Result<Option<PathBuf>> {
    let out = path.with_extension(""); // foo.zst -> foo
    if out == path {
        return Ok(None);
    }
    if out.exists() {
        return Ok(None);
    }
    let input = fs::File::open(path)?;
    let mut decoder = zstd::stream::read::Decoder::new(input)
        .map_err(|e| LynixError::Archive(format!("zstd decode: {e}")))?;
    let mut buf = Vec::new();
    decoder
        .read_to_end(&mut buf)
        .map_err(|e| LynixError::Archive(format!("zstd read: {e}")))?;
    let mut f = fs::File::create(&out)?;
    f.write_all(&buf)?;
    Ok(Some(out))
}

fn decompress_gzip_file(path: &Path) -> Result<Option<PathBuf>> {
    let out = path.with_extension("");
    if out == path || out.exists() {
        return Ok(None);
    }
    let input = fs::File::open(path)?;
    let mut decoder = flate2::read::GzDecoder::new(input);
    let mut buf = Vec::new();
    decoder
        .read_to_end(&mut buf)
        .map_err(|e| LynixError::Archive(format!("gzip read: {e}")))?;
    let mut f = fs::File::create(&out)?;
    f.write_all(&buf)?;
    Ok(Some(out))
}

fn maybe_decompress_magic(path: &Path) -> Result<Option<PathBuf>> {
    let mut f = fs::File::open(path)?;
    let mut magic = [0u8; 4];
    let n = f.read(&mut magic)?;
    if n < 4 {
        return Ok(None);
    }
    // Zstd magic number 0xFD2FB528 (little endian)
    let is_zstd = magic == [0x28, 0xB5, 0x2F, 0xFD];
    // Gzip magic 1F 8B
    let is_gzip = magic[0] == 0x1F && magic[1] == 0x8B;
    if is_zstd {
        let out = path.with_extension("decompressed");
        if out.exists() {
            return Ok(None);
        }
        let input = fs::File::open(path)?;
        let mut decoder = zstd::stream::read::Decoder::new(input)
            .map_err(|e| LynixError::Archive(format!("zstd decode: {e}")))?;
        let mut buf = Vec::new();
        decoder
            .read_to_end(&mut buf)
            .map_err(|e| LynixError::Archive(format!("zstd read: {e}")))?;
        fs::write(&out, buf)?;
        return Ok(Some(out));
    }
    if is_gzip {
        let out = path.with_extension("decompressed");
        if out.exists() {
            return Ok(None);
        }
        let input = fs::File::open(path)?;
        let mut decoder = flate2::read::GzDecoder::new(input);
        let mut buf = Vec::new();
        decoder
            .read_to_end(&mut buf)
            .map_err(|e| LynixError::Archive(format!("gzip read: {e}")))?;
        fs::write(&out, buf)?;
        return Ok(Some(out));
    }
    Ok(None)
}
