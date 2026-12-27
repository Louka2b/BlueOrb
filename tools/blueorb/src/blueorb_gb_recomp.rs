//! BlueOrb GB/GBC Static Recompiler Integration — powered by `arcanite24/gb-recompiled` (MIT).
//!
//! Translates user-supplied legally dumped `.gb` / `.gbc` ROMs into native C projects
//! using `gbrecomp`, compiles them via CMake + Ninja (or native CMake generator) into
//! standalone native executables with full SDL2 video, APU audio, GBC color, MBC1/3/5 + RTC,
//! battery `.sav` persistence, savestates, and controller support.
//!
//! Zero copyrighted ROM bytes are stored in the repository or binary.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use sha2::{Digest, Sha256};

/// Bump whenever the integration layout changes.
pub const GB_RECOMP_ABI_VERSION: u32 = 11;

#[derive(Clone, Debug)]
pub enum GbBuildStage {
    Generating,
    Configuring,
    Compiling,
    Done(PathBuf),
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct GbBuildJob {
    pub title_id: u64,
    pub game_name: String,
    pub started: Instant,
    pub stage: GbBuildStage,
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

/// Locates the bundled or local `gbrecomp` binary and its `runtime/` directory.
pub fn find_gbrecomp(data_dir: &Path) -> Result<(PathBuf, Option<PathBuf>), String> {
    let exe_name = if cfg!(target_os = "windows") {
        "gbrecomp.exe"
    } else {
        "gbrecomp"
    };

    let mut candidates: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    if let Ok(cur_exe) = std::env::current_exe() {
        if let Some(dir) = cur_exe.parent() {
            // macOS .app bundle: Contents/MacOS/BlueOrb -> Contents/Resources/gbrecomp/
            let mac_res = dir.join("../Resources/gbrecomp");
            candidates.push((mac_res.join(exe_name), Some(mac_res.join("runtime"))));
            // Portable Windows/Linux: next to executable
            candidates.push((dir.join("gbrecomp").join(exe_name), Some(dir.join("gbrecomp").join("runtime"))));
            candidates.push((dir.join(exe_name), Some(dir.join("runtime"))));
        }
    }
    candidates.push((
        data_dir.join("tools/gbrecomp").join(exe_name),
        Some(data_dir.join("tools/gbrecomp/runtime")),
    ));
    candidates.push((
        PathBuf::from("build/recomp_sdk/gb-recompiled/build/bin").join(exe_name),
        Some(PathBuf::from("build/recomp_sdk/gb-recompiled/runtime")),
    ));

    for (bin, rt) in candidates {
        if bin.is_file() {
            let rt_ok = rt.filter(|p| p.is_dir());
            return Ok((bin, rt_ok));
        }
    }
    Err("gbrecomp tool not found. Rebuild BlueOrb with `make fast` or install gb-recompiled.".to_owned())
}

fn find_tool(names: &[&str]) -> Option<PathBuf> {
    let extra_dirs = ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"];
    for name in names {
        if Command::new(name)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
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

pub fn is_compiled_at(title_id: u64, rom_path: &Path, base_dir: &Path) -> bool {
    let exe = executable_path(title_id, base_dir);
    let hash_path = recomp_dir(title_id, base_dir).join("recomp.sha256");
    if !exe.is_file() || !hash_path.is_file() {
        return false;
    }
    let Ok(rom) = fs::read(rom_path) else {
        return false;
    };
    let expected = rom_sha256_hex(&rom);
    fs::read_to_string(&hash_path)
        .ok()
        .is_some_and(|h| h.trim() == expected)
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
    let has_sav = fs::read_dir(&save_dir)
        .ok()
        .is_some_and(|rd| {
            rd.flatten()
                .any(|e| e.path().extension().is_some_and(|ext| ext.eq_ignore_ascii_case("sav")))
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

    let mut cmd = Command::new(&exe);
    cmd.arg("--save-dir").arg(&save_dir);
    if !game_name.is_empty() {
        cmd.env("BLUEORB_GAME_TITLE", game_name);
    }
    if let Ok((_, Some(rt))) = find_gbrecomp(save_data_dir) {
        let ctrl_dir = rt.join("controllers");
        if ctrl_dir.is_dir() {
            cmd.env("BLUEORB_CONTROLLERS_DIR", ctrl_dir);
        }
    }
    // Ensure Homebrew /usr/local/lib & /opt/homebrew/lib are visible on macOS
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
    }
    cmd.spawn()
        .map_err(|e| format!("Failed to launch {}: {e}", exe.display()))?;
    Ok(())
}

/// Starts a background `arcanite24/gb-recompiled` build (C generation + CMake + Ninja) and launches when done.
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

            let (gbrecomp_bin, runtime_dir) = find_gbrecomp(&save_data_dir)?;
            let cmake_bin = find_tool(&["cmake"]).ok_or_else(|| {
                "cmake not found (install CMake to compile GB/GBC projects).".to_owned()
            })?;
            let ninja_bin = find_tool(&["ninja"]);

            // Stage 1: Static analysis & C code generation via gbrecomp
            set_job_stage(GbBuildStage::Generating);
            let prefix = format!("gb_{title_id:016X}");
            let mut gen_cmd = Command::new(&gbrecomp_bin);
            gen_cmd
                .arg(&rom_path)
                .arg("-o")
                .arg(&out_dir)
                .arg("--output-prefix")
                .arg(&prefix)
                .arg("-j")
                .arg("0");
            if let Some(ref rt) = runtime_dir {
                gen_cmd.arg("--runtime-dir").arg(rt);
            }
            let gen_out = gen_cmd
                .output()
                .map_err(|e| format!("Failed running gbrecomp: {e}"))?;
            if !gen_out.status.success() {
                let err = String::from_utf8_lossy(&gen_out.stderr);
                return Err(format!("gbrecomp failed: {}", err.trim()));
            }

            // Stage 2: Configure CMake project
            set_job_stage(GbBuildStage::Configuring);
            let build_dir = out_dir.join("build");
            let mut cfg_cmd = Command::new(&cmake_bin);
            if let Some(ref ninja) = ninja_bin {
                cfg_cmd.arg("-G").arg("Ninja").arg(format!("-DCMAKE_MAKE_PROGRAM={}", ninja.display()));
            }
            cfg_cmd
                .arg("-S")
                .arg(&out_dir)
                .arg("-B")
                .arg(&build_dir)
                .arg("-DCMAKE_BUILD_TYPE=Release");
            // Ensure /opt/homebrew/bin is on PATH so cmake finds sdl2-config/clang cleanly from macOS .app
            let cur_path = std::env::var("PATH").unwrap_or_default();
            cfg_cmd.env("PATH", format!("/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:{cur_path}"));
            let cfg_out = cfg_cmd
                .output()
                .map_err(|e| format!("Failed running cmake configure: {e}"))?;
            if !cfg_out.status.success() {
                let err = String::from_utf8_lossy(&cfg_out.stderr);
                return Err(format!("CMake configure failed: {}", err.trim()));
            }

            // Stage 3: Compile generated C + SDL2 runtime in parallel
            set_job_stage(GbBuildStage::Compiling);
            let mut bld_cmd = Command::new(&cmake_bin);
            bld_cmd
                .arg("--build")
                .arg(&build_dir)
                .arg("--parallel");
            bld_cmd.env("PATH", format!("/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:{cur_path}"));
            let bld_out = bld_cmd
                .output()
                .map_err(|e| format!("Failed running cmake build: {e}"))?;
            if !bld_out.status.success() {
                let err = String::from_utf8_lossy(&bld_out.stderr);
                return Err(format!("C build failed: {}", err.trim()));
            }

            let exe = executable_path(title_id, &recomp_base_dir);
            if !exe.is_file() {
                return Err(format!("Expected compiled binary not found: {}", exe.display()));
            }
            let _ = fs::write(out_dir.join("recomp.sha256"), &expected_hash);
            launch_compiled(title_id, &game_name, &recomp_base_dir, &save_data_dir)?;
            Ok(exe)
        })();

        match res {
            Ok(exe) => set_job_stage(GbBuildStage::Done(exe)),
            Err(err) => set_job_stage(GbBuildStage::Failed(err)),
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
        assert!(exe.to_string_lossy().contains("gb_recomp/FFFF000100000004/build/gb_FFFF000100000004"));
        let sdir = save_dir_for_title(0xFFFF_0001_0000_0004, &base);
        assert!(sdir.ends_with("user/gb_saves/FFFF000100000004"));
    }
}
