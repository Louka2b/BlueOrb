//! BlueOrb Windowless Setup Step (`--prepare --game=<path>`).
//!
//! Runs the same recompilation as the launcher window, without a window: checks the ROM, compiles it
//! with the installed C compiler (or the portable `zig cc`), and prints `progress <0-1> <text>` lines.
//! A file that can't be used is reported as `wrong-input <game|update> <reason>`.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::recompile::{Job, Stage, Toolchain};
use crate::settings::Settings;
use crate::{cli, controller_ui, library, rom_mods, zig};

/// How often a line is printed while nothing changes.
const HEARTBEAT: Duration = Duration::from_secs(30);

enum Failure {
    /// The file the player picked (`game` or `update`) is the wrong one.
    WrongInput(&'static str, String),
    Other(String),
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Failure::Other(message)
    }
}

/// Is BlueOrb managed by RecompLauncher or Flatpak, which installs its updates itself?
pub fn managed_by_launcher() -> bool {
    std::env::var("RECOMPLAUNCHER").is_ok_and(|v| v == "1")
        || std::env::var_os("FLATPAK_ID").is_some_and(|v| !v.is_empty())
        || std::env::var("BLUEORB_FLATPAK").is_ok_and(|v| v == "1")
}

/// The folder RecompLauncher gives BlueOrb for everything it writes.
pub fn launcher_data_dir() -> Option<PathBuf> {
    std::env::var_os("RECOMPLAUNCHER_DATA").filter(|dir| !dir.is_empty()).map(PathBuf::from)
}

/// Runs the setup step and returns the exit code.
pub fn run(options: &cli::Options, data_dir: Option<&Path>) -> i32 {
    match prepare(options, data_dir) {
        Ok(()) => 0,
        Err(Failure::WrongInput(input, reason)) => {
            say(&format!("wrong-input {input} {}", one_line(&reason)));
            1
        }
        Err(Failure::Other(message)) => {
            say(&message);
            1
        }
    }
}

fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn progress(fraction: f32, text: &str) {
    say(&format!("progress {:.3} {text}", fraction.clamp(0.0, 1.0)));
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn prepare(options: &cli::Options, data_dir: Option<&Path>) -> Result<(), Failure> {
    let rom = options.game.as_deref().or(options.rom.as_deref()).ok_or_else(|| "--prepare needs --game=<path>".to_owned())?;
    let rom = std::path::absolute(rom).map_err(|e| e.to_string())?;
    let data_dir = data_dir.ok_or_else(|| "There is no folder to keep BlueOrb's data in.".to_owned())?;

    // Held by the system for as long as this process lives, so a cancelled run never leaves it locked.
    let cache = data_dir.join("cache");
    fs::create_dir_all(&cache).map_err(|e| format!("Could not create {}: {e}", cache.display()))?;
    let lock_path = cache.join("prepare.lock");
    let lock = fs::File::create(&lock_path).map_err(|e| format!("Could not create {}: {e}", lock_path.display()))?;
    if lock.try_lock().is_err() {
        return Err("BlueOrb is already being set up. Wait for it to finish, then try again.".to_owned().into());
    }

    progress(0.0, "Checking your copy");
    let program_id = check_rom(&rom)?;
    let game_name = game_name_for(program_id);
    let explicit_update = match options.update.as_deref() {
        Some(path) => {
            let path = std::path::absolute(path).map_err(|e| e.to_string())?;
            check_update(&path, program_id)?;
            Some(path)
        }
        None => None,
    };
    let update = update_for(&rom, explicit_update.as_deref());

    rom_mods::sync_oras_mods(
        &rom,
        program_id,
        Some(data_dir),
        options.omega_ruby_exclusives,
        options.level_trade_evolutions,
    )
    .map_err(|e| format!("The optional game changes could not be applied: {e}"))?;

    let mut settings = Settings::load();
    settings.blueorb_rom = Some(rom.clone());
    settings.selected_title_id = program_id;
    settings
        .blueorb_library_roms
        .insert(crate::launcher_ui::title_key(program_id), rom.clone());
    if program_id == rom_mods::AS_TITLE_ID {
        settings.blueorb_rom_as = Some(rom.clone());
    } else if program_id == rom_mods::OR_TITLE_ID {
        settings.blueorb_rom_or = Some(rom.clone());
    }
    if let Some(ref upd) = explicit_update {
        settings
            .blueorb_library_updates
            .insert(crate::launcher_ui::title_key(program_id), upd.clone());
    }
    settings.blueorb_update = explicit_update;
    settings.oras_include_omega_ruby = options.omega_ruby_exclusives;
    settings.oras_level_trade_evos = options.level_trade_evolutions;

    let wanted = build_stamp(&rom, update.as_deref())?;
    if is_built(program_id, &wanted) {
        settings.last_recompiled_version = controller_ui::BLUEORB_RECOMP_VERSION;
        settings.save();
        let _ = write_stamp(program_id, &wanted);
        progress(1.0, "Already built");
        return Ok(());
    }

    forget_build(program_id);
    let work_dir = recomp3ds::build::cache_dir(program_id);
    // Keep any already-compiled atomic `.o` files from an interrupted run so compilation resumes where it stopped!
    build(&rom, update.as_deref(), program_id, game_name, data_dir)?;
    let _ = fs::remove_dir_all(&work_dir);

    settings.last_recompiled_version = controller_ui::BLUEORB_RECOMP_VERSION;
    settings.save();
    write_stamp(program_id, &wanted)?;
    progress(1.0, "Ready to play");
    Ok(())
}

fn game_name_for(program_id: u64) -> &'static str {
    crate::launcher_ui::spec_for_title(program_id).full_name
}

fn build(rom: &Path, update: Option<&Path>, program_id: u64, game_name: &str, data_dir: &Path) -> Result<(), Failure> {
    let tools = zig::tools_dir(Some(data_dir));
    let toolchain = match recomp3ds::compile::check(None) {
        Ok(compiler) => Toolchain::Ready(compiler),
        Err(error) => match (tools.as_deref().and_then(zig::installed), tools) {
            (Some(compiler), _) => Toolchain::Ready(compiler),
            (None, Some(tools)) if zig::download_size().is_some() && zig::can_download() => Toolchain::Download(tools),
            _ => return Err(format!("Building the game needs a C compiler, or curl to download one: {error}.").into()),
        },
    };

    let job = Job::start(rom, update, program_id, game_name, Some(data_dir), toolchain);
    let mut last_line = String::new();
    let mut last_said = Instant::now();
    loop {
        let stage = job.stage();
        let (fraction, text) = match &stage {
            Stage::Downloading(arrived) => (0.01 + 0.09 * arrived, "Downloading the compiler (Zig)".to_owned()),
            Stage::Generating => (0.1, "Translating the game's code".to_owned()),
            Stage::Compiling { done, total } => {
                (0.1 + 0.86 * *done as f32 / (*total).max(1) as f32, format!("Compiling the game ({done} of {total})"))
            }
            Stage::Installing => (0.97, "Finishing the build".to_owned()),
            Stage::Done => return Ok(()),
            Stage::Failed(error) => return Err(format!("Building the game failed: {error}").into()),
        };
        let line = format!("{fraction:.3} {text}");
        if line != last_line || last_said.elapsed() >= HEARTBEAT {
            progress(fraction, &text);
            last_line = line;
            last_said = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Runs a loader on a file that may be cut short or encrypted, where it can panic instead of failing.
fn load<T>(loader: impl FnOnce() -> Result<T, zakuro_fs::FsError>) -> Result<T, String> {
    use zakuro_fs::FsError;
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(loader)) {
        Ok(Ok(loaded)) => Ok(loaded),
        Ok(Err(FsError::Io(error))) => Err(format!("The file can't be opened ({error}).")),
        Ok(Err(FsError::UnknownFormat)) => Err("This isn't a Nintendo 3DS game file.".to_owned()),
        Ok(Err(FsError::Encrypted(_) | FsError::EncryptedCia)) => Err("This file is encrypted. BlueOrb needs a decrypted one.".to_owned()),
        Ok(Err(error)) => Err(format!("This file can't be read, it's still encrypted or damaged ({error}).")),
        Err(_) => Err("This file can't be read, it's still encrypted or damaged.".to_owned()),
    }
}

fn check_rom(rom: &Path) -> Result<u64, Failure> {
    let wrong = |reason: String| Failure::WrongInput("game", reason);
    let title = load(|| zakuro_fs::Title::load(rom))
        .map_err(|reason| wrong(format!("{reason} Choose your decrypted 3DS Pokémon dump (.3ds, .cci or .cxi).")))?;
    let pid = title.program_id();
    if crate::launcher_ui::POKEMON_3DS_GAMES.iter().any(|g| g.title_id == pid) {
        Ok(pid)
    } else {
        Err(wrong(format!("This is another game (title ID {pid:016X}). BlueOrb supports all 8 mainline 3DS Pokémon titles (ORAS, X/Y, Sun/Moon, Ultra Sun/Moon).")))
    }
}

fn check_update(path: &Path, expected_program_id: u64) -> Result<(), Failure> {
    let wrong = |reason: String| Failure::WrongInput("update", reason);
    let update = load(|| zakuro_fs::Update::load(path))
        .map_err(|reason| wrong(format!("{reason} Choose the decrypted 3DS Pokémon update (.cia) matching your game.")))?;
    let low = update.title_id & 0xFFFF_FFFF;
    if low != (expected_program_id & 0xFFFF_FFFF) {
        return Err(wrong(format!("This update is for another game (title ID {:016X}).", update.title_id)));
    }
    Ok(())
}

/// The update the game is built and played with: the one picked, or one lying next to the ROM.
fn update_for(rom: &Path, explicit: Option<&Path>) -> Option<PathBuf> {
    explicit.map(Path::to_owned).or_else(|| library::addons_beside(rom).and_then(|(update, _, _)| update.map(|u| u.path)))
}

/// What a build was made from. The same text means the build can be kept.
fn build_stamp(rom: &Path, update: Option<&Path>) -> Result<String, String> {
    let mut title = load(|| zakuro_fs::Title::load(rom))?;
    let mut update_version = "none".to_owned();
    if let Some(path) = update {
        let update = load(|| zakuro_fs::Update::load(path))?;
        update_version = update.version.to_string();
        title.attach_update(update);
    }
    let mut hasher = Sha256::new();
    hasher.update(load(|| title.code())?);
    Ok(format!(
        "recompiler={}\ncodegen={}.{}\ntitle={:016X}\nupdate={update_version}\ncode={:x}\n",
        controller_ui::BLUEORB_RECOMP_VERSION,
        recomp3ds::abi::ABI,
        recomp3ds::abi::GENERATION,
        title.program_id(),
        hasher.finalize(),
    ))
}

fn stamp_path(program_id: u64) -> Option<PathBuf> {
    Some(recomp3ds::abi::library_dir()?.join(format!("prepared_{program_id:016X}.txt")))
}

fn generic_stamp_path() -> Option<PathBuf> {
    Some(recomp3ds::abi::library_dir()?.join("prepared.txt"))
}

fn is_built(program_id: u64, wanted: &str) -> bool {
    recomp3ds::abi::installed(program_id).is_some()
        && (stamp_path(program_id).and_then(|path| fs::read_to_string(path).ok()).is_some_and(|stamp| stamp == wanted)
            || generic_stamp_path().and_then(|path| fs::read_to_string(path).ok()).is_some_and(|stamp| stamp == wanted))
}

fn write_stamp(program_id: u64, stamp: &str) -> Result<(), String> {
    let path = stamp_path(program_id).ok_or("There is no folder to keep the build in.")?;
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(&path, stamp).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    if let Some(generic) = generic_stamp_path() {
        let _ = fs::write(&generic, stamp);
    }
    Ok(())
}

/// Call before a build is replaced or removed, so one cut short never looks finished.
pub fn forget_build(program_id: u64) {
    if !crate::launcher_ui::POKEMON_3DS_GAMES.iter().any(|g| g.title_id == program_id) {
        return;
    }
    if let Some(path) = stamp_path(program_id) {
        let _ = fs::remove_file(path);
    }
    if let Some(path) = generic_stamp_path() {
        let _ = fs::remove_file(path);
    }
}

/// Records a build made in the window under RecompLauncher, so the setup step doesn't make it again.
pub fn remember_build(settings: &Settings) {
    let Some(rom) = settings.blueorb_rom.as_deref().filter(|_| launcher_data_dir().is_some()) else { return };
    let Ok(program_id) = check_rom(rom) else { return };
    let update = update_for(rom, settings.blueorb_update.as_deref().filter(|p| p.is_file()));
    if let Err(error) = build_stamp(rom, update.as_deref()).and_then(|stamp| write_stamp(program_id, &stamp)) {
        log::warn!("could not record the build, {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_that_are_not_a_3ds_game_are_refused_with_a_reason() {
        let path = std::env::temp_dir().join(format!("blueorb-prepare-{}.3ds", std::process::id()));
        fs::write(&path, vec![0u8; 0x4000]).unwrap();
        assert!(matches!(check_rom(&path), Err(Failure::WrongInput("game", reason)) if reason.contains("isn't a Nintendo 3DS")));
        assert!(matches!(check_update(&path, rom_mods::AS_TITLE_ID), Err(Failure::WrongInput("update", _))));

        // An NCCH header without the "not encrypted" flag, then nothing a decrypted dump would have.
        let mut encrypted = vec![0xA5u8; 0x4000];
        encrypted[0x100..0x104].copy_from_slice(b"NCCH");
        encrypted[0x188..0x190].copy_from_slice(&[0, 0, 0, 1, 1, 3, 0, 0]);
        fs::write(&path, encrypted).unwrap();
        assert!(matches!(check_rom(&path), Err(Failure::WrongInput("game", reason)) if reason.contains("encrypted")));
        fs::remove_file(&path).unwrap();
        assert!(matches!(check_rom(&path), Err(Failure::WrongInput("game", reason)) if reason.contains("can't be opened")));
    }

    #[test]
    fn reasons_fit_on_one_line() {
        assert_eq!(one_line("a\n  b\tc"), "a b c");
    }
}
