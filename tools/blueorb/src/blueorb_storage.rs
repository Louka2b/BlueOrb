//! BlueOrb Installation & Storage Mode Manager.
//!
//! Supports three installation modes:
//! - Portable: stores all data (settings, saves, recompiled libs, cache, mods, tools)
//!   in `<exe_dir>/BlueOrbData` right next to the executable.
//! - Default: stores data in the standard OS application data directory.
//! - Custom: stores data in any user-selected directory.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

const LOCATION_FILE_NAME: &str = "blueorb_location.txt";
const PORTABLE_DATA_SUBDIR: &str = "BlueOrb";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallMode {
    Portable,
    Default,
    Custom(PathBuf),
}

impl InstallMode {
    pub fn label(&self) -> &'static str {
        match self {
            InstallMode::Portable => "Portable",
            InstallMode::Default => "Default",
            InstallMode::Custom(_) => "Custom",
        }
    }
}

#[derive(Debug, Clone)]
pub struct StorageState {
    pub mode: InstallMode,
    pub root_dir: PathBuf,
    pub needs_first_run_prompt: bool,
}

static ACTIVE_STATE: RwLock<Option<StorageState>> = RwLock::new(None);

/// Directory containing the running executable (or AppImage / macOS `.app` parent).
pub fn executable_dir() -> Option<PathBuf> {
    if let Some(appimage) = std::env::var_os("APPIMAGE").filter(|v| !v.is_empty()) {
        if let Some(parent) = PathBuf::from(appimage).parent() {
            return Some(parent.to_path_buf());
        }
    }
    let exe = std::env::current_exe().ok()?;
    #[cfg(target_os = "macos")]
    {
        // .../BlueOrb.app/Contents/MacOS/BlueOrb -> parent of BlueOrb.app
        if let Some(bundle) = exe.ancestors().nth(3) {
            if bundle.extension().and_then(|e| e.to_str()) == Some("app") {
                if let Some(parent) = bundle.parent() {
                    return Some(parent.to_path_buf());
                }
            }
        }
    }
    exe.parent().map(Path::to_path_buf)
}

/// Portable data directory next to the executable (`<exe_dir>/BlueOrbData`).
pub fn portable_data_dir() -> Option<PathBuf> {
    executable_dir().map(|d| d.join(PORTABLE_DATA_SUBDIR))
}

/// Standard OS data directory (`%APPDATA%\BlueOrb`, `~/Library/Application Support/BlueOrb`, `~/.local/share/BlueOrb`).
pub fn system_default_data_dir() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let dir = if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|home| home.join(".local/share")))
    };
    dir.map(|d| d.join(PORTABLE_DATA_SUBDIR))
}

fn legacy_zakuro_data_dir() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let dir = if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|home| home.join(".local/share")))
    };
    dir.map(|d| d.join("zakuro"))
}

fn legacy_recomp_lib_dir() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let dir = if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|home| home.join(".local/share")))
    };
    dir.map(|d| d.join("3dsrecomp"))
}

/// Standard OS config directory where the location pointer is kept when `<exe_dir>` is read-only.
fn global_pointer_path() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let dir = if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|home| home.join(".config")))
    };
    dir.map(|d| d.join("BlueOrb").join(LOCATION_FILE_NAME))
}

fn local_pointer_path() -> Option<PathBuf> {
    executable_dir().map(|d| d.join(LOCATION_FILE_NAME))
}

fn legacy_system_settings_path() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let dir = if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|home| home.join(".config")))
    };
    dir.map(|d| d.join("zakuro").join("settings.toml"))
}

pub fn serialize_mode(mode: &InstallMode) -> String {
    match mode {
        InstallMode::Portable => "portable\n".to_owned(),
        InstallMode::Default => "default\n".to_owned(),
        InstallMode::Custom(path) => format!("custom:{}\n", path.display()),
    }
}

pub fn parse_mode(text: &str) -> Option<InstallMode> {
    let trimmed = text.trim();
    if trimmed.eq_ignore_ascii_case("portable") {
        Some(InstallMode::Portable)
    } else if trimmed.eq_ignore_ascii_case("default") {
        Some(InstallMode::Default)
    } else if let Some(rest) = trimmed.strip_prefix("custom:") {
        let p = rest.trim();
        if !p.is_empty() {
            Some(InstallMode::Custom(PathBuf::from(p)))
        } else {
            None
        }
    } else {
        None
    }
}

pub fn resolve_root_for_mode(mode: &InstallMode) -> PathBuf {
    match mode {
        InstallMode::Portable => portable_data_dir()
            .or_else(system_default_data_dir)
            .unwrap_or_else(|| PathBuf::from(PORTABLE_DATA_SUBDIR)),
        InstallMode::Default => system_default_data_dir()
            .or_else(portable_data_dir)
            .unwrap_or_else(|| PathBuf::from(PORTABLE_DATA_SUBDIR)),
        InstallMode::Custom(path) => {
            let already_named = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case(PORTABLE_DATA_SUBDIR));
            if already_named {
                path.clone()
            } else {
                path.join(PORTABLE_DATA_SUBDIR)
            }
        }
    }
}

/// Initializes storage resolution on startup (before `Settings::load()`).
/// Sets `BLUEORB_DATA_DIR` so `3dsrecomp`, `zakuro-gpu`, `zig`, `settings`, and `mods` all use the same root.
pub fn init(cli_data_override: Option<&Path>) -> StorageState {
    if let Some(rl) = crate::prepare::launcher_data_dir() {
        let st = StorageState {
            mode: InstallMode::Custom(rl.clone()),
            root_dir: rl,
            needs_first_run_prompt: false,
        };
        apply_runtime_state(&st);
        return st;
    }

    if let Some(explicit) = cli_data_override {
        let root = explicit.to_path_buf();
        let st = StorageState {
            mode: InstallMode::Custom(root.clone()),
            root_dir: root,
            needs_first_run_prompt: false,
        };
        apply_runtime_state(&st);
        return st;
    }

    // 1. Pointer file next to the executable (highest priority for portable USB / folder installs)
    if let Some(local_ptr) = local_pointer_path() {
        if let Ok(text) = fs::read_to_string(&local_ptr) {
            if let Some(mode) = parse_mode(&text) {
                let root_dir = resolve_root_for_mode(&mode);
                let st = StorageState {
                    mode,
                    root_dir,
                    needs_first_run_prompt: false,
                };
                apply_runtime_state(&st);
                return st;
            }
        }
    }

    // 2. Existing Portable folder right next to the executable
    if let Some(port_dir) = portable_data_dir() {
        if port_dir.join("settings.toml").is_file() || port_dir.join("user").is_dir() {
            let st = StorageState {
                mode: InstallMode::Portable,
                root_dir: port_dir,
                needs_first_run_prompt: false,
            };
            apply_runtime_state(&st);
            return st;
        }
    }

    // 3. Global pointer file in OS config directory
    if let Some(global_ptr) = global_pointer_path() {
        if let Ok(text) = fs::read_to_string(&global_ptr) {
            if let Some(mode) = parse_mode(&text) {
                let root_dir = resolve_root_for_mode(&mode);
                let st = StorageState {
                    mode,
                    root_dir,
                    needs_first_run_prompt: false,
                };
                apply_runtime_state(&st);
                return st;
            }
        }
    }

    // 4. First launch (or upgrading user without pointer): check if legacy settings already exist
    let has_legacy = legacy_system_settings_path().is_some_and(|p| p.is_file());
    let root_dir = system_default_data_dir()
        .or_else(portable_data_dir)
        .unwrap_or_else(|| PathBuf::from(PORTABLE_DATA_SUBDIR));

    if has_legacy {
        migrate_legacy_to_blueorb_dir(&root_dir);
    }

    let st = StorageState {
        mode: InstallMode::Default,
        root_dir,
        needs_first_run_prompt: !has_legacy && std::env::var_os("CI").is_none(),
    };
    apply_runtime_state(&st);
    st
}

/// Migrates saves, settings, mods, and compiled libraries from older scattered `zakuro`/`3dsrecomp`
/// folders into the unified `BlueOrb/` folder on first upgrade (non-destructive copy).
fn migrate_legacy_to_blueorb_dir(target_root: &Path) {
    let _ = fs::create_dir_all(target_root);
    if let Some(old_settings) = legacy_system_settings_path() {
        let new_settings = target_root.join("settings.toml");
        if old_settings.is_file() && !new_settings.exists() {
            let _ = fs::copy(&old_settings, &new_settings);
        }
    }
    if let Some(old_zakuro) = legacy_zakuro_data_dir() {
        let old_user = old_zakuro.join("user");
        let new_user = target_root.join("user");
        if old_user.is_dir() && !new_user.exists() {
            let _ = copy_dir_recursive(&old_user, &new_user);
        }
        let old_mods = old_zakuro.join("mods");
        let new_mods = target_root.join("mods");
        if old_mods.is_dir() && !new_mods.exists() {
            let _ = copy_dir_recursive(&old_mods, &new_mods);
        }
    }
    if let Some(old_recomp) = legacy_recomp_lib_dir() {
        let new_build = target_root.join("build");
        if old_recomp.is_dir() && !new_build.exists() {
            let _ = copy_dir_recursive(&old_recomp, &new_build);
        }
    }
}

fn apply_runtime_state(state: &StorageState) {
    // Always unify all BlueOrb files (build/, mods/, user/, cache/, settings.toml) inside state.root_dir
    std::env::set_var("BLUEORB_DATA_DIR", &state.root_dir);
    let _ = fs::create_dir_all(state.root_dir.join("build"));
    let _ = fs::create_dir_all(state.root_dir.join("mods"));
    let _ = fs::create_dir_all(state.root_dir.join("user"));
    if let Ok(mut guard) = ACTIVE_STATE.write() {
        *guard = Some(state.clone());
    }
}

pub fn current_state() -> StorageState {
    if let Ok(guard) = ACTIVE_STATE.read() {
        if let Some(st) = guard.as_ref() {
            return st.clone();
        }
    }
    init(None)
}

pub fn active_data_dir() -> Option<PathBuf> {
    if let Some(rl) = crate::prepare::launcher_data_dir() {
        return Some(rl);
    }
    if let Ok(guard) = ACTIVE_STATE.read() {
        if let Some(st) = guard.as_ref() {
            return Some(st.root_dir.clone());
        }
    }
    system_default_data_dir()
}

/// Returns the settings.toml path inside the unified BlueOrb installation folder.
pub fn active_settings_path() -> Option<PathBuf> {
    if let Ok(guard) = ACTIVE_STATE.read() {
        if let Some(st) = guard.as_ref() {
            return Some(st.root_dir.join("settings.toml"));
        }
    }
    system_default_data_dir()
        .map(|d| d.join("settings.toml"))
        .or_else(legacy_system_settings_path)
}

/// Persists the chosen installation mode, creates the target folder, optionally copies saves if
/// moving from an existing directory, and updates runtime paths immediately.
pub fn set_install_mode(mode: InstallMode) -> Result<StorageState, String> {
    let previous = current_state();
    let new_root = resolve_root_for_mode(&mode);

    fs::create_dir_all(&new_root)
        .map_err(|e| format!("Cannot create installation folder '{}': {e}", new_root.display()))?;

    // Verify write access inside the chosen folder
    let probe = new_root.join(".blueorb_write_test");
    fs::write(&probe, b"ok")
        .map_err(|e| format!("Installation folder '{}' is not writable: {e}", new_root.display()))?;
    let _ = fs::remove_file(&probe);

    let serialized = serialize_mode(&mode);

    // For Portable mode, writing the pointer next to the exe is preferred so the folder stays self-contained
    let mut wrote_any_pointer = false;
    if let Some(local_ptr) = local_pointer_path() {
        if fs::write(&local_ptr, &serialized).is_ok() {
            wrote_any_pointer = true;
        } else if matches!(mode, InstallMode::Portable) {
            return Err(format!(
                "Cannot write portable marker next to the executable ({}). Choose Default or Custom folder instead.",
                local_ptr.display()
            ));
        }
    }
    if let Some(global_ptr) = global_pointer_path() {
        if let Some(parent) = global_ptr.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if fs::write(&global_ptr, &serialized).is_ok() {
            wrote_any_pointer = true;
        }
    }
    if !wrote_any_pointer {
        return Err("Could not save installation location preference.".to_owned());
    }

    // Safely copy existing saves (`user/`), `pokebank/`, `covers/`, `mods/`, and compiled `build/` if switching to a fresh folder
    if previous.root_dir != new_root {
        for sub in ["user", "pokebank", "covers", "mods", "build"] {
            let old_sub = previous.root_dir.join(sub);
            let new_sub = new_root.join(sub);
            if old_sub.is_dir() && !new_sub.exists() {
                let _ = copy_dir_recursive(&old_sub, &new_sub);
            }
        }
    }

    let next_state = StorageState {
        mode,
        root_dir: new_root,
        needs_first_run_prompt: false,
    };
    apply_runtime_state(&next_state);
    Ok(next_state)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let dst_path = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &dst_path)?;
        } else if ty.is_file() {
            fs::copy(entry.path(), dst_path)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_serialization_round_trips() {
        assert_eq!(parse_mode(&serialize_mode(&InstallMode::Portable)), Some(InstallMode::Portable));
        assert_eq!(parse_mode(&serialize_mode(&InstallMode::Default)), Some(InstallMode::Default));
        let custom = InstallMode::Custom(PathBuf::from("/tmp/BlueOrbCustom"));
        assert_eq!(parse_mode(&serialize_mode(&custom)), Some(custom));
        assert_eq!(parse_mode("custom:   "), None);
        assert_eq!(parse_mode("unknown"), None);
    }
}
