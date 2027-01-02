//! BlueOrb GBA Static Recompiler Integration (BETA) — powered by `JRickey/gba-recomp` (MIT / Apache-2.0).
//!
//! Translates user-supplied legally dumped `.gba` ROMs ahead-of-time into native C11 shared
//! libraries (ARMv4T / Thumb -> C11 -> `cc`) and runs them natively with hardware PPU, APU,
//! DMA/timers/IRQ, BIOS HLE (or user-provided `gba_bios.bin`), full controller support, and
//! battery/Flash `.sav` persistence inside `<data_dir>/user/gba_saves/<TITLE_ID>/`.
//!
//! Zero copyrighted ROM or BIOS bytes are stored in the repository or binary.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use sha2::{Digest, Sha256};

/// GBA recompilation ABI version. Bump only when `gba-recomp` changes require invalidating stamps.
pub const GBA_RECOMP_ABI_VERSION: u32 = 2;

/// Embedded `gba-recomp` (`recomp.exe` + `gamedb.sqlite`) zip archive populated in single-file
/// builds (like `BlueOrb-Windows-x64.exe`) so GBA recompilation works 100% offline with zero downloads.
const EMBEDDED_GBARECOMP_ZIP: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/embedded_gbarecomp.zip"));

pub const TITLE_GBA_RUBY: u64 = 0xFFFF_0003_0000_0001;
pub const TITLE_GBA_SAPPHIRE: u64 = 0xFFFF_0003_0000_0002;
pub const TITLE_GBA_FIRERED: u64 = 0xFFFF_0003_0000_0003;
pub const TITLE_GBA_LEAFGREEN: u64 = 0xFFFF_0003_0000_0004;
pub const TITLE_GBA_EMERALD: u64 = 0xFFFF_0003_0000_0005;
pub const TITLE_GBA_PMD_RED: u64 = 0xFFFF_0099_0000_0007;
pub const TITLE_GBA_PINBALL_RS: u64 = 0xFFFF_0099_0000_000E;

#[inline]
pub fn is_gba_title(title_id: u64) -> bool {
    matches!(
        title_id,
        TITLE_GBA_RUBY
            | TITLE_GBA_SAPPHIRE
            | TITLE_GBA_FIRERED
            | TITLE_GBA_LEAFGREEN
            | TITLE_GBA_EMERALD
            | TITLE_GBA_PMD_RED
            | TITLE_GBA_PINBALL_RS
    )
}

#[derive(Clone, Debug)]
pub enum GbaBuildStage {
    Preparing,
    Compiling { pct: u8 },
    Done,
    Failed(String),
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct GbaBuildJob {
    pub title_id: u64,
    pub game_name: String,
    pub started: Instant,
    pub stage: GbaBuildStage,
}

#[derive(Clone, Debug)]
pub struct GbaTools {
    pub bin: PathBuf,
    pub gamedb: Option<PathBuf>,
}

static ACTIVE_GBA_JOB: OnceLock<Mutex<Option<GbaBuildJob>>> = OnceLock::new();

fn job_lock() -> &'static Mutex<Option<GbaBuildJob>> {
    ACTIVE_GBA_JOB.get_or_init(|| Mutex::new(None))
}

pub fn active_job() -> Option<GbaBuildJob> {
    job_lock().lock().ok().and_then(|g| g.clone())
}

pub fn clear_job() {
    if let Ok(mut g) = job_lock().lock() {
        *g = None;
    }
}

fn set_job_stage(stage: GbaBuildStage) {
    if let Ok(mut g) = job_lock().lock() {
        if let Some(job) = g.as_mut() {
            job.stage = stage;
        }
    }
}

fn hidden_command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = cmd;
        cmd.creation_flags(0x0800_0000);
        return cmd;
    }
    #[allow(unreachable_code)]
    cmd
}

pub fn recomp_dir(title_id: u64, base_dir: &Path) -> PathBuf {
    base_dir.join("gba_recomp").join(format!("{title_id:016X}"))
}

pub fn save_dir_for_title(title_id: u64, data_dir: &Path) -> PathBuf {
    data_dir
        .join("user")
        .join("gba_saves")
        .join(format!("{title_id:016X}"))
}

pub fn staged_rom_path(title_id: u64, data_dir: &Path) -> PathBuf {
    save_dir_for_title(title_id, data_dir).join(format!("gba_{title_id:016X}.gba"))
}

pub fn default_save_path(title_id: u64, data_dir: &Path) -> PathBuf {
    save_dir_for_title(title_id, data_dir).join(format!("gba_{title_id:016X}.sav"))
}

fn rom_sha256_hex(rom: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(rom);
    h.update(GBA_RECOMP_ABI_VERSION.to_le_bytes());
    let digest = h.finalize();
    let mut s = String::with_capacity(digest.len() * 2);
    for b in digest {
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

/// Locates the bundled or locally-built `gba-recomp` (`recomp`) binary and optional `gamedb.sqlite`.
pub fn find_gbarecomp(data_dir: &Path) -> Result<GbaTools, String> {
    let exe_name = if cfg!(target_os = "windows") {
        "recomp.exe"
    } else {
        "recomp"
    };

    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(env_bin) = std::env::var("BLUEORB_GBARECOMP_BIN") {
        if !env_bin.trim().is_empty() {
            candidates.push(PathBuf::from(env_bin));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            // macOS .app/Contents/MacOS/../Resources/gbarecomp/recomp
            candidates.push(dir.join("../Resources/gbarecomp").join(exe_name));
            // Linux AppImage usr/bin/../share/gbarecomp/recomp
            candidates.push(dir.join("../share/gbarecomp").join(exe_name));
            candidates.push(dir.join("gbarecomp").join(exe_name));
            candidates.push(dir.join(exe_name));
        }
    }
    candidates.push(data_dir.join("tools/gbarecomp").join(exe_name));
    candidates.push(
        PathBuf::from("build/recomp_sdk/gba-recomp/target/release").join(exe_name),
    );
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(
            cwd.join("build/recomp_sdk/gba-recomp/target/release")
                .join(exe_name),
        );
    }

    for bin in candidates {
        if bin.is_file() {
            let gamedb = bin
                .parent()
                .map(|p| p.join("gamedb.sqlite"))
                .filter(|p| p.is_file())
                .or_else(|| {
                    let dev = PathBuf::from("build/recomp_sdk/gba-recomp/gamedb.sqlite");
                    dev.is_file().then_some(dev)
                });
            return Ok(GbaTools { bin, gamedb });
        }
    }

    Err(
        "GBA recompiler binary (gba-recomp) not found inside this BlueOrb bundle."
            .to_owned(),
    )
}

fn extract_zip_offline(zip_path: &Path, dest_dir: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        let out = hidden_command("powershell")
            .args([
                "-NoProfile",
                "-Command",
                &format!(
                    "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
                    zip_path.display().to_string().replace('\'', "''"),
                    dest_dir.display().to_string().replace('\'', "''"),
                ),
            ])
            .output()
            .map_err(|e| format!("Failed spawning PowerShell Expand-Archive: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "Failed extracting embedded gbarecomp zip: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        return Ok(());
    }
    #[cfg(not(windows))]
    {
        let out = hidden_command("unzip")
            .args(["-o", "-q"])
            .arg(zip_path)
            .arg("-d")
            .arg(dest_dir)
            .output()
            .map_err(|e| format!("Failed spawning unzip: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "Failed extracting embedded gbarecomp zip: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        Ok(())
    }
}

/// Ensures the bundled `gba-recomp` binary is ready to run (100% offline, zero downloads):
/// uses the app bundle copy (.app / .AppImage / portable zip) if present, or extracts the
/// embedded archive from single-file executables (`BlueOrb-Windows-x64.exe`).
fn ensure_gbarecomp(data_dir: &Path) -> Result<GbaTools, String> {
    let exe_name = if cfg!(target_os = "windows") { "recomp.exe" } else { "recomp" };

    // 1. Prefer direct bundle copy (.app / .AppImage / portable zip)
    if let Ok(cur_exe) = std::env::current_exe() {
        if let Some(dir) = cur_exe.parent() {
            for rel in ["../Resources/gbarecomp", "../share/gbarecomp", "gbarecomp"] {
                if dir.join(rel).join(exe_name).is_file() {
                    return find_gbarecomp(data_dir);
                }
            }
        }
    }

    // 2. Extract embedded archive from single-file exe (Windows standalone) offline
    if !EMBEDDED_GBARECOMP_ZIP.is_empty() {
        let tools_root = data_dir.join("tools");
        let final_dir = tools_root.join("gbarecomp");
        let stamp_file = final_dir.join(".pack.sha256");
        let wanted_stamp = {
            let mut h = Sha256::new();
            h.update(EMBEDDED_GBARECOMP_ZIP);
            let d = h.finalize();
            let mut s = String::with_capacity(d.len() * 2);
            for b in d {
                let _ = write!(&mut s, "{b:02x}");
            }
            s
        };
        let up_to_date = final_dir.join(exe_name).is_file()
            && fs::read_to_string(&stamp_file)
                .ok()
                .is_some_and(|s| s.trim() == wanted_stamp);
        if !up_to_date {
            fs::create_dir_all(&tools_root)
                .map_err(|e| format!("Failed creating tools dir {}: {e}", tools_root.display()))?;
            let zip_path = tools_root.join("_embedded_gbarecomp.zip");
            let unpack_dir = tools_root.join("_gbarecomp_unpack");
            let _ = fs::remove_file(&zip_path);
            let _ = fs::remove_dir_all(&unpack_dir);
            fs::write(&zip_path, EMBEDDED_GBARECOMP_ZIP)
                .map_err(|e| format!("Failed writing embedded gbarecomp zip: {e}"))?;
            fs::create_dir_all(&unpack_dir)
                .map_err(|e| format!("Failed creating unpack dir: {e}"))?;
            extract_zip_offline(&zip_path, &unpack_dir)?;
            let _ = fs::remove_file(&zip_path);
            let source_dir = if unpack_dir.join(exe_name).is_file() {
                unpack_dir.clone()
            } else if unpack_dir.join("gbarecomp").join(exe_name).is_file() {
                unpack_dir.join("gbarecomp")
            } else {
                let _ = fs::remove_dir_all(&unpack_dir);
                return Err(format!("Embedded gbarecomp archive did not contain {exe_name}"));
            };
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let bin = source_dir.join(exe_name);
                if let Ok(meta) = fs::metadata(&bin) {
                    let mut perms = meta.permissions();
                    perms.set_mode(0o755);
                    let _ = fs::set_permissions(&bin, perms);
                }
            }
            if final_dir.exists() {
                let _ = fs::remove_dir_all(&final_dir);
            }
            if fs::rename(&source_dir, &final_dir).is_err() {
                let _ = fs::create_dir_all(&final_dir);
                if let Ok(entries) = fs::read_dir(&source_dir) {
                    for entry in entries.flatten() {
                        let _ = fs::copy(entry.path(), final_dir.join(entry.file_name()));
                    }
                }
            }
            let _ = fs::remove_dir_all(&unpack_dir);
            let _ = fs::write(&stamp_file, &wanted_stamp);
        }
        return find_gbarecomp(data_dir);
    }

    find_gbarecomp(data_dir)
}

/// Ensures the user's `.gba` ROM is staged inside `user/gba_saves/<TID>/gba_<TID>.gba`
/// so `gba-recomp` automatically reads/writes its `.sav` file in BlueOrb's save folder
/// (and Pokémon Bank finds it at `gba_<TID>.sav`).
fn stage_rom_for_save_dir(title_id: u64, rom_path: &Path, data_dir: &Path) -> Result<PathBuf, String> {
    let save_dir = save_dir_for_title(title_id, data_dir);
    fs::create_dir_all(&save_dir)
        .map_err(|e| format!("Failed creating GBA save dir {}: {e}", save_dir.display()))?;
    let staged = staged_rom_path(title_id, data_dir);
    let src_canon = fs::canonicalize(rom_path).unwrap_or_else(|_| rom_path.to_path_buf());

    // Refresh symlink / copy if missing or pointing to a different ROM
    let needs_update = match fs::symlink_metadata(&staged) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                fs::read_link(&staged)
                    .ok()
                    .and_then(|t| fs::canonicalize(t).ok())
                    != Some(src_canon.clone())
            } else {
                // Regular file copy: compare size/mtime
                let src_len = fs::metadata(&src_canon).map(|m| m.len()).unwrap_or(0);
                meta.len() != src_len
            }
        }
        Err(_) => true,
    };

    if needs_update {
        let _ = fs::remove_file(&staged);
        #[cfg(unix)]
        {
            if std::os::unix::fs::symlink(&src_canon, &staged).is_err() {
                fs::copy(&src_canon, &staged)
                    .map_err(|e| format!("Failed staging GBA ROM: {e}"))?;
            }
        }
        #[cfg(not(unix))]
        {
            fs::copy(&src_canon, &staged)
                .map_err(|e| format!("Failed staging GBA ROM: {e}"))?;
        }
    }
    Ok(staged)
}

fn file_mtime_nanos(meta: &fs::Metadata) -> u128 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// Returns true if this GBA ROM has already been translated & cached for the current ABI.
pub fn is_compiled_at(title_id: u64, rom_path: &Path, base_dir: &Path) -> bool {
    use std::collections::HashMap;
    static CACHE: OnceLock<Mutex<HashMap<(u64, PathBuf, PathBuf), (u64, u128, u128, bool)>>> =
        OnceLock::new();

    let hash_path = recomp_dir(title_id, base_dir).join("recomp.sha256");
    let (Ok(hash_meta), Ok(rom_meta)) = (fs::metadata(&hash_path), fs::metadata(rom_path)) else {
        return false;
    };
    if !hash_meta.is_file() || !rom_meta.is_file() {
        return false;
    }

    let sig = (
        rom_meta.len(),
        file_mtime_nanos(&rom_meta),
        file_mtime_nanos(&hash_meta),
    );
    let key = (title_id, rom_path.to_path_buf(), base_dir.to_path_buf());
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock() {
        if let Some(&(len, rmt, hmt, ok)) = map.get(&key) {
            if (len, rmt, hmt) == sig {
                return ok;
            }
        }
    }

    let ok = (|| {
        let rom = fs::read(rom_path).ok()?;
        let stored = fs::read_to_string(&hash_path).ok()?;
        Some(stored.trim() == rom_sha256_hex(&rom))
    })()
    .unwrap_or(false);

    if let Ok(mut map) = cache.lock() {
        map.insert(key, (sig.0, sig.1, sig.2, ok));
    }
    ok
}

/// Spawns the Discord Rich Presence watcher for a running GBA process.
fn spawn_discord_watcher(child_pid: u32, title_id: u64) {
    let exe = std::env::var_os("APPIMAGE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok());
    if let Some(cur_exe) = exe {
        let _ = hidden_command(cur_exe)
            .args([
                "--gb-rpc",
                &child_pid.to_string(),
                &format!("{title_id:016X}"),
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

/// Launches an already-translated GBA game directly via `gba-recomp` (loads its cached native library).
pub fn launch_compiled(
    title_id: u64,
    game_name: &str,
    rom_path: &Path,
    data_dir: &Path,
) -> Result<(), String> {
    let tools = ensure_gbarecomp(data_dir)?;
    let staged_rom = stage_rom_for_save_dir(title_id, rom_path, data_dir)?;

    let bdr = crate::gb_recomp::border_path(title_id, data_dir);
    log::info!(
        "gba_recomp: launching '{}' ({title_id:016X}) bin={} rom={} custom_border={}",
        game_name,
        tools.bin.display(),
        staged_rom.display(),
        bdr.is_file()
    );
    let mut cmd = hidden_command(&tools.bin);
    cmd.arg("play").arg(&staged_rom);
    if let Some(ref db) = tools.gamedb {
        cmd.arg("--gamedb").arg(db);
    }
    if !game_name.is_empty() {
        cmd.env("BLUEORB_GAME_TITLE", game_name);
    }
    cmd.env("BLUEORB_TITLE_ID", format!("{title_id:016X}"));
    cmd.env("BLUEORB_BORDER_FILE", &bdr);
    cmd.env(
        "BLUEORB_BORDER_HAS_ONLINE",
        if crate::gb_recomp::community_border_url(title_id).is_some() { "1" } else { "0" },
    );
    let launcher_exe = std::env::var_os("APPIMAGE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok());
    if let Some(ref exe_path) = launcher_exe {
        cmd.env("BLUEORB_LAUNCHER_EXE", exe_path);
    }
    if let Ok(zig) = crate::gb_recomp::ensure_zig_binary(data_dir) {
        let zig_cache = data_dir.join("zig_cache");
        let _ = fs::create_dir_all(&zig_cache);
        cmd.env("BLUEORB_ZIG_BIN", &zig)
            .env("ZIG_GLOBAL_CACHE_DIR", &zig_cache)
            .env("ZIG_LOCAL_CACHE_DIR", &zig_cache);
    }
    if let Some(dir) = staged_rom.parent() {
        cmd.current_dir(dir);
    }
    // Redirect stdout/stderr to null / log file so recomp.exe never panics with
    // Windows broken-pipe (os error 232) after the BlueOrb launcher exits.
    cmd.stdin(Stdio::null()).stdout(Stdio::null());
    let log_path = save_dir_for_title(title_id, data_dir).join("recomp_play.log");
    if let Ok(log_file) = fs::File::create(&log_path) {
        cmd.stderr(Stdio::from(log_file));
    } else {
        cmd.stderr(Stdio::null());
    }
    let child = cmd
        .spawn()
        .map_err(|e| format!("Failed launching GBA recompiler ({}): {e}", tools.bin.display()))?;
    spawn_discord_watcher(child.id(), title_id);
    Ok(())
}

/// Runs first-time GBA AOT static recompilation in the background with live progress (`STATUS building <pct>`),
/// then transitions seamlessly into the live game window once `STATUS playing` is emitted.
pub fn start_background_recompile(
    title_id: u64,
    game_name: String,
    rom_path: PathBuf,
    recomp_base_dir: PathBuf,
    save_data_dir: PathBuf,
) {
    if let Ok(mut g) = job_lock().lock() {
        *g = Some(GbaBuildJob {
            title_id,
            game_name: game_name.clone(),
            started: Instant::now(),
            stage: GbaBuildStage::Preparing,
        });
    }

    std::thread::spawn(move || {
        let res = (|| -> Result<(), String> {
            let rom = fs::read(&rom_path).map_err(|e| format!("Failed reading GBA ROM: {e}"))?;
            if rom.len() < 0xC0 {
                return Err("Selected file is too small to be a valid GBA ROM.".to_owned());
            }
            let expected_hash = rom_sha256_hex(&rom);
            let out_dir = recomp_dir(title_id, &recomp_base_dir);
            let _ = fs::create_dir_all(&out_dir);
            let _ = fs::remove_file(out_dir.join("recomp.sha256"));

            let tools = ensure_gbarecomp(&save_data_dir)?;
            let staged_rom = stage_rom_for_save_dir(title_id, &rom_path, &save_data_dir)?;

            set_job_stage(GbaBuildStage::Compiling { pct: 5 });

            let mut cmd = hidden_command(&tools.bin);
            cmd.arg("play")
                .arg(&staged_rom)
                .arg("--status");
            if let Some(ref db) = tools.gamedb {
                cmd.arg("--gamedb").arg(db);
            }
            if !game_name.is_empty() {
                cmd.env("BLUEORB_GAME_TITLE", &game_name);
            }
            cmd.env("BLUEORB_TITLE_ID", format!("{title_id:016X}"));
            cmd.env("BLUEORB_BORDER_FILE", crate::gb_recomp::border_path(title_id, &save_data_dir));
            cmd.env(
                "BLUEORB_BORDER_HAS_ONLINE",
                if crate::gb_recomp::community_border_url(title_id).is_some() { "1" } else { "0" },
            );
            let launcher_exe = std::env::var_os("APPIMAGE")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .or_else(|| std::env::current_exe().ok());
            if let Some(ref exe_path) = launcher_exe {
                cmd.env("BLUEORB_LAUNCHER_EXE", exe_path);
            }
            if let Ok(zig) = crate::gb_recomp::ensure_zig_binary(&save_data_dir) {
                let zig_cache = save_data_dir.join("zig_cache");
                let _ = fs::create_dir_all(&zig_cache);
                cmd.env("BLUEORB_ZIG_BIN", &zig)
                    .env("ZIG_GLOBAL_CACHE_DIR", &zig_cache)
                    .env("ZIG_LOCAL_CACHE_DIR", &zig_cache);
            }
            if let Some(dir) = staged_rom.parent() {
                cmd.current_dir(dir);
            }
            // Use regular files (NOT pipes!) for stdout/stderr: pipes close when the
            // BlueOrb launcher exits after `STATUS playing`, causing recomp.exe's next
            // println!/eprintln! on Windows to panic with `os error 232` (broken pipe)
            // at the very first game screen!
            let status_log = out_dir.join("recomp_status.log");
            let err_log = out_dir.join("recomp_err.log");
            let stdout_file = fs::File::create(&status_log)
                .map_err(|e| format!("Failed creating {}: {e}", status_log.display()))?;
            let stderr_file = fs::File::create(&err_log)
                .map_err(|e| format!("Failed creating {}: {e}", err_log.display()))?;
            cmd.stdin(Stdio::null())
                .stdout(Stdio::from(stdout_file))
                .stderr(Stdio::from(stderr_file));

            let mut child = cmd
                .spawn()
                .map_err(|e| format!("Failed starting gba-recomp: {e}"))?;
            let child_pid = child.id();

            let mut started_playing = false;
            let mut last_pct = 5u8;
            loop {
                if let Ok(content) = fs::read_to_string(&status_log) {
                    for line in content.lines() {
                        let trimmed = line.trim();
                        if let Some(rest) = trimmed.strip_prefix("STATUS building ") {
                            if let Ok(pct) = rest.trim().trim_end_matches('%').parse::<u8>() {
                                let clamped = pct.min(99);
                                if clamped > last_pct {
                                    last_pct = clamped;
                                    set_job_stage(GbaBuildStage::Compiling { pct: clamped });
                                }
                            }
                        } else if trimmed == "STATUS playing"
                            || trimmed.starts_with("STATUS playing ")
                        {
                            started_playing = true;
                        }
                    }
                }
                if started_playing {
                    break;
                }
                match child.try_wait() {
                    Ok(Some(_)) => break,
                    Ok(None) => std::thread::sleep(std::time::Duration::from_millis(150)),
                    Err(_) => break,
                }
            }

            if started_playing {
                let _ = fs::write(out_dir.join("recomp.sha256"), &expected_hash);
                spawn_discord_watcher(child_pid, title_id);
                // Detach child cleanly; game window is now live and owns its file handles!
                std::mem::forget(child);
                Ok(())
            } else {
                let stderr = fs::read_to_string(&err_log).unwrap_or_default();
                let snippet: String = stderr.trim().chars().take(600).collect();
                if snippet.is_empty() {
                    Err("GBA recompiler exited before opening the game window.".to_owned())
                } else {
                    Err(format!("GBA recompiler failed: {snippet}"))
                }
            }
        })();

        match res {
            Ok(()) => {
                log::info!("[gba_recomp] successfully compiled and launched {game_name}");
                set_job_stage(GbaBuildStage::Done);
            }
            Err(err) => {
                log::error!("[gba_recomp] failed compiling {game_name}: {err}");
                set_job_stage(GbaBuildStage::Failed(err));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gba_title_ids_and_paths_are_valid() {
        assert!(is_gba_title(TITLE_GBA_RUBY));
        assert!(is_gba_title(TITLE_GBA_SAPPHIRE));
        assert!(is_gba_title(TITLE_GBA_FIRERED));
        assert!(is_gba_title(TITLE_GBA_LEAFGREEN));
        assert!(is_gba_title(TITLE_GBA_EMERALD));
        assert!(!is_gba_title(0xFFFF_0001_0000_0001));
        assert!(!is_gba_title(0x0004_0000_0011_C500));

        let base = PathBuf::from("/tmp/blueorb_gba_test");
        let sdir = save_dir_for_title(TITLE_GBA_EMERALD, &base);
        assert!(sdir.ends_with("user/gba_saves/FFFF000300000005"));
        let sav = default_save_path(TITLE_GBA_EMERALD, &base);
        assert!(sav.ends_with("user/gba_saves/FFFF000300000005/gba_FFFF000300000005.sav"));
    }
}
