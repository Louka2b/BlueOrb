//! BlueOrb GB/GBC Static Recompiler Integration — powered by `arcanite24/gb-recompiled` (MIT).
//!
//! Translates user-supplied legally dumped `.gb` / `.gbc` ROMs into native C projects
//! using `gbrecomp`, then compiles them directly with BlueOrb's portable Zig C/C++
//! toolchain (`zig cc` / `zig c++`) and bundled SDL2 into standalone native executables
//! with full SDL2 video, APU audio, GBC color, MBC1/3/5 + RTC, battery `.sav` persistence,
//! savestates, and controller support — with ZERO external tools required on Windows,
//! macOS, or Linux (no CMake, no Ninja, no Visual Studio, no Homebrew, no `libsdl2-dev`).
//!
//! Zero copyrighted ROM bytes are stored in the repository or binary.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use sha2::{Digest, Sha256};

/// GB/GBC recompilation ABI version. ONLY bump when `gbrecomp` or the GB/GBC runtime
/// (`platform_sdl.cpp`, flags, etc.) actually changes and requires recompiling existing GB/GBC games.
/// Never bump on launcher/UI/3DS-only updates.
pub const GB_RECOMP_ABI_VERSION: u32 = 26;

/// GitHub Release base URL for on-demand `gbrecomp` pack downloads (fallback if not bundled/embedded).
const GBRECOMP_RELEASE_BASE: &str =
    "https://github.com/Louka2b/BlueOrb/releases/latest/download";

/// Embedded `gbrecomp` + `runtime/` + `sdl2/` zip archive (populated in single-file builds like
/// `BlueOrb-Windows-x64.exe` so GB/GBC compilation works 100% offline with zero extra downloads).
const EMBEDDED_GBRECOMP_ZIP: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/embedded_gbrecomp.zip"));

/// Exact C runtime files from `arcanite24/gb-recompiled/runtime/CMakeLists.txt`.
const GBRT_C_SOURCES: &[&str] = &[
    "src/gbrt.c",
    "src/gbrt_data_mod.c",
    "src/gbrt_hash.c",
    "src/gbrt_host_configuration.c",
    "src/gbrt_port.c",
    "src/gbrt_presentation.c",
    "src/gbrt_semantic.c",
    "src/differential.c",
    "src/interpreter.c",
    "src/ppu.c",
    "src/sgb.c",
    "src/audio.c",
    "src/audio_stats.c",
];

/// Exact C++ runtime + Dear ImGui files from `arcanite24/gb-recompiled/runtime/CMakeLists.txt`.
const GBRT_CXX_SOURCES: &[&str] = &[
    "src/platform_sdl.cpp",
    "vendor/imgui/imgui.cpp",
    "vendor/imgui/imgui_draw.cpp",
    "vendor/imgui/imgui_tables.cpp",
    "vendor/imgui/imgui_widgets.cpp",
    "vendor/imgui/backends/imgui_impl_sdl2.cpp",
    "vendor/imgui/backends/imgui_impl_sdlrenderer2.cpp",
];

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub enum GbBuildStage {
    Downloading(String),
    Generating,
    Configuring,
    Compiling { done: usize, total: usize },
    Linking,
    Done(PathBuf),
    Failed(String),
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct GbBuildJob {
    pub title_id: u64,
    pub game_name: String,
    pub started: Instant,
    pub stage: GbBuildStage,
}

#[derive(Clone, Debug)]
pub struct GbTools {
    pub bin: PathBuf,
    pub runtime: PathBuf,
    pub sdl2: Option<PathBuf>,
}

static ACTIVE_GB_JOB: OnceLock<Mutex<Option<GbBuildJob>>> = OnceLock::new();

fn job_lock() -> &'static Mutex<Option<GbBuildJob>> {
    ACTIVE_GB_JOB.get_or_init(|| Mutex::new(None))
}

pub fn active_job() -> Option<GbBuildJob> {
    job_lock().lock().ok().and_then(|g| g.clone())
}

pub fn clear_job() {
    if let Ok(mut g) = job_lock().lock() {
        *g = None;
    }
}

fn set_job_stage(stage: GbBuildStage) {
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
    base_dir.join("gb_recomp").join(format!("{title_id:016X}"))
}

pub fn executable_path(title_id: u64, base_dir: &Path) -> PathBuf {
    let name = if cfg!(target_os = "windows") {
        format!("gb_{title_id:016X}.exe")
    } else {
        format!("gb_{title_id:016X}")
    };
    recomp_dir(title_id, base_dir).join("build").join(name)
}

pub fn save_dir_for_title(title_id: u64, data_dir: &Path) -> PathBuf {
    data_dir
        .join("user")
        .join("gb_saves")
        .join(format!("{title_id:016X}"))
}

fn rom_sha256_hex(rom: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(rom);
    h.update(GB_RECOMP_ABI_VERSION.to_le_bytes());
    let digest = h.finalize();
    let mut s = String::with_capacity(digest.len() * 2);
    for b in digest {
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

/// Returns the GitHub Release asset name for the current OS/arch `gbrecomp` pack.
pub fn gbrecomp_pack_name() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Some("BlueOrb-gbrecomp-windows-x64.zip"),
        ("macos", "aarch64") => Some("BlueOrb-gbrecomp-macos-arm64.zip"),
        ("linux", "x86_64") => Some("BlueOrb-gbrecomp-linux-x64.zip"),
        _ => None,
    }
}

fn has_sdl2_headers(prefix: &Path) -> bool {
    prefix.join("include/SDL2/SDL.h").is_file() || prefix.join("include/SDL.h").is_file()
}

fn find_system_sdl2() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        for p in ["/opt/homebrew/opt/sdl2", "/usr/local/opt/sdl2", "/opt/homebrew", "/usr/local"] {
            let path = PathBuf::from(p);
            if has_sdl2_headers(&path) && path.join("lib").is_dir() {
                return Some(path);
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        for p in ["/usr", "/usr/local"] {
            let path = PathBuf::from(p);
            if has_sdl2_headers(&path) {
                return Some(path);
            }
        }
    }
    None
}

/// Locates the bundled, downloaded, or local `gbrecomp` binary, its `runtime/` directory,
/// and its bundled (or system) `sdl2/` prefix.
pub fn find_gbrecomp(data_dir: &Path) -> Result<GbTools, String> {
    let exe_name = if cfg!(target_os = "windows") {
        "gbrecomp.exe"
    } else {
        "gbrecomp"
    };

    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(cur_exe) = std::env::current_exe() {
        if let Some(dir) = cur_exe.parent() {
            // macOS .app bundle: Contents/MacOS/BlueOrb -> Contents/Resources/gbrecomp/
            roots.push(dir.join("../Resources/gbrecomp"));
            // Linux AppImage: usr/bin/BlueOrb -> usr/share/gbrecomp/
            roots.push(dir.join("../share/gbrecomp"));
            // Portable Windows/Linux zip: gbrecomp/ next to BlueOrb[.exe]
            roots.push(dir.join("gbrecomp"));
            // Direct sibling
            roots.push(dir.to_path_buf());
        }
    }
    // Auto-downloaded pack in BlueOrb user data dir
    roots.push(data_dir.join("tools").join("gbrecomp"));

    for root in roots {
        let bin = root.join(exe_name);
        let runtime = root.join("runtime");
        if bin.is_file() && runtime.is_dir() {
            let bundled_sdl = root.join("sdl2");
            let sdl2 = if has_sdl2_headers(&bundled_sdl) {
                Some(bundled_sdl)
            } else {
                find_system_sdl2()
            };
            // On Windows, require bundled SDL2 headers/libs so an incomplete install triggers a clean download
            if cfg!(windows) && sdl2.is_none() {
                continue;
            }
            return Ok(GbTools { bin, runtime, sdl2 });
        }
    }

    // Local developer checkout fallback
    let dev_bin = PathBuf::from("build/recomp_sdk/gb-recompiled/build/bin").join(exe_name);
    let dev_rt = PathBuf::from("build/recomp_sdk/gb-recompiled/runtime");
    if dev_bin.is_file() && dev_rt.is_dir() {
        let dev_sdl = PathBuf::from("build/recomp_sdk/gb-recompiled/sdl2");
        let sdl2 = if has_sdl2_headers(&dev_sdl) {
            Some(dev_sdl)
        } else {
            find_system_sdl2()
        };
        return Ok(GbTools {
            bin: dev_bin,
            runtime: dev_rt,
            sdl2,
        });
    }

    Err("gbrecomp pack not found locally.".to_owned())
}

/// Ensures `gbrecomp` + `runtime/` + `sdl2/` are present.
/// Prefers bundled app resources (`Contents/Resources/gbrecomp`, `usr/share/gbrecomp`, `./gbrecomp`),
/// then extracts the embedded archive inside the executable (Windows single-file `.exe`),
/// and only falls back to GitHub Releases if neither is present.
fn ensure_gbrecomp(data_dir: &Path) -> Result<GbTools, String> {
    let exe_name = if cfg!(target_os = "windows") { "gbrecomp.exe" } else { "gbrecomp" };

    // 1. If a bundle ships directly beside/inside the app (.app / .AppImage / portable zip), use it immediately.
    if let Ok(cur_exe) = std::env::current_exe() {
        if let Some(dir) = cur_exe.parent() {
            for rel in ["../Resources/gbrecomp", "../share/gbrecomp", "gbrecomp"] {
                let root = dir.join(rel);
                if root.join(exe_name).is_file() && root.join("runtime").is_dir() {
                    return find_gbrecomp(data_dir);
                }
            }
        }
    }

    // 2. If the executable itself embeds `gbrecomp` + `runtime/` + `sdl2/`, extract it offline into
    // `data_dir/tools/gbrecomp` (and automatically refresh whenever BlueOrb is updated with a new pack).
    if !EMBEDDED_GBRECOMP_ZIP.is_empty() {
        let tools_root = data_dir.join("tools");
        let final_dir = tools_root.join("gbrecomp");
        let stamp_file = final_dir.join(".pack.sha256");
        let wanted_stamp = {
            let mut h = Sha256::new();
            h.update(EMBEDDED_GBRECOMP_ZIP);
            let d = h.finalize();
            let mut s = String::with_capacity(d.len() * 2);
            for b in d {
                let _ = write!(&mut s, "{b:02x}");
            }
            s
        };
        let up_to_date = final_dir.join(exe_name).is_file()
            && final_dir.join("runtime").is_dir()
            && fs::read_to_string(&stamp_file)
                .ok()
                .is_some_and(|s| s.trim() == wanted_stamp);
        if !up_to_date {
            set_job_stage(GbBuildStage::Downloading("Extracting bundled gbrecomp".to_owned()));
            fs::create_dir_all(&tools_root)
                .map_err(|e| format!("Failed creating tools directory {}: {e}", tools_root.display()))?;
            let zip_path = tools_root.join("_embedded_gbrecomp.zip");
            let unpack_dir = tools_root.join("_gbrecomp_unpack");
            let _ = fs::remove_file(&zip_path);
            let _ = fs::remove_dir_all(&unpack_dir);
            fs::write(&zip_path, EMBEDDED_GBRECOMP_ZIP)
                .map_err(|e| format!("Failed writing embedded gbrecomp archive: {e}"))?;
            fs::create_dir_all(&unpack_dir)
                .map_err(|e| format!("Failed creating unpack dir: {e}"))?;
            extract_zip(&zip_path, &unpack_dir)?;
            let _ = fs::remove_file(&zip_path);
            let source_dir = if unpack_dir.join(exe_name).is_file() {
                unpack_dir.clone()
            } else if unpack_dir.join("gbrecomp").join(exe_name).is_file() {
                unpack_dir.join("gbrecomp")
            } else {
                let _ = fs::remove_dir_all(&unpack_dir);
                return Err(format!("Embedded gbrecomp archive did not contain {exe_name}"));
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
                copy_dir_all(&source_dir, &final_dir)?;
            }
            let _ = fs::remove_dir_all(&unpack_dir);
            let _ = fs::write(&stamp_file, &wanted_stamp);
        }
        return find_gbrecomp(data_dir);
    }

    if let Ok(tools) = find_gbrecomp(data_dir) {
        return Ok(tools);
    }

    let pack_name = gbrecomp_pack_name().ok_or_else(|| {
        "Automatic GB/GBC toolchain download is not available for this platform.".to_owned()
    })?;

    set_job_stage(GbBuildStage::Downloading("gbrecomp & SDL2 pack".to_owned()));

    let tools_root = data_dir.join("tools");
    fs::create_dir_all(&tools_root)
        .map_err(|e| format!("Failed creating tools directory {}: {e}", tools_root.display()))?;

    let zip_path = tools_root.join(format!("{pack_name}.part"));
    let unpack_dir = tools_root.join("_gbrecomp_unpack");
    let final_dir = tools_root.join("gbrecomp");
    let _ = fs::remove_file(&zip_path);
    let _ = fs::remove_dir_all(&unpack_dir);

    let url = format!("{GBRECOMP_RELEASE_BASE}/{pack_name}");
    let curl_bin = if cfg!(windows) { "curl.exe" } else { "curl" };
    let dl = hidden_command(curl_bin)
        .args([
            "-fsSL",
            "--connect-timeout",
            "20",
            "--max-time",
            "180",
            "-o",
        ])
        .arg(&zip_path)
        .arg(&url)
        .output()
        .map_err(|e| format!("Failed running {curl_bin} to download {pack_name}: {e}"))?;

    if !dl.status.success() {
        let _ = fs::remove_file(&zip_path);
        let err = String::from_utf8_lossy(&dl.stderr);
        return Err(format!(
            "Failed downloading GB/GBC toolchain ({pack_name}): {}",
            err.trim()
        ));
    }

    fs::create_dir_all(&unpack_dir)
        .map_err(|e| format!("Failed creating unpack dir: {e}"))?;
    extract_zip(&zip_path, &unpack_dir)?;
    let _ = fs::remove_file(&zip_path);

    // Support both flat archive (gbrecomp[.exe] + runtime/ + sdl2/ at root)
    // and nested archive (gbrecomp/gbrecomp[.exe] + gbrecomp/runtime/ + gbrecomp/sdl2/)
    let exe_name = if cfg!(windows) { "gbrecomp.exe" } else { "gbrecomp" };
    let source_dir = if unpack_dir.join(exe_name).is_file() {
        unpack_dir.clone()
    } else if unpack_dir.join("gbrecomp").join(exe_name).is_file() {
        unpack_dir.join("gbrecomp")
    } else {
        let _ = fs::remove_dir_all(&unpack_dir);
        return Err(format!("Downloaded {pack_name} did not contain {exe_name}"));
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
        copy_dir_all(&source_dir, &final_dir)?;
    }
    let _ = fs::remove_dir_all(&unpack_dir);

    find_gbrecomp(data_dir)
}

fn extract_zip(zip_path: &Path, dest: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        // Windows 10/11 ships with bsdtar (`tar.exe`) which extracts .zip natively and fast
        let tar_ok = hidden_command("tar.exe")
            .arg("-xf")
            .arg(zip_path)
            .arg("-C")
            .arg(dest)
            .output()
            .is_ok_and(|o| o.status.success());
        if tar_ok {
            return Ok(());
        }
        let ps = hidden_command("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                &format!(
                    "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
                    zip_path.display().to_string().replace('\'', "''"),
                    dest.display().to_string().replace('\'', "''")
                ),
            ])
            .output()
            .map_err(|e| format!("Failed extracting zip with PowerShell: {e}"))?;
        if !ps.status.success() {
            return Err(format!(
                "Failed extracting zip: {}",
                String::from_utf8_lossy(&ps.stderr).trim()
            ));
        }
        return Ok(());
    }

    #[cfg(target_os = "macos")]
    {
        let out = hidden_command("ditto")
            .args(["-x", "-k"])
            .arg(zip_path)
            .arg(dest)
            .output()
            .map_err(|e| format!("Failed running ditto: {e}"))?;
        if out.status.success() {
            return Ok(());
        }
    }

    #[cfg(unix)]
    {
        let unzip_ok = hidden_command("unzip")
            .args(["-o", "-q"])
            .arg(zip_path)
            .arg("-d")
            .arg(dest)
            .output()
            .is_ok_and(|o| o.status.success());
        if unzip_ok {
            return Ok(());
        }
        let py = hidden_command("python3")
            .args(["-m", "zipfile", "-e"])
            .arg(zip_path)
            .arg(dest)
            .output()
            .map_err(|e| format!("Failed extracting zip (neither unzip nor python3 worked): {e}"))?;
        if !py.status.success() {
            return Err(format!(
                "Failed extracting zip: {}",
                String::from_utf8_lossy(&py.stderr).trim()
            ));
        }
        Ok(())
    }
}

fn copy_dir_all(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("Failed creating {}: {e}", dst.display()))?;
    for entry in fs::read_dir(src).map_err(|e| format!("Failed reading {}: {e}", src.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let sp = entry.path();
        let dp = dst.join(entry.file_name());
        if sp.is_dir() {
            copy_dir_all(&sp, &dp)?;
        } else {
            fs::copy(&sp, &dp).map_err(|e| format!("Failed copying {}: {e}", sp.display()))?;
            #[cfg(unix)]
            if let Ok(meta) = fs::metadata(&sp) {
                let _ = fs::set_permissions(&dp, meta.permissions());
            }
        }
    }
    Ok(())
}

/// Ensures BlueOrb's portable Zig compiler is installed (downloads it automatically if missing).
pub(crate) fn ensure_zig_binary(data_dir: &Path) -> Result<PathBuf, String> {
    let tools_dir = crate::zig::tools_dir(Some(data_dir))
        .ok_or_else(|| "Could not determine tools directory for portable Zig".to_owned())?;
    if let Some(compiler) = crate::zig::installed(&tools_dir) {
        return Ok(compiler.program);
    }
    set_job_stage(GbBuildStage::Downloading("Zig compiler (0%)".to_owned()));
    let cancel = AtomicBool::new(false);
    let compiler = crate::zig::download(
        &tools_dir,
        &|pct| {
            let p = (pct.clamp(0.0, 1.0) * 100.0).round() as u32;
            set_job_stage(GbBuildStage::Downloading(format!("Zig compiler ({p}%)")));
        },
        &cancel,
    )?;
    Ok(compiler.program)
}

fn zig_command(zig_bin: &Path, subcmd: &str, data_dir: &Path) -> Command {
    let mut cmd = hidden_command(zig_bin);
    cmd.arg(subcmd);
    // Explicitly target MinGW on Windows so portable Zig never depends on a local Visual Studio SDK
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    cmd.args(["-target", "x86_64-windows-gnu"]);
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    cmd.args(["-target", "aarch64-windows-gnu"]);
    let zig_cache = data_dir.join("cache").join("zig");
    let _ = fs::create_dir_all(&zig_cache);
    cmd.env("ZIG_GLOBAL_CACHE_DIR", &zig_cache)
        .env("ZIG_LOCAL_CACHE_DIR", &zig_cache);
    cmd
}

fn platform_define() -> &'static str {
    if cfg!(target_os = "macos") {
        "-DGB_PLATFORM_MACOS"
    } else if cfg!(target_os = "windows") {
        "-DGB_PLATFORM_WINDOWS"
    } else {
        "-DGB_PLATFORM_LINUX"
    }
}

fn common_compile_flags(runtime_dir: &Path, sdl2_dir: &Path, out_dir: &Path) -> Vec<String> {
    let mut flags = vec![
        "-DGB_HAS_SDL2".to_owned(),
        "-DSDL_MAIN_HANDLED".to_owned(),
        platform_define().to_owned(),
        "-w".to_owned(),
        format!("-I{}", runtime_dir.join("include").display()),
        format!("-I{}", runtime_dir.join("vendor").join("imgui").display()),
        format!(
            "-I{}",
            runtime_dir.join("vendor").join("imgui").join("backends").display()
        ),
        format!("-I{}", sdl2_dir.join("include").display()),
        format!("-I{}", sdl2_dir.join("include").join("SDL2").display()),
        format!("-I{}", out_dir.display()),
    ];
    #[cfg(not(windows))]
    {
        flags.push("-fPIC".to_owned());
    }
    #[cfg(target_os = "linux")]
    {
        // Expose POSIX functions like fileno(), fsync(), and strdup() on Linux glibc/musl
        // (fixes Bazzite/SteamOS build failure in gbrt_host_configuration.c:214).
        flags.push("-D_POSIX_C_SOURCE=200809L".to_owned());
        flags.push("-D_DEFAULT_SOURCE".to_owned());
    }
    flags
}

struct CompileTask {
    src: PathBuf,
    obj: PathBuf,
    is_cxx: bool,
    opt_flag: &'static str,
}

fn compile_units_parallel(
    zig_bin: &Path,
    data_dir: &Path,
    common_flags: &[String],
    tasks: Vec<CompileTask>,
) -> Result<Vec<PathBuf>, String> {
    let total = tasks.len();
    let mut objs = Vec::with_capacity(total);
    let mut pending = Vec::new();
    let mut already_done = 0usize;

    for task in tasks {
        objs.push(task.obj.clone());
        if task.obj.is_file() {
            already_done += 1;
        } else {
            pending.push(task);
        }
    }

    set_job_stage(GbBuildStage::Compiling {
        done: already_done,
        total,
    });

    if pending.is_empty() {
        return Ok(objs);
    }

    let num_workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .min(pending.len())
        .max(1);

    let queue = Arc::new(Mutex::new(pending.into_iter()));
    let done_count = Arc::new(AtomicUsize::new(already_done));
    let failed = Arc::new(AtomicBool::new(false));
    let first_err: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let flags_arc = Arc::new(common_flags.to_vec());

    let mut handles = Vec::with_capacity(num_workers);
    for _ in 0..num_workers {
        let queue = Arc::clone(&queue);
        let done_count = Arc::clone(&done_count);
        let failed = Arc::clone(&failed);
        let first_err = Arc::clone(&first_err);
        let flags_arc = Arc::clone(&flags_arc);
        let zig_bin = zig_bin.to_path_buf();
        let data_dir = data_dir.to_path_buf();

        handles.push(std::thread::spawn(move || loop {
            if failed.load(Ordering::Relaxed) {
                break;
            }
            let next_task = {
                let mut q = match queue.lock() {
                    Ok(g) => g,
                    Err(_) => break,
                };
                q.next()
            };
            let Some(task) = next_task else {
                break;
            };

            if let Some(parent) = task.obj.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let tmp_obj = task.obj.with_extension("o.tmp");
            let subcmd = if task.is_cxx { "c++" } else { "cc" };
            let std_flag = if task.is_cxx { "-std=c++17" } else { "-std=gnu11" };

            let mut cmd = zig_command(&zig_bin, subcmd, &data_dir);
            cmd.arg("-c")
                .arg(task.opt_flag)
                .arg(std_flag)
                .args(flags_arc.as_slice())
                .arg(&task.src)
                .arg("-o")
                .arg(&tmp_obj);

            match cmd.output() {
                Ok(out) if out.status.success() => {
                    if let Err(e) = fs::rename(&tmp_obj, &task.obj) {
                        let _ = fs::remove_file(&tmp_obj);
                        failed.store(true, Ordering::Relaxed);
                        if let Ok(mut err) = first_err.lock() {
                            if err.is_none() {
                                *err = Some(format!(
                                    "Failed finalizing {}: {e}",
                                    task.obj.display()
                                ));
                            }
                        }
                        break;
                    }
                    let d = done_count.fetch_add(1, Ordering::Relaxed) + 1;
                    set_job_stage(GbBuildStage::Compiling { done: d, total });
                }
                Ok(out) => {
                    let _ = fs::remove_file(&tmp_obj);
                    failed.store(true, Ordering::Relaxed);
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    let snippet: String = stderr.trim().chars().take(600).collect();
                    if let Ok(mut err) = first_err.lock() {
                        if err.is_none() {
                            *err = Some(format!(
                                "Failed compiling {}: {}",
                                task.src.file_name().unwrap_or_default().to_string_lossy(),
                                snippet
                            ));
                        }
                    }
                    break;
                }
                Err(e) => {
                    let _ = fs::remove_file(&tmp_obj);
                    failed.store(true, Ordering::Relaxed);
                    if let Ok(mut err) = first_err.lock() {
                        if err.is_none() {
                            *err = Some(format!("Failed spawning zig {subcmd}: {e}"));
                        }
                    }
                    break;
                }
            }
        }));
    }

    for h in handles {
        let _ = h.join();
    }

    if let Ok(err) = first_err.lock() {
        if let Some(ref msg) = *err {
            return Err(msg.clone());
        }
    }
    Ok(objs)
}

#[cfg(target_os = "linux")]
fn host_has_native_sdl2() -> bool {
    [
        "/usr/lib64/libSDL2-2.0.so.0",
        "/usr/lib/libSDL2-2.0.so.0",
        "/usr/lib/x86_64-linux-gnu/libSDL2-2.0.so.0",
        "/usr/lib/aarch64-linux-gnu/libSDL2-2.0.so.0",
    ]
    .iter()
    .any(|p| Path::new(p).is_file())
}

/// Copies bundled runtime SDL2 shared library next to the compiled executable so it launches
/// cleanly even if BlueOrb is moved or run from an AppImage / portable folder.
fn stage_sdl2_runtime_lib(sdl2_dir: &Path, build_dir: &Path) {
    #[cfg(windows)]
    {
        for candidate in [
            sdl2_dir.join("bin").join("SDL2.dll"),
            sdl2_dir.join("lib").join("SDL2.dll"),
        ] {
            if candidate.is_file() {
                let _ = fs::copy(&candidate, build_dir.join("SDL2.dll"));
                break;
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        for name in [
            "libSDL2-2.0.0.dylib",
            "libSDL2.dylib",
            "libSDL3.0.dylib",
            "libSDL3.dylib",
        ] {
            let src = sdl2_dir.join("lib").join(name);
            if src.is_file() {
                let _ = fs::copy(&src, build_dir.join(name));
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        // On Bazzite/Fedora/SteamOS/Arch, prefer the distro's native libSDL2-2.0.so.0 (PipeWire,
        // Wayland, GameScope, ROG Ally support) instead of Ubuntu's bundled .so which may expect
        // Ubuntu-only transitive libraries like libsndio.so.7.
        if host_has_native_sdl2() {
            let _ = fs::remove_file(build_dir.join("libSDL2-2.0.so.0"));
            let _ = fs::remove_file(build_dir.join("libSDL2.so"));
            return;
        }
        for name in ["libSDL2-2.0.so.0", "libSDL2.so"] {
            let src = sdl2_dir.join("lib").join(name);
            if src.is_file() {
                let _ = fs::copy(&src, build_dir.join(name));
            }
        }
    }
}

/// Direct zero-CMake compilation using portable Zig (`zig cc` / `zig c++`) + bundled SDL2.
fn compile_with_zig(
    zig_bin: &Path,
    tools: &GbTools,
    sdl2_dir: &Path,
    out_dir: &Path,
    build_dir: &Path,
    exe_out: &Path,
    recomp_base_dir: &Path,
    data_dir: &Path,
) -> Result<(), String> {
    fs::create_dir_all(build_dir)
        .map_err(|e| format!("Failed creating build dir {}: {e}", build_dir.display()))?;

    let rt_obj_dir = recomp_base_dir
        .join("gb_recomp")
        .join(format!("_runtime_objs_v{GB_RECOMP_ABI_VERSION}"));
    let game_obj_dir = build_dir.join("objs");
    fs::create_dir_all(&rt_obj_dir).map_err(|e| format!("Failed creating runtime obj dir: {e}"))?;
    fs::create_dir_all(&game_obj_dir).map_err(|e| format!("Failed creating game obj dir: {e}"))?;

    let mut tasks = Vec::new();

    // 1. Runtime C sources (cached once across all GB/GBC games!)
    for rel in GBRT_C_SOURCES {
        let src = tools.runtime.join(rel);
        if src.is_file() {
            let stem = rel.replace('/', "_").replace(".c", "");
            tasks.push(CompileTask {
                src,
                obj: rt_obj_dir.join(format!("{stem}.o")),
                is_cxx: false,
                opt_flag: "-O2",
            });
        }
    }

    // 2. Runtime C++ + Dear ImGui sources (cached once across all GB/GBC games!)
    for rel in GBRT_CXX_SOURCES {
        let src = tools.runtime.join(rel);
        if src.is_file() {
            let stem = rel.replace('/', "_").replace(".cpp", "");
            tasks.push(CompileTask {
                src,
                obj: rt_obj_dir.join(format!("{stem}.o")),
                is_cxx: true,
                opt_flag: "-O2",
            });
        }
    }

    // 3. Generated game C files in out_dir
    let mut gen_c_files: Vec<PathBuf> = fs::read_dir(out_dir)
        .map_err(|e| format!("Failed reading generated C dir {}: {e}", out_dir.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("c"))
        })
        .collect();
    gen_c_files.sort();

    if gen_c_files.is_empty() {
        return Err(format!(
            "gbrecomp did not generate any .c files in {}",
            out_dir.display()
        ));
    }

    for src in gen_c_files {
        let stem = src
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        tasks.push(CompileTask {
            src,
            obj: game_obj_dir.join(format!("{stem}.o")),
            is_cxx: false,
            opt_flag: "-O1",
        });
    }

    let common_flags = common_compile_flags(&tools.runtime, sdl2_dir, out_dir);
    let objs = compile_units_parallel(zig_bin, data_dir, &common_flags, tasks)?;

    // 4. Link all object files + SDL2 into final native executable
    // Use a response file (@link_objs.rsp) to avoid Windows' 32,767-char CreateProcessW limit!
    set_job_stage(GbBuildStage::Linking);
    let rsp_path = build_dir.join("link_objs.rsp");
    let mut rsp_body = String::with_capacity(objs.len() * 96);
    for obj in &objs {
        let p = obj.to_string_lossy().replace('\\', "/");
        rsp_body.push('"');
        rsp_body.push_str(&p);
        rsp_body.push_str("\"\n");
    }
    fs::write(&rsp_path, &rsp_body)
        .map_err(|e| format!("Failed writing linker response file: {e}"))?;

    let tmp_exe = exe_out.with_extension(if cfg!(windows) { "exe.tmp" } else { "tmp" });
    let mut link = zig_command(zig_bin, "c++", data_dir);
    link.arg(format!("@{}", rsp_path.display()));
    link.arg("-o").arg(&tmp_exe);

    let sdl_lib_dir = sdl2_dir.join("lib");
    #[cfg(windows)]
    {
        // Zig's `-lSDL2` search on Windows only checks `SDL2.dll`, `SDL2.lib`, and `libSDL2.a`,
        // missing MinGW's `libSDL2.dll.a` import library. Pass the import library explicitly when present.
        let sdl_bin_dir = sdl2_dir.join("bin");
        let explicit_lib = [
            sdl_lib_dir.join("libSDL2.dll.a"),
            sdl_lib_dir.join("SDL2.lib"),
            sdl_lib_dir.join("libSDL2.a"),
            sdl_bin_dir.join("SDL2.dll"),
        ]
        .into_iter()
        .find(|p| p.is_file());
        if let Some(lib_path) = explicit_lib {
            link.arg(&lib_path);
        } else {
            if sdl_lib_dir.is_dir() {
                link.arg(format!("-L{}", sdl_lib_dir.display()));
            }
            if sdl_bin_dir.is_dir() {
                link.arg(format!("-L{}", sdl_bin_dir.display()));
            }
            link.arg("-lSDL2");
        }
    }
    #[cfg(not(windows))]
    {
        if sdl_lib_dir.is_dir() {
            link.arg(format!("-L{}", sdl_lib_dir.display()));
        }
        link.arg("-lSDL2");
    }

    // Note: do NOT pass `-mwindows` on Windows! Generated main.c defines `main()` (with
    // `-DSDL_MAIN_HANDLED`), whereas `-mwindows` requires `WinMain` and fails to link.
    // Console window suppression on Windows is handled via CREATE_NO_WINDOW at spawn time.
    #[cfg(target_os = "macos")]
    {
        link.args(["-lm", "-lpthread"]);
        link.arg("-Wl,-rpath,@executable_path");
        if sdl_lib_dir.is_dir() {
            link.arg(format!("-Wl,-rpath,{}", sdl_lib_dir.display()));
        }
    }
    #[cfg(target_os = "linux")]
    {
        link.args(["-lm", "-lpthread", "-ldl", "-Wl,--allow-shlib-undefined"]);
        link.arg("-Wl,-rpath,$ORIGIN");
        if !host_has_native_sdl2() && sdl_lib_dir.is_dir() {
            link.arg(format!("-Wl,-rpath,{}", sdl_lib_dir.display()));
        }
    }

    let link_out = link
        .output()
        .map_err(|e| format!("Failed spawning zig c++ linker: {e}"))?;
    if !link_out.status.success() {
        let _ = fs::remove_file(&tmp_exe);
        let stderr = String::from_utf8_lossy(&link_out.stderr);
        let snippet: String = stderr.trim().chars().take(800).collect();
        return Err(format!("Linking GB/GBC executable failed: {snippet}"));
    }

    let _ = fs::remove_file(exe_out);
    fs::rename(&tmp_exe, exe_out)
        .map_err(|e| format!("Failed finalizing {}: {e}", exe_out.display()))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(exe_out) {
            let mut perms = meta.permissions();
            perms.set_mode(0o755);
            let _ = fs::set_permissions(exe_out, perms);
        }
    }

    stage_sdl2_runtime_lib(sdl2_dir, build_dir);
    Ok(())
}

fn find_tool(names: &[&str]) -> Option<PathBuf> {
    let extra_dirs = ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"];
    for name in names {
        if hidden_command(name)
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
        {
            return Some(PathBuf::from(name));
        }
        for dir in extra_dirs {
            let p = Path::new(dir).join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Optional fallback if a local dev machine has CMake + system SDL2 without bundled SDL2.
fn compile_with_cmake_fallback(out_dir: &Path, build_dir: &Path) -> Result<(), String> {
    let cmake_bin = find_tool(&["cmake"]).ok_or_else(|| {
        "Bundled SDL2 not found and CMake is not installed.".to_owned()
    })?;
    let ninja_bin = find_tool(&["ninja"]);

    set_job_stage(GbBuildStage::Configuring);
    let mut cfg_cmd = hidden_command(&cmake_bin);
    if let Some(ref ninja) = ninja_bin {
        cfg_cmd
            .arg("-G")
            .arg("Ninja")
            .arg(format!("-DCMAKE_MAKE_PROGRAM={}", ninja.display()));
    }
    cfg_cmd
        .arg("-S")
        .arg(out_dir)
        .arg("-B")
        .arg(build_dir)
        .arg("-DCMAKE_BUILD_TYPE=Release");
    #[cfg(unix)]
    {
        let cur_path = std::env::var("PATH").unwrap_or_default();
        cfg_cmd.env(
            "PATH",
            format!("/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:{cur_path}"),
        );
    }
    let cfg_out = cfg_cmd
        .output()
        .map_err(|e| format!("Failed running cmake configure: {e}"))?;
    if !cfg_out.status.success() {
        let err = String::from_utf8_lossy(&cfg_out.stderr);
        return Err(format!("CMake configure failed: {}", err.trim()));
    }

    set_job_stage(GbBuildStage::Compiling { done: 0, total: 1 });
    let mut bld_cmd = hidden_command(&cmake_bin);
    bld_cmd.arg("--build").arg(build_dir).arg("--parallel");
    #[cfg(unix)]
    {
        let cur_path = std::env::var("PATH").unwrap_or_default();
        bld_cmd.env(
            "PATH",
            format!("/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:{cur_path}"),
        );
    }
    let bld_out = bld_cmd
        .output()
        .map_err(|e| format!("Failed running cmake build: {e}"))?;
    if !bld_out.status.success() {
        let err = String::from_utf8_lossy(&bld_out.stderr);
        return Err(format!("C build failed: {}", err.trim()));
    }
    Ok(())
}

fn file_mtime_nanos(meta: &fs::Metadata) -> u128 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

pub fn is_compiled_at(title_id: u64, rom_path: &Path, base_dir: &Path) -> bool {
    use std::collections::HashMap;
    static CACHE: OnceLock<Mutex<HashMap<(u64, PathBuf, PathBuf), (u64, u128, u128, bool)>>> =
        OnceLock::new();

    let exe = executable_path(title_id, base_dir);
    let hash_path = recomp_dir(title_id, base_dir).join("recomp.sha256");
    let (Ok(exe_meta), Ok(hash_meta), Ok(rom_meta)) = (
        fs::metadata(&exe),
        fs::metadata(&hash_path),
        fs::metadata(rom_path),
    ) else {
        return false;
    };
    if !exe_meta.is_file() || !hash_meta.is_file() || !rom_meta.is_file() {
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
        // Matches ROM bytes + GB_RECOMP_ABI_VERSION: stays cached across unrelated BlueOrb updates,
        // and automatically recompiles when GB_RECOMP_ABI_VERSION is bumped for GB/GBC runtime changes.
        Some(stored.trim() == rom_sha256_hex(&rom))
    })()
    .unwrap_or(false);

    if let Ok(mut map) = cache.lock() {
        map.insert(key, (sig.0, sig.1, sig.2, ok));
    }
    ok
}

/// Launches an already-compiled `gb-recompiled` native executable in its own SDL2 window.
pub fn launch_compiled(
    title_id: u64,
    game_name: &str,
    base_dir: &Path,
    save_data_dir: &Path,
) -> Result<(), String> {
    let exe = executable_path(title_id, base_dir);
    if !exe.is_file() {
        return Err(format!("Compiled GB executable not found at {}", exe.display()));
    }
    let save_dir = save_dir_for_title(title_id, save_data_dir);
    fs::create_dir_all(&save_dir).map_err(|e| format!("Failed creating GB save dir: {e}"))?;

    // Migrate any legacy `<TITLE_ID>.sav` into the game's dedicated save folder if none exists yet
    let has_sav = fs::read_dir(&save_dir).ok().is_some_and(|rd| {
        rd.flatten().any(|e| {
            e.path()
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("sav"))
        })
    });
    if !has_sav {
        let legacy = save_data_dir
            .join("user")
            .join("gb_saves")
            .join(format!("{title_id:016X}.sav"));
        if legacy.is_file() {
            let _ = fs::copy(&legacy, save_dir.join(format!("gb_{title_id:016X}.sav")));
        }
    }

    // On Windows, hide the console window cleanly with CREATE_NO_WINDOW (without needing -mwindows/WinMain)
    let bdr = border_path(title_id, save_data_dir);
    log::info!(
        "gb_recomp: launching '{}' ({title_id:016X}) exe={} save_dir={} custom_border={}",
        game_name,
        exe.display(),
        save_dir.display(),
        bdr.is_file()
    );
    let mut cmd = hidden_command(&exe);
    cmd.arg("--save-dir").arg(&save_dir);
    if !game_name.is_empty() {
        cmd.env("BLUEORB_GAME_TITLE", game_name);
    }
    cmd.env("BLUEORB_TITLE_ID", format!("{title_id:016X}"));
    cmd.env("BLUEORB_BORDER_FILE", &bdr);
    cmd.env(
        "BLUEORB_BORDER_HAS_ONLINE",
        if community_border_url(title_id).is_some() { "1" } else { "0" },
    );
    let launcher_exe = std::env::var_os("APPIMAGE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok());
    if let Some(ref exe_path) = launcher_exe {
        cmd.env("BLUEORB_LAUNCHER_EXE", exe_path);
    }
    if let Ok(tools) = find_gbrecomp(save_data_dir) {
        let ctrl_src = tools.runtime.join("controllers");
        if ctrl_src.is_dir() {
            // Stage controller blueprints into persistent data_dir so they remain accessible
            // after a Linux AppImage launcher exits and unmounts /tmp/.mount_*!
            let ctrl_dst = save_data_dir.join("cache").join("controllers");
            let mut staged = false;
            if fs::create_dir_all(&ctrl_dst).is_ok() {
                if let Ok(rd) = fs::read_dir(&ctrl_src) {
                    for entry in rd.flatten() {
                        let p = entry.path();
                        if p.is_file() {
                            if let Some(name) = p.file_name() {
                                let target = ctrl_dst.join(name);
                                if !target.is_file() {
                                    let _ = fs::copy(&p, &target);
                                }
                                staged = true;
                            }
                        }
                    }
                }
            }
            cmd.env(
                "BLUEORB_CONTROLLERS_DIR",
                if staged { ctrl_dst } else { ctrl_src },
            );
        }
        if let Some(ref sdl2) = tools.sdl2 {
            if let Some(dir) = exe.parent() {
                stage_sdl2_runtime_lib(sdl2, dir);
            }
            let sdl_lib = sdl2.join("lib");
            if sdl_lib.is_dir() {
                #[cfg(target_os = "linux")]
                {
                    if !host_has_native_sdl2() {
                        let cur = std::env::var("LD_LIBRARY_PATH").unwrap_or_default();
                        let val = if cur.is_empty() {
                            sdl_lib.display().to_string()
                        } else {
                            format!("{}:{cur}", sdl_lib.display())
                        };
                        cmd.env("LD_LIBRARY_PATH", val);
                    }
                }
                #[cfg(target_os = "macos")]
                {
                    let cur = std::env::var("DYLD_LIBRARY_PATH").unwrap_or_default();
                    let val = if cur.is_empty() {
                        sdl_lib.display().to_string()
                    } else {
                        format!("{}:{cur}", sdl_lib.display())
                    };
                    cmd.env("DYLD_LIBRARY_PATH", val);
                    let sdl3 = sdl_lib.join("libSDL3.0.dylib");
                    if sdl3.is_file() {
                        cmd.env("SDL3_DYNAMIC_API", &sdl3);
                    }
                }
            }
        }
    }
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
    }
    let child = cmd
        .spawn()
        .map_err(|e| format!("Failed to launch {}: {e}", exe.display()))?;
    // Keep Discord Rich Presence active while the standalone GB/GBC executable runs
    // (the launcher exits right after launching the game). Prefer APPIMAGE on Linux
    // so the helper does not run from a dying FUSE mount.
    if let Some(ref cur_exe) = launcher_exe {
        let _ = hidden_command(cur_exe)
            .args([
                "--gb-rpc",
                &child.id().to_string(),
                &format!("{title_id:016X}"),
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
    Ok(())
}

/// Starts a background `arcanite24/gb-recompiled` build (auto-downloads `gbrecomp` pack &
/// portable Zig if needed, translates SM83 -> C, compiles directly with `zig cc` / `zig c++`,
/// and launches the resulting native executable when done).
pub fn start_background_recompile(
    title_id: u64,
    game_name: String,
    rom_path: PathBuf,
    recomp_base_dir: PathBuf,
    save_data_dir: PathBuf,
) {
    if let Ok(mut g) = job_lock().lock() {
        *g = Some(GbBuildJob {
            title_id,
            game_name: game_name.clone(),
            started: Instant::now(),
            stage: GbBuildStage::Generating,
        });
    }

    std::thread::spawn(move || {
        let res = (|| -> Result<PathBuf, String> {
            let rom = fs::read(&rom_path).map_err(|e| format!("Failed reading ROM: {e}"))?;
            let expected_hash = rom_sha256_hex(&rom);
            let out_dir = recomp_dir(title_id, &recomp_base_dir);
            let _ = fs::create_dir_all(&out_dir);
            // Clean stale generated C/header files and object files from any previous ROM
            // or failed build (saves live separately in `user/gb_saves/` and are never touched).
            let _ = fs::remove_file(out_dir.join("recomp.sha256"));
            let _ = fs::remove_dir_all(out_dir.join("build").join("objs"));
            if let Ok(entries) = fs::read_dir(&out_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_file()
                        && p.extension().is_some_and(|e| {
                            e.eq_ignore_ascii_case("c") || e.eq_ignore_ascii_case("h")
                        })
                    {
                        let _ = fs::remove_file(&p);
                    }
                }
            }

            // Stage 0: Ensure gbrecomp + runtime + SDL2 pack is present (bundled or auto-downloaded)
            let tools = ensure_gbrecomp(&save_data_dir)?;

            // Stage 1: Static analysis & C code generation via gbrecomp
            set_job_stage(GbBuildStage::Generating);
            let prefix = format!("gb_{title_id:016X}");
            let mut gen_cmd = hidden_command(&tools.bin);
            gen_cmd
                .arg(&rom_path)
                .arg("-o")
                .arg(&out_dir)
                .arg("--output-prefix")
                .arg(&prefix)
                .arg("-j")
                .arg("0")
                .arg("--runtime-dir")
                .arg(&tools.runtime);
            let gen_out = gen_cmd
                .output()
                .map_err(|e| format!("Failed running gbrecomp: {e}"))?;
            if !gen_out.status.success() {
                let err = String::from_utf8_lossy(&gen_out.stderr);
                return Err(format!("gbrecomp failed: {}", err.trim()));
            }

            // Stage 2 & 3: Direct zero-CMake compilation with portable Zig + bundled SDL2
            let build_dir = out_dir.join("build");
            let exe = executable_path(title_id, &recomp_base_dir);

            if let Some(ref sdl2_dir) = tools.sdl2 {
                let zig_bin = ensure_zig_binary(&save_data_dir)?;
                compile_with_zig(
                    &zig_bin,
                    &tools,
                    sdl2_dir,
                    &out_dir,
                    &build_dir,
                    &exe,
                    &recomp_base_dir,
                    &save_data_dir,
                )?;
            } else {
                compile_with_cmake_fallback(&out_dir, &build_dir)?;
            }

            if !exe.is_file() {
                return Err(format!(
                    "Expected compiled binary not found: {}",
                    exe.display()
                ));
            }
            let _ = fs::write(out_dir.join("recomp.sha256"), &expected_hash);
            launch_compiled(title_id, &game_name, &recomp_base_dir, &save_data_dir)?;
            Ok(exe)
        })();

        match res {
            Ok(exe) => {
                log::info!("[gb_recomp] successfully built and launched {}", exe.display());
                set_job_stage(GbBuildStage::Done(exe));
            }
            Err(err) => {
                log::error!("[gb_recomp] failed compiling {game_name}: {err}");
                set_job_stage(GbBuildStage::Failed(err));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn executable_and_save_paths_are_stable() {
        let base = PathBuf::from("/tmp/blueorb_test");
        let exe = executable_path(0xFFFF_0001_0000_0004, &base);
        let exe_s = exe.to_string_lossy().replace('\\', "/");
        assert!(exe_s.contains("gb_recomp/FFFF000100000004/build/gb_FFFF000100000004"));
        let sdir = save_dir_for_title(0xFFFF_0001_0000_0004, &base);
        assert!(sdir.ends_with("user/gb_saves/FFFF000100000004"));
    }

    #[test]
    fn platform_pack_and_runtime_sources_are_valid() {
        assert_eq!(GBRT_C_SOURCES.len(), 13);
        assert_eq!(GBRT_CXX_SOURCES.len(), 7);
        assert!(GBRT_CXX_SOURCES.contains(&"src/platform_sdl.cpp"));
        if matches!(
            (std::env::consts::OS, std::env::consts::ARCH),
            ("windows", "x86_64") | ("macos", "aarch64") | ("linux", "x86_64")
        ) {
            assert!(gbrecomp_pack_name().is_some());
        }
    }

    #[test]
    fn common_compile_flags_include_sdl2_and_platform_define() {
        let flags = common_compile_flags(
            Path::new("/rt"),
            Path::new("/sdl2"),
            Path::new("/out"),
        );
        assert!(flags.iter().any(|f| f == "-DGB_HAS_SDL2"));
        assert!(flags.iter().any(|f| f == "-DSDL_MAIN_HANDLED"));
        assert!(flags.iter().any(|f| f == platform_define()));
        assert!(flags.iter().any(|f| f.contains("vendor") && f.contains("imgui")));
    }

    #[test]
    fn custom_border_cutout_and_bob1_roundtrip() {
        // 256x224 image with transparent 160x144 center at (48, 40)
        let mut img = image::RgbaImage::from_pixel(256, 224, image::Rgba([40, 80, 160, 255]));
        for y in 40..(40 + 144) {
            for x in 48..(48 + 160) {
                img.put_pixel(x, y, image::Rgba([0, 0, 0, 0]));
            }
        }
        let (ix, iy, iw, ih) = detect_border_cutout(&img, false);
        assert!((ix - 48.0 / 256.0).abs() < 1e-4);
        assert!((iy - 40.0 / 224.0).abs() < 1e-4);
        assert!((iw - 160.0 / 256.0).abs() < 1e-4);
        assert!((ih - 144.0 / 224.0).abs() < 1e-4);
        // 192x108 side-only 16:9 bezel (full-height transparent center, ch == h)
        let mut side = image::RgbaImage::from_pixel(192, 108, image::Rgba([200, 60, 20, 255]));
        for y in 0..108 {
            for x in 15..177 {
                side.put_pixel(x, y, image::Rgba([0, 0, 0, 0]));
            }
        }
        let (sx, sy, sw, sh) = detect_border_cutout(&side, true);
        assert!((sx - 15.0 / 192.0).abs() < 1e-4);
        assert!(sy.abs() < 1e-4);
        assert!((sw - 162.0 / 192.0).abs() < 1e-4);
        assert!((sh - 1.0).abs() < 1e-4);
        assert!(community_border_url(0xFFFF_0001_0000_0004).is_some()); // Yellow
        assert!(community_border_url(0xFFFF_0002_0000_0001).is_some()); // Gold
        assert!(community_border_url(0xFFFF_0002_0000_0003).is_some()); // Crystal
        assert!(community_border_url(0xFFFF_0003_0000_0001).is_some()); // Ruby
        assert!(community_border_url(0xFFFF_0003_0000_0002).is_some()); // Sapphire
        assert!(community_border_url(0xFFFF_0003_0000_0003).is_some()); // FireRed
        assert!(community_border_url(0xFFFF_0003_0000_0004).is_some()); // LeafGreen
        assert!(community_border_url(0xFFFF_0003_0000_0005).is_some()); // Emerald
    }
}

/* ============================================================================
 * Custom / Auto-Downloaded Screen Borders (BOB1 RGBA32 format)
 * ========================================================================== */

/// Path to a game's converted custom screen border (`user/borders/<TITLE_ID>.bdr`).
pub fn border_path(title_id: u64, data_dir: &Path) -> PathBuf {
    data_dir
        .join("user")
        .join("borders")
        .join(format!("{title_id:016X}.bdr"))
}

/// Returns true if a custom or downloaded screen border is installed for `title_id`.
pub fn has_custom_border(title_id: u64, data_dir: &Path) -> bool {
    border_path(title_id, data_dir).is_file()
}

/// Removes a game's custom/downloaded screen border (falls back to ROM SGB border or none).
pub fn clear_custom_border(title_id: u64, data_dir: &Path) -> Result<(), String> {
    let p = border_path(title_id, data_dir);
    if p.is_file() {
        fs::remove_file(&p).map_err(|e| format!("Failed removing border {}: {e}", p.display()))?;
    }
    Ok(())
}

/// Verified public community bezel URLs (TheBezelProject, GitHub) — downloaded on demand
/// into the user's local data directory so zero copyrighted artwork is stored in BlueOrb.
pub fn community_border_url(title_id: u64) -> Option<&'static str> {
    match title_id {
        0xFFFF_0001_0000_0001 => Some(
            "https://raw.githubusercontent.com/thebezelproject/bezelproject-GB/master/retroarch/overlay/GameBezels/GB/Pokemon%20-%20Red%20Version%20(USA,%20Europe)%20(SGB%20Enhanced).png",
        ),
        0xFFFF_0001_0000_0003 => Some(
            "https://raw.githubusercontent.com/thebezelproject/bezelproject-GB/master/retroarch/overlay/GameBezels/GB/Pokemon%20-%20Blue%20Version%20(USA,%20Europe)%20(SGB%20Enhanced).png",
        ),
        0xFFFF_0001_0000_0004 => Some(
            "https://raw.githubusercontent.com/thebezelproject/bezelproject-GB/master/retroarch/overlay/GameBezels/GB/Pokemon%20-%20Yellow%20Version%20-%20Special%20Pikachu%20Edition%20(USA,%20Europe)%20(CGB%2BSGB%20Enhanced).png",
        ),
        0xFFFF_0002_0000_0001 => Some(
            "https://raw.githubusercontent.com/thebezelproject/bezelproject-GBC/master/retroarch/overlay/GameBezels/GBC/Pokemon%20-%20Gold%20Version%20(USA,%20Europe)%20(SGB%20Enhanced)%20(GB%20Compatible).png",
        ),
        0xFFFF_0002_0000_0002 => Some(
            "https://raw.githubusercontent.com/thebezelproject/bezelproject-GBC/master/retroarch/overlay/GameBezels/GBC/Pokemon%20-%20Silver%20Version%20(USA,%20Europe)%20(SGB%20Enhanced)%20(GB%20Compatible).png",
        ),
        0xFFFF_0002_0000_0003 => Some(
            "https://raw.githubusercontent.com/thebezelproject/bezelproject-GBC/master/retroarch/overlay/GameBezels/GBC/Pokemon%20-%20Crystal%20Version%20(USA).png",
        ),
        // GBA (Gen 3)
        0xFFFF_0003_0000_0001 => Some(
            "https://raw.githubusercontent.com/thebezelproject/bezelproject-GBA/master/retroarch/overlay/GameBezels/GBA/Pokemon%20-%20Ruby%20Version%20(USA,%20Europe).png",
        ),
        0xFFFF_0003_0000_0002 => Some(
            "https://raw.githubusercontent.com/thebezelproject/bezelproject-GBA/master/retroarch/overlay/GameBezels/GBA/Pokemon%20-%20Sapphire%20Version%20(USA,%20Europe).png",
        ),
        0xFFFF_0003_0000_0003 => Some(
            "https://raw.githubusercontent.com/thebezelproject/bezelproject-GBA/master/retroarch/overlay/GameBezels/GBA/Pokemon%20-%20FireRed%20Version%20(USA,%20Europe).png",
        ),
        0xFFFF_0003_0000_0004 => Some(
            "https://raw.githubusercontent.com/thebezelproject/bezelproject-GBA/master/retroarch/overlay/GameBezels/GBA/Pokemon%20-%20LeafGreen%20Version%20(USA,%20Europe).png",
        ),
        0xFFFF_0003_0000_0005 => Some(
            "https://raw.githubusercontent.com/thebezelproject/bezelproject-GBA/master/retroarch/overlay/GameBezels/GBA/Pokemon%20-%20Emerald%20Version%20(USA,%20Europe).png",
        ),
        _ => None,
    }
}

/// Detects the normalized `(x, y, w, h)` inner game screen cutout of a border image.
/// Uses a BFS flood-fill from the center pixel over transparent pixels (`alpha < 128`) so
/// bezel overlays with transparent centers (TheBezelProject, RetroArch, SGB rips) align
/// pixel-accurately, with clean fallbacks for opaque SGB 256×224 or custom frames.
fn detect_border_cutout(img: &image::RgbaImage, is_gba: bool) -> (f32, f32, f32, f32) {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return if is_gba {
            (0.125, 0.125, 0.75, 0.75)
        } else {
            (48.0 / 256.0, 40.0 / 224.0, 160.0 / 256.0, 144.0 / 224.0)
        };
    }
    let cx = w / 2;
    let cy = h / 2;
    if img.get_pixel(cx, cy).0[3] < 128 {
        let mut visited = vec![false; (w as usize) * (h as usize)];
        let mut queue = std::collections::VecDeque::new();
        visited[(cy as usize) * (w as usize) + (cx as usize)] = true;
        queue.push_back((cx, cy));
        let mut min_x = cx;
        let mut max_x = cx;
        let mut min_y = cy;
        let mut max_y = cy;
        while let Some((x, y)) = queue.pop_front() {
            if x < min_x { min_x = x; }
            if x > max_x { max_x = x; }
            if y < min_y { min_y = y; }
            if y > max_y { max_y = y; }
            let neighbors = [
                (x.wrapping_sub(1), y, x > 0),
                (x + 1, y, x + 1 < w),
                (x, y.wrapping_sub(1), y > 0),
                (x, y + 1, y + 1 < h),
            ];
            for (nx, ny, ok) in neighbors {
                if !ok {
                    continue;
                }
                let idx = (ny as usize) * (w as usize) + (nx as usize);
                if !visited[idx] && img.get_pixel(nx, ny).0[3] < 128 {
                    visited[idx] = true;
                    queue.push_back((nx, ny));
                }
            }
        }
        let cw = max_x - min_x + 1;
        let ch = max_y - min_y + 1;
        if cw >= w / 5 && ch >= h / 5 && (cw < w || ch < h) {
            return (
                min_x as f32 / w as f32,
                min_y as f32 / h as f32,
                cw as f32 / w as f32,
                ch as f32 / h as f32,
            );
        }
    }
    // Exact 256×224 Super Game Boy aspect ratio (8:7)
    if !is_gba && w * 7 == h * 8 {
        return (48.0 / 256.0, 40.0 / 224.0, 160.0 / 256.0, 144.0 / 224.0);
    }
    // Fallback for opaque custom frames: centered 3:2 (GBA) or 10:9 (GB/GBC) viewport
    let aspect = if is_gba { 240.0 / 160.0 } else { 160.0 / 144.0 };
    let mut ih = 0.72_f32;
    let mut iw = (ih * h as f32 * aspect) / w as f32;
    if iw > 0.85 {
        iw = 0.85;
        ih = (iw * w as f32 / aspect) / h as f32;
    }
    ((1.0 - iw) * 0.5, (1.0 - ih) * 0.5, iw, ih)
}

/// Saves a decoded RGBA image as a fast-loading `BOB1` border file at `dest`.
fn save_border_rgba_to_path(
    title_id: u64,
    img: &image::RgbaImage,
    dest: &Path,
) -> Result<PathBuf, String> {
    let mut owned = if img.width() > 1920 || img.height() > 1080 {
        image::DynamicImage::ImageRgba8(img.clone())
            .resize(1920, 1080, image::imageops::FilterType::Lanczos3)
            .to_rgba8()
    } else {
        img.clone()
    };

    let (w, h) = owned.dimensions();
    if w < 16 || h < 16 {
        return Err("Border image is too small.".to_owned());
    }
    let center_opaque = owned.get_pixel(w / 2, h / 2).0[3] >= 128;
    let is_gba = crate::gba_recomp::is_gba_title(title_id);
    let (ix, iy, iw, ih) = detect_border_cutout(&owned, is_gba);
    if center_opaque {
        // Opaque image (e.g. JPEG or solid PNG frame): punch out the inner game window to alpha=0
        let x0 = ((ix * w as f32).round() as u32).min(w);
        let y0 = ((iy * h as f32).round() as u32).min(h);
        let x1 = (((ix + iw) * w as f32).round() as u32).min(w);
        let y1 = (((iy + ih) * h as f32).round() as u32).min(h);
        for y in y0..y1 {
            for x in x0..x1 {
                owned.get_pixel_mut(x, y).0[3] = 0;
            }
        }
    }

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed creating borders directory: {e}"))?;
    }

    let raw = owned.as_raw();
    let mut buf = Vec::with_capacity(28 + raw.len());
    buf.extend_from_slice(b"BOB1");
    buf.extend_from_slice(&w.to_le_bytes());
    buf.extend_from_slice(&h.to_le_bytes());
    buf.extend_from_slice(&ix.to_le_bytes());
    buf.extend_from_slice(&iy.to_le_bytes());
    buf.extend_from_slice(&iw.to_le_bytes());
    buf.extend_from_slice(&ih.to_le_bytes());
    buf.extend_from_slice(raw);

    let tmp = dest.with_extension("bdr.tmp");
    fs::write(&tmp, &buf).map_err(|e| format!("Failed writing border file: {e}"))?;
    let _ = fs::remove_file(dest);
    fs::rename(&tmp, dest).map_err(|e| format!("Failed finalizing border file: {e}"))?;
    Ok(dest.to_path_buf())
}

fn sanitize_border_slug(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else if ch.is_whitespace() {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_').to_owned();
    if trimmed.is_empty() {
        "Custom_Border".to_owned()
    } else {
        trimmed
    }
}

fn community_border_slug(title_id: u64) -> &'static str {
    match title_id {
        0xFFFF_0001_0000_0001 => "Pokemon_Red_Bezel",
        0xFFFF_0001_0000_0003 => "Pokemon_Blue_Bezel",
        0xFFFF_0001_0000_0004 => "Pokemon_Yellow_Bezel",
        0xFFFF_0002_0000_0001 => "Pokemon_Gold_Bezel",
        0xFFFF_0002_0000_0002 => "Pokemon_Silver_Bezel",
        0xFFFF_0002_0000_0003 => "Pokemon_Crystal_Bezel",
        0xFFFF_0003_0000_0001 => "Pokemon_Ruby_Bezel",
        0xFFFF_0003_0000_0002 => "Pokemon_Sapphire_Bezel",
        0xFFFF_0003_0000_0003 => "Pokemon_FireRed_Bezel",
        0xFFFF_0003_0000_0004 => "Pokemon_LeafGreen_Bezel",
        0xFFFF_0003_0000_0005 => "Pokemon_Emerald_Bezel",
        _ => "Community_Border",
    }
}

fn save_copy_to_library(active_bdr: &Path, label: &str) {
    let Some(borders_dir) = active_bdr.parent() else {
        return;
    };
    let lib_dir = borders_dir.join("library");
    if fs::create_dir_all(&lib_dir).is_ok() {
        let slug = sanitize_border_slug(label);
        let lib_file = lib_dir.join(format!("{slug}.bdr"));
        let _ = fs::copy(active_bdr, &lib_file);
    }
}

/// Directory storing all imported & downloaded borders (`user/borders/library/`).
pub fn border_library_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("user").join("borders").join("library")
}

/// Lists all saved borders in `user/borders/library/` as `(display_name, path)` sorted by name.
pub fn list_border_library(data_dir: &Path) -> Vec<(String, PathBuf)> {
    let dir = border_library_dir(data_dir);
    let mut items = Vec::new();
    if let Ok(rd) = fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("bdr")) {
                if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                    items.push((stem.replace('_', " "), p));
                }
            }
        }
    }
    items.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    items
}

/// Applies an existing border from `user/borders/library/` to `title_id`.
pub fn apply_border_from_library(
    title_id: u64,
    lib_path: &Path,
    data_dir: &Path,
) -> Result<PathBuf, String> {
    let dest = border_path(title_id, data_dir);
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed creating borders directory: {e}"))?;
    }
    fs::copy(lib_path, &dest)
        .map_err(|e| format!("Failed applying border {}: {e}", lib_path.display()))?;
    Ok(dest)
}

/// Deletes a border entry from `user/borders/library/`.
pub fn delete_border_from_library(lib_path: &Path) -> Result<(), String> {
    if lib_path.is_file() {
        fs::remove_file(lib_path)
            .map_err(|e| format!("Failed deleting border {}: {e}", lib_path.display()))?;
    }
    Ok(())
}

/// Saves a decoded RGBA image as a fast-loading `BOB1` border file (`user/borders/<TITLE_ID>.bdr`).
fn save_border_rgba_image(
    title_id: u64,
    img: &image::RgbaImage,
    data_dir: &Path,
) -> Result<PathBuf, String> {
    let dest = border_path(title_id, data_dir);
    save_border_rgba_to_path(title_id, img, &dest)
}

/// Imports any local PNG/JPG/BMP/WebP image as a custom screen border for `title_id`,
/// and also saves a named copy in `user/borders/library/` so it appears in Browse Borders.
pub fn import_custom_border_from_file(
    title_id: u64,
    image_path: &Path,
    data_dir: &Path,
) -> Result<PathBuf, String> {
    let bytes = fs::read(image_path)
        .map_err(|e| format!("Failed reading {}: {e}", image_path.display()))?;
    let decoded = image::load_from_memory(&bytes)
        .map_err(|e| format!("Unsupported or invalid border image: {e}"))?;
    let dest = save_border_rgba_image(title_id, &decoded.to_rgba8(), data_dir)?;
    let label = image_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Custom_Border");
    save_copy_to_library(&dest, label);
    Ok(dest)
}

/// Auto-downloads a community screen border PNG for `title_id` from GitHub (TheBezelProject)
/// and installs it locally at `dest` (plus a copy in `library/`).
fn download_community_border_to_path(title_id: u64, dest: &Path) -> Result<PathBuf, String> {
    let url = community_border_url(title_id)
        .ok_or_else(|| "No online community border available for this title.".to_owned())?;
    let curl_bin = if cfg!(windows) { "curl.exe" } else { "curl" };
    let out = hidden_command(curl_bin)
        .args(["-fsSL", "--connect-timeout", "15", "--max-time", "45", url])
        .output()
        .map_err(|e| format!("Failed running {curl_bin} to download border: {e}"))?;
    if !out.status.success() || out.stdout.is_empty() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "Failed downloading community border: {}",
            stderr.trim()
        ));
    }
    let decoded = image::load_from_memory(&out.stdout)
        .map_err(|e| format!("Downloaded border image could not be decoded: {e}"))?;
    let saved = save_border_rgba_to_path(title_id, &decoded.to_rgba8(), dest)?;
    save_copy_to_library(&saved, community_border_slug(title_id));
    Ok(saved)
}

/// Auto-downloads a community screen border PNG for `title_id` from GitHub (TheBezelProject)
/// and installs it locally in `user/borders/<TITLE_ID>.bdr`.
pub fn download_community_border(title_id: u64, data_dir: &Path) -> Result<PathBuf, String> {
    let dest = border_path(title_id, data_dir);
    download_community_border_to_path(title_id, &dest)
}

/// Headless CLI helper invoked by in-game Esc → Video menus (both GB/GBC and GBA) so users can
/// auto-download, import local images via native file picker, or remove custom screen borders
/// live while playing without restarting the game.
pub fn maybe_run_border_cli_from_args() -> bool {
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--border-download") {
        if let (Some(tid_s), Some(dest_s)) = (args.get(pos + 1), args.get(pos + 2)) {
            if let Ok(tid) = u64::from_str_radix(tid_s.trim_start_matches("0x"), 16) {
                let _ = download_community_border_to_path(tid, Path::new(dest_s));
            }
        }
        return true;
    }
    if let Some(pos) = args.iter().position(|a| a == "--border-import") {
        if let (Some(tid_s), Some(dest_s)) = (args.get(pos + 1), args.get(pos + 2)) {
            if let Ok(tid) = u64::from_str_radix(tid_s.trim_start_matches("0x"), 16) {
                if let Some(picked) = rfd::FileDialog::new()
                    .set_title("Import Custom Screen Border")
                    .add_filter("Border Image", &["png", "PNG", "jpg", "jpeg", "bmp", "webp"])
                    .pick_file()
                {
                    if let Ok(bytes) = fs::read(&picked) {
                        if let Ok(decoded) = image::load_from_memory(&bytes) {
                            let dest = Path::new(dest_s);
                            if let Ok(saved) =
                                save_border_rgba_to_path(tid, &decoded.to_rgba8(), dest)
                            {
                                let label = picked
                                    .file_stem()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or("Custom_Border");
                                save_copy_to_library(&saved, label);
                            }
                        }
                    }
                }
            }
        }
        return true;
    }
    if let Some(pos) = args.iter().position(|a| a == "--border-remove") {
        if let Some(dest_s) = args.get(pos + 1) {
            let _ = fs::remove_file(dest_s);
        }
        return true;
    }
    false
}
