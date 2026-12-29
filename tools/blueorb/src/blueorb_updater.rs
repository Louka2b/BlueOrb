//! BlueOrb In-Place Launcher Auto-Updater.
//!
//! Checks `update-manifest.json` from GitHub Releases in the background, verifies SHA-256
//! checksums before touching anything, atomically swaps ONLY the launcher executable / `.app`
//! bundle (leaving saves, settings, ROM path, and already-recompiled native libraries untouched),
//! and relaunches automatically.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use egui::{Color32, CornerRadius, RichText, Stroke};
use sha2::{Digest, Sha256};

use crate::menus::Action;

pub const CURRENT_BUILD_COMMIT: &str = "__BLUEORB_BUILD_COMMIT__";
const MANIFEST_URL: &str = "https://github.com/Louka2b/BlueOrb/releases/latest/download/update-manifest.json";
const DOWNLOAD_BASE: &str = "https://github.com/Louka2b/BlueOrb/releases/latest/download";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetEntry {
    pub file: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateManifest {
    pub commit: String,
    pub tag: String,
    #[allow(dead_code)]
    pub published_at: String,
    pub windows_x64: Option<AssetEntry>,
    pub macos_arm64: Option<AssetEntry>,
    pub linux_x64: Option<AssetEntry>,
}

impl UpdateManifest {
    pub fn asset_for_current_platform(&self) -> Option<&AssetEntry> {
        match (std::env::consts::OS, std::env::consts::ARCH) {
            ("windows", "x86_64") => self.windows_x64.as_ref(),
            ("macos", "aarch64") => self.macos_arm64.as_ref(),
            ("linux", "x86_64") => self.linux_x64.as_ref(),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate { commit: String },
    Available { tag: String, commit: String, file: String, sha256: String },
    Downloading { file: String, percent: u8 },
    Installing,
    ReadyToRestart,
    Error(String),
}

pub struct UpdaterRuntime {
    state: Arc<Mutex<UpdateStatus>>,
    auto_started: bool,
    busy: Arc<AtomicBool>,
}

impl UpdaterRuntime {
    pub fn new() -> Self {
        #[cfg(target_os = "windows")]
        spawn_windows_old_exe_cleanup();
        Self {
            state: Arc::new(Mutex::new(UpdateStatus::Idle)),
            auto_started: false,
            busy: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn status(&self) -> UpdateStatus {
        self.state.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn auto_started(&self) -> bool {
        self.auto_started
    }

    pub fn should_exit_for_restart(&self) -> bool {
        matches!(self.status(), UpdateStatus::ReadyToRestart)
    }

    pub fn short_commit() -> String {
        let trimmed = CURRENT_BUILD_COMMIT.trim();
        if trimmed.is_empty() || trimmed == "__BLUEORB_BUILD_COMMIT__" || trimmed == "dev" {
            "dev".to_owned()
        } else {
            trimmed.chars().take(7).collect()
        }
    }

    /// Starts a background check against GitHub Releases `update-manifest.json`.
    /// Works both standalone and when launched from RecompLauncher so players always get
    /// the latest BlueOrb release immediately even if RecompLauncher's catalog is behind.
    pub fn start_check(&mut self, manual: bool) {
        if !manual && Self::short_commit() == "dev" {
            return;
        }
        if self.busy.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Ok(mut s) = self.state.lock() {
            *s = UpdateStatus::Checking;
        }
        let state = self.state.clone();
        let busy = self.busy.clone();
        std::thread::Builder::new()
            .name("blueorb-update-check".into())
            .spawn(move || {
                let res = fetch_manifest().and_then(|manifest| {
                    let asset = manifest
                        .asset_for_current_platform()
                        .cloned()
                        .ok_or_else(|| "No release package for this OS/architecture.".to_owned())?;
                    Ok((manifest, asset))
                });

                if let Ok(mut s) = state.lock() {
                    match res {
                        Ok((manifest, asset)) => {
                            if is_update_available(CURRENT_BUILD_COMMIT, &manifest.commit) {
                                *s = UpdateStatus::Available {
                                    tag: manifest.tag,
                                    commit: manifest.commit,
                                    file: asset.file,
                                    sha256: asset.sha256,
                                };
                            } else {
                                *s = UpdateStatus::UpToDate {
                                    commit: manifest.commit,
                                };
                            }
                        }
                        Err(err) => {
                            if manual {
                                *s = UpdateStatus::Error(err);
                            } else {
                                *s = UpdateStatus::Idle;
                            }
                        }
                    }
                }
                busy.store(false, Ordering::SeqCst);
            })
            .ok();
    }

    /// Downloads, SHA-256 verifies, stages, and schedules an in-place launcher swap + restart.
    pub fn start_install(&mut self, auto_triggered: bool) {
        if auto_triggered && Self::short_commit() == "dev" {
            return;
        }
        let (file, expected_sha) = match self.status() {
            UpdateStatus::Available { file, sha256, .. } => (file, sha256),
            _ => return,
        };
        if self.busy.swap(true, Ordering::SeqCst) {
            return;
        }
        if auto_triggered {
            self.auto_started = true;
        }
        if let Ok(mut s) = self.state.lock() {
            *s = UpdateStatus::Downloading {
                file: file.clone(),
                percent: 0,
            };
        }

        let state = self.state.clone();
        let busy = self.busy.clone();
        std::thread::Builder::new()
            .name("blueorb-update-install".into())
            .spawn(move || {
                let outcome = download_verify_and_stage(&file, &expected_sha, &state);
                if let Ok(mut s) = state.lock() {
                    match outcome {
                        Ok(()) => *s = UpdateStatus::ReadyToRestart,
                        Err(err) => *s = UpdateStatus::Error(err),
                    }
                }
                busy.store(false, Ordering::SeqCst);
            })
            .ok();
    }
}

pub fn is_update_available(current_commit: &str, remote_commit: &str) -> bool {
    let cur = current_commit.trim().to_ascii_lowercase();
    let rem = remote_commit.trim().to_ascii_lowercase();
    if rem.len() < 7 {
        return false;
    }
    // If current commit is unknown (dev build or placeholder), always allow updates
    if cur.is_empty() || cur == "dev" || cur == "__blueorb_build_commit__" {
        return true;
    }
    if cur.len() < 7 {
        return true;
    }
    // If commits are different, allow update
    if !rem.starts_with(&cur) && !cur.starts_with(&rem) {
        return true;
    }
    // If commits match or are related, no update needed
    false
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn verify_sha256_bytes(bytes: &[u8], expected_hex: &str) -> Result<(), String> {
    let expected = expected_hex.trim().to_ascii_lowercase();
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Invalid SHA-256 checksum in manifest.".to_owned());
    }
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let actual = format!("{:x}", hasher.finalize());
    if actual == expected {
        Ok(())
    } else {
        Err(format!(
            "SHA-256 verification failed (expected {}, got {}).",
            &expected[..12],
            &actual[..12]
        ))
    }
}

fn verify_sha256_file(path: &Path, expected_hex: &str) -> Result<(), String> {
    let expected = expected_hex.trim().to_ascii_lowercase();
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Invalid SHA-256 checksum in manifest.".to_owned());
    }
    let mut f = fs::File::open(path).map_err(|e| format!("Failed to open update archive: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).map_err(|e| format!("Failed reading update archive: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let actual = format!("{:x}", hasher.finalize());
    if actual == expected {
        Ok(())
    } else {
        Err(format!(
            "SHA-256 verification failed (expected {}, got {}).",
            &expected[..12],
            &actual[..12]
        ))
    }
}

pub fn parse_manifest(json: &str) -> Option<UpdateManifest> {
    let commit = extract_json_string(json, "commit")?;
    let tag = extract_json_string(json, "tag").unwrap_or_else(|| "latest".to_owned());
    let published_at = extract_json_string(json, "published_at").unwrap_or_default();
    let assets_obj = extract_json_object(json, "assets")?;

    let parse_asset = |key: &str| -> Option<AssetEntry> {
        let block = extract_json_object(assets_obj, key)?;
        Some(AssetEntry {
            file: extract_json_string(block, "file")?,
            sha256: extract_json_string(block, "sha256")?,
        })
    };

    Some(UpdateManifest {
        commit,
        tag,
        published_at,
        windows_x64: parse_asset("windows-x64"),
        macos_arm64: parse_asset("macos-arm64"),
        linux_x64: parse_asset("linux-x64"),
    })
}

fn extract_json_string(src: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\"");
    let start = src.find(&pat)? + pat.len();
    let rest = src[start..].trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let mut out = String::new();
    let mut esc = false;
    for ch in rest.chars() {
        if esc {
            out.push(ch);
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

fn extract_json_object<'a>(src: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("\"{key}\"");
    let start = src.find(&pat)? + pat.len();
    let rest = src[start..].trim_start().strip_prefix(':')?.trim_start();
    if !rest.starts_with('{') {
        return None;
    }
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    for (idx, ch) in rest.char_indices() {
        if in_str {
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&rest[..=idx]);
                }
            }
            _ => {}
        }
    }
    None
}

fn curl_program() -> &'static str {
    if cfg!(windows) {
        "curl.exe"
    } else {
        "curl"
    }
}

fn silent_command(prog: &str) -> Command {
    let cmd = Command::new(prog);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut cmd = cmd;
        cmd.creation_flags(CREATE_NO_WINDOW);
        return cmd;
    }
    #[allow(unreachable_code)]
    cmd
}

fn fetch_manifest() -> Result<UpdateManifest, String> {
    let out = silent_command(curl_program())
        .args([
            "-fsSL",
            "--connect-timeout",
            "8",
            "--max-time",
            "15",
            MANIFEST_URL,
        ])
        .output()
        .map_err(|e| format!("Could not run curl: {e}"))?;
    if !out.status.success() {
        return Err(format!("Manifest download returned status {}", out.status));
    }
    let body = String::from_utf8(out.stdout).map_err(|_| "Manifest is not UTF-8.".to_owned())?;
    parse_manifest(&body).ok_or_else(|| "Invalid update-manifest.json format.".to_owned())
}

fn probe_content_length(url: &str) -> Option<u64> {
    let out = silent_command(curl_program())
        .args(["-fsSIL", "--connect-timeout", "6", "--max-time", "10", url])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let headers = String::from_utf8_lossy(&out.stdout);
    headers
        .lines()
        .filter_map(|line| {
            let (k, v) = line.split_once(':')?;
            if k.trim().eq_ignore_ascii_case("content-length") {
                v.trim().parse::<u64>().ok()
            } else {
                None
            }
        })
        .next_back()
}

fn unique_update_dir() -> Result<PathBuf, String> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("blueorb_update_{}_{}", std::process::id(), stamp));
    fs::create_dir_all(&dir).map_err(|e| format!("Cannot create temp folder: {e}"))?;
    Ok(dir)
}

fn download_verify_and_stage(
    file: &str,
    expected_sha: &str,
    state: &Arc<Mutex<UpdateStatus>>,
) -> Result<(), String> {
    let url = format!("{DOWNLOAD_BASE}/{file}");
    let total_bytes = probe_content_length(&url);
    let work_dir = unique_update_dir()?;
    let dl_path = work_dir.join(file);

    let mut child = silent_command(curl_program())
        .args([
            "-fL",
            "--silent",
            "--show-error",
            "--connect-timeout",
            "15",
            "--max-time",
            "600",
            "-o",
        ])
        .arg(&dl_path)
        .arg(&url)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to start update download: {e}"))?;

    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    let _ = fs::remove_dir_all(&work_dir);
                    return Err(format!("Update download failed ({status})."));
                }
                break;
            }
            Ok(None) => {
                if let (Some(total), Ok(meta)) = (total_bytes, fs::metadata(&dl_path)) {
                    if total > 0 {
                        let pct = ((meta.len() * 100) / total).min(99) as u8;
                        if let Ok(mut s) = state.lock() {
                            *s = UpdateStatus::Downloading {
                                file: file.to_owned(),
                                percent: pct,
                            };
                        }
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(120));
            }
            Err(e) => {
                let _ = fs::remove_dir_all(&work_dir);
                return Err(format!("Download wait error: {e}"));
            }
        }
    }

    if let Ok(mut s) = state.lock() {
        *s = UpdateStatus::Installing;
    }

    if let Err(err) = verify_sha256_file(&dl_path, expected_sha) {
        let _ = fs::remove_dir_all(&work_dir);
        return Err(err);
    }

    // Automatically snapshot all 3DS, GB/GBC, GBA (.sav), and Pokémon Bank saves
    // before applying the update so users can always recover if anything goes wrong.
    if let Some(backup_path) = backup_all_saves_before_update() {
        log::info!("updater: backed up saves before update to {}", backup_path.display());
    }

    if let Err(err) = install_and_spawn_relauncher(&work_dir, &dl_path) {
        let _ = fs::remove_dir_all(&work_dir);
        return Err(err);
    }

    Ok(())
}

/// Backs up all local BlueOrb saves (3DS `savedata`, GB/GBC `gb_saves`, GBA `.sav` files,
/// and `pokebank`) into `<data_dir>/user/save_backups/pre-update-<unix_ts>/`, keeping the
/// 5 most recent snapshots.
pub fn backup_all_saves_before_update() -> Option<PathBuf> {
    let data_dir = crate::storage::active_data_dir()?;
    backup_saves_in_dir(&data_dir).ok().flatten()
}

pub fn backup_saves_in_dir(data_dir: &Path) -> Result<Option<PathBuf>, String> {
    let user_dir = data_dir.join("user");
    let sources: [(&str, bool); 4] = [
        ("savedata", false),  // 3DS saves
        ("gb_saves", true),   // GB/GBC (.sav / .state only, skip ROMs)
        ("gba_saves", true),  // GBA (.sav only, skip staged .gba ROMs)
        ("pokebank", false),  // Pokémon Bank storage
    ];
    let has_any = sources.iter().any(|(name, _)| user_dir.join(name).is_dir());
    if !has_any {
        return Ok(None);
    }

    let backups_root = user_dir.join("save_backups");
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut dest = backups_root.join(format!("pre-update-{ts}"));
    let mut suffix = 1u32;
    while dest.exists() {
        dest = backups_root.join(format!("pre-update-{ts}-{suffix}"));
        suffix += 1;
    }

    let mut copied_files = 0usize;
    for (name, sav_only) in sources {
        let src = user_dir.join(name);
        if src.is_dir() {
            copied_files += copy_save_tree(&src, &dest.join(name), sav_only)?;
        }
    }

    if copied_files == 0 {
        let _ = fs::remove_dir_all(&dest);
        return Ok(None);
    }

    // Keep only the 5 most recent pre-update-* backups
    if let Ok(entries) = fs::read_dir(&backups_root) {
        let mut dirs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_dir()
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with("pre-update-"))
            })
            .collect();
        dirs.sort();
        while dirs.len() > 5 {
            let oldest = dirs.remove(0);
            let _ = fs::remove_dir_all(oldest);
        }
    }

    Ok(Some(dest))
}

fn copy_save_tree(src: &Path, dst: &Path, sav_only: bool) -> Result<usize, String> {
    let mut count = 0usize;
    let entries = fs::read_dir(src).map_err(|e| format!("read_dir {}: {e}", src.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let target = dst.join(entry.file_name());
        if path.is_dir() {
            count += copy_save_tree(&path, &target, sav_only)?;
        } else if path.is_file() {
            if sav_only {
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_ascii_lowercase());
                if !matches!(ext.as_deref(), Some("sav" | "srm" | "rtc" | "bak")) {
                    continue;
                }
            }
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("create_dir_all {}: {e}", parent.display()))?;
            }
            fs::copy(&path, &target)
                .map_err(|e| format!("copy {} -> {}: {e}", path.display(), target.display()))?;
            count += 1;
        }
    }
    Ok(count)
}

#[cfg(target_os = "macos")]
fn find_current_app_bundle(exe: &Path) -> Option<PathBuf> {
    let mut cur = Some(exe);
    while let Some(p) = cur {
        if p.extension().is_some_and(|e| e == "app") && p.is_dir() {
            return Some(p.to_path_buf());
        }
        cur = p.parent();
    }
    None
}

#[cfg(target_os = "macos")]
fn install_and_spawn_relauncher(work_dir: &Path, archive_path: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("Cannot locate running executable: {e}"))?;
    let current_app = find_current_app_bundle(&exe)
        .ok_or_else(|| "BlueOrb must be inside BlueOrb.app to auto-update on macOS.".to_owned())?;
    let app_str = current_app.to_string_lossy();
    if app_str.starts_with("/Volumes/") {
        return Err("Drag BlueOrb.app to Applications first so auto-updates can write to it.".to_owned());
    }

    let stage_dir = work_dir.join("staged");
    fs::create_dir_all(&stage_dir).map_err(|e| format!("Staging dir error: {e}"))?;
    let ok = Command::new("ditto")
        .arg("-x")
        .arg("-k")
        .arg(archive_path)
        .arg(&stage_dir)
        .status()
        .map_err(|e| format!("Failed to extract update zip: {e}"))?;
    if !ok.success() {
        return Err("Could not unpack macOS update zip.".to_owned());
    }

    let staged_app = stage_dir.join("BlueOrb.app");
    if !staged_app.is_dir() {
        return Err("Update archive does not contain BlueOrb.app.".to_owned());
    }
    let _ = Command::new("xattr").args(["-cr"]).arg(&staged_app).status();

    let pid_str = std::process::id().to_string();
    let script = r#"PID="$1"; CUR="$2"; NEW="$3"; WORK="$4"; shift 4
while kill -0 "$PID" 2>/dev/null; do sleep 0.2; done
rm -rf "${CUR}.old"
if mv "$CUR" "${CUR}.old" && mv "$NEW" "$CUR"; then
  rm -rf "${CUR}.old" "$WORK"
  xattr -cr "$CUR" 2>/dev/null || true
  if [ -n "${RECOMPLAUNCHER_DATA:-}" ] || [ "$#" -gt 0 ]; then
    "$CUR/Contents/MacOS/BlueOrb" "$@" >/dev/null 2>&1 &
  else
    open -n "$CUR"
  fi
else
  rm -rf "$CUR" 2>/dev/null || true
  mv "${CUR}.old" "$CUR" 2>/dev/null || true
  exit 1
fi"#;
    let mut cmd = Command::new("/bin/sh");
    cmd.args(["-c", script, "_", &pid_str])
        .arg(&current_app)
        .arg(&staged_app)
        .arg(work_dir);
    for arg in std::env::args_os().skip(1) {
        cmd.arg(arg);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Failed to start updater helper: {e}"))?;
    Ok(())
}

/// Atomically replaces `exe` with `staged_exe` by renaming the running binary aside first.
/// On Windows NTFS, renaming a currently running `.exe` within the same folder is permitted,
/// avoiding `cmd.exe`, `.bat` loops, flashing `ping.exe` console windows, and lock races.
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
fn atomic_swap_running_exe(exe: &Path, staged_exe: &Path, old_exe: &Path) -> Result<(), String> {
    let _ = fs::remove_file(old_exe);
    if let Err(err) = fs::rename(exe, old_exe) {
        let _ = fs::remove_file(staged_exe);
        return Err(format!("Could not move running executable aside: {err}"));
    }
    if let Err(err) = fs::rename(staged_exe, exe) {
        let _ = fs::rename(old_exe, exe);
        let _ = fs::remove_file(staged_exe);
        return Err(format!("Could not place updated executable: {err}"));
    }
    Ok(())
}

/// Cleans up leftover `*.update_old*` / `*.update_tmp` binaries from a prior Windows self-update.
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
fn cleanup_old_exe_files_in(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.contains(".update_old") || name.ends_with(".update_tmp") {
            let _ = fs::remove_file(&path);
        }
    }
}

#[cfg(target_os = "windows")]
fn spawn_windows_old_exe_cleanup() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(parent) = exe.parent().map(Path::to_path_buf) else {
        return;
    };
    std::thread::Builder::new()
        .name("blueorb-old-exe-cleanup".into())
        .spawn(move || {
            // Brief delay so the just-exiting previous BlueOrb.exe releases its file handle.
            std::thread::sleep(std::time::Duration::from_millis(600));
            cleanup_old_exe_files_in(&parent);
        })
        .ok();
}

#[cfg(target_os = "windows")]
fn install_and_spawn_relauncher(work_dir: &Path, archive_path: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("Cannot locate running exe: {e}"))?;
    let parent = exe.parent().ok_or_else(|| "Invalid executable directory.".to_owned())?;
    let file_name = exe
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("BlueOrb.exe");
    let staged_exe = parent.join(format!("{file_name}.update_tmp"));
    let old_exe = parent.join(format!("{file_name}.update_old.{}", std::process::id()));

    let _ = fs::remove_file(&staged_exe);
    fs::copy(archive_path, &staged_exe)
        .map(|_| ())
        .or_else(|_| fs::rename(archive_path, &staged_exe))
        .map_err(|e| format!("Could not write staged Windows executable: {e}"))?;

    atomic_swap_running_exe(&exe, &staged_exe, &old_exe)?;
    let _ = fs::remove_dir_all(work_dir);

    // Relaunch the updated executable directly (preserving RecompLauncher env & CLI args).
    let mut relaunch = Command::new(&exe);
    relaunch.current_dir(parent);
    for arg in std::env::args_os().skip(1) {
        relaunch.arg(arg);
    }
    if let Err(e) = relaunch
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        // Roll back to previous binary if launching the new executable failed (e.g. AV quarantine).
        let _ = fs::remove_file(&exe);
        let _ = fs::rename(&old_exe, &exe);
        return Err(format!("Update rolled back because relaunch failed: {e}"));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn install_and_spawn_relauncher(work_dir: &Path, archive_path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;

    let target = std::env::var_os("APPIMAGE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or(
            std::env::current_exe().map_err(|e| format!("Cannot locate running executable: {e}"))?,
        );

    let parent = target.parent().ok_or_else(|| "Invalid AppImage directory.".to_owned())?;
    let staged = parent.join(format!(".blueorb_update_{}.tmp", std::process::id()));
    let backup = target.with_extension("old_tmp");
    let _ = fs::remove_file(&staged);
    let _ = fs::remove_file(&backup);

    fs::copy(archive_path, &staged).map_err(|e| format!("Could not stage updated AppImage: {e}"))?;
    fs::set_permissions(&staged, fs::Permissions::from_mode(0o755))
        .map_err(|e| format!("chmod failed: {e}"))?;

    fs::rename(&target, &backup).map_err(|e| {
        let _ = fs::remove_file(&staged);
        format!("Cannot replace current AppImage: {e}")
    })?;
    if let Err(err) = fs::rename(&staged, &target) {
        let _ = fs::rename(&backup, &target);
        let _ = fs::remove_file(&staged);
        return Err(format!("Could not install updated AppImage: {err}"));
    }
    let _ = fs::remove_file(&backup);
    let _ = fs::remove_dir_all(work_dir);

    // Strip stale AppImage mount env vars so the new AppImage mounts cleanly on its own
    // (while preserving RECOMPLAUNCHER_DATA and original CLI args).
    let mut relaunch = Command::new(&target);
    relaunch
        .env_remove("APPDIR")
        .env_remove("APPIMAGE")
        .env_remove("ARGV0")
        .env_remove("OWD")
        .env_remove("LD_LIBRARY_PATH");
    for arg in std::env::args_os().skip(1) {
        relaunch.arg(arg);
    }
    relaunch
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Updated AppImage written, but relaunch failed: {e}"))?;
    Ok(())
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn install_and_spawn_relauncher(_work_dir: &Path, _archive_path: &Path) -> Result<(), String> {
    Err("Self-update is only supported on macOS, Windows, and Linux.".to_owned())
}

/// Compact pill for the Launcher top header showing live update state + quick click action.
pub fn draw_launcher_update_bar(ui: &mut egui::Ui, status: &UpdateStatus) -> Option<Action> {
    match status {
        UpdateStatus::Checking => {
            ui.label(RichText::new("Checking updates…").size(11.5).color(Color32::from_rgb(174, 218, 255)));
            None
        }
        UpdateStatus::Available { tag, commit, .. } => {
            let short: String = commit.chars().take(7).collect();
            let resp = ui.add(
                egui::Button::new(
                    RichText::new(format!("Update {tag} ({short})"))
                        .size(12.0)
                        .strong()
                        .color(Color32::WHITE),
                )
                .fill(Color32::from_rgb(42, 132, 232))
                .stroke(Stroke::new(1.0, Color32::from_rgb(138, 206, 255)))
                .corner_radius(CornerRadius::same(10)),
            );
            if resp.clicked() { Some(Action::InstallUpdate) } else { None }
        }
        UpdateStatus::Downloading { percent, .. } => {
            ui.label(
                RichText::new(format!("Updating {percent}%…"))
                    .size(12.0)
                    .strong()
                    .color(Color32::from_rgb(132, 224, 178)),
            );
            None
        }
        UpdateStatus::Installing | UpdateStatus::ReadyToRestart => {
            ui.label(
                RichText::new("Restarting to apply update…")
                    .size(12.0)
                    .strong()
                    .color(Color32::from_rgb(255, 226, 134)),
            );
            None
        }
        UpdateStatus::UpToDate { .. } | UpdateStatus::Idle | UpdateStatus::Error(_) => {
            let resp = ui.add(
                egui::Button::new(RichText::new("Updates").size(12.0).color(Color32::from_rgb(220, 232, 250)))
                    .fill(Color32::from_rgba_unmultiplied(12, 22, 42, 168))
                    .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(164, 208, 255, 76)))
                    .corner_radius(CornerRadius::same(10)),
            );
            if resp.clicked() { Some(Action::CheckUpdates) } else { None }
        }
    }
}

/// Update management card shown inside `Esc -> System & Cheats`.
pub fn draw_pause_update_section(
    ui: &mut egui::Ui,
    status: &UpdateStatus,
    auto_update: &mut bool,
) -> Vec<Action> {
    let mut actions = Vec::new();
    let short_cur = UpdaterRuntime::short_commit();
    let cw = ui.available_width();
    ui.horizontal(|ui| {
        ui.label(RichText::new("Launcher Updates").size(14.5).strong().color(crate::controller_ui::TEXT_PRIMARY));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(format!("build {short_cur}")).size(11.5).monospace().color(crate::controller_ui::TEXT_SECONDARY));
        });
    });
    ui.add_space(6.0);
    crate::controller_ui::toggle_row(
        ui,
        cw,
        "Auto-Update on Startup",
        "Checks GitHub Releases automatically and preserves all save files.",
        auto_update,
    );
    ui.add_space(8.0);

    match status {
        UpdateStatus::Idle => {
            if crate::controller_ui::secondary_button(ui, 152.0, 30.0, "Check for Updates", true) {
                actions.push(Action::CheckUpdates);
            }
        }
        UpdateStatus::Checking => {
            ui.label(RichText::new("Checking GitHub Releases...").size(12.0).color(crate::controller_ui::ACCENT_CYAN));
        }
        UpdateStatus::UpToDate { commit } => {
            let short_rem: String = commit.chars().take(7).collect();
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Up to date ({short_rem})")).size(12.0).color(Color32::from_rgb(122, 238, 174)));
                ui.add_space(10.0);
                if crate::controller_ui::secondary_button(ui, 110.0, 26.0, "Check Again", true) {
                    actions.push(Action::CheckUpdates);
                }
            });
        }
        UpdateStatus::Available { tag, commit, file, .. } => {
            let short_rem: String = commit.chars().take(7).collect();
            ui.label(RichText::new(format!("New release {tag} ({short_rem}) — {file}")).size(12.0).color(Color32::from_rgb(255, 226, 134)));
            ui.add_space(6.0);
            if crate::controller_ui::primary_button(ui, 210.0, 32.0, "Download, Install & Restart") {
                actions.push(Action::InstallUpdate);
            }
        }
        UpdateStatus::Downloading { file, percent } => {
            ui.label(RichText::new(format!("Downloading {file} ({percent}%)...")).size(12.0).color(crate::controller_ui::TEXT_PRIMARY));
            ui.add(egui::ProgressBar::new((*percent as f32) / 100.0).show_percentage());
        }
        UpdateStatus::Installing | UpdateStatus::ReadyToRestart => {
            ui.label(RichText::new("Swapping launcher in-place & restarting (saves kept safe)...").size(12.0).color(Color32::from_rgb(255, 226, 134)));
        }
        UpdateStatus::Error(err) => {
            ui.label(RichText::new(format!("Update check failed: {err}")).size(11.5).color(Color32::from_rgb(255, 146, 146)));
            ui.add_space(6.0);
            if crate::controller_ui::secondary_button(ui, 116.0, 28.0, "Retry Check", true) {
                actions.push(Action::CheckUpdates);
            }
        }
    }
    actions
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_parser_extracts_commit_and_platform_assets() {
        let sample = r#"{
          "commit": "0123456789abcdef0123456789abcdef01234567",
          "tag": "latest",
          "published_at": "2026-11-26T20:00:00Z",
          "assets": {
            "windows-x64": {
              "file": "BlueOrb-Windows-x64.exe",
              "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
            },
            "macos-arm64": {
              "file": "BlueOrb-macOS-AppleSilicon.zip",
              "sha256": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
            },
            "linux-x64": {
              "file": "BlueOrb-Linux-x86_64.AppImage",
              "sha256": "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"
            }
          }
        }"#;
        let m = parse_manifest(sample).unwrap();
        assert_eq!(m.commit, "0123456789abcdef0123456789abcdef01234567");
        assert_eq!(m.tag, "latest");
        assert_eq!(m.windows_x64.unwrap().file, "BlueOrb-Windows-x64.exe");
        assert_eq!(m.macos_arm64.unwrap().file, "BlueOrb-macOS-AppleSilicon.zip");
        assert_eq!(m.linux_x64.unwrap().file, "BlueOrb-Linux-x86_64.AppImage");
    }

    #[test]
    fn version_comparison_detects_new_commit_and_allows_dev_builds() {
        let sha_a = "abcdef1234567890abcdef1234567890abcdef12";
        let sha_b = "9999991234567890abcdef1234567890abcdef12";
        // Dev builds should always allow updates
        assert!(is_update_available("dev", sha_a));
        assert!(is_update_available("__BLUEORB_BUILD_COMMIT__", sha_a));
        assert!(is_update_available("", sha_a));
        // Same commit should not trigger update
        assert!(!is_update_available(sha_a, sha_a));
        // Short commit (7 chars) that matches prefix should not trigger update
        assert!(!is_update_available("abcdef1", sha_a));
        // Different commits should trigger update
        assert!(is_update_available(sha_a, sha_b));
    }

    #[test]
    fn sha256_verification_accepts_matching_and_rejects_tampered() {
        let data = b"BlueOrb legal launcher payload";
        let mut h = Sha256::new();
        h.update(data);
        let good = format!("{:x}", h.finalize());
        assert!(verify_sha256_bytes(data, &good).is_ok());
        assert!(verify_sha256_bytes(b"tampered", &good).is_err());
        assert!(verify_sha256_bytes(data, "short").is_err());
    }

    #[test]
    fn windows_atomic_swap_and_cleanup_replace_binary_cleanly() {
        let dir = std::env::temp_dir().join(format!("blueorb_swap_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let exe = dir.join("BlueOrb.exe");
        let staged = dir.join("BlueOrb.exe.update_tmp");
        let old = dir.join("BlueOrb.exe.update_old.42");
        fs::write(&exe, b"old_binary").unwrap();
        fs::write(&staged, b"new_binary").unwrap();

        atomic_swap_running_exe(&exe, &staged, &old).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"new_binary");
        assert_eq!(fs::read(&old).unwrap(), b"old_binary");
        assert!(!staged.exists());

        cleanup_old_exe_files_in(&dir);
        assert!(!old.exists());
        assert!(exe.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn pre_update_backup_copies_saves_skips_roms_and_prunes_old() {
        let dir = std::env::temp_dir().join(format!("blueorb_save_bak_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let user = dir.join("user");
        fs::create_dir_all(user.join("savedata/000400000011C500")).unwrap();
        fs::create_dir_all(user.join("gba_saves/FFFF000300000005")).unwrap();
        fs::create_dir_all(user.join("gb_saves/FFFF000100000001")).unwrap();
        fs::write(user.join("savedata/000400000011C500/main"), b"3ds-save").unwrap();
        fs::write(user.join("gba_saves/FFFF000300000005/gba_FFFF000300000005.sav"), b"gba-save").unwrap();
        fs::write(user.join("gba_saves/FFFF000300000005/gba_FFFF000300000005.gba"), b"huge-rom").unwrap();
        fs::write(user.join("gb_saves/FFFF000100000001/gb_FFFF000100000001.sav"), b"gb-save").unwrap();

        let bak = backup_saves_in_dir(&dir).unwrap().expect("backup created");
        assert_eq!(fs::read(bak.join("savedata/000400000011C500/main")).unwrap(), b"3ds-save");
        assert_eq!(
            fs::read(bak.join("gba_saves/FFFF000300000005/gba_FFFF000300000005.sav")).unwrap(),
            b"gba-save"
        );
        // Staged .gba ROM must NOT be duplicated in backups
        assert!(!bak.join("gba_saves/FFFF000300000005/gba_FFFF000300000005.gba").exists());
        assert_eq!(
            fs::read(bak.join("gb_saves/FFFF000100000001/gb_FFFF000100000001.sav")).unwrap(),
            b"gb-save"
        );

        // Creating 6 more backups should prune down to 5 total
        for _ in 0..6 {
            backup_saves_in_dir(&dir).unwrap();
        }
        let count = fs::read_dir(user.join("save_backups"))
            .unwrap()
            .flatten()
            .count();
        assert_eq!(count, 5);

        let _ = fs::remove_dir_all(&dir);
    }
}
