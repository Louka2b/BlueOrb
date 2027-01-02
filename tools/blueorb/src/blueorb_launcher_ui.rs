//! BlueOrb — Apple Dark Glass Cover-Art Launcher for Nintendo 3DS Pokémon Titles.
//!
//! Legal design:
//! - Zero copyrighted artwork is bundled in the repository or binary.
//! - Offline / initial state renders bespoke original procedural cover art per game.
//! - On the user's machine, 3DS boxart is fetched asynchronously from GameTDB's public
//!   cover database and cached locally under `<data_dir>/covers/`.
//! - Users can also drop custom `<TITLE_ID>.png` or `<TITLE_ID>.jpg` files in `<data_dir>/covers/`.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Layout, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, TextureHandle, Ui, Vec2,
};

use crate::controller_ui::{
    self, BORDER_STRONG, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::library::{Game, Library};
use crate::menus::Action;
use crate::recompile::{Job, Stage};
use crate::settings::Settings;
use crate::updater::UpdateStatus;

pub const TITLE_X: u64 = 0x0004_0000_0005_5D00;
pub const TITLE_Y: u64 = 0x0004_0000_0005_5E00;
pub const TITLE_OR: u64 = 0x0004_0000_0011_C400;
pub const TITLE_AS: u64 = 0x0004_0000_0011_C500;
pub const TITLE_SUN: u64 = 0x0004_0000_0016_4800;
pub const TITLE_MOON: u64 = 0x0004_0000_0017_5E00;
pub const TITLE_USUN: u64 = 0x0004_0000_001B_5000;
pub const TITLE_UMOON: u64 = 0x0004_0000_001B_5100;
pub const TITLE_PSMD: u64 = 0x0004_0000_0017_4600;
pub const TITLE_PSMD_EUR: u64 = 0x0004_0000_0017_4400;
pub const TITLE_PSMD_JPN: u64 = 0x0004_0000_0014_9B00;
pub const TITLE_BANK: u64 = 0x0004_0000_000C_9B00;
const POKEBANK_ICON_URL: &str = "https://www.pokepedia.fr/images/7/7c/Ic%C3%B4ne_Banque_Pok%C3%A9mon_HOME.png";
const POKEBANK_ICON_FALLBACK_URL: &str = "https://archives.bulbagarden.net/media/upload/f/f7/HOME_Bank_icon.png";

static GAME_SETTINGS_MODAL: OnceLock<Mutex<Option<(u64, u8)>>> = OnceLock::new();
static GB_RECOMP_MODAL: OnceLock<Mutex<Option<(u64, PathBuf, PathBuf)>>> = OnceLock::new();
static COVER_CACHE_GEN: AtomicU64 = AtomicU64::new(0);
static LAST_SEEN_COVER_GEN: AtomicU64 = AtomicU64::new(0);
/// Tracks `(program_id, compile_start_instant, baseline_done_after_cache)` for accurate ETA even on resumed builds.
static BUILD_ETA_STATE: OnceLock<Mutex<Option<(u64, std::time::Instant, usize)>>> = OnceLock::new();
static BANK_FOCUSED: AtomicBool = AtomicBool::new(false);
static SEMI_AOT_INFO_OPEN: AtomicBool = AtomicBool::new(false);
static PENDING_GAMEPAD_ACTIONS: OnceLock<Mutex<Vec<Action>>> = OnceLock::new();
static LAST_STICK_NAV: OnceLock<Mutex<Option<std::time::Instant>>> = OnceLock::new();

fn push_gamepad_action(action: Action) {
    if let Ok(mut q) = PENDING_GAMEPAD_ACTIONS.get_or_init(|| Mutex::new(Vec::new())).lock() {
        q.push(action);
    }
}

fn move_launcher_selection(settings: &mut Settings, dx: i32, dy: i32) {
    let ordered = sorted_launcher_games(settings, None);
    if ordered.is_empty() {
        return;
    }
    let total = ordered.len() as i32;
    let cols = 4i32;
    let cur_tid = active_selected_title(settings);
    let cur_idx = ordered
        .iter()
        .position(|g| g.title_id == cur_tid)
        .unwrap_or(0) as i32;
    let in_bank = BANK_FOCUSED.load(Ordering::Relaxed);

    if in_bank {
        if dy < 0 {
            BANK_FOCUSED.store(false, Ordering::Relaxed);
            let col = cur_idx % cols;
            let last_row = (total - 1) / cols;
            let next = (last_row * cols + col).min(total - 1) as usize;
            let spec = ordered[next];
            settings.selected_title_id = spec.title_id;
            settings.blueorb_rom = rom_for_title(settings, spec.title_id);
        }
        return;
    }

    let mut row = cur_idx / cols;
    let mut col = cur_idx % cols;
    let max_row = (total - 1) / cols;
    if dx != 0 {
        col = (col + dx).rem_euclid(cols);
    }
    if dy > 0 {
        if row >= max_row {
            BANK_FOCUSED.store(true, Ordering::Relaxed);
            return;
        }
        row += 1;
    } else if dy < 0 && row > 0 {
        row -= 1;
    }

    let next_idx = (row * cols + col).min(total - 1) as usize;
    if let Some(spec) = ordered.get(next_idx) {
        if settings.selected_title_id != spec.title_id {
            settings.selected_title_id = spec.title_id;
            settings.blueorb_rom = rom_for_title(settings, spec.title_id);
            settings.save();
        }
    }
}

/// Handles controller button presses while in the Launcher (`self.game.is_none()`).
pub fn handle_gamepad_button(
    button: gilrs::Button,
    settings: &mut Settings,
    settings_open: &mut bool,
    mods_open: &mut bool,
    feedback_open: &mut bool,
    install_loc_open: &mut bool,
) {
    use gilrs::Button;

    if crate::gb3d::is_gb3d_open() {
        let _ = crate::gb3d::handle_gamepad_button(button);
        return;
    }

    // B / Circle closes whichever modal is open
    if button == Button::East {
        if crate::pokebank::is_pokebank_open() {
            crate::pokebank::close_pokebank();
            return;
        }
        if let Ok(mut gm) = game_settings_modal().lock() {
            if gm.is_some() {
                *gm = None;
                return;
            }
        }
        if *mods_open {
            *mods_open = false;
            return;
        }
        if *settings_open {
            *settings_open = false;
            return;
        }
        if *feedback_open {
            *feedback_open = false;
            return;
        }
        if *install_loc_open {
            *install_loc_open = false;
            return;
        }
        return;
    }

    // L / R switch tabs in Per-Game Settings or flip PC Boxes in Pokémon Bank
    if button == Button::LeftTrigger || button == Button::RightTrigger {
        let delta = if button == Button::RightTrigger { 1 } else { -1 };
        if crate::pokebank::is_pokebank_open() {
            crate::pokebank::step_pokebank_box(delta);
            return;
        }
        if let Ok(mut gm) = game_settings_modal().lock() {
            if let Some((_, ref mut tab)) = *gm {
                *tab = if *tab == 0 { 1 } else { 0 };
                return;
            }
        }
    }

    // Ignore shelf navigation while a modal is open
    if *settings_open || *mods_open || *feedback_open || *install_loc_open || is_any_modal_open() {
        return;
    }

    match button {
        Button::DPadLeft => move_launcher_selection(settings, -1, 0),
        Button::DPadRight => move_launcher_selection(settings, 1, 0),
        Button::DPadUp => move_launcher_selection(settings, 0, -1),
        Button::DPadDown => move_launcher_selection(settings, 0, 1),
        Button::South => {
            let tid = active_selected_title(settings);
            let spec = spec_for_title(tid);
            if BANK_FOCUSED.load(Ordering::Relaxed) {
                let data_dir = crate::storage::active_data_dir()
                    .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
                crate::pokebank::open_pokebank(&data_dir, tid);
            } else if spec.wip {
                // WIP DS games are not launchable yet
            } else if is_gb_gen1_title(tid) {
                let data_dir = crate::storage::active_data_dir()
                    .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
                if let Some(rom) = rom_for_title(settings, tid) {
                    if crate::gb_recomp::is_compiled_at(tid, &rom, &data_dir) {
                        if crate::gb3d::open_gb3d(tid, spec.full_name, &rom, &data_dir).is_ok() {
                            push_gamepad_action(Action::Quit);
                        }
                    } else {
                        open_gb_recomp_prompt(tid, rom);
                    }
                } else if pick_gb_rom(settings, tid).is_some() {
                    push_gamepad_action(Action::Settings);
                }
            } else if is_gba_gen3_title(tid) {
                let data_dir = crate::storage::active_data_dir()
                    .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
                if let Some(rom) = rom_for_title(settings, tid) {
                    if crate::gba_recomp::is_compiled_at(tid, &rom, &data_dir) {
                        if crate::gba_recomp::launch_compiled(tid, spec.full_name, &rom, &data_dir).is_ok() {
                            push_gamepad_action(Action::Quit);
                        }
                    } else {
                        crate::gba_recomp::start_background_recompile(
                            tid,
                            spec.full_name.to_owned(),
                            rom,
                            data_dir.clone(),
                            data_dir,
                        );
                    }
                } else if pick_gba_rom(settings, tid).is_some() {
                    push_gamepad_action(Action::Settings);
                }
            } else if is_nds_gen45_title(tid) {
                let data_dir = crate::storage::active_data_dir()
                    .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
                if let Some(rom) = rom_for_title(settings, tid) {
                    if crate::nds_recomp::is_compiled_at(tid, &rom, &data_dir) {
                        if crate::nds_recomp::launch_compiled(tid, spec.full_name, &rom, &data_dir, &data_dir).is_ok() {
                            push_gamepad_action(Action::Quit);
                        }
                    } else {
                        crate::nds_recomp::start_background_recompile(
                            tid,
                            spec.full_name.to_owned(),
                            rom,
                            data_dir.clone(),
                            data_dir,
                        );
                    }
                } else if pick_nds_rom(settings, tid).is_some() {
                    push_gamepad_action(Action::Settings);
                }
            } else if let Some(rom) = rom_for_title(settings, tid) {
                push_gamepad_action(Action::Play(rom));
            } else {
                push_gamepad_action(Action::PickRomFile);
            }
        }
        Button::West => {
            // X / Square -> Per-Game Settings modal (same as right-click, playable games only)
            let tid = active_selected_title(settings);
            if !spec_for_title(tid).wip {
                BANK_FOCUSED.store(false, Ordering::Relaxed);
                if let Ok(mut gm) = game_settings_modal().lock() {
                    *gm = Some((tid, 0));
                }
            }
        }
        Button::North => {
            // Y / Triangle -> Mods Manager (GameBanana — 3DS games only)
            let tid = active_selected_title(settings);
            if !spec_for_title(tid).wip
                && !is_gb_gen1_title(tid)
                && !is_gba_gen3_title(tid)
                && !is_nds_gen45_title(tid)
            {
                *mods_open = true;
            }
        }
        Button::Start => {
            *settings_open = true;
        }
        _ => {}
    }
}

/// Handles Left Stick navigation in the Launcher with a smooth 200ms repeat cooldown.
pub fn handle_gamepad_stick(x: f32, y: f32, settings: &mut Settings, modal_open: bool) {
    if modal_open || is_any_modal_open() {
        return;
    }
    let dx = if x > 0.55 { 1 } else if x < -0.55 { -1 } else { 0 };
    // Circle pad +Y is UP, -Y is DOWN
    let dy = if y > 0.55 { -1 } else if y < -0.55 { 1 } else { 0 };
    if dx == 0 && dy == 0 {
        if let Ok(mut last) = LAST_STICK_NAV.get_or_init(|| Mutex::new(None)).lock() {
            *last = None;
        }
        return;
    }
    let now = std::time::Instant::now();
    if let Ok(mut last) = LAST_STICK_NAV.get_or_init(|| Mutex::new(None)).lock() {
        if last.is_some_and(|t| now.duration_since(t) < std::time::Duration::from_millis(200)) {
            return;
        }
        *last = Some(now);
    }
    move_launcher_selection(settings, dx, dy);
}

fn format_eta_secs(secs: u64, fr: bool) -> String {
    let s = secs.max(1);
    if s >= 60 {
        let m = s / 60;
        let rem = s % 60;
        if fr {
            format!("~{m}m {rem:02}s restantes")
        } else {
            format!("~{m}m {rem:02}s left")
        }
    } else if fr {
        format!("~{s}s restantes")
    } else {
        format!("~{s}s left")
    }
}

fn estimate_build_eta(program_id: u64, stage: &Stage, elapsed: std::time::Duration, fr: bool) -> Option<String> {
    let lock = BUILD_ETA_STATE.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().ok()?;
    match stage {
        Stage::Downloading(p) => {
            *guard = None;
            let f = *p as f64;
            if f > 0.03 && f < 0.995 && elapsed.as_secs_f64() >= 1.5 {
                let rem = elapsed.as_secs_f64() * (1.0 - f) / f;
                return Some(format_eta_secs(rem.round() as u64, fr));
            }
            None
        }
        Stage::Generating => {
            *guard = None;
            Some(if fr { "Estimation en cours…".to_owned() } else { "Estimating…".to_owned() })
        }
        Stage::Compiling { done, total } => {
            if *total == 0 || *done >= *total {
                return Some(format_eta_secs(4, fr));
            }
            let now = std::time::Instant::now();
            let (base_t, base_done) = match *guard {
                Some((pid, t, bd)) if pid == program_id && *done >= bd => (t, bd),
                _ => {
                    if *done > 0 {
                        *guard = Some((program_id, now, *done));
                    }
                    return Some(if fr { "Calcul ETA…".to_owned() } else { "Calculating ETA…".to_owned() });
                }
            };
            let delta_done = done.saturating_sub(base_done);
            let dt = now.duration_since(base_t).as_secs_f64();
            if delta_done >= 2 && dt >= 1.5 {
                let rate = delta_done as f64 / dt;
                let rem = ((*total - *done) as f64 / rate) + 4.0;
                Some(format_eta_secs(rem.round() as u64, fr))
            } else {
                Some(if fr { "Calcul ETA…".to_owned() } else { "Calculating ETA…".to_owned() })
            }
        }
        Stage::Installing => {
            *guard = None;
            Some(format_eta_secs(4, fr))
        }
        Stage::Done | Stage::Failed(_) => {
            *guard = None;
            None
        }
    }
}

fn game_settings_modal() -> &'static Mutex<Option<(u64, u8)>> {
    GAME_SETTINGS_MODAL.get_or_init(|| Mutex::new(None))
}

pub fn is_gb_gen1_title(title_id: u64) -> bool {
    matches!(
        title_id,
        0xFFFF_0001_0000_0001..=0xFFFF_0001_0000_0004
            | 0xFFFF_0002_0000_0001..=0xFFFF_0002_0000_0003
            | 0xFFFF_0099_0000_000F // Pokémon Trading Card Game (GBC)
    )
}

pub fn is_gba_gen3_title(title_id: u64) -> bool {
    crate::gba_recomp::is_gba_title(title_id)
}

pub fn is_nds_gen45_title(title_id: u64) -> bool {
    crate::nds_recomp::is_nds_title(title_id)
}

pub fn verify_handheld_rom_for_title(path: &Path, expected_title_id: u64) -> Result<(), String> {
    let exp_spec = spec_for_title(expected_title_id);
    match identify_handheld_rom_strict(path) {
        Some(detected) if detected == expected_title_id => Ok(()),
        Some(detected) => {
            let det_spec = spec_for_title(detected);
            Err(format!(
                "Wrong ROM selected!\n\nThis file is {} ({}), but the selected game is {}.\n\nPlease select a valid {} ROM.",
                det_spec.full_name, det_spec.generation, exp_spec.full_name, exp_spec.full_name
            ))
        }
        None => Err(format!(
            "Unrecognized or invalid ROM!\n\nThe selected file does not match {} ({}).\n\nPlease select a valid, uncorrupted {} ROM.",
            exp_spec.full_name, exp_spec.generation, exp_spec.full_name
        )),
    }
}

pub fn pick_gba_rom(settings: &mut Settings, title_id: u64) -> Option<PathBuf> {
    let exp_spec = spec_for_title(title_id);
    let path = rfd::FileDialog::new()
        .set_title(format!("Select {} ROM (.gba)", exp_spec.full_name))
        .add_filter("Game Boy Advance ROM", &["gba", "GBA"])
        .pick_file()?;
    if let Err(msg) = verify_handheld_rom_for_title(&path, title_id) {
        let _ = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Warning)
            .set_title("BlueOrb — Wrong ROM")
            .set_description(&msg)
            .set_buttons(rfd::MessageButtons::Ok)
            .show();
        return None;
    }
    settings
        .blueorb_library_roms
        .insert(title_key(title_id), path.clone());
    settings.save();
    Some(path)
}

pub fn pick_nds_rom(settings: &mut Settings, title_id: u64) -> Option<PathBuf> {
    let exp_spec = spec_for_title(title_id);
    let path = rfd::FileDialog::new()
        .set_title(format!("Select {} ROM (.nds)", exp_spec.full_name))
        .add_filter("Nintendo DS ROM", &["nds", "NDS"])
        .pick_file()?;
    if let Err(msg) = verify_handheld_rom_for_title(&path, title_id) {
        let _ = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Warning)
            .set_title("BlueOrb — Wrong ROM")
            .set_description(&msg)
            .set_buttons(rfd::MessageButtons::Ok)
            .show();
        return None;
    }
    settings
        .blueorb_library_roms
        .insert(title_key(title_id), path.clone());
    settings.save();
    Some(path)
}

/// Strictly identifies a `.gb`, `.gbc`, `.gba`, or `.nds` ROM's BlueOrb Title ID from its
/// internal cartridge header across all regions (USA/EUR/JPN/FR/DE/ES/IT/KR). Returns `None`
/// if the file is not one of BlueOrb's supported Pokémon titles.
pub fn identify_handheld_rom_strict(path: &Path) -> Option<u64> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())?
        .to_ascii_lowercase();
    if ext == "nds" {
        let mut f = fs::File::open(path).ok()?;
        let mut hdr = [0u8; 32];
        std::io::Read::read_exact(&mut f, &mut hdr).ok()?;
        let code = String::from_utf8_lossy(&hdr[0x0C..0x10]).to_ascii_uppercase();
        if code.starts_with("ADA") {
            return Some(crate::nds_recomp::TITLE_NDS_DIAMOND);
        }
        if code.starts_with("APA") {
            return Some(crate::nds_recomp::TITLE_NDS_PEARL);
        }
        if code.starts_with("CPU") {
            return Some(crate::nds_recomp::TITLE_NDS_PLATINUM);
        }
        if code.starts_with("IPK") {
            return Some(crate::nds_recomp::TITLE_NDS_HEARTGOLD);
        }
        if code.starts_with("IPG") {
            return Some(crate::nds_recomp::TITLE_NDS_SOULSILVER);
        }
        if code.starts_with("IRB") {
            return Some(crate::nds_recomp::TITLE_NDS_BLACK);
        }
        if code.starts_with("IRA") {
            return Some(crate::nds_recomp::TITLE_NDS_WHITE);
        }
        if code.starts_with("IRE") {
            return Some(crate::nds_recomp::TITLE_NDS_BLACK2);
        }
        if code.starts_with("IRD") {
            return Some(crate::nds_recomp::TITLE_NDS_WHITE2);
        }
        return None;
    }
    if ext == "gba" {
        let mut f = fs::File::open(path).ok()?;
        let mut hdr = [0u8; 0xB0];
        std::io::Read::read_exact(&mut f, &mut hdr).ok()?;
        let title = String::from_utf8_lossy(&hdr[0xA0..0xAC]).to_ascii_uppercase();
        let code = String::from_utf8_lossy(&hdr[0xAC..0xB0]).to_ascii_uppercase();
        if code.starts_with("AXV") || title.contains("POKEMON RUBY") {
            return Some(0xFFFF_0003_0000_0001);
        }
        if code.starts_with("AXP") || title.contains("POKEMON SAPP") {
            return Some(0xFFFF_0003_0000_0002);
        }
        if code.starts_with("BPR") || title.contains("POKEMON FIRE") {
            return Some(0xFFFF_0003_0000_0003);
        }
        if code.starts_with("BPG") || title.contains("POKEMON LEAF") {
            return Some(0xFFFF_0003_0000_0004);
        }
        if code.starts_with("BPE") || title.contains("POKEMON EMER") {
            return Some(0xFFFF_0003_0000_0005);
        }
        if code.starts_with("B24") || (title.contains("POKE") && title.contains("DUNGEON")) {
            return Some(0xFFFF_0099_0000_0007);
        }
        if code.starts_with("BPP") || (title.contains("POKE") && title.contains("PINBALL")) {
            return Some(0xFFFF_0099_0000_000E);
        }
        return None;
    }
    if ext == "gb" || ext == "gbc" {
        let mut f = fs::File::open(path).ok()?;
        let mut hdr = [0u8; 0x150];
        std::io::Read::read_exact(&mut f, &mut hdr).ok()?;
        let title = String::from_utf8_lossy(&hdr[0x134..0x144]).to_ascii_uppercase();
        if title.contains("POKECARD") || title.contains("POKEMON CARD") || title.contains("POKE CARD") {
            return Some(0xFFFF_0099_0000_000F);
        }
        if title.contains("CRYSTAL") || title.contains("CRISTAL") || title.contains("XTAL") {
            return Some(0xFFFF_0002_0000_0003);
        }
        if title.contains("_GLD") || title.contains("POKEMON GOLD") || title.contains("POKEMON OR") {
            return Some(0xFFFF_0002_0000_0001);
        }
        if title.contains("_SLV") || title.contains("POKEMON SILV") || title.contains("POKEMON ARG") {
            return Some(0xFFFF_0002_0000_0002);
        }
        if title.contains("YELLOW") || title.contains("JAUNE") || title.contains("PIKACHU") {
            return Some(0xFFFF_0001_0000_0004);
        }
        if title.contains("GREEN") || title.contains("MIDORI") || title.contains("POKEMON VERT") {
            return Some(0xFFFF_0001_0000_0002);
        }
        if title.contains("BLUE") || title.contains("BLEU") {
            return Some(0xFFFF_0001_0000_0003);
        }
        if title.contains("POKEMON RED") || title.contains("PM_RED") || title.contains("ROUGE") {
            return Some(0xFFFF_0001_0000_0001);
        }
        return None;
    }
    None
}

/// Auto-detects a dropped `.gb`, `.gbc`, `.gba`, or `.nds` ROM's BlueOrb Title ID strictly
/// from its internal cartridge header.
pub fn detect_handheld_rom_title(path: &Path, _fallback_selected: u64) -> Option<u64> {
    identify_handheld_rom_strict(path)
}

pub fn pick_gb_rom(settings: &mut Settings, title_id: u64) -> Option<PathBuf> {
    let exp_spec = spec_for_title(title_id);
    let path = rfd::FileDialog::new()
        .set_title(format!("Select {} ROM (.gb / .gbc)", exp_spec.full_name))
        .add_filter("Game Boy ROM", &["gb", "gbc", "GB", "GBC"])
        .pick_file()?;
    if let Err(msg) = verify_handheld_rom_for_title(&path, title_id) {
        let _ = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Warning)
            .set_title("BlueOrb — Wrong ROM")
            .set_description(&msg)
            .set_buttons(rfd::MessageButtons::Ok)
            .show();
        return None;
    }
    settings
        .blueorb_library_roms
        .insert(title_key(title_id), path.clone());
    settings.save();
    Some(path)
}

fn gb_recomp_modal() -> &'static Mutex<Option<(u64, PathBuf, PathBuf)>> {
    GB_RECOMP_MODAL.get_or_init(|| Mutex::new(None))
}

fn open_gb_recomp_prompt(title_id: u64, rom_path: PathBuf) {
    let default_dir = crate::storage::active_data_dir()
        .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
    if let Ok(mut g) = gb_recomp_modal().lock() {
        *g = Some((title_id, rom_path, default_dir));
    }
}

pub fn is_any_modal_open() -> bool {
    let game_open = game_settings_modal().lock().ok().is_some_and(|g| g.is_some());
    let gb_prompt_open = gb_recomp_modal().lock().ok().is_some_and(|g| g.is_some());
    game_open
        || gb_prompt_open
        || SEMI_AOT_INFO_OPEN.load(Ordering::Relaxed)
        || crate::pokebank::is_pokebank_open()
        || crate::gb3d::is_gb3d_open()
}

#[derive(Debug, Clone, Copy)]
pub struct PokemonTitleSpec {
    pub title_id: u64,
    pub short_name: &'static str,
    pub full_name: &'static str,
    pub generation: &'static str,
    pub emblem_letter: &'static str,
    pub accent: Color32,
    pub grad_top: Color32,
    pub grad_bottom: Color32,
    pub gametdb_code: &'static str,
    pub gamebanana_id: u64,
    pub wip: bool,
}

impl PokemonTitleSpec {
    #[inline]
    pub fn is_beta(&self) -> bool {
        is_nds_gen45_title(self.title_id)
    }
}

pub const POKEMON_3DS_GAMES: [PokemonTitleSpec; 8] = [
    PokemonTitleSpec {
        title_id: TITLE_AS,
        short_name: "Alpha Sapphire",
        full_name: "Pokémon Alpha Sapphire",
        generation: "Gen 6 · Hoenn",
        emblem_letter: "AS",
        accent: Color32::from_rgb(30, 144, 255),
        grad_top: Color32::from_rgb(14, 72, 146),
        grad_bottom: Color32::from_rgb(8, 24, 58),
        gametdb_code: "ECLA",
        gamebanana_id: 5877,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: TITLE_OR,
        short_name: "Omega Ruby",
        full_name: "Pokémon Omega Ruby",
        generation: "Gen 6 · Hoenn",
        emblem_letter: "OR",
        accent: Color32::from_rgb(238, 72, 62),
        grad_top: Color32::from_rgb(148, 34, 24),
        grad_bottom: Color32::from_rgb(52, 12, 12),
        gametdb_code: "ECRA",
        gamebanana_id: 5877,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: TITLE_X,
        short_name: "Pokémon X",
        full_name: "Pokémon X",
        generation: "Gen 6 · Kalos",
        emblem_letter: "X",
        accent: Color32::from_rgb(28, 146, 255),
        grad_top: Color32::from_rgb(16, 66, 138),
        grad_bottom: Color32::from_rgb(8, 22, 54),
        gametdb_code: "EKJA",
        gamebanana_id: 7496,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: TITLE_Y,
        short_name: "Pokémon Y",
        full_name: "Pokémon Y",
        generation: "Gen 6 · Kalos",
        emblem_letter: "Y",
        accent: Color32::from_rgb(255, 69, 58),
        grad_top: Color32::from_rgb(138, 24, 34),
        grad_bottom: Color32::from_rgb(48, 10, 18),
        gametdb_code: "EK2A",
        gamebanana_id: 7496,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: TITLE_SUN,
        short_name: "Pokémon Sun",
        full_name: "Pokémon Sun",
        generation: "Gen 7 · Alola",
        emblem_letter: "S",
        accent: Color32::from_rgb(255, 159, 10),
        grad_top: Color32::from_rgb(162, 84, 14),
        grad_bottom: Color32::from_rgb(56, 24, 8),
        gametdb_code: "BNDA",
        gamebanana_id: 5897,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: TITLE_MOON,
        short_name: "Pokémon Moon",
        full_name: "Pokémon Moon",
        generation: "Gen 7 · Alola",
        emblem_letter: "M",
        accent: Color32::from_rgb(108, 106, 255),
        grad_top: Color32::from_rgb(46, 38, 128),
        grad_bottom: Color32::from_rgb(16, 14, 48),
        gametdb_code: "BNEA",
        gamebanana_id: 5897,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: TITLE_USUN,
        short_name: "Ultra Sun",
        full_name: "Pokémon Ultra Sun",
        generation: "Gen 7 · Alola",
        emblem_letter: "US",
        accent: Color32::from_rgb(255, 204, 0),
        grad_top: Color32::from_rgb(164, 112, 12),
        grad_bottom: Color32::from_rgb(58, 30, 10),
        gametdb_code: "A2AA",
        gamebanana_id: 6192,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: TITLE_UMOON,
        short_name: "Ultra Moon",
        full_name: "Pokémon Ultra Moon",
        generation: "Gen 7 · Alola",
        emblem_letter: "UM",
        accent: Color32::from_rgb(191, 90, 242),
        grad_top: Color32::from_rgb(92, 30, 134),
        grad_bottom: Color32::from_rgb(28, 10, 48),
        gametdb_code: "A2BA",
        gamebanana_id: 6192,
        wip: false,
    },
];

pub const LAUNCHER_WIP_GAMES: [PokemonTitleSpec; 37] = [
    // Gen 1 · Kanto (Game Boy) — includes original JP Green
    PokemonTitleSpec {
        title_id: 0xFFFF_0001_0000_0001,
        short_name: "Pokémon Red",
        full_name: "Pokémon Red Version",
        generation: "Gen 1 · Kanto (GB)",
        emblem_letter: "R",
        accent: Color32::from_rgb(235, 64, 52),
        grad_top: Color32::from_rgb(138, 28, 24),
        grad_bottom: Color32::from_rgb(48, 12, 12),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0001_0000_0002,
        short_name: "Pokémon Green",
        full_name: "Pokémon Green Version (JP)",
        generation: "Gen 1 · Kanto (GB)",
        emblem_letter: "G",
        accent: Color32::from_rgb(66, 194, 98),
        grad_top: Color32::from_rgb(22, 102, 52),
        grad_bottom: Color32::from_rgb(10, 38, 22),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0001_0000_0003,
        short_name: "Pokémon Blue",
        full_name: "Pokémon Blue Version",
        generation: "Gen 1 · Kanto (GB)",
        emblem_letter: "B",
        accent: Color32::from_rgb(46, 134, 242),
        grad_top: Color32::from_rgb(20, 68, 142),
        grad_bottom: Color32::from_rgb(8, 24, 54),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0001_0000_0004,
        short_name: "Pokémon Yellow",
        full_name: "Pokémon Yellow Version",
        generation: "Gen 1 · Kanto (GB)",
        emblem_letter: "Y",
        accent: Color32::from_rgb(248, 204, 34),
        grad_top: Color32::from_rgb(148, 114, 14),
        grad_bottom: Color32::from_rgb(56, 40, 8),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: false,
    },
    // Gen 2 · Johto (Game Boy Color)
    PokemonTitleSpec {
        title_id: 0xFFFF_0002_0000_0001,
        short_name: "Pokémon Gold",
        full_name: "Pokémon Gold Version",
        generation: "Gen 2 · Johto (GBC)",
        emblem_letter: "GD",
        accent: Color32::from_rgb(228, 182, 54),
        grad_top: Color32::from_rgb(134, 98, 20),
        grad_bottom: Color32::from_rgb(48, 32, 10),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0002_0000_0002,
        short_name: "Pokémon Silver",
        full_name: "Pokémon Silver Version",
        generation: "Gen 2 · Johto (GBC)",
        emblem_letter: "SV",
        accent: Color32::from_rgb(174, 192, 214),
        grad_top: Color32::from_rgb(76, 92, 116),
        grad_bottom: Color32::from_rgb(26, 32, 44),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0002_0000_0003,
        short_name: "Pokémon Crystal",
        full_name: "Pokémon Crystal Version",
        generation: "Gen 2 · Johto (GBC)",
        emblem_letter: "CR",
        accent: Color32::from_rgb(72, 204, 236),
        grad_top: Color32::from_rgb(24, 104, 138),
        grad_bottom: Color32::from_rgb(12, 36, 56),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: false,
    },
    // Gen 3 · Hoenn / Kanto (GBA — BETA)
    PokemonTitleSpec {
        title_id: 0xFFFF_0003_0000_0001,
        short_name: "Pokémon Ruby",
        full_name: "Pokémon Ruby Version",
        generation: "Gen 3 · Hoenn (GBA)",
        emblem_letter: "RB",
        accent: Color32::from_rgb(220, 56, 62),
        grad_top: Color32::from_rgb(132, 24, 30),
        grad_bottom: Color32::from_rgb(48, 10, 14),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0003_0000_0002,
        short_name: "Pokémon Sapphire",
        full_name: "Pokémon Sapphire Version",
        generation: "Gen 3 · Hoenn (GBA)",
        emblem_letter: "SP",
        accent: Color32::from_rgb(42, 114, 232),
        grad_top: Color32::from_rgb(18, 56, 136),
        grad_bottom: Color32::from_rgb(8, 22, 54),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0003_0000_0003,
        short_name: "FireRed",
        full_name: "Pokémon FireRed Version",
        generation: "Gen 3 · Kanto (GBA)",
        emblem_letter: "FR",
        accent: Color32::from_rgb(252, 104, 42),
        grad_top: Color32::from_rgb(154, 48, 16),
        grad_bottom: Color32::from_rgb(56, 18, 8),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0003_0000_0004,
        short_name: "LeafGreen",
        full_name: "Pokémon LeafGreen Version",
        generation: "Gen 3 · Kanto (GBA)",
        emblem_letter: "LG",
        accent: Color32::from_rgb(92, 206, 98),
        grad_top: Color32::from_rgb(38, 118, 42),
        grad_bottom: Color32::from_rgb(16, 46, 18),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0003_0000_0005,
        short_name: "Emerald",
        full_name: "Pokémon Emerald Version",
        generation: "Gen 3 · Hoenn (GBA)",
        emblem_letter: "EM",
        accent: Color32::from_rgb(44, 212, 142),
        grad_top: Color32::from_rgb(16, 112, 74),
        grad_bottom: Color32::from_rgb(8, 42, 30),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: false,
    },
    // Gen 4 · Sinnoh / Johto (Nintendo DS — WIP)
    PokemonTitleSpec {
        title_id: 0xFFFF_0004_0000_0001,
        short_name: "Diamond",
        full_name: "Pokémon Diamond Version",
        generation: "Gen 4 · Sinnoh (DS)",
        emblem_letter: "DP",
        accent: Color32::from_rgb(108, 168, 246),
        grad_top: Color32::from_rgb(42, 78, 142),
        grad_bottom: Color32::from_rgb(16, 28, 56),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0004_0000_0002,
        short_name: "Pearl",
        full_name: "Pokémon Pearl Version",
        generation: "Gen 4 · Sinnoh (DS)",
        emblem_letter: "PR",
        accent: Color32::from_rgb(232, 138, 198),
        grad_top: Color32::from_rgb(122, 56, 102),
        grad_bottom: Color32::from_rgb(44, 20, 42),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0004_0000_0003,
        short_name: "Platinum",
        full_name: "Pokémon Platinum Version",
        generation: "Gen 4 · Sinnoh (DS)",
        emblem_letter: "PT",
        accent: Color32::from_rgb(156, 164, 182),
        grad_top: Color32::from_rgb(72, 76, 92),
        grad_bottom: Color32::from_rgb(24, 26, 36),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0004_0000_0004,
        short_name: "HeartGold",
        full_name: "Pokémon HeartGold Version",
        generation: "Gen 4 · Johto (DS)",
        emblem_letter: "HG",
        accent: Color32::from_rgb(236, 192, 68),
        grad_top: Color32::from_rgb(138, 98, 22),
        grad_bottom: Color32::from_rgb(52, 34, 10),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0004_0000_0005,
        short_name: "SoulSilver",
        full_name: "Pokémon SoulSilver Version",
        generation: "Gen 4 · Johto (DS)",
        emblem_letter: "SS",
        accent: Color32::from_rgb(168, 198, 232),
        grad_top: Color32::from_rgb(66, 92, 128),
        grad_bottom: Color32::from_rgb(22, 32, 48),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: false,
    },
    // Gen 5 · Unova (Nintendo DS — WIP)
    PokemonTitleSpec {
        title_id: 0xFFFF_0005_0000_0001,
        short_name: "Pokémon Black",
        full_name: "Pokémon Black Version",
        generation: "Gen 5 · Unova (DS)",
        emblem_letter: "BK",
        accent: Color32::from_rgb(142, 152, 174),
        grad_top: Color32::from_rgb(44, 48, 60),
        grad_bottom: Color32::from_rgb(12, 14, 20),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0005_0000_0002,
        short_name: "Pokémon White",
        full_name: "Pokémon White Version",
        generation: "Gen 5 · Unova (DS)",
        emblem_letter: "WH",
        accent: Color32::from_rgb(222, 230, 242),
        grad_top: Color32::from_rgb(104, 114, 132),
        grad_bottom: Color32::from_rgb(38, 44, 56),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0005_0000_0003,
        short_name: "Black 2",
        full_name: "Pokémon Black Version 2",
        generation: "Gen 5 · Unova (DS)",
        emblem_letter: "B2",
        accent: Color32::from_rgb(96, 176, 248),
        grad_top: Color32::from_rgb(34, 54, 82),
        grad_bottom: Color32::from_rgb(12, 18, 30),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0005_0000_0004,
        short_name: "White 2",
        full_name: "Pokémon White Version 2",
        generation: "Gen 5 · Unova (DS)",
        emblem_letter: "W2",
        accent: Color32::from_rgb(244, 128, 108),
        grad_top: Color32::from_rgb(112, 58, 56),
        grad_bottom: Color32::from_rgb(42, 22, 26),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: false,
    },
    // Side Games · Coming Soon (GameCube / N64 / Wii / GBA / DS / 3DS / GBC)
    PokemonTitleSpec {
        title_id: 0xFFFF_0099_0000_0001,
        short_name: "Colosseum",
        full_name: "Pokémon Colosseum",
        generation: "Side Game · Orre (GameCube)",
        emblem_letter: "CL",
        accent: Color32::from_rgb(138, 92, 236),
        grad_top: Color32::from_rgb(66, 36, 128),
        grad_bottom: Color32::from_rgb(20, 12, 42),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: true,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0099_0000_0002,
        short_name: "XD: Gale of Darkness",
        full_name: "Pokémon XD: Gale of Darkness",
        generation: "Side Game · Orre (GameCube)",
        emblem_letter: "XD",
        accent: Color32::from_rgb(164, 72, 224),
        grad_top: Color32::from_rgb(76, 26, 112),
        grad_bottom: Color32::from_rgb(22, 10, 36),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: true,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0099_0000_0003,
        short_name: "Stadium",
        full_name: "Pokémon Stadium",
        generation: "Side Game · N64",
        emblem_letter: "S1",
        accent: Color32::from_rgb(236, 86, 68),
        grad_top: Color32::from_rgb(124, 38, 32),
        grad_bottom: Color32::from_rgb(38, 14, 16),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: true,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0099_0000_0004,
        short_name: "Stadium 2",
        full_name: "Pokémon Stadium 2",
        generation: "Side Game · N64",
        emblem_letter: "S2",
        accent: Color32::from_rgb(238, 188, 66),
        grad_top: Color32::from_rgb(126, 94, 24),
        grad_bottom: Color32::from_rgb(42, 30, 12),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: true,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0099_0000_0005,
        short_name: "Pokémon Snap",
        full_name: "Pokémon Snap",
        generation: "Side Game · N64",
        emblem_letter: "SN",
        accent: Color32::from_rgb(84, 198, 246),
        grad_top: Color32::from_rgb(32, 96, 134),
        grad_bottom: Color32::from_rgb(12, 34, 52),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: true,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0099_0000_0006,
        short_name: "Battle Revolution",
        full_name: "Pokémon Battle Revolution",
        generation: "Side Game · Wii",
        emblem_letter: "BR",
        accent: Color32::from_rgb(76, 164, 246),
        grad_top: Color32::from_rgb(28, 74, 138),
        grad_bottom: Color32::from_rgb(10, 26, 54),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: true,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0099_0000_0007,
        short_name: "Mystery Dungeon Red",
        full_name: "Pokémon Mystery Dungeon: Red Rescue Team",
        generation: "Side Game · GBA",
        emblem_letter: "MR",
        accent: Color32::from_rgb(232, 88, 76),
        grad_top: Color32::from_rgb(134, 40, 32),
        grad_bottom: Color32::from_rgb(46, 14, 12),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0099_0000_0008,
        short_name: "Explorers of Sky",
        full_name: "Pokémon Mystery Dungeon: Explorers of Sky",
        generation: "Side Game · DS",
        emblem_letter: "ES",
        accent: Color32::from_rgb(92, 194, 242),
        grad_top: Color32::from_rgb(32, 92, 134),
        grad_bottom: Color32::from_rgb(12, 34, 54),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: true,
    },
    PokemonTitleSpec {
        title_id: TITLE_PSMD,
        short_name: "Super Mystery Dungeon",
        full_name: "Pokémon Super Mystery Dungeon",
        generation: "Side Game · 3DS",
        emblem_letter: "SM",
        accent: Color32::from_rgb(110, 174, 250),
        grad_top: Color32::from_rgb(42, 76, 136),
        grad_bottom: Color32::from_rgb(16, 28, 56),
        gametdb_code: "BPXE",
        gamebanana_id: 0,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0099_0000_000A,
        short_name: "Pokémon Ranger",
        full_name: "Pokémon Ranger",
        generation: "Side Game · DS",
        emblem_letter: "R1",
        accent: Color32::from_rgb(236, 98, 72),
        grad_top: Color32::from_rgb(132, 46, 32),
        grad_bottom: Color32::from_rgb(48, 16, 12),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: true,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0099_0000_000B,
        short_name: "Shadows of Almia",
        full_name: "Pokémon Ranger: Shadows of Almia",
        generation: "Side Game · DS",
        emblem_letter: "R2",
        accent: Color32::from_rgb(76, 148, 236),
        grad_top: Color32::from_rgb(30, 66, 126),
        grad_bottom: Color32::from_rgb(12, 24, 48),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: true,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0099_0000_000C,
        short_name: "Guardian Signs",
        full_name: "Pokémon Ranger: Guardian Signs",
        generation: "Side Game · DS",
        emblem_letter: "R3",
        accent: Color32::from_rgb(242, 168, 58),
        grad_top: Color32::from_rgb(132, 82, 20),
        grad_bottom: Color32::from_rgb(48, 28, 10),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: true,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0099_0000_000D,
        short_name: "Conquest",
        full_name: "Pokémon Conquest",
        generation: "Side Game · DS",
        emblem_letter: "CQ",
        accent: Color32::from_rgb(220, 142, 68),
        grad_top: Color32::from_rgb(112, 58, 26),
        grad_bottom: Color32::from_rgb(40, 20, 10),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: true,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0099_0000_000E,
        short_name: "Pinball R&S",
        full_name: "Pokémon Pinball: Ruby & Sapphire",
        generation: "Side Game · GBA",
        emblem_letter: "PB",
        accent: Color32::from_rgb(228, 74, 96),
        grad_top: Color32::from_rgb(128, 32, 50),
        grad_bottom: Color32::from_rgb(46, 12, 22),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0099_0000_000F,
        short_name: "Trading Card Game",
        full_name: "Pokémon Trading Card Game",
        generation: "Side Game · GBC",
        emblem_letter: "TC",
        accent: Color32::from_rgb(246, 198, 54),
        grad_top: Color32::from_rgb(138, 104, 18),
        grad_bottom: Color32::from_rgb(48, 36, 8),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: false,
    },
    PokemonTitleSpec {
        title_id: 0xFFFF_0099_0000_0010,
        short_name: "PokéPark Wii",
        full_name: "PokéPark Wii: Pikachu's Adventure",
        generation: "Side Game · Wii",
        emblem_letter: "PP",
        accent: Color32::from_rgb(104, 212, 92),
        grad_top: Color32::from_rgb(42, 118, 38),
        grad_bottom: Color32::from_rgb(16, 46, 14),
        gametdb_code: "",
        gamebanana_id: 0,
        wip: true,
    },
];

/// Chronological original release order across all 45 games (1996 Red/Green .. 2017 Ultra Sun/Ultra Moon).
pub fn release_order(title_id: u64) -> u16 {
    match title_id {
        // 1996
        0xFFFF_0001_0000_0001 => 1,  // Red (Feb 1996)
        0xFFFF_0001_0000_0002 => 2,  // Green (Feb 1996)
        0xFFFF_0001_0000_0003 => 3,  // Blue (Oct 1996)
        // 1998
        0xFFFF_0001_0000_0004 => 4,  // Yellow (Sep 1998)
        0xFFFF_0099_0000_000F => 5,  // Trading Card Game (Dec 1998)
        // 1999
        0xFFFF_0099_0000_0005 => 6,  // Pokémon Snap (Mar 1999)
        0xFFFF_0099_0000_0003 => 7,  // Pokémon Stadium (Apr 1999)
        0xFFFF_0002_0000_0001 => 8,  // Gold (Nov 1999)
        0xFFFF_0002_0000_0002 => 9,  // Silver (Nov 1999)
        // 2000
        0xFFFF_0002_0000_0003 => 10, // Crystal (Dec 2000)
        0xFFFF_0099_0000_0004 => 11, // Pokémon Stadium 2 (Dec 2000)
        // 2002
        0xFFFF_0003_0000_0001 => 12, // Ruby (Nov 2002)
        0xFFFF_0003_0000_0002 => 13, // Sapphire (Nov 2002)
        // 2003
        0xFFFF_0099_0000_000E => 14, // Pinball: Ruby & Sapphire (Jul 2003)
        0xFFFF_0099_0000_0001 => 15, // Pokémon Colosseum (Nov 2003)
        // 2004
        0xFFFF_0003_0000_0003 => 16, // FireRed (Jan 2004)
        0xFFFF_0003_0000_0004 => 17, // LeafGreen (Jan 2004)
        0xFFFF_0003_0000_0005 => 18, // Emerald (Sep 2004)
        // 2005
        0xFFFF_0099_0000_0002 => 19, // Pokémon XD: Gale of Darkness (Aug 2005)
        0xFFFF_0099_0000_0007 => 20, // Mystery Dungeon: Red Rescue Team (Nov 2005)
        // 2006
        0xFFFF_0099_0000_000A => 21, // Pokémon Ranger (Mar 2006)
        0xFFFF_0004_0000_0001 => 22, // Diamond (Sep 2006)
        0xFFFF_0004_0000_0002 => 23, // Pearl (Sep 2006)
        0xFFFF_0099_0000_0006 => 24, // Battle Revolution (Dec 2006)
        // 2008
        0xFFFF_0099_0000_000B => 25, // Ranger: Shadows of Almia (Mar 2008)
        0xFFFF_0004_0000_0003 => 26, // Platinum (Sep 2008)
        // 2009
        0xFFFF_0099_0000_0008 => 27, // Mystery Dungeon: Explorers of Sky (Apr 2009)
        0xFFFF_0004_0000_0004 => 28, // HeartGold (Sep 2009)
        0xFFFF_0004_0000_0005 => 29, // SoulSilver (Sep 2009)
        0xFFFF_0099_0000_0010 => 30, // PokéPark Wii (Dec 2009)
        // 2010
        0xFFFF_0099_0000_000C => 31, // Ranger: Guardian Signs (Mar 2010)
        0xFFFF_0005_0000_0001 => 32, // Black (Sep 2010)
        0xFFFF_0005_0000_0002 => 33, // White (Sep 2010)
        // 2012
        0xFFFF_0099_0000_000D => 34, // Pokémon Conquest (Mar 2012)
        0xFFFF_0005_0000_0003 => 35, // Black 2 (Jun 2012)
        0xFFFF_0005_0000_0004 => 36, // White 2 (Jun 2012)
        // 2013
        TITLE_X => 37,               // X (Oct 2013)
        TITLE_Y => 38,               // Y (Oct 2013)
        // 2014
        TITLE_OR => 39,              // Omega Ruby (Nov 2014)
        TITLE_AS => 40,              // Alpha Sapphire (Nov 2014)
        // 2015
        TITLE_PSMD | TITLE_PSMD_EUR | TITLE_PSMD_JPN => 41, // Super Mystery Dungeon (Sep 2015)
        // 2016
        TITLE_SUN => 42,             // Sun (Nov 2016)
        TITLE_MOON => 43,            // Moon (Nov 2016)
        // 2017
        TITLE_USUN => 44,            // Ultra Sun (Nov 2017)
        TITLE_UMOON => 45,           // Ultra Moon (Nov 2017)
        _ => 999,
    }
}

/// Returns all launcher games sorted so ready-to-play games appear first,
/// and strictly by chronological release order within each tier.
pub fn sorted_launcher_games(
    settings: &Settings,
    library: Option<&Library>,
) -> Vec<&'static PokemonTitleSpec> {
    let data_dir = crate::storage::active_data_dir()
        .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
    let mut entries: Vec<(u8, u16, &'static PokemonTitleSpec)> = POKEMON_3DS_GAMES
        .iter()
        .chain(LAUNCHER_WIP_GAMES.iter())
        .map(|spec| {
            let tier = if spec.wip {
                3u8
            } else if is_gb_gen1_title(spec.title_id) {
                if let Some(rom) = rom_for_title(settings, spec.title_id) {
                    if crate::gb_recomp::is_compiled_at(spec.title_id, &rom, &data_dir) {
                        0u8
                    } else {
                        1u8
                    }
                } else {
                    2u8
                }
            } else if is_gba_gen3_title(spec.title_id) {
                if let Some(rom) = rom_for_title(settings, spec.title_id) {
                    if crate::gba_recomp::is_compiled_at(spec.title_id, &rom, &data_dir) {
                        0u8
                    } else {
                        1u8
                    }
                } else {
                    2u8
                }
            } else if is_nds_gen45_title(spec.title_id) {
                if let Some(rom) = rom_for_title(settings, spec.title_id) {
                    if crate::nds_recomp::is_compiled_at(spec.title_id, &rom, &data_dir) {
                        0u8
                    } else {
                        1u8
                    }
                } else {
                    2u8
                }
            } else if let Some(rom) = rom_for_title(settings, spec.title_id) {
                let recompiled = library
                    .and_then(|lib| lib.games.iter().find(|g| g.program_id == spec.title_id || g.path == rom))
                    .is_some_and(|g| g.recompiled)
                    || zakuro_core::recompiled::installed(spec.title_id).is_some();
                if recompiled { 0u8 } else { 1u8 }
            } else {
                2u8
            };
            (tier, release_order(spec.title_id), spec)
        })
        .collect();
    entries.sort_by_key(|(tier, order, _)| (*tier, *order));
    entries.into_iter().map(|(_, _, spec)| spec).collect()
}

pub fn spec_for_title(title_id: u64) -> &'static PokemonTitleSpec {
    let canonical = match title_id {
        TITLE_PSMD_EUR | TITLE_PSMD_JPN => TITLE_PSMD,
        other => other,
    };
    POKEMON_3DS_GAMES
        .iter()
        .chain(LAUNCHER_WIP_GAMES.iter())
        .find(|g| g.title_id == canonical)
        .unwrap_or(&POKEMON_3DS_GAMES[0]) // Default to Alpha Sapphire
}

pub fn title_key(title_id: u64) -> String {
    format!("{title_id:016X}")
}

/// Resolves the ROM path configured for a given 3DS Pokémon title, checking both the unified
/// `blueorb_library_roms` map and legacy `blueorb_rom_as`/`blueorb_rom_or` fields.
pub fn rom_for_title(settings: &Settings, title_id: u64) -> Option<PathBuf> {
    let key = title_key(title_id);
    if let Some(p) = settings.blueorb_library_roms.get(&key).filter(|p| p.is_file()) {
        return Some(p.clone());
    }
    if title_id == TITLE_AS {
        if let Some(p) = settings.blueorb_rom_as.as_ref().filter(|p| p.is_file()) {
            return Some(p.clone());
        }
    } else if title_id == TITLE_OR {
        if let Some(p) = settings.blueorb_rom_or.as_ref().filter(|p| p.is_file()) {
            return Some(p.clone());
        }
    }
    None
}

pub fn update_for_title(settings: &Settings, title_id: u64) -> Option<PathBuf> {
    let key = title_key(title_id);
    if let Some(p) = settings.blueorb_library_updates.get(&key).filter(|p| p.is_file()) {
        return Some(p.clone());
    }
    if settings
        .blueorb_rom
        .as_ref()
        .is_some_and(|r| rom_for_title(settings, title_id).as_ref() == Some(r))
    {
        return settings.blueorb_update.as_ref().filter(|p| p.is_file()).cloned();
    }
    None
}

pub fn active_selected_title(settings: &Settings) -> u64 {
    if POKEMON_3DS_GAMES
        .iter()
        .chain(LAUNCHER_WIP_GAMES.iter())
        .any(|g| g.title_id == settings.selected_title_id)
    {
        return settings.selected_title_id;
    }
    for g in POKEMON_3DS_GAMES.iter().chain(LAUNCHER_WIP_GAMES.iter()) {
        if !g.wip && rom_for_title(settings, g.title_id).is_some() {
            return g.title_id;
        }
    }
    TITLE_AS
}

// ---------------------------------------------------------------------------
// Async Client-Side Boxart Loader (100% legal: cached locally in data_dir/covers)
// ---------------------------------------------------------------------------

#[derive(Default)]
struct CoverFetchState {
    requested: HashSet<u64>,
    pending: HashMap<u64, Vec<u8>>,
}

static COVER_STATE: OnceLock<Mutex<CoverFetchState>> = OnceLock::new();

fn cover_state() -> &'static Mutex<CoverFetchState> {
    COVER_STATE.get_or_init(|| Mutex::new(CoverFetchState::default()))
}

fn cover_tex_key(title_id: u64) -> PathBuf {
    PathBuf::from(format!("__blueorb_cover_{title_id:016X}__"))
}

fn covers_dir() -> PathBuf {
    crate::storage::active_data_dir()
        .unwrap_or_else(|| PathBuf::from("BlueOrbData"))
        .join("covers")
}

fn local_cover_candidates(dir: &Path, title_id: u64) -> [PathBuf; 3] {
    let hex = title_key(title_id);
    [
        dir.join(format!("{hex}.png")),
        dir.join(format!("{hex}.jpg")),
        dir.join(format!("{hex}.img")),
    ]
}

fn decode_cover_image(bytes: &[u8]) -> Option<egui::ColorImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w < 16 || h < 16 {
        return None;
    }
    Some(egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw()))
}

static COVER_IN_FLIGHT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn fetch_url_bytes(url: &str) -> Option<Vec<u8>> {
    // Limit concurrent downloads to avoid GameTDB / CDN rate-limiting when fetching 29 covers at once
    while COVER_IN_FLIGHT.load(Ordering::Relaxed) >= 3 {
        std::thread::sleep(std::time::Duration::from_millis(60));
    }
    COVER_IN_FLIGHT.fetch_add(1, Ordering::Relaxed);
    let result = (|| {
        for attempt in 0..3 {
            let prog = if cfg!(windows) { "curl.exe" } else { "curl" };
            let mut cmd = Command::new(prog);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            if let Ok(out) = cmd
                .args([
                    "-fsSL",
                    "--connect-timeout",
                    "8",
                    "--max-time",
                    "18",
                    "-H",
                    "User-Agent: BlueOrb/1.0",
                    url,
                ])
                .output()
            {
                if out.status.success() && out.stdout.len() >= 1024 {
                    return Some(out.stdout);
                }
            }
            if attempt < 2 {
                std::thread::sleep(std::time::Duration::from_millis(250 * (attempt + 1) as u64));
            }
        }
        None
    })();
    COVER_IN_FLIGHT.fetch_sub(1, Ordering::Relaxed);
    result
}

/// Clears cached cover downloads so the user can reload covers or apply custom covers immediately.
pub fn clear_cover_cache() {
    let dir = covers_dir();
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("img") {
                let _ = fs::remove_file(p);
            }
        }
    }
    if let Ok(mut st) = cover_state().lock() {
        st.requested.clear();
        st.pending.clear();
    }
    COVER_CACHE_GEN.fetch_add(1, Ordering::SeqCst);
}

pub fn cover_url_for_spec(spec: &PokemonTitleSpec) -> Option<String> {
    if !spec.wip && !spec.gametdb_code.is_empty() {
        return Some(format!("https://art.gametdb.com/3ds/coverM/US/{}.jpg", spec.gametdb_code));
    }
    match spec.title_id {
        // Gen 1 · Game Boy (libretro-thumbnails via jsDelivr)
        0xFFFF_0001_0000_0001 => Some("https://cdn.jsdelivr.net/gh/libretro-thumbnails/Nintendo_-_Game_Boy@master/Named_Boxarts/Pokemon%20-%20Red%20Version%20(USA,%20Europe)%20(SGB%20Enhanced).png".to_owned()),
        0xFFFF_0001_0000_0002 => Some("https://cdn.jsdelivr.net/gh/libretro-thumbnails/Nintendo_-_Game_Boy@master/Named_Boxarts/Pocket%20Monsters%20-%20Midori%20(Japan)%20(SGB%20Enhanced).png".to_owned()),
        0xFFFF_0001_0000_0003 => Some("https://cdn.jsdelivr.net/gh/libretro-thumbnails/Nintendo_-_Game_Boy@master/Named_Boxarts/Pokemon%20-%20Blue%20Version%20(USA,%20Europe)%20(SGB%20Enhanced).png".to_owned()),
        0xFFFF_0001_0000_0004 => Some("https://cdn.jsdelivr.net/gh/libretro-thumbnails/Nintendo_-_Game_Boy@master/Named_Boxarts/Pokemon%20-%20Yellow%20Version%20-%20Special%20Pikachu%20Edition%20(USA,%20Europe)%20(CGB%2BSGB%20Enhanced).png".to_owned()),
        // Gen 2 · Game Boy Color (libretro-thumbnails via jsDelivr)
        0xFFFF_0002_0000_0001 => Some("https://cdn.jsdelivr.net/gh/libretro-thumbnails/Nintendo_-_Game_Boy_Color@master/Named_Boxarts/Pokemon%20-%20Gold%20Version%20(USA,%20Europe)%20(SGB%20Enhanced)%20(GB%20Compatible).png".to_owned()),
        0xFFFF_0002_0000_0002 => Some("https://cdn.jsdelivr.net/gh/libretro-thumbnails/Nintendo_-_Game_Boy_Color@master/Named_Boxarts/Pokemon%20-%20Silver%20Version%20(USA,%20Europe)%20(SGB%20Enhanced)%20(GB%20Compatible).png".to_owned()),
        0xFFFF_0002_0000_0003 => Some("https://cdn.jsdelivr.net/gh/libretro-thumbnails/Nintendo_-_Game_Boy_Color@master/Named_Boxarts/Pokemon%20-%20Crystal%20Version%20(USA).png".to_owned()),
        // Gen 3 · Game Boy Advance (libretro-thumbnails via jsDelivr)
        0xFFFF_0003_0000_0001 => Some("https://cdn.jsdelivr.net/gh/libretro-thumbnails/Nintendo_-_Game_Boy_Advance@master/Named_Boxarts/Pokemon%20-%20Ruby%20Version%20(USA,%20Europe).png".to_owned()),
        0xFFFF_0003_0000_0002 => Some("https://cdn.jsdelivr.net/gh/libretro-thumbnails/Nintendo_-_Game_Boy_Advance@master/Named_Boxarts/Pokemon%20-%20Sapphire%20Version%20(USA,%20Europe).png".to_owned()),
        0xFFFF_0003_0000_0003 => Some("https://cdn.jsdelivr.net/gh/libretro-thumbnails/Nintendo_-_Game_Boy_Advance@master/Named_Boxarts/Pokemon%20-%20FireRed%20Version%20(USA,%20Europe).png".to_owned()),
        0xFFFF_0003_0000_0004 => Some("https://cdn.jsdelivr.net/gh/libretro-thumbnails/Nintendo_-_Game_Boy_Advance@master/Named_Boxarts/Pokemon%20-%20LeafGreen%20Version%20(USA,%20Europe).png".to_owned()),
        0xFFFF_0003_0000_0005 => Some("https://cdn.jsdelivr.net/gh/libretro-thumbnails/Nintendo_-_Game_Boy_Advance@master/Named_Boxarts/Pokemon%20-%20Emerald%20Version%20(USA,%20Europe).png".to_owned()),
        // Gen 4 & Gen 5 · Nintendo DS (GameTDB)
        0xFFFF_0004_0000_0001 => Some("https://art.gametdb.com/ds/coverM/US/ADAE.jpg".to_owned()),
        0xFFFF_0004_0000_0002 => Some("https://art.gametdb.com/ds/coverM/US/APAE.jpg".to_owned()),
        0xFFFF_0004_0000_0003 => Some("https://art.gametdb.com/ds/coverM/US/CPUE.jpg".to_owned()),
        0xFFFF_0004_0000_0004 => Some("https://art.gametdb.com/ds/coverM/US/IPKE.jpg".to_owned()),
        0xFFFF_0004_0000_0005 => Some("https://art.gametdb.com/ds/coverM/US/IPGE.jpg".to_owned()),
        0xFFFF_0005_0000_0001 => Some("https://art.gametdb.com/ds/coverM/US/IRBO.jpg".to_owned()),
        0xFFFF_0005_0000_0002 => Some("https://art.gametdb.com/ds/coverM/US/IRAO.jpg".to_owned()),
        0xFFFF_0005_0000_0003 => Some("https://art.gametdb.com/ds/coverM/US/IREO.jpg".to_owned()),
        0xFFFF_0005_0000_0004 => Some("https://art.gametdb.com/ds/coverM/US/IRDO.jpg".to_owned()),
        // Side Games (Coming Soon)
        0xFFFF_0099_0000_0001 => Some("https://art.gametdb.com/wii/cover/US/GC6E01.png".to_owned()),
        0xFFFF_0099_0000_0002 => Some("https://art.gametdb.com/wii/cover/US/GXXE01.png".to_owned()),
        0xFFFF_0099_0000_0003 => Some("https://cdn.jsdelivr.net/gh/libretro-thumbnails/Nintendo_-_Nintendo_64@master/Named_Boxarts/Pokemon%20Stadium%20(USA).png".to_owned()),
        0xFFFF_0099_0000_0004 => Some("https://cdn.jsdelivr.net/gh/libretro-thumbnails/Nintendo_-_Nintendo_64@master/Named_Boxarts/Pokemon%20Stadium%202%20(USA).png".to_owned()),
        0xFFFF_0099_0000_0005 => Some("https://cdn.jsdelivr.net/gh/libretro-thumbnails/Nintendo_-_Nintendo_64@master/Named_Boxarts/Pokemon%20Snap%20(USA).png".to_owned()),
        0xFFFF_0099_0000_0006 => Some("https://art.gametdb.com/wii/cover/US/RPBE01.png".to_owned()),
        0xFFFF_0099_0000_0007 => Some("https://cdn.jsdelivr.net/gh/libretro-thumbnails/Nintendo_-_Game_Boy_Advance@master/Named_Boxarts/Pokemon%20Mystery%20Dungeon%20-%20Red%20Rescue%20Team%20(USA,%20Australia).png".to_owned()),
        0xFFFF_0099_0000_0008 => Some("https://art.gametdb.com/ds/coverM/US/C2SE.jpg".to_owned()),
        TITLE_PSMD | TITLE_PSMD_EUR | TITLE_PSMD_JPN => Some("https://art.gametdb.com/3ds/coverM/US/BPXE.jpg".to_owned()),
        0xFFFF_0099_0000_000A => Some("https://art.gametdb.com/ds/coverM/US/ARGE.jpg".to_owned()),
        0xFFFF_0099_0000_000B => Some("https://art.gametdb.com/ds/coverM/US/YP2E.jpg".to_owned()),
        0xFFFF_0099_0000_000C => Some("https://art.gametdb.com/ds/coverM/US/B3RE.jpg".to_owned()),
        0xFFFF_0099_0000_000D => Some("https://art.gametdb.com/ds/coverM/US/VPYT.jpg".to_owned()),
        0xFFFF_0099_0000_000E => Some("https://cdn.jsdelivr.net/gh/libretro-thumbnails/Nintendo_-_Game_Boy_Advance@master/Named_Boxarts/Pokemon%20Pinball%20-%20Ruby%20_%20Sapphire%20(USA).png".to_owned()),
        0xFFFF_0099_0000_000F => Some("https://cdn.jsdelivr.net/gh/libretro-thumbnails/Nintendo_-_Game_Boy_Color@master/Named_Boxarts/Pokemon%20Trading%20Card%20Game%20(USA,%20Australia)%20(SGB%20Enhanced)%20(GB%20Compatible).png".to_owned()),
        0xFFFF_0099_0000_0010 => Some("https://art.gametdb.com/wii/cover/US/R8AE01.png".to_owned()),
        _ => None,
    }
}

fn get_or_request_cover(
    ctx: &egui::Context,
    icons: &mut HashMap<PathBuf, TextureHandle>,
    spec: &PokemonTitleSpec,
    allow_download: bool,
) -> Option<(egui::TextureId, [usize; 2])> {
    if let Ok(mut st) = cover_state().try_lock() {
        if !st.pending.is_empty() {
            let drained: Vec<(u64, Vec<u8>)> = st.pending.drain().collect();
            drop(st);
            for (tid, bytes) in drained {
                if let Some(img) = decode_cover_image(&bytes) {
                    let tex = ctx.load_texture(
                        format!("blueorb_cover_{tid:016X}"),
                        img,
                        egui::TextureOptions::LINEAR,
                    );
                    icons.insert(cover_tex_key(tid), tex);
                }
            }
        }
    }

    let key = cover_tex_key(spec.title_id);
    if let Some(tex) = icons.get(&key) {
        return Some((tex.id(), tex.size()));
    }

    {
        let Ok(mut st) = cover_state().lock() else { return None };
        if !st.requested.insert(spec.title_id) {
            return None;
        }
    }

    let tid = spec.title_id;
    let url = cover_url_for_spec(spec);
    let dir = covers_dir();
    let ctx_clone = ctx.clone();

    std::thread::Builder::new()
        .name(format!("blueorb-cover-{tid:016X}"))
        .spawn(move || {
            for candidate in local_cover_candidates(&dir, tid) {
                if !allow_download && candidate.extension().and_then(|e| e.to_str()) == Some("img") {
                    continue;
                }
                if let Ok(bytes) = fs::read(&candidate) {
                    if bytes.len() >= 1024 {
                        if let Ok(mut st) = cover_state().lock() {
                            st.pending.insert(tid, bytes);
                        }
                        ctx_clone.request_repaint();
                        return;
                    }
                }
            }

            if !allow_download {
                return;
            }
            let Some(url) = url else {
                return;
            };
            if let Some(bytes) = fetch_url_bytes(&url) {
                let _ = fs::create_dir_all(&dir);
                let _ = fs::write(dir.join(format!("{tid:016X}.img")), &bytes);
                if let Ok(mut st) = cover_state().lock() {
                    st.pending.insert(tid, bytes);
                }
                ctx_clone.request_repaint();
            }
        })
        .ok();

    None
}

fn get_or_request_bank_icon(
    ctx: &egui::Context,
    icons: &mut HashMap<PathBuf, TextureHandle>,
    allow_download: bool,
) -> Option<(egui::TextureId, [usize; 2])> {
    if let Ok(mut st) = cover_state().try_lock() {
        if let Some(bytes) = st.pending.remove(&TITLE_BANK) {
            drop(st);
            if let Some(img) = decode_cover_image(&bytes) {
                let tex = ctx.load_texture(
                    "blueorb_cover_pokebank",
                    img,
                    egui::TextureOptions::LINEAR,
                );
                icons.insert(cover_tex_key(TITLE_BANK), tex);
            }
        }
    }

    let key = cover_tex_key(TITLE_BANK);
    if let Some(tex) = icons.get(&key) {
        return Some((tex.id(), tex.size()));
    }

    {
        let Ok(mut st) = cover_state().lock() else { return None };
        if !st.requested.insert(TITLE_BANK) {
            return None;
        }
    }

    let dir = covers_dir();
    let ctx_clone = ctx.clone();
    std::thread::Builder::new()
        .name("blueorb-cover-bank".into())
        .spawn(move || {
            for candidate in local_cover_candidates(&dir, TITLE_BANK) {
                if !allow_download && candidate.extension().and_then(|e| e.to_str()) == Some("img") {
                    continue;
                }
                if let Ok(bytes) = fs::read(&candidate) {
                    if decode_cover_image(&bytes).is_some() {
                        if let Ok(mut st) = cover_state().lock() {
                            st.pending.insert(TITLE_BANK, bytes);
                        }
                        ctx_clone.request_repaint();
                        return;
                    } else if candidate.extension().and_then(|e| e.to_str()) == Some("img") {
                        let _ = fs::remove_file(&candidate);
                    }
                }
            }
            if !allow_download {
                return;
            }
            if let Some(bytes) = fetch_url_bytes(POKEBANK_ICON_URL)
                .filter(|b| decode_cover_image(b).is_some())
                .or_else(|| fetch_url_bytes(POKEBANK_ICON_FALLBACK_URL).filter(|b| decode_cover_image(b).is_some()))
            {
                let _ = fs::create_dir_all(&dir);
                let _ = fs::write(dir.join(format!("{TITLE_BANK:016X}.img")), &bytes);
                if let Ok(mut st) = cover_state().lock() {
                    st.pending.insert(TITLE_BANK, bytes);
                }
                ctx_clone.request_repaint();
            }
        })
        .ok();
    None
}

// ---------------------------------------------------------------------------
// Visual Helpers
// ---------------------------------------------------------------------------

fn cover_uv(target: Vec2, tex_size: [usize; 2]) -> Rect {
    let sw = target.x.max(1.0);
    let sh = target.y.max(1.0);
    let tw = (tex_size[0] as f32).max(1.0);
    let th = (tex_size[1] as f32).max(1.0);
    let s_ratio = sw / sh;
    let t_ratio = tw / th;
    if s_ratio > t_ratio {
        let h_frac = t_ratio / s_ratio;
        let pad = (1.0 - h_frac) * 0.5;
        Rect::from_min_max(Pos2::new(0.0, pad), Pos2::new(1.0, 1.0 - pad))
    } else {
        let w_frac = s_ratio / t_ratio;
        let pad = (1.0 - w_frac) * 0.5;
        Rect::from_min_max(Pos2::new(pad, 0.0), Pos2::new(1.0 - pad, 1.0))
    }
}

/// Computes an aspect-ratio-preserving rect inside `bounds` so ZERO pixels of the boxart are ever cropped!
fn fit_contain_rect(bounds: Rect, tex_size: [usize; 2]) -> Rect {
    let tw = (tex_size[0] as f32).max(1.0);
    let th = (tex_size[1] as f32).max(1.0);
    let scale = (bounds.width() / tw).min(bounds.height() / th);
    let w = (tw * scale).floor().max(1.0);
    let h = (th * scale).floor().max(1.0);
    Rect::from_center_size(bounds.center(), Vec2::new(w, h))
}

fn glass_pill_button(ui: &mut Ui, label: &str, enabled: bool) -> bool {
    let btn = egui::Button::new(
        RichText::new(label)
            .size(12.2)
            .color(if enabled { TEXT_PRIMARY } else { TEXT_MUTED }),
    )
    .fill(Color32::from_rgba_unmultiplied(28, 32, 42, 204))
    .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 34)))
    .corner_radius(CornerRadius::same(9));
    ui.add_enabled(enabled, btn.min_size(Vec2::new(0.0, 28.0))).clicked()
}

fn accent_cta_button(ui: &mut Ui, width: f32, height: f32, label: &str, accent: Color32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    if ui.is_rect_visible(rect) {
        let down = resp.is_pointer_button_down_on();
        let fill = if down {
            Color32::from_rgb(
                (accent.r() as f32 * 0.80) as u8,
                (accent.g() as f32 * 0.80) as u8,
                (accent.b() as f32 * 0.80) as u8,
            )
        } else if resp.hovered() {
            Color32::from_rgb(
                accent.r().saturating_add(22),
                accent.g().saturating_add(22),
                accent.b().saturating_add(22),
            )
        } else {
            accent
        };
        ui.painter().rect_filled(rect, CornerRadius::same(11), fill);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(11),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 72)),
            StrokeKind::Inside,
        );
        let lum = 0.299 * accent.r() as f32 + 0.587 * accent.g() as f32 + 0.114 * accent.b() as f32;
        let text_col = if lum > 185.0 { Color32::from_rgb(16, 18, 24) } else { Color32::WHITE };
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(14.0),
            text_col,
        );
    }
    resp.clicked()
}

fn secondary_dock_button(ui: &mut Ui, width: f32, height: f32, label: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if resp.is_pointer_button_down_on() {
            Color32::from_rgba_unmultiplied(255, 255, 255, 18)
        } else if resp.hovered() {
            Color32::from_rgba_unmultiplied(255, 255, 255, 40)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 24)
        };
        ui.painter().rect_filled(rect, CornerRadius::same(11), fill);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(11),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 42)),
            StrokeKind::Inside,
        );
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(13.0),
            TEXT_PRIMARY,
        );
    }
    resp.clicked()
}

fn open_external_url(url: &str) {
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(url).spawn();
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("cmd.exe")
            .args(["/C", "start", "", url])
            .creation_flags(0x0800_0000)
            .spawn();
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

fn paint_orb_badge(painter: &egui::Painter, center: Pos2, radius: f32, accent: Color32) {
    painter.circle_filled(center, radius, accent);
    painter.circle_filled(
        Pos2::new(center.x, center.y + radius * 0.34),
        radius * 0.62,
        Color32::from_rgba_unmultiplied(18, 22, 30, 120),
    );
    painter.line_segment(
        [Pos2::new(center.x - radius + 1.0, center.y), Pos2::new(center.x + radius - 1.0, center.y)],
        Stroke::new(2.0, Color32::from_rgb(18, 20, 28)),
    );
    painter.circle_filled(center, radius * 0.32, Color32::from_rgb(18, 20, 28));
    painter.circle_filled(center, radius * 0.20, Color32::WHITE);
    painter.circle_stroke(
        center,
        radius,
        Stroke::new(1.2, Color32::from_rgba_unmultiplied(255, 255, 255, 90)),
    );
}

fn paint_vertical_gradient(painter: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

/// Paints a bespoke original artistic fallback cover (used offline or while boxart downloads).
fn paint_original_cover_art(painter: &egui::Painter, rect: Rect, spec: &PokemonTitleSpec) {
    paint_vertical_gradient(painter, rect, spec.grad_top, spec.grad_bottom);
    let c = rect.center();
    let r = (rect.width().min(rect.height()) * 0.30).clamp(16.0, 38.0);
    painter.circle_filled(
        c,
        r * 1.45,
        Color32::from_rgba_unmultiplied(spec.accent.r(), spec.accent.g(), spec.accent.b(), 30),
    );
    painter.circle_filled(
        c,
        r * 1.02,
        Color32::from_rgba_unmultiplied(spec.accent.r(), spec.accent.g(), spec.accent.b(), 54),
    );
    painter.circle_stroke(
        c,
        r * 0.88,
        Stroke::new(1.5, Color32::from_rgba_unmultiplied(255, 255, 255, 100)),
    );
    painter.text(
        c,
        Align2::CENTER_CENTER,
        spec.emblem_letter,
        FontId::proportional((r * 0.90).clamp(16.0, 30.0)),
        Color32::from_rgba_unmultiplied(255, 255, 255, 236),
    );
}

fn paint_bank_icon_tile(painter: &egui::Painter, rect: Rect) {
    let r = CornerRadius::same(9);
    // Warm orange-to-deep-amber Pokémon Bank gradient tile (crisp at Retina 2x)
    let cp = painter.with_clip_rect(rect);
    paint_vertical_gradient(
        &cp,
        rect,
        Color32::from_rgb(255, 164, 38),
        Color32::from_rgb(224, 92, 18),
    );
    // Top glossy sheen
    let sheen = Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.top() + rect.height() * 0.44));
    paint_vertical_gradient(
        &cp,
        sheen,
        Color32::from_rgba_unmultiplied(255, 255, 255, 62),
        Color32::from_rgba_unmultiplied(255, 255, 255, 0),
    );

    let c = rect.center();
    let s = (rect.width().min(rect.height()) / 34.0).clamp(0.65, 1.4);

    // Crisp white storage box silhouette at bottom half
    let box_rect = Rect::from_center_size(
        Pos2::new(c.x, c.y + 5.5 * s),
        Vec2::new(20.0 * s, 11.5 * s),
    );
    cp.rect_filled(box_rect, CornerRadius::same(3), Color32::from_rgb(246, 248, 252));
    cp.rect_stroke(
        box_rect,
        CornerRadius::same(3),
        Stroke::new(1.1 * s, Color32::from_rgb(168, 62, 10)),
        StrokeKind::Inside,
    );

    // Iconic red-and-white Poké Ball rising cleanly out of the Bank box
    let ball_c = Pos2::new(c.x, c.y - 3.2 * s);
    let ball_r = 8.4 * s;
    cp.circle_filled(ball_c, ball_r, Color32::from_rgb(250, 252, 255));
    // Red upper hemisphere
    let top_clip = cp.with_clip_rect(Rect::from_min_max(
        Pos2::new(ball_c.x - ball_r - 1.0, ball_c.y - ball_r - 1.0),
        Pos2::new(ball_c.x + ball_r + 1.0, ball_c.y),
    ));
    top_clip.circle_filled(ball_c, ball_r, Color32::from_rgb(232, 46, 46));
    // Dark outline + center band + center button
    cp.circle_stroke(ball_c, ball_r, Stroke::new(1.5 * s, Color32::from_rgb(38, 34, 38)));
    cp.line_segment(
        [Pos2::new(ball_c.x - ball_r + 0.5, ball_c.y), Pos2::new(ball_c.x + ball_r - 0.5, ball_c.y)],
        Stroke::new(1.8 * s, Color32::from_rgb(38, 34, 38)),
    );
    cp.circle_filled(ball_c, 2.8 * s, Color32::from_rgb(38, 34, 38));
    cp.circle_filled(ball_c, 1.6 * s, Color32::WHITE);

    // Specular glass border
    painter.rect_stroke(
        rect,
        r,
        Stroke::new(1.1, Color32::from_rgba_unmultiplied(255, 255, 255, 110)),
        StrokeKind::Inside,
    );
}

/// Paints a sleek frosted amber "SEMI-AOT (i)" banner pill in the top-left of NDS game covers
/// and returns its bounding rect so the caller can attach a hover tooltip explaining that
/// only FreeBIOS is statically recompiled AOT for now.
fn paint_beta_banner(painter: &egui::Painter, cover_rect: Rect) -> Rect {
    let badge_w = 84.0;
    let badge_h = 20.0;
    let badge = Rect::from_min_size(
        Pos2::new(cover_rect.left() + 7.0, cover_rect.top() + 7.0),
        Vec2::new(badge_w, badge_h),
    );
    // Subtle drop shadow for contrast over bright boxart
    painter.rect_filled(
        badge.translate(Vec2::new(0.0, 1.5)),
        CornerRadius::same(7),
        Color32::from_rgba_unmultiplied(0, 0, 0, 150),
    );
    painter.rect_filled(
        badge,
        CornerRadius::same(7),
        Color32::from_rgba_unmultiplied(235, 146, 22, 240),
    );
    painter.rect_stroke(
        badge,
        CornerRadius::same(7),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 228, 156, 215)),
        StrokeKind::Inside,
    );
    painter.text(
        Pos2::new(badge.left() + 7.0, badge.center().y),
        Align2::LEFT_CENTER,
        "SEMI-AOT",
        FontId::monospace(9.5),
        Color32::from_rgb(18, 12, 6),
    );
    // Crisp circular "i" icon on the right side of the pill
    let info_c = Pos2::new(badge.right() - 10.5, badge.center().y);
    painter.circle_filled(info_c, 6.2, Color32::from_rgba_unmultiplied(24, 16, 8, 215));
    painter.text(
        info_c,
        Align2::CENTER_CENTER,
        "i",
        FontId::proportional(9.5),
        Color32::from_rgb(255, 228, 156),
    );
    badge
}

/// Paints a sleek diagonal WIP strike-through + centered frosted WIP badge over non-ORAS titles.
fn paint_wip_overlay(painter: &egui::Painter, cover_rect: Rect) {
    // Subtle dark frosted veil so ORAS stands out immediately
    painter.rect_filled(
        cover_rect,
        CornerRadius::ZERO,
        Color32::from_rgba_unmultiplied(8, 10, 16, 132),
    );
    // Crisp diagonal slash line across the cover
    let p0 = Pos2::new(cover_rect.left() + 8.0, cover_rect.bottom() - 8.0);
    let p1 = Pos2::new(cover_rect.right() - 8.0, cover_rect.top() + 8.0);
    painter.line_segment([p0, p1], Stroke::new(4.5, Color32::from_rgba_unmultiplied(10, 12, 18, 180)));
    painter.line_segment([p0, p1], Stroke::new(2.0, Color32::from_rgba_unmultiplied(255, 255, 255, 165)));

    // Centered Apple-style frosted "SOON" pill
    let pill = Rect::from_center_size(cover_rect.center(), Vec2::new(66.0, 24.0));
    painter.rect_filled(pill, CornerRadius::same(12), Color32::from_rgba_unmultiplied(16, 18, 26, 236));
    painter.rect_stroke(
        pill,
        CornerRadius::same(12),
        Stroke::new(1.2, Color32::from_rgba_unmultiplied(255, 255, 255, 140)),
        StrokeKind::Inside,
    );
    painter.text(
        pill.center(),
        Align2::CENTER_CENTER,
        "SOON",
        FontId::monospace(12.0),
        Color32::from_rgb(245, 248, 255),
    );
}

#[allow(clippy::too_many_arguments)]
pub fn draw_multi_pokemon_launcher(
    ui: &mut Ui,
    bg_tex: Option<(egui::TextureId, [usize; 2])>,
    library: &Library,
    icons: &mut HashMap<PathBuf, TextureHandle>,
    settings: &mut Settings,
    jobs: &[Job],
    update_status: &UpdateStatus,
    settings_open: &mut bool,
    mods_open: &mut bool,
    feedback_open: &mut bool,
    _game_settings: &mut Option<(u64, String)>,
    show_install_apps: bool,
    toast: &mut Option<(String, std::time::Instant)>,
) -> Vec<Action> {
    let mut actions = Vec::new();
    // When a Game Boy game is running, render ONLY the game viewport — never draw the launcher
    // or Pokémon Bank underneath so clicks/keys can never leak into the launcher or open Pokémon Bank.
    if crate::gb3d::is_gb3d_open() {
        if crate::gb3d::draw_gb3d_viewport(ui.ctx(), settings) {
            actions.push(Action::Settings);
        }
        return actions;
    }
    if let Ok(mut q) = PENDING_GAMEPAD_ACTIONS.get_or_init(|| Mutex::new(Vec::new())).lock() {
        actions.append(&mut *q);
    }
    let active_job = jobs.iter().find(|j| !j.stage().finished());
    let failed_job = jobs.iter().rev().find_map(|j| match j.stage() {
        Stage::Failed(err) if err != "cancelled" => Some((j.program_id, err)),
        _ => None,
    });
    let hovering_file = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());

    let fr = settings.app_language == 1;
    let allow_covers = settings.fetch_boxart_covers;
    let cur_gen = COVER_CACHE_GEN.load(Ordering::SeqCst);
    if LAST_SEEN_COVER_GEN.swap(cur_gen, Ordering::SeqCst) != cur_gen {
        icons.retain(|k, _| !k.to_string_lossy().starts_with("__blueorb_cover_"));
    }
    let selected_tid = active_selected_title(settings);
    let selected_spec = spec_for_title(selected_tid);
    let selected_rom = rom_for_title(settings, selected_tid);
    let selected_update = update_for_title(settings, selected_tid);

    let find_game_meta = |tid: u64, rom: Option<&PathBuf>| -> Option<&Game> {
        rom.and_then(|r| library.games.iter().find(|g| &g.path == r))
            .or_else(|| library.games.iter().find(|g| g.program_id == tid))
    };

    let full_rect = ui.available_rect_before_wrap();
    ui.scope_builder(egui::UiBuilder::new().max_rect(full_rect), |ui| {
        // 1. Deep Apple obsidian backdrop + subtle Water & Fire ambient glow
        ui.painter().rect_filled(full_rect, CornerRadius::ZERO, Color32::from_rgb(9, 11, 17));
        if let Some((tex_id, tex_size)) = bg_tex {
            let uv = cover_uv(full_rect.size(), tex_size);
            ui.painter().image(
                tex_id,
                full_rect,
                uv,
                Color32::from_rgba_unmultiplied(255, 255, 255, 78),
            );
        }
        paint_vertical_gradient(
            ui.painter(),
            full_rect,
            Color32::from_rgba_unmultiplied(10, 12, 20, 190),
            Color32::from_rgba_unmultiplied(8, 10, 16, 244),
        );
        // Subtle ambient aura tinted with the selected game's accent at the top center
        let aura_center = Pos2::new(full_rect.center().x, full_rect.top() + 80.0);
        ui.painter().circle_filled(
            aura_center,
            full_rect.width() * 0.42,
            Color32::from_rgba_unmultiplied(
                selected_spec.accent.r(),
                selected_spec.accent.g(),
                selected_spec.accent.b(),
                18,
            ),
        );

        let pad_x = 26.0;
        // 2. Floating Apple Header Bar
        let header_rect = Rect::from_min_max(
            Pos2::new(full_rect.left() + pad_x, full_rect.top() + 14.0),
            Pos2::new(full_rect.right() - pad_x, full_rect.top() + 50.0),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(header_rect), |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let (icon_rect, icon_resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
                paint_orb_badge(ui.painter(), icon_rect.center(), 11.5, selected_spec.accent);
                if icon_resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("BlueOrb on GitHub")
                    .clicked()
                {
                    open_external_url("https://github.com/Louka2b/BlueOrb");
                }
                ui.label(RichText::new("BlueOrb").size(18.5).strong().color(Color32::WHITE));
                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 16))
                    .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 34)))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::symmetric(8, 2))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("GB · GBC · GBA · 3DS")
                                .size(10.0)
                                .strong()
                                .monospace()
                                .color(Color32::from_rgb(228, 234, 246)),
                        );
                    });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let short_commit = crate::updater::UpdaterRuntime::short_commit();
                    ui.label(
                        RichText::new(format!("build {short_commit}"))
                            .size(10.5)
                            .monospace()
                            .color(TEXT_MUTED),
                    );
                    if glass_pill_button(ui, if fr { "Paramètres" } else { "Settings" }, true) {
                        *settings_open = true;
                    }
                    if glass_pill_button(ui, "Mods", true) {
                        *mods_open = true;
                    }
                    if glass_pill_button(ui, if fr { "Contact" } else { "Feedback" }, true) {
                        *feedback_open = true;
                    }
                    if glass_pill_button(ui, "Logs", true) {
                        controller_ui::reveal_blueorb_log_file();
                    }
                    if show_install_apps && glass_pill_button(ui, "Install to /Applications", true) {
                        actions.push(Action::InstallToApplications);
                    }
                    if let Some(upd_act) = crate::updater::draw_launcher_update_bar(ui, update_status) {
                        actions.push(upd_act);
                    }
                });
            });
        });

        // Proportional scale factor when shrinking the window so everything keeps the exact same 4x2 layout
        let ui_scale = (full_rect.width() / 1080.0).min(full_rect.height() / 820.0).clamp(0.62, 1.0);

        // 3. Bottom Action Dock geometry — CONSTANT height so selecting/compiling a game NEVER shifts or resizes the 8 game covers!
        let err_h = if failed_job.is_some() && active_job.is_none() { 42.0 } else { 0.0 };
        let dock_h = (122.0 * ui_scale).max(100.0) + err_h;
        let dock_bottom = full_rect.bottom() - (16.0 * ui_scale).round();
        let dock_top = (dock_bottom - dock_h).max(header_rect.bottom() + 140.0);
        let dock_rect = Rect::from_min_max(
            Pos2::new(full_rect.left() + pad_x, dock_top),
            Pos2::new(full_rect.right() - pad_x, dock_bottom),
        );

        // 4. 4x2 Cover-Art Shelf Grid + Pokémon Bank button underneath
        let grid_top = header_rect.bottom() + (12.0 * ui_scale).round();
        let grid_bottom = (dock_rect.top() - (24.0 * ui_scale).round().max(14.0)).max(grid_top + 130.0);
        let grid_rect = Rect::from_min_max(
            Pos2::new(full_rect.left() + pad_x, grid_top),
            Pos2::new(full_rect.right() - pad_x, grid_bottom),
        );

        ui.scope_builder(egui::UiBuilder::new().max_rect(grid_rect), |ui| {
            let ordered_games = sorted_launcher_games(settings, Some(library));
            let data_dir_counts = crate::storage::active_data_dir()
                .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
            let total_playable = ordered_games.iter().filter(|g| !g.wip).count();
            let wip_count = ordered_games.iter().filter(|g| g.wip).count();
            let configured_count = ordered_games
                .iter()
                .filter(|g| !g.wip && rom_for_title(settings, g.title_id).is_some())
                .count();
            let ready_count = ordered_games
                .iter()
                .filter(|g| {
                    if g.wip {
                        return false;
                    }
                    let Some(rom) = rom_for_title(settings, g.title_id) else {
                        return false;
                    };
                    if is_gb_gen1_title(g.title_id) {
                        crate::gb_recomp::is_compiled_at(g.title_id, &rom, &data_dir_counts)
                    } else if is_gba_gen3_title(g.title_id) {
                        crate::gba_recomp::is_compiled_at(g.title_id, &rom, &data_dir_counts)
                    } else if is_nds_gen45_title(g.title_id) {
                        crate::nds_recomp::is_compiled_at(g.title_id, &rom, &data_dir_counts)
                    } else {
                        find_game_meta(g.title_id, Some(&rom)).is_some_and(|m| m.recompiled)
                            || zakuro_core::recompiled::installed(g.title_id).is_some()
                    }
                })
                .count();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(if fr { "Bibliothèque Pokémon" } else { "Pokémon Library" })
                        .size(14.0 * ui_scale.max(0.85))
                        .strong()
                        .color(Color32::from_rgb(240, 244, 252)),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(if fr {
                        "·  Jeux prêts en premier  ·  Gen 4–5 (DS) en WIP  ·  Side games en Soon  ·  Clic droit pour paramètres"
                    } else {
                        "·  Ready games first  ·  Gen 4–5 (DS) WIP  ·  Side games Soon  ·  Right-click any game for settings"
                    })
                    .size(11.5 * ui_scale.max(0.85))
                    .color(TEXT_MUTED),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(if fr {
                            format!("{ready_count} prêts · {configured_count} / {total_playable} ROMs · {wip_count} Soon")
                        } else {
                            format!("{ready_count} ready · {configured_count} / {total_playable} ROMs · {wip_count} Soon")
                        })
                        .size(11.5 * ui_scale.max(0.85))
                        .color(TEXT_SECONDARY),
                    );
                });
            });
            ui.add_space((8.0 * ui_scale).round());

            let bank_bar_h = (46.0 * ui_scale).round().max(34.0);
            let bank_gap = (8.0 * ui_scale).round().max(5.0);
            let avail_w = grid_rect.width();
            let scroll_h = (grid_bottom - ui.cursor().top() - bank_bar_h - bank_gap).max(110.0);
            let cols = 4usize;
            let rows = ordered_games.len().div_ceil(cols);
            let gap = (12.0 * ui_scale).round().max(6.0);
            let footer_h = (34.0 * ui_scale).round().max(24.0);
            let pad_in = (6.0 * ui_scale).round().max(3.0);

            // Exact 3DS boxart aspect ratio (400 / 352 = 1.13636) sized so 2 full rows + a peek of row 3 show
            const BOXART_RATIO: f32 = 400.0 / 352.0;
            let scrollbar_reserve = 10.0;
            let inner_w = (avail_w - scrollbar_reserve).max(200.0);
            let max_card_w = ((inner_w - gap * (cols as f32 - 1.0)) / cols as f32).floor().max(68.0);
            let max_card_h = ((scroll_h - gap * 1.4) / 2.28).floor().max(68.0);
            let max_cover_h = (max_card_h - footer_h - pad_in * 2.0).max(34.0);
            let max_cover_w = (max_card_w - pad_in * 2.0).max(40.0);
            let cover_w = max_cover_w.min((max_cover_h * BOXART_RATIO).floor());
            let cover_h = (cover_w / BOXART_RATIO).floor();
            let card_w = (cover_w + pad_in * 2.0).floor();
            let card_h = (cover_h + footer_h + pad_in * 2.0).floor();
            let total_row_w = card_w * cols as f32 + gap * (cols as f32 - 1.0);
            let left_offset = ((inner_w - total_row_w) * 0.5).max(0.0);

            egui::ScrollArea::vertical()
                .id_salt("launcher_games_scroll")
                .max_height(scroll_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for row in 0..rows {
                        ui.horizontal(|ui| {
                            if left_offset > 0.5 {
                                ui.add_space(left_offset);
                            }
                            ui.spacing_mut().item_spacing.x = gap;
                            for col in 0..cols {
                                let idx = row * cols + col;
                                let Some(spec) = ordered_games.get(idx).copied() else { continue };
                                let is_gb = is_gb_gen1_title(spec.title_id);
                                let is_gba = is_gba_gen3_title(spec.title_id);
                                let is_nds = is_nds_gen45_title(spec.title_id);
                                let rom = if spec.wip { None } else { rom_for_title(settings, spec.title_id) };
                                let meta = if spec.wip || is_gb || is_gba || is_nds { None } else { find_game_meta(spec.title_id, rom.as_ref()) };
                                let is_recompiled = if is_gb {
                                    rom.as_ref().is_some_and(|r| {
                                        crate::gb_recomp::is_compiled_at(spec.title_id, r, &data_dir_counts)
                                    })
                                } else if is_gba {
                                    rom.as_ref().is_some_and(|r| {
                                        crate::gba_recomp::is_compiled_at(spec.title_id, r, &data_dir_counts)
                                    })
                                } else if is_nds {
                                    rom.as_ref().is_some_and(|r| {
                                        crate::nds_recomp::is_compiled_at(spec.title_id, r, &data_dir_counts)
                                    })
                                } else {
                                    !spec.wip
                                        && (meta.is_some_and(|g| g.recompiled)
                                            || zakuro_core::recompiled::installed(spec.title_id).is_some())
                                };
                                let is_selected = selected_tid == spec.title_id;

                                let cover_tex = get_or_request_cover(ui.ctx(), icons, spec, allow_covers);

                                let (rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
                                let semi_aot_hit = Rect::from_min_size(
                                    Pos2::new(rect.left() + 10.0, rect.top() + 10.0),
                                    Vec2::new(92.0, 26.0),
                                );
                                let clicked_semi_aot = spec.is_beta()
                                    && resp
                                        .interact_pointer_pos()
                                        .is_some_and(|p| semi_aot_hit.contains(p));
                                if resp.clicked() && clicked_semi_aot {
                                    SEMI_AOT_INFO_OPEN.store(true, Ordering::Relaxed);
                                } else if resp.clicked() {
                                    BANK_FOCUSED.store(false, Ordering::Relaxed);
                                    settings.selected_title_id = spec.title_id;
                                    if let Some(ref rom_path) = rom {
                                        settings.blueorb_rom = Some(rom_path.clone());
                                    }
                                    actions.push(Action::Settings);
                                    if spec.wip {
                                        *toast = Some((
                                            format!("{} ({}) — Work in Progress (Coming Soon)", spec.full_name, spec.generation),
                                            std::time::Instant::now(),
                                        ));
                                    } else if resp.double_clicked() {
                                        if is_gb {
                                            if let Some(ref rom_path) = rom {
                                                let data_dir = crate::storage::active_data_dir()
                                                    .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
                                                if crate::gb_recomp::is_compiled_at(spec.title_id, rom_path, &data_dir) {
                                                    match crate::gb3d::open_gb3d(spec.title_id, spec.full_name, rom_path, &data_dir) {
                                                        Ok(()) => actions.push(Action::Quit),
                                                        Err(err) => *toast = Some((err, std::time::Instant::now())),
                                                    }
                                                } else {
                                                    open_gb_recomp_prompt(spec.title_id, rom_path.clone());
                                                }
                                            } else {
                                                let _ = pick_gb_rom(settings, spec.title_id);
                                                actions.push(Action::Settings);
                                            }
                                        } else if is_gba {
                                            if let Some(ref rom_path) = rom {
                                                let data_dir = crate::storage::active_data_dir()
                                                    .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
                                                if crate::gba_recomp::is_compiled_at(spec.title_id, rom_path, &data_dir) {
                                                    match crate::gba_recomp::launch_compiled(spec.title_id, spec.full_name, rom_path, &data_dir) {
                                                        Ok(()) => actions.push(Action::Quit),
                                                        Err(err) => *toast = Some((err, std::time::Instant::now())),
                                                    }
                                                } else {
                                                    crate::gba_recomp::start_background_recompile(
                                                        spec.title_id,
                                                        spec.full_name.to_owned(),
                                                        rom_path.clone(),
                                                        data_dir.clone(),
                                                        data_dir,
                                                    );
                                                }
                                            } else {
                                                let _ = pick_gba_rom(settings, spec.title_id);
                                                actions.push(Action::Settings);
                                            }
                                        } else if is_nds {
                                            if let Some(ref rom_path) = rom {
                                                let data_dir = crate::storage::active_data_dir()
                                                    .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
                                                if crate::nds_recomp::is_compiled_at(spec.title_id, rom_path, &data_dir) {
                                                    match crate::nds_recomp::launch_compiled(spec.title_id, spec.full_name, rom_path, &data_dir, &data_dir) {
                                                        Ok(()) => actions.push(Action::Quit),
                                                        Err(err) => *toast = Some((err, std::time::Instant::now())),
                                                    }
                                                } else {
                                                    crate::nds_recomp::start_background_recompile(
                                                        spec.title_id,
                                                        spec.full_name.to_owned(),
                                                        rom_path.clone(),
                                                        data_dir.clone(),
                                                        data_dir,
                                                    );
                                                }
                                            } else {
                                                let _ = pick_nds_rom(settings, spec.title_id);
                                                actions.push(Action::Settings);
                                            }
                                        } else if let Some(ref rom_path) = rom {
                                            actions.push(Action::Play(rom_path.clone()));
                                        } else {
                                            actions.push(Action::PickRomFile);
                                        }
                                    }
                                }
                                if resp.secondary_clicked() && !spec.wip {
                                    settings.selected_title_id = spec.title_id;
                                    if let Some(ref rom_path) = rom {
                                        settings.blueorb_rom = Some(rom_path.clone());
                                    }
                                    actions.push(Action::Settings);
                                    if let Ok(mut modal) = game_settings_modal().lock() {
                                        *modal = Some((spec.title_id, 0));
                                    }
                                }

                                if ui.is_rect_visible(rect) {
                                    if is_selected {
                                        ui.painter().rect_filled(
                                            rect.expand(2.5),
                                            CornerRadius::same(16),
                                            Color32::from_rgba_unmultiplied(
                                                spec.accent.r(),
                                                spec.accent.g(),
                                                spec.accent.b(),
                                                52,
                                            ),
                                        );
                                    } else if resp.hovered() {
                                        ui.painter().rect_filled(
                                            rect.expand(2.0),
                                            CornerRadius::same(15),
                                            Color32::from_rgba_unmultiplied(0, 0, 0, 110),
                                        );
                                    }

                                    let card_bg = if is_selected {
                                        Color32::from_rgba_unmultiplied(28, 32, 44, 240)
                                    } else if resp.hovered() {
                                        Color32::from_rgba_unmultiplied(24, 28, 38, 230)
                                    } else {
                                        Color32::from_rgba_unmultiplied(18, 21, 30, 218)
                                    };
                                    ui.painter().rect_filled(rect, CornerRadius::same(14), card_bg);

                                    let cover_box = Rect::from_min_size(
                                        Pos2::new(rect.left() + pad_in, rect.top() + pad_in),
                                        Vec2::new(cover_w, cover_h),
                                    );
                                    let cp = ui.painter().with_clip_rect(cover_box);
                                    paint_vertical_gradient(&cp, cover_box, spec.grad_top, spec.grad_bottom);
                                    if let Some((tid, tsize)) = cover_tex {
                                        let fit = fit_contain_rect(cover_box, tsize);
                                        let tint = if spec.wip {
                                            Color32::from_rgb(155, 160, 172)
                                        } else {
                                            Color32::WHITE
                                        };
                                        cp.image(
                                            tid,
                                            fit,
                                            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                                            tint,
                                        );
                                    } else {
                                        paint_original_cover_art(&cp, cover_box, spec);
                                    }

                                    if spec.wip {
                                        paint_wip_overlay(&cp, cover_box);
                                    } else if spec.is_beta() {
                                        let badge_rect = paint_beta_banner(&cp, cover_box);
                                        let info_tip = if fr {
                                            "Semi-AOT : seul le BIOS (FreeBIOS ARM9/ARM7) est recompilé AOT pour le moment.\nClique pour plus d'infos."
                                        } else {
                                            "Semi-AOT: only the BIOS (FreeBIOS ARM9/ARM7) is recompiled AOT for now.\nClick for more details."
                                        };
                                        let bresp = ui
                                            .interact(
                                                badge_rect,
                                                ui.id().with(("nds_semi_aot_info", spec.title_id)),
                                                Sense::click(),
                                            )
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .on_hover_text(info_tip);
                                        if bresp.clicked() {
                                            SEMI_AOT_INFO_OPEN.store(true, Ordering::Relaxed);
                                        }
                                    }

                                    ui.painter().rect_stroke(
                                        cover_box,
                                        CornerRadius::same(9),
                                        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 24)),
                                        StrokeKind::Inside,
                                    );

                                    let foot_top = cover_box.bottom() + 3.0;
                                    let foot_center_y = (foot_top + rect.bottom() - 2.0) * 0.5;
                                    let foot_clip = Rect::from_min_max(
                                        Pos2::new(rect.left() + 8.0, foot_top),
                                        Pos2::new(rect.right() - 8.0, rect.bottom() - 2.0),
                                    );
                                    let fp = ui.painter().with_clip_rect(foot_clip);

                                    let title_col = if spec.wip {
                                        Color32::from_rgb(176, 184, 198)
                                    } else {
                                        Color32::WHITE
                                    };
                                    fp.text(
                                        Pos2::new(rect.left() + 10.0, foot_center_y - 5.5),
                                        Align2::LEFT_CENTER,
                                        spec.short_name,
                                        FontId::proportional(12.6),
                                        title_col,
                                    );

                                    let (dot_col, status_lbl, status_col) = if spec.wip {
                                        (Color32::from_rgb(255, 159, 10), spec.generation, Color32::from_rgb(218, 178, 118))
                                    } else if rom.is_some() && is_recompiled {
                                        (
                                            Color32::from_rgb(48, 209, 88),
                                            if fr { "Prêt à jouer" } else { "Ready to Play" },
                                            Color32::from_rgb(166, 238, 186),
                                        )
                                    } else if rom.is_some() {
                                        (
                                            spec.accent,
                                            if fr { "Prêt à compiler" } else { "Ready to Compile" },
                                            Color32::from_rgb(200, 222, 255),
                                        )
                                    } else {
                                        (
                                            TEXT_MUTED,
                                            if fr { "Ajouter ROM" } else { "Add ROM" },
                                            TEXT_SECONDARY,
                                        )
                                    };
                                    fp.circle_filled(Pos2::new(rect.left() + 13.0, foot_center_y + 8.0), 2.8, dot_col);
                                    fp.text(
                                        Pos2::new(rect.left() + 20.0, foot_center_y + 8.0),
                                        Align2::LEFT_CENTER,
                                        status_lbl,
                                        FontId::proportional(10.2),
                                        status_col,
                                    );

                                    let border = if is_selected {
                                        Stroke::new(2.0, spec.accent)
                                    } else if resp.hovered() {
                                        Stroke::new(1.2, Color32::from_rgba_unmultiplied(255, 255, 255, 96))
                                    } else {
                                        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 26))
                                    };
                                    ui.painter().rect_stroke(rect, CornerRadius::same(14), border, StrokeKind::Inside);
                                }
                            }
                        });
                        if row + 1 < rows {
                            ui.add_space(gap);
                        } else {
                            ui.add_space(8.0);
                        }
                    }
                });
            ui.add_space(bank_gap);

            // Pokémon Bank button right below the 8 games (aligned with the 4-card grid width)
            let (bank_rect, bank_resp) = ui
                .horizontal(|ui| {
                    if left_offset > 0.5 {
                        ui.add_space(left_offset);
                    }
                    ui.allocate_exact_size(Vec2::new(total_row_w, bank_bar_h), Sense::click())
                })
                .inner;
            if bank_resp.clicked() {
                BANK_FOCUSED.store(true, Ordering::Relaxed);
                let data_dir = crate::storage::active_data_dir()
                    .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
                crate::pokebank::open_pokebank(&data_dir, selected_tid);
            }
            let bank_is_focused = BANK_FOCUSED.load(Ordering::Relaxed);
            if ui.is_rect_visible(bank_rect) {
                let bank_fill = if bank_resp.is_pointer_button_down_on() {
                    Color32::from_rgba_unmultiplied(24, 38, 60, 228)
                } else if bank_resp.hovered() || bank_is_focused {
                    Color32::from_rgba_unmultiplied(28, 44, 70, 238)
                } else {
                    Color32::from_rgba_unmultiplied(19, 26, 40, 226)
                };
                ui.painter().rect_filled(bank_rect, CornerRadius::same(13), bank_fill);
                ui.painter().rect_stroke(
                    bank_rect,
                    CornerRadius::same(13),
                    Stroke::new(
                        if bank_is_focused { 2.0 } else { 1.0 },
                        if bank_is_focused {
                            Color32::from_rgb(56, 189, 248)
                        } else if bank_resp.hovered() {
                            Color32::from_rgba_unmultiplied(56, 189, 248, 160)
                        } else {
                            Color32::from_rgba_unmultiplied(56, 189, 248, 76)
                        },
                    ),
                    StrokeKind::Inside,
                );
                let icon_sz = (bank_rect.height() - 10.0).clamp(26.0, 36.0);
                let icon_tile = Rect::from_min_size(
                    Pos2::new(bank_rect.left() + 8.0, bank_rect.center().y - icon_sz * 0.5),
                    Vec2::splat(icon_sz),
                );
                if let Some((tid, tsize)) = get_or_request_bank_icon(ui.ctx(), icons, allow_covers) {
                    ui.painter().rect_filled(icon_tile, CornerRadius::same(8), Color32::from_rgb(14, 24, 42));
                    let fit = fit_contain_rect(icon_tile.shrink(1.0), tsize);
                    ui.painter().image(
                        tid,
                        fit,
                        Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    ui.painter().rect_stroke(
                        icon_tile,
                        CornerRadius::same(8),
                        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 70)),
                        StrokeKind::Inside,
                    );
                } else {
                    paint_bank_icon_tile(ui.painter(), icon_tile);
                }

                let text_x = icon_tile.right() + 12.0;
                ui.painter().text(
                    Pos2::new(text_x, bank_rect.center().y - 6.5),
                    Align2::LEFT_CENTER,
                    "Pokémon Bank",
                    FontId::proportional(13.5),
                    Color32::WHITE,
                );
                ui.painter().text(
                    Pos2::new(text_x, bank_rect.center().y + 8.0),
                    Align2::LEFT_CENTER,
                    if fr {
                        "Transfère & stocke tes Pokémon sur les 29 jeux (GB · GBC · GBA · DS · 3DS)"
                    } else {
                        "Transfer & store Pokémon across all 29 titles (GB · GBC · GBA · DS · 3DS)"
                    },
                    FontId::proportional(11.0),
                    TEXT_SECONDARY,
                );
                let pill = Rect::from_center_size(
                    Pos2::new(bank_rect.right() - 42.0, bank_rect.center().y),
                    Vec2::new(58.0, 22.0),
                );
                ui.painter().rect_filled(pill, CornerRadius::same(10), Color32::from_rgba_unmultiplied(48, 209, 88, 36));
                ui.painter().rect_stroke(
                    pill,
                    CornerRadius::same(10),
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(48, 209, 88, 150)),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    pill.center(),
                    Align2::CENTER_CENTER,
                    if fr { "OUVRIR" } else { "OPEN" },
                    FontId::monospace(10.5),
                    Color32::from_rgb(152, 244, 178),
                );
            }
        });

        // 5. Bottom Frosted Dark Glass Hero Action Dock
        let selected_cover = get_or_request_cover(ui.ctx(), icons, selected_spec, allow_covers);
        ui.scope_builder(egui::UiBuilder::new().max_rect(dock_rect), |ui| {
            ui.vertical(|ui| {
                if let Some((_, ref err)) = failed_job.filter(|_| active_job.is_none()) {
                    egui::Frame::NONE
                        .fill(Color32::from_rgba_unmultiplied(78, 18, 28, 228))
                        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 118, 130, 128)))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(egui::Margin::symmetric(12, 7))
                        .show(ui, |ui| {
                            ui.set_width((dock_rect.width() - 26.0).max(160.0));
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!("Build failed: {err}"))
                                        .size(12.2)
                                        .color(Color32::from_rgb(255, 210, 214)),
                                )
                                .truncate(),
                            );
                        });
                    ui.add_space(8.0);
                }

                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(18, 21, 30, 236))
                    .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 34)))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(egui::Margin::symmetric(18, 12))
                    .show(ui, |ui| {
                        let cw = (dock_rect.width() - 38.0).max(200.0);
                        ui.set_min_width(cw);
                        ui.set_max_width(cw);

                        if let Some(gb_job) = crate::gb_recomp::active_job() {
                            match &gb_job.stage {
                                crate::gb_recomp::GbBuildStage::Done(_) => {
                                    crate::gb_recomp::clear_job();
                                    actions.push(Action::Quit);
                                }
                                crate::gb_recomp::GbBuildStage::Failed(err) => {
                                    *toast = Some((err.clone(), std::time::Instant::now()));
                                    crate::gb_recomp::clear_job();
                                }
                                _ => {
                                    ui.ctx().request_repaint();
                                    let secs = gb_job.started.elapsed().as_secs();
                                    let (step_txt, frac): (String, f32) = match &gb_job.stage {
                                        crate::gb_recomp::GbBuildStage::Downloading(what) => (
                                            if fr {
                                                format!("Téléchargement ({what})…")
                                            } else {
                                                format!("Downloading ({what})…")
                                            },
                                            0.12,
                                        ),
                                        crate::gb_recomp::GbBuildStage::Generating => (
                                            if fr {
                                                "Analyse SM83 & génération du projet C (gb-recompiled)…".to_owned()
                                            } else {
                                                "Analyzing SM83 & generating C project (gb-recompiled)…".to_owned()
                                            },
                                            0.28,
                                        ),
                                        crate::gb_recomp::GbBuildStage::Configuring => (
                                            if fr {
                                                "Préparation de la compilation…".to_owned()
                                            } else {
                                                "Preparing native build…".to_owned()
                                            },
                                            0.35,
                                        ),
                                        crate::gb_recomp::GbBuildStage::Compiling { done, total } => {
                                            let t = (*total).max(1);
                                            let p = (*done as f32 / t as f32).clamp(0.0, 1.0);
                                            (
                                                if fr {
                                                    format!("Compilation C/C++ native ({done} / {t})…")
                                                } else {
                                                    format!("Compiling native C/C++ units ({done} / {t})…")
                                                },
                                                0.30 + p * 0.60,
                                            )
                                        }
                                        crate::gb_recomp::GbBuildStage::Linking => (
                                            if fr {
                                                "Édition de liens avec SDL2…".to_owned()
                                            } else {
                                                "Linking native executable with SDL2…".to_owned()
                                            },
                                            0.94,
                                        ),
                                        _ => (String::new(), 1.0),
                                    };
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            ui.label(RichText::new(&gb_job.game_name).size(15.5).strong().color(Color32::WHITE));
                                            ui.label(RichText::new(step_txt).size(12.0).color(TEXT_SECONDARY));
                                        });
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            ui.label(
                                                RichText::new(format!("{:02}:{:02}", secs / 60, secs % 60))
                                                    .size(12.0)
                                                    .monospace()
                                                    .color(TEXT_MUTED),
                                            );
                                        });
                                    });
                                    ui.add_space(9.0);
                                    ui.add(egui::ProgressBar::new(frac).desired_height(8.0));
                                }
                            }
                        } else if let Some(gba_job) = crate::gba_recomp::active_job() {
                            match &gba_job.stage {
                                crate::gba_recomp::GbaBuildStage::Done => {
                                    crate::gba_recomp::clear_job();
                                    actions.push(Action::Quit);
                                }
                                crate::gba_recomp::GbaBuildStage::Failed(err) => {
                                    *toast = Some((err.clone(), std::time::Instant::now()));
                                    crate::gba_recomp::clear_job();
                                }
                                _ => {
                                    ui.ctx().request_repaint();
                                    let secs = gba_job.started.elapsed().as_secs();
                                    let (step_txt, frac): (String, f32) = match &gba_job.stage {
                                        crate::gba_recomp::GbaBuildStage::Preparing => (
                                            if fr {
                                                "Préparation du recompilateur GBA (gba-recomp)…".to_owned()
                                            } else {
                                                "Preparing GBA static recompiler (gba-recomp)…".to_owned()
                                            },
                                            0.08,
                                        ),
                                        crate::gba_recomp::GbaBuildStage::Compiling { pct } => (
                                            if fr {
                                                format!("Recompilation ARM7TDMI → C11 natif ({pct}%)…")
                                            } else {
                                                format!("Recompiling ARM7TDMI → native C11 ({pct}%)…")
                                            },
                                            (*pct as f32 / 100.0).clamp(0.08, 0.98),
                                        ),
                                        _ => (String::new(), 1.0),
                                    };
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            ui.label(RichText::new(&gba_job.game_name).size(15.5).strong().color(Color32::WHITE));
                                            ui.label(RichText::new(step_txt).size(12.0).color(TEXT_SECONDARY));
                                        });
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            ui.label(
                                                RichText::new(format!("{:02}:{:02}", secs / 60, secs % 60))
                                                    .size(12.0)
                                                    .monospace()
                                                    .color(TEXT_MUTED),
                                            );
                                        });
                                    });
                                    ui.add_space(9.0);
                                    ui.add(egui::ProgressBar::new(frac).desired_height(8.0));
                                }
                            }
                        } else if let Some(nds_job) = crate::nds_recomp::active_job() {
                            match &nds_job.stage {
                                crate::nds_recomp::NdsBuildStage::Done => {
                                    crate::nds_recomp::clear_job();
                                    actions.push(Action::Quit);
                                }
                                crate::nds_recomp::NdsBuildStage::Failed(err) => {
                                    *toast = Some((err.clone(), std::time::Instant::now()));
                                    crate::nds_recomp::clear_job();
                                }
                                _ => {
                                    ui.ctx().request_repaint();
                                    let secs = nds_job.started.elapsed().as_secs();
                                    let (step_txt, frac): (String, f32) = match &nds_job.stage {
                                        crate::nds_recomp::NdsBuildStage::Preparing => (
                                            if fr {
                                                "Préparation du recompilateur Nintendo DS (ndsrecomp · WIP)…".to_owned()
                                            } else {
                                                "Preparing Nintendo DS recompiler (ndsrecomp · WIP)…".to_owned()
                                            },
                                            0.10,
                                        ),
                                        crate::nds_recomp::NdsBuildStage::Compiling { pct } => (
                                            if fr {
                                                format!("Préparation ARM9/ARM7 + FreeBIOS ({pct}%)…")
                                            } else {
                                                format!("Preparing ARM9/ARM7 + FreeBIOS ({pct}%)…")
                                            },
                                            (*pct as f32 / 100.0).clamp(0.10, 0.98),
                                        ),
                                        _ => (String::new(), 1.0),
                                    };
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            ui.label(RichText::new(&nds_job.game_name).size(15.5).strong().color(Color32::WHITE));
                                            ui.label(RichText::new(step_txt).size(12.0).color(TEXT_SECONDARY));
                                        });
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            ui.label(
                                                RichText::new(format!("{:02}:{:02}", secs / 60, secs % 60))
                                                    .size(12.0)
                                                    .monospace()
                                                    .color(TEXT_MUTED),
                                            );
                                        });
                                    });
                                    ui.add_space(9.0);
                                    ui.add(egui::ProgressBar::new(frac).desired_height(8.0));
                                }
                            }
                        } else if let Some(job) = active_job {
                            ui.ctx().request_repaint();
                            let stage = job.stage();
                            let mins = job.elapsed().as_secs() / 60;
                            let secs = job.elapsed().as_secs() % 60;
                            let eta_txt = estimate_build_eta(job.program_id, &stage, job.elapsed(), fr);
                            let pct = (stage.fraction().clamp(0.0, 1.0) * 100.0).round() as u32;
                            let step_txt = match &stage {
                                Stage::Downloading(p) => format!("Downloading portable Zig compiler ({:.0}%)", p * 100.0),
                                Stage::Generating => "Translating ARM11 & CRO modules to native C…".to_owned(),
                                Stage::Compiling { done, total } => format!("Compiling native units ({done} / {total})"),
                                Stage::Installing => "Linking native library…".to_owned(),
                                Stage::Done => "Launching game…".to_owned(),
                                Stage::Failed(e) => format!("Failed: {e}"),
                            };
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&job.name).size(15.5).strong().color(Color32::WHITE));
                                    ui.label(RichText::new(&step_txt).size(12.0).color(TEXT_SECONDARY));
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if glass_pill_button(ui, "Cancel", true) {
                                        actions.push(Action::CancelRecompile(job.program_id));
                                    }
                                    ui.add_space(10.0);
                                    let time_label = if let Some(ref eta) = eta_txt {
                                        format!("{mins:02}:{secs:02} · {eta}")
                                    } else {
                                        format!("{mins:02}:{secs:02}")
                                    };
                                    ui.label(RichText::new(time_label).size(12.0).monospace().color(TEXT_MUTED));
                                    ui.add_space(8.0);
                                    ui.label(RichText::new(format!("{pct}%")).size(16.5).strong().color(selected_spec.accent));
                                });
                            });
                            ui.add_space(9.0);
                            ui.add(egui::ProgressBar::new(stage.fraction().clamp(0.0, 1.0)).desired_height(8.0));
                        } else {
                            let selected_meta = find_game_meta(selected_tid, selected_rom.as_ref());
                            let is_recompiled = selected_meta.is_some_and(|g| g.recompiled)
                                || zakuro_core::recompiled::installed(selected_tid).is_some();

                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 14.0;
                                // Uncropped mini cover thumbnail in the Hero Dock (exact 400:352 ratio)
                                let (thumb_rect, _) = ui.allocate_exact_size(Vec2::new(56.0, 49.0), Sense::hover());
                                ui.painter().rect_filled(thumb_rect, CornerRadius::same(7), Color32::from_rgb(10, 12, 18));
                                if let Some((tid, tsize)) = selected_cover {
                                    let fit = fit_contain_rect(thumb_rect, tsize);
                                    let cp = ui.painter().with_clip_rect(thumb_rect);
                                    cp.image(
                                        tid,
                                        fit,
                                        Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                                        if selected_spec.wip { Color32::from_rgb(170, 175, 185) } else { Color32::WHITE },
                                    );
                                } else {
                                    paint_original_cover_art(ui.painter(), thumb_rect, selected_spec);
                                }
                                ui.painter().rect_stroke(
                                    thumb_rect,
                                    CornerRadius::same(7),
                                    Stroke::new(1.2, selected_spec.accent),
                                    StrokeKind::Inside,
                                );

                                ui.vertical(|ui| {
                                    let max_w = (cw - 420.0).max(140.0);
                                    ui.set_max_width(max_w);
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(selected_spec.full_name).size(19.0).strong().color(Color32::WHITE),
                                            )
                                            .truncate(),
                                        );
                                        if selected_spec.wip {
                                            egui::Frame::NONE
                                                .fill(Color32::from_rgba_unmultiplied(255, 159, 10, 34))
                                                .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 159, 10, 140)))
                                                .corner_radius(CornerRadius::same(6))
                                                .inner_margin(egui::Margin::symmetric(6, 1))
                                                .show(ui, |ui| {
                                                    ui.label(
                                                        RichText::new("SOON")
                                                            .size(10.0)
                                                            .strong()
                                                            .monospace()
                                                            .color(Color32::from_rgb(255, 198, 106)),
                                                    );
                                                });
                                        } else if selected_spec.is_beta() {
                                            egui::Frame::NONE
                                                .fill(Color32::from_rgba_unmultiplied(235, 138, 18, 44))
                                                .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 186, 66, 175)))
                                                .corner_radius(CornerRadius::same(6))
                                                .inner_margin(egui::Margin::symmetric(7, 1))
                                                .show(ui, |ui| {
                                                    ui.label(
                                                        RichText::new("WIP")
                                                            .size(10.0)
                                                            .strong()
                                                            .monospace()
                                                            .color(Color32::from_rgb(255, 212, 118)),
                                                    );
                                                });
                                        }
                                    });
                                    let is_gb_sel = is_gb_gen1_title(selected_tid);
                                    let is_gba_sel = is_gba_gen3_title(selected_tid);
                                    let is_nds_sel = is_nds_gen45_title(selected_tid);
                                    let dock_data_dir = crate::storage::active_data_dir()
                                        .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
                                    let subtitle = if selected_spec.wip {
                                        if fr {
                                            format!("{}  ·  En cours de développement — Bientôt disponible", selected_spec.generation)
                                        } else {
                                            format!("{}  ·  Work in Progress — Coming Soon", selected_spec.generation)
                                        }
                                    } else if is_gb_sel {
                                        if let Some(ref r) = selected_rom {
                                            let compiled = crate::gb_recomp::is_compiled_at(selected_tid, r, &dock_data_dir);
                                            if compiled {
                                                if fr {
                                                    format!("{}  ·  Prêt à jouer  ·  Binaire C natif", selected_spec.generation)
                                                } else {
                                                    format!("{}  ·  Ready to Play  ·  Native AOT", selected_spec.generation)
                                                }
                                            } else if fr {
                                                format!("{}  ·  ROM ajoutée  ·  Clique sur Compiler & Jouer", selected_spec.generation)
                                            } else {
                                                format!("{}  ·  ROM Added  ·  Click Compile & Play", selected_spec.generation)
                                            }
                                        } else if fr {
                                            format!("{}  ·  Dépose ou choisis ta ROM .gb / .gbc", selected_spec.generation)
                                        } else {
                                            format!("{}  ·  Drop or select your .gb / .gbc ROM to play", selected_spec.generation)
                                        }
                                    } else if is_gba_sel {
                                        if let Some(ref r) = selected_rom {
                                            let compiled = crate::gba_recomp::is_compiled_at(selected_tid, r, &dock_data_dir);
                                            let is_side_gba = selected_tid >= 0xFFFF_0099_0000_0000;
                                            if compiled {
                                                if is_side_gba {
                                                    if fr {
                                                        format!("{}  ·  Prêt à jouer  ·  Binaire C natif", selected_spec.generation)
                                                    } else {
                                                        format!("{}  ·  Ready to Play  ·  Native AOT", selected_spec.generation)
                                                    }
                                                } else if fr {
                                                    format!("{}  ·  Prêt à jouer  ·  Compatible Pokémon Bank", selected_spec.generation)
                                                } else {
                                                    format!("{}  ·  Ready to Play  ·  Pokémon Bank Ready", selected_spec.generation)
                                                }
                                            } else if fr {
                                                format!("{}  ·  ROM ajoutée  ·  Clique sur Compiler & Jouer", selected_spec.generation)
                                            } else {
                                                format!("{}  ·  ROM Added  ·  Click Compile & Play", selected_spec.generation)
                                            }
                                        } else if fr {
                                            format!("{}  ·  Dépose ou choisis ta ROM .gba", selected_spec.generation)
                                        } else {
                                            format!("{}  ·  Drop or select your .gba ROM to play", selected_spec.generation)
                                        }
                                    } else if is_nds_sel {
                                        if let Some(ref r) = selected_rom {
                                            let compiled = crate::nds_recomp::is_compiled_at(selected_tid, r, &dock_data_dir);
                                            if compiled {
                                                if fr {
                                                    format!("{}  ·  Prêt à jouer (Semi-AOT · BIOS recompilé)", selected_spec.generation)
                                                } else {
                                                    format!("{}  ·  Ready to Play (Semi-AOT · BIOS recompiled)", selected_spec.generation)
                                                }
                                            } else if fr {
                                                format!("{}  ·  ROM ajoutée (Semi-AOT)  ·  Clique sur Compiler & Jouer", selected_spec.generation)
                                            } else {
                                                format!("{}  ·  ROM Added (Semi-AOT)  ·  Click Compile & Play", selected_spec.generation)
                                            }
                                        } else if fr {
                                            format!("{}  ·  Semi-AOT (seul le BIOS est recompilé)  ·  Dépose ta ROM .nds", selected_spec.generation)
                                        } else {
                                            format!("{}  ·  Semi-AOT (BIOS-only recompiled)  ·  Drop your .nds ROM", selected_spec.generation)
                                        }
                                    } else if selected_rom.is_some() && is_recompiled {
                                        if fr {
                                            format!("{}  ·  Prêt à jouer  ·  HD natif & Ultrawide", selected_spec.generation)
                                        } else {
                                            format!("{}  ·  Ready to Play  ·  Native HD & Ultrawide", selected_spec.generation)
                                        }
                                    } else if selected_rom.is_some() {
                                        if fr {
                                            format!("{}  ·  ROM ajoutée  ·  Clique sur Jouer pour compiler en natif", selected_spec.generation)
                                        } else {
                                            format!("{}  ·  ROM Added  ·  Click Play to Compile Natively", selected_spec.generation)
                                        }
                                    } else if fr {
                                        format!("{}  ·  Dépose une ROM .3ds décryptée ou clique sur Ajouter ROM", selected_spec.generation)
                                    } else {
                                        format!("{}  ·  Drop a decrypted .3ds ROM or click Add ROM", selected_spec.generation)
                                    };
                                    ui.add(
                                        egui::Label::new(RichText::new(subtitle).size(12.0).color(TEXT_SECONDARY)).truncate(),
                                    );
                                });

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    let play_txt = if fr { "Jouer" } else { "Play" };
                                    let compile_play_txt = if fr { "Compiler & Jouer" } else { "Compile & Play" };
                                    let recompile_txt = if fr { "Recompiler" } else { "Recompile" };
                                    let change_txt = if fr { "Changer…" } else { "Change…" };
                                    let add_rom_txt = if fr { "Ajouter ROM…" } else { "Add ROM…" };

                                    if is_gb_gen1_title(selected_tid) {
                                        if let Some(ref rom) = selected_rom {
                                            let data_dir = crate::storage::active_data_dir()
                                                .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
                                            let compiled = crate::gb_recomp::is_compiled_at(selected_tid, rom, &data_dir);
                                            let play_lbl = if compiled { play_txt } else { compile_play_txt };
                                            if accent_cta_button(ui, if compiled { 134.0 } else { 156.0 }, 40.0, play_lbl, selected_spec.accent) {
                                                if compiled {
                                                    match crate::gb3d::open_gb3d(selected_tid, selected_spec.full_name, rom, &data_dir) {
                                                        Ok(()) => actions.push(Action::Quit),
                                                        Err(err) => *toast = Some((err, std::time::Instant::now())),
                                                    }
                                                } else {
                                                    open_gb_recomp_prompt(selected_tid, rom.clone());
                                                }
                                            }
                                            if secondary_dock_button(ui, 108.0, 40.0, recompile_txt) {
                                                open_gb_recomp_prompt(selected_tid, rom.clone());
                                            }
                                            if secondary_dock_button(ui, 102.0, 40.0, change_txt) {
                                                let _ = pick_gb_rom(settings, selected_tid);
                                                actions.push(Action::Settings);
                                            }
                                        } else if accent_cta_button(ui, 168.0, 40.0, add_rom_txt, selected_spec.accent) {
                                            let _ = pick_gb_rom(settings, selected_tid);
                                            actions.push(Action::Settings);
                                        }
                                    } else if is_gba_gen3_title(selected_tid) {
                                        if let Some(ref rom) = selected_rom {
                                            let data_dir = crate::storage::active_data_dir()
                                                .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
                                            let compiled = crate::gba_recomp::is_compiled_at(selected_tid, rom, &data_dir);
                                            let play_lbl = if compiled { play_txt } else { compile_play_txt };
                                            if accent_cta_button(ui, if compiled { 134.0 } else { 156.0 }, 40.0, play_lbl, selected_spec.accent) {
                                                if compiled {
                                                    match crate::gba_recomp::launch_compiled(selected_tid, selected_spec.full_name, rom, &data_dir) {
                                                        Ok(()) => actions.push(Action::Quit),
                                                        Err(err) => *toast = Some((err, std::time::Instant::now())),
                                                    }
                                                } else {
                                                    crate::gba_recomp::start_background_recompile(
                                                        selected_tid,
                                                        selected_spec.full_name.to_owned(),
                                                        rom.clone(),
                                                        data_dir.clone(),
                                                        data_dir.clone(),
                                                    );
                                                }
                                            }
                                            if secondary_dock_button(ui, 108.0, 40.0, recompile_txt) {
                                                let out_dir = crate::gba_recomp::recomp_dir(selected_tid, &data_dir);
                                                let _ = fs::remove_file(out_dir.join("recomp.sha256"));
                                                crate::gba_recomp::start_background_recompile(
                                                    selected_tid,
                                                    selected_spec.full_name.to_owned(),
                                                    rom.clone(),
                                                    data_dir.clone(),
                                                    data_dir,
                                                );
                                            }
                                            if secondary_dock_button(ui, 102.0, 40.0, change_txt) {
                                                let _ = pick_gba_rom(settings, selected_tid);
                                                actions.push(Action::Settings);
                                            }
                                        } else if accent_cta_button(ui, 168.0, 40.0, add_rom_txt, selected_spec.accent) {
                                            let _ = pick_gba_rom(settings, selected_tid);
                                            actions.push(Action::Settings);
                                        }
                                    } else if is_nds_gen45_title(selected_tid) {
                                        if let Some(ref rom) = selected_rom {
                                            let data_dir = crate::storage::active_data_dir()
                                                .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
                                            let compiled = crate::nds_recomp::is_compiled_at(selected_tid, rom, &data_dir);
                                            let play_lbl = if compiled { play_txt } else { compile_play_txt };
                                            if accent_cta_button(ui, if compiled { 134.0 } else { 156.0 }, 40.0, play_lbl, selected_spec.accent) {
                                                if compiled {
                                                    match crate::nds_recomp::launch_compiled(selected_tid, selected_spec.full_name, rom, &data_dir, &data_dir) {
                                                        Ok(()) => actions.push(Action::Quit),
                                                        Err(err) => *toast = Some((err, std::time::Instant::now())),
                                                    }
                                                } else {
                                                    crate::nds_recomp::start_background_recompile(
                                                        selected_tid,
                                                        selected_spec.full_name.to_owned(),
                                                        rom.clone(),
                                                        data_dir.clone(),
                                                        data_dir.clone(),
                                                    );
                                                }
                                            }
                                            if secondary_dock_button(ui, 108.0, 40.0, recompile_txt) {
                                                let out_dir = crate::nds_recomp::recomp_dir(selected_tid, &data_dir);
                                                let _ = fs::remove_file(out_dir.join("rom.sha256"));
                                                crate::nds_recomp::start_background_recompile(
                                                    selected_tid,
                                                    selected_spec.full_name.to_owned(),
                                                    rom.clone(),
                                                    data_dir.clone(),
                                                    data_dir,
                                                );
                                            }
                                            if secondary_dock_button(ui, 102.0, 40.0, change_txt) {
                                                let _ = pick_nds_rom(settings, selected_tid);
                                                actions.push(Action::Settings);
                                            }
                                        } else if accent_cta_button(ui, 168.0, 40.0, add_rom_txt, selected_spec.accent) {
                                            let _ = pick_nds_rom(settings, selected_tid);
                                            actions.push(Action::Settings);
                                        }
                                    } else if let Some(ref rom) = selected_rom {
                                        let compiled_3ds = find_game_meta(selected_tid, Some(rom)).is_some_and(|g| g.recompiled)
                                            || zakuro_core::recompiled::installed(selected_tid).is_some();
                                        let play_lbl = if compiled_3ds { play_txt } else { compile_play_txt };
                                        if accent_cta_button(ui, if compiled_3ds { 134.0 } else { 156.0 }, 40.0, play_lbl, selected_spec.accent) {
                                            actions.push(Action::Play(rom.clone()));
                                        }
                                        if secondary_dock_button(ui, 108.0, 40.0, recompile_txt) {
                                            actions.push(Action::ForceRecompileRom(rom.clone()));
                                        }
                                        if secondary_dock_button(ui, 102.0, 40.0, change_txt) {
                                            actions.push(Action::PickRomFile);
                                        }
                                    } else if selected_spec.wip {
                                        if secondary_dock_button(ui, 168.0, 40.0, if fr { "Bientôt · Soon" } else { "Coming Soon" }) {
                                            *toast = Some((
                                                if fr {
                                                    format!("{} — En cours de développement", selected_spec.full_name)
                                                } else {
                                                    format!("{} — Work in Progress (Coming Soon)", selected_spec.full_name)
                                                },
                                                std::time::Instant::now(),
                                            ));
                                        }
                                    } else if accent_cta_button(ui, 168.0, 40.0, add_rom_txt, selected_spec.accent) {
                                        actions.push(Action::PickRomFile);
                                    }
                                });
                            });

                            if selected_rom.is_some()
                                && !is_gb_gen1_title(selected_tid)
                                && !is_gba_gen3_title(selected_tid)
                                && !is_nds_gen45_title(selected_tid)
                            {
                                ui.add_space(9.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    if let Some(ref upd_path) = selected_update {
                                        let short_name = upd_path
                                            .file_name()
                                            .map(|n| n.to_string_lossy().into_owned())
                                            .unwrap_or_else(|| "Update.cia".to_owned());
                                        if glass_pill_button(
                                            ui,
                                            &format!("Update: {}", controller_ui::truncate_label(&short_name, 20)),
                                            true,
                                        ) {
                                            actions.push(Action::PickUpdateFile);
                                        }
                                        if glass_pill_button(ui, "x", true) {
                                            actions.push(Action::ClearUpdateFile);
                                        }
                                    } else if glass_pill_button(ui, "+ Update .cia", true) {
                                        actions.push(Action::PickUpdateFile);
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if glass_pill_button(ui, "Game Mods (GameBanana)", true) {
                                            *mods_open = true;
                                        }
                                    });
                                });
                            }
                        }
                    });
            });
        });

        // Semi-AOT Info Modal (opened by clicking the "SEMI-AOT (i)" badge on any DS cover)
        if SEMI_AOT_INFO_OPEN.load(Ordering::Relaxed) {
            let ctx = ui.ctx().clone();
            let mut close_info = ctx.input(|i| i.key_pressed(egui::Key::Escape));
            egui::Area::new(egui::Id::new("nds_semi_aot_scrim"))
                .order(egui::Order::Foreground)
                .fixed_pos(full_rect.min)
                .show(&ctx, |ui| {
                    let (r, resp) = ui.allocate_exact_size(full_rect.size(), Sense::click());
                    ui.painter().rect_filled(r, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(6, 9, 16, 178));
                    if resp.clicked() {
                        close_info = true;
                    }
                });
            egui::Area::new(egui::Id::new("nds_semi_aot_modal"))
                .order(egui::Order::Tooltip)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(&ctx, |ui| {
                    egui::Frame::NONE
                        .fill(Color32::from_rgba_unmultiplied(20, 24, 36, 248))
                        .stroke(Stroke::new(1.2, Color32::from_rgba_unmultiplied(235, 146, 22, 180)))
                        .corner_radius(CornerRadius::same(16))
                        .inner_margin(egui::Margin::same(22))
                        .show(ui, |ui| {
                            ui.set_max_width(430.0);
                            ui.horizontal(|ui| {
                                egui::Frame::NONE
                                    .fill(Color32::from_rgba_unmultiplied(235, 146, 22, 238))
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(egui::Margin::symmetric(8, 3))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new("SEMI-AOT")
                                                .monospace()
                                                .strong()
                                                .size(11.0)
                                                .color(Color32::from_rgb(18, 12, 6)),
                                        );
                                    });
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(if fr {
                                        "Nintendo DS · Recompilation partielle"
                                    } else {
                                        "Nintendo DS · Partial Recompilation"
                                    })
                                    .strong()
                                    .size(15.5)
                                    .color(TEXT_PRIMARY),
                                );
                            });
                            ui.add_space(12.0);
                            ui.label(
                                RichText::new(if fr {
                                    "Pour les jeux Nintendo DS, seul le BIOS (FreeBIOS ARM9 & ARM7) est recompilé statiquement en AOT pour le moment.\n\nLe code du jeu DS tourne encore via l'interpréteur de nds_runner, contrairement aux jeux Game Boy, GBC, GBA et 3DS qui sont 100% recompilés AOT."
                                } else {
                                    "For Nintendo DS games, only the BIOS (FreeBIOS ARM9 & ARM7) is statically recompiled AOT for now.\n\nDS game code currently runs via the nds_runner interpreter, unlike Game Boy, GBC, GBA, and 3DS games which are 100% AOT recompiled."
                                })
                                .size(13.0)
                                .color(TEXT_SECONDARY),
                            );
                            ui.add_space(16.0);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn = egui::Button::new(
                                    RichText::new(if fr { "Compris" } else { "Got it" })
                                        .strong()
                                        .size(13.0)
                                        .color(Color32::WHITE),
                                )
                                .fill(Color32::from_rgb(30, 144, 255))
                                .corner_radius(CornerRadius::same(10))
                                .min_size(Vec2::new(96.0, 32.0));
                                if ui.add(btn).clicked() {
                                    close_info = true;
                                }
                            });
                        });
                });
            if close_info {
                SEMI_AOT_INFO_OPEN.store(false, Ordering::Relaxed);
            }
        }

        // Floating Toast
        if let Some((text, since)) = toast.as_ref() {
            if since.elapsed() < std::time::Duration::from_millis(2600) {
                let ctx = ui.ctx().clone();
                egui::Area::new(egui::Id::new("launcher_toast"))
                    .order(egui::Order::Foreground)
                    .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 58.0))
                    .interactable(false)
                    .show(&ctx, |ui| {
                        egui::Frame::NONE
                            .fill(Color32::from_rgba_unmultiplied(16, 18, 26, 238))
                            .stroke(Stroke::new(1.0, BORDER_STRONG))
                            .corner_radius(CornerRadius::same(14))
                            .inner_margin(egui::Margin::symmetric(16, 7))
                            .show(ui, |ui| {
                                ui.label(RichText::new(text).size(12.8).color(TEXT_PRIMARY));
                            });
                    });
                ctx.request_repaint();
            } else {
                *toast = None;
            }
        }

        // Drag-and-Drop Overlay
        if hovering_file {
            let ctx = ui.ctx().clone();
            egui::Area::new(egui::Id::new("blueorb_drop_overlay"))
                .order(egui::Order::Foreground)
                .fixed_pos(full_rect.min)
                .interactable(false)
                .show(&ctx, |ui| {
                    ui.set_min_size(full_rect.size());
                    ui.set_max_size(full_rect.size());
                    ui.painter().rect_filled(full_rect, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(8, 10, 16, 192));
                    let drop_card = Rect::from_center_size(
                        full_rect.center(),
                        Vec2::new((full_rect.width() - 64.0).clamp(280.0, 520.0), 168.0),
                    );
                    ui.painter().rect_filled(drop_card, CornerRadius::same(16), Color32::from_rgba_unmultiplied(22, 24, 34, 240));
                    ui.painter().rect_stroke(drop_card, CornerRadius::same(16), Stroke::new(1.8, selected_spec.accent), StrokeKind::Inside);
                    paint_orb_badge(ui.painter(), Pos2::new(drop_card.center().x, drop_card.top() + 44.0), 20.0, selected_spec.accent);
                    ui.painter().text(
                        Pos2::new(drop_card.center().x, drop_card.center().y + 10.0),
                        Align2::CENTER_CENTER,
                        if fr {
                            "Dépose une ROM Pokémon (.gb / .gbc / .gba / .3ds / .cia)"
                        } else {
                            "Drop any Pokémon ROM (.gb / .gbc / .gba / .3ds / .cia)"
                        },
                        FontId::proportional(17.5),
                        Color32::WHITE,
                    );
                    ui.painter().text(
                        Pos2::new(drop_card.center().x, drop_card.center().y + 38.0),
                        Align2::CENTER_CENTER,
                        if fr {
                            "Détection auto : Gen 1 (GB) · Gen 2 (GBC) · Gen 3 (GBA) · Gen 6 & 7 (3DS)"
                        } else {
                            "Auto-detects Gen 1 (GB) · Gen 2 (GBC) · Gen 3 (GBA) · Gen 6 & 7 (3DS)"
                        },
                        FontId::proportional(11.8),
                        TEXT_SECONDARY,
                    );
                });
        }
    });

    // Right-click Per-Game Settings modal (all-in-one Apple Dark Glass: Game & ROM | Graphics & Enhancements)
    let modal_state = game_settings_modal().lock().ok().and_then(|g| *g);
    if let Some((tid, mut modal_tab)) = modal_state {
        let mut close_modal = false;
        let spec = spec_for_title(tid);
        let rom = rom_for_title(settings, tid);
        let upd = update_for_title(settings, tid);
        let modal_cover = get_or_request_cover(ui.ctx(), icons, spec, allow_covers);
        let ctx = ui.ctx().clone();
        let screen = ctx.content_rect();

        egui::Area::new(egui::Id::new("blueorb_game_cfg_scrim"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .interactable(true)
            .show(&ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(r, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(4, 6, 10, 178));
                if resp.clicked() {
                    close_modal = true;
                }
            });

        let win_w = (screen.width() - 32.0).clamp(380.0, 560.0);
        let win_h = (screen.height() - 32.0).clamp(380.0, 560.0);
        egui::Area::new(egui::Id::new("blueorb_game_cfg_modal"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(&ctx, |ui| {
                ui.set_min_size(Vec2::new(win_w, win_h));
                ui.set_max_size(Vec2::new(win_w, win_h));
                let rect = Rect::from_min_size(ui.max_rect().min, Vec2::new(win_w, win_h));
                ui.painter().rect_filled(rect, CornerRadius::same(16), Color32::from_rgba_unmultiplied(20, 22, 30, 248));
                ui.painter().rect_stroke(rect, CornerRadius::same(16), Stroke::new(1.2, spec.accent), StrokeKind::Inside);

                egui::Frame::NONE
                    .inner_margin(egui::Margin { left: 20, right: 20, top: 16, bottom: 16 })
                    .show(ui, |ui| {
                        let cw = (win_w - 40.0).max(280.0);
                        ui.set_min_width(cw);
                        ui.set_max_width(cw);

                        // Header with uncropped game cover + title + Done
                        ui.horizontal(|ui| {
                            let (thumb, _) = ui.allocate_exact_size(Vec2::new(48.0, 42.0), Sense::hover());
                            ui.painter().rect_filled(thumb, CornerRadius::same(7), Color32::from_rgb(10, 12, 18));
                            if let Some((ctid, tsize)) = modal_cover {
                                let fit = fit_contain_rect(thumb, tsize);
                                ui.painter().image(
                                    ctid,
                                    fit,
                                    Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                            } else {
                                paint_original_cover_art(ui.painter(), thumb, spec);
                            }
                            ui.add_space(10.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(spec.full_name).size(16.5).strong().color(Color32::WHITE));
                                ui.label(
                                    RichText::new(format!("{}  ·  {}", spec.generation, title_key(tid)))
                                        .size(11.0)
                                        .monospace()
                                        .color(TEXT_SECONDARY),
                                );
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if controller_ui::secondary_button(ui, 68.0, 28.0, if fr { "Fermer" } else { "Done" }, true) {
                                    close_modal = true;
                                }
                            });
                        });
                        ui.add_space(12.0);

                        let is_gb_title = is_gb_gen1_title(tid);
                        let is_gba_title = is_gba_gen3_title(tid);
                        let is_nds_title = is_nds_gen45_title(tid);
                        if !is_gb_title && !is_gba_title && !is_nds_title {
                            // Clean 2-tab Apple segmented pill (3DS titles only)
                            let tabs = [
                                (0u8, if fr { "Jeu & ROM" } else { "Game & ROM" }),
                                (1u8, if fr { "Graphismes & Langue" } else { "Graphics & Language" }),
                            ];
                            if let Some(t) = controller_ui::segmented_pill(ui, cw, 30.0, modal_tab, &tabs, "game_cfg_tabs") {
                                modal_tab = t;
                            }
                            ui.add_space(12.0);
                        } else {
                            modal_tab = 0;
                        }

                        // Scrollable middle area so footer stays neatly anchored strictly inside the rounded border
                        let scroll_h = (win_h - 208.0).max(150.0);
                        egui::ScrollArea::vertical()
                            .id_salt("blueorb_game_cfg_scroll")
                            .max_height(scroll_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let sw = (ui.available_width() - 4.0).max(240.0);
                                if is_nds_title {
                                    let data_dir = crate::storage::active_data_dir()
                                        .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
                                    let compiled = rom
                                        .as_ref()
                                        .is_some_and(|rp| crate::nds_recomp::is_compiled_at(tid, rp, &data_dir));
                                    controller_ui::frosted_card(ui, sw, |ui, _| {
                                        controller_ui::section_title(
                                            ui,
                                            if fr { "Moteur Nintendo DS · WIP (ndsrecomp)" } else { "Nintendo DS Recomp Runtime · WIP (ndsrecomp)" },
                                            Some(if fr {
                                                "Recompilateur Nintendo DS expérimental (RetroPortingToolKit/ndsrecomp) avec FreeBIOS recompilé, Direct Boot, RTC et sauvegarde Flash 512 Ko."
                                            } else {
                                                "Experimental Nintendo DS recompiler runtime (RetroPortingToolKit/ndsrecomp) with recompiled FreeBIOS, Direct Boot, host RTC & 512 KB Flash saves."
                                            }),
                                        );
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(if fr { "Statut :" } else { "Build Status:" }).size(12.0).color(TEXT_SECONDARY));
                                            ui.label(
                                                RichText::new(if compiled {
                                                    if fr { "Prêt (profil cartouche en cache)" } else { "Ready (cartridge profile cached)" }
                                                } else if fr {
                                                    "Non préparé"
                                                } else {
                                                    "Not prepared yet"
                                                })
                                                .size(12.0)
                                                .strong()
                                                .color(if compiled { Color32::from_rgb(72, 224, 130) } else { TEXT_MUTED }),
                                            );
                                        });
                                    });
                                    ui.add_space(10.0);

                                    controller_ui::frosted_card(ui, sw, |ui, _| {
                                        controller_ui::section_title(ui, if fr { "ROM & Sauvegarde (.sav 512 Ko)" } else { "ROM & Save Data (.sav 512 KB)" }, None);
                                        ui.horizontal(|ui| {
                                            let rom_txt = rom
                                                .as_ref()
                                                .and_then(|p| p.file_name())
                                                .map(|n| n.to_string_lossy().into_owned())
                                                .unwrap_or_else(|| if fr { "Aucune ROM sélectionnée".to_owned() } else { "No ROM selected".to_owned() });
                                            ui.label(RichText::new("ROM:").size(12.0).color(TEXT_SECONDARY));
                                            ui.label(
                                                RichText::new(controller_ui::truncate_label(&rom_txt, 30))
                                                    .size(12.0)
                                                    .monospace()
                                                    .color(TEXT_PRIMARY),
                                            );
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if controller_ui::secondary_button(ui, 118.0, 26.0, if fr { "Choisir .nds…" } else { "Select .nds…" }, true) {
                                                    let _ = pick_nds_rom(settings, tid);
                                                    actions.push(Action::Settings);
                                                    close_modal = true;
                                                }
                                            });
                                        });
                                        ui.add_space(8.0);
                                        let sav_file = crate::nds_recomp::default_save_path(tid, &data_dir);
                                        let has_save = sav_file.is_file();
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(if fr { "Sauvegarde :" } else { "Save Data:" }).size(12.0).color(TEXT_SECONDARY));
                                            ui.label(
                                                RichText::new(if has_save {
                                                    if fr { "Présente (.sav)" } else { "Present (.sav)" }
                                                } else if fr {
                                                    "Aucune"
                                                } else {
                                                    "None"
                                                })
                                                .size(12.0)
                                                .monospace()
                                                .color(if has_save { Color32::from_rgb(72, 224, 130) } else { TEXT_MUTED }),
                                            );
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if has_save && controller_ui::danger_button(ui, 110.0, 26.0, if fr { "Supprimer…" } else { "Delete…" }) {
                                                    let confirm = rfd::MessageDialog::new()
                                                        .set_level(rfd::MessageLevel::Warning)
                                                        .set_title(format!("Delete Save — {}", spec.full_name))
                                                        .set_description(if fr {
                                                            format!("Supprimer la sauvegarde locale de {} ?", spec.full_name)
                                                        } else {
                                                            format!("Permanently delete the local save for {}?", spec.full_name)
                                                        })
                                                        .set_buttons(rfd::MessageButtons::YesNo)
                                                        .show();
                                                    if confirm == rfd::MessageDialogResult::Yes {
                                                        let _ = fs::remove_file(&sav_file);
                                                    }
                                                }
                                            });
                                        });
                                    });
                                } else if is_gba_title {
                                    let data_dir = crate::storage::active_data_dir()
                                        .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
                                    let compiled = rom
                                        .as_ref()
                                        .is_some_and(|rp| crate::gba_recomp::is_compiled_at(tid, rp, &data_dir));
                                    controller_ui::frosted_card(ui, sw, |ui, _| {
                                        controller_ui::section_title(
                                            ui,
                                            if fr { "Moteur Natif GBA (gba-recomp)" } else { "GBA Native AOT Runtime (gba-recomp)" },
                                            Some(if fr {
                                                "Recompilation statique ARM7TDMI → C11 (JRickey/gba-recomp) avec BIOS HLE intégré, manettes et compatibilité Pokémon Bank Gen 3."
                                            } else {
                                                "Static AOT ARM7TDMI → C11 recompilation (JRickey/gba-recomp) with built-in BIOS HLE, controller support & Gen 3 Pokémon Bank."
                                            }),
                                        );
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(if fr { "Compilation :" } else { "Build Status:" }).size(12.0).color(TEXT_SECONDARY));
                                            ui.label(
                                                RichText::new(if compiled {
                                                    if fr { "Prêt (bibliothèque native en cache)" } else { "Ready (native library cached)" }
                                                } else if fr {
                                                    "Non recompilé"
                                                } else {
                                                    "Not compiled yet"
                                                })
                                                .size(12.0)
                                                .strong()
                                                .color(if compiled { Color32::from_rgb(72, 224, 130) } else { TEXT_MUTED }),
                                            );
                                        });
                                    });
                                    ui.add_space(10.0);

                                    controller_ui::frosted_card(ui, sw, |ui, _| {
                                        controller_ui::section_title(ui, if fr { "ROM & Sauvegarde (.sav 128 Ko)" } else { "ROM & Save Data (.sav 128 KB)" }, None);
                                        ui.horizontal(|ui| {
                                            let rom_txt = rom
                                                .as_ref()
                                                .and_then(|p| p.file_name())
                                                .map(|n| n.to_string_lossy().into_owned())
                                                .unwrap_or_else(|| if fr { "Aucune ROM sélectionnée".to_owned() } else { "No ROM selected".to_owned() });
                                            ui.label(RichText::new("ROM:").size(12.0).color(TEXT_SECONDARY));
                                            ui.label(
                                                RichText::new(controller_ui::truncate_label(&rom_txt, 30))
                                                    .size(12.0)
                                                    .monospace()
                                                    .color(TEXT_PRIMARY),
                                            );
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if controller_ui::secondary_button(ui, 118.0, 26.0, if fr { "Choisir .gba…" } else { "Select .gba…" }, true) {
                                                    let _ = pick_gba_rom(settings, tid);
                                                    actions.push(Action::Settings);
                                                    close_modal = true;
                                                }
                                            });
                                        });
                                        ui.add_space(8.0);
                                        let save_dir = crate::gba_recomp::save_dir_for_title(tid, &data_dir);
                                        let sav_file = crate::gba_recomp::default_save_path(tid, &data_dir);
                                        let has_save = sav_file.is_file()
                                            || fs::read_dir(&save_dir).ok().is_some_and(|rd| {
                                                rd.flatten().any(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("sav")))
                                            });
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(if fr { "Sauvegarde :" } else { "Save Data:" }).size(12.0).color(TEXT_SECONDARY));
                                            ui.label(
                                                RichText::new(if has_save {
                                                    if fr { "Présente (.sav)" } else { "Present (.sav)" }
                                                } else if fr {
                                                    "Aucune"
                                                } else {
                                                    "None"
                                                })
                                                .size(12.0)
                                                .monospace()
                                                .color(if has_save { Color32::from_rgb(72, 224, 130) } else { TEXT_MUTED }),
                                            );
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if has_save && controller_ui::danger_button(ui, 110.0, 26.0, if fr { "Supprimer…" } else { "Delete…" }) {
                                                    let confirm = rfd::MessageDialog::new()
                                                        .set_level(rfd::MessageLevel::Warning)
                                                        .set_title(format!("Delete Save — {}", spec.full_name))
                                                        .set_description(if fr {
                                                            format!("Supprimer la sauvegarde locale de {} ?", spec.full_name)
                                                        } else {
                                                            format!("Permanently delete the local save for {}?", spec.full_name)
                                                        })
                                                        .set_buttons(rfd::MessageButtons::YesNo)
                                                        .show();
                                                    if confirm == rfd::MessageDialogResult::Yes {
                                                        let _ = fs::remove_file(&sav_file);
                                                        *toast = Some((
                                                            if fr { format!("Sauvegarde supprimée : {}", spec.short_name) } else { format!("Save deleted: {}", spec.short_name) },
                                                            std::time::Instant::now(),
                                                        ));
                                                    }
                                                }
                                                if controller_ui::secondary_button(ui, 118.0, 26.0, if fr { "Importer .sav…" } else { "Import .sav…" }, true) {
                                                    if let Some(picked) = rfd::FileDialog::new()
                                                        .add_filter("GBA Save", &["sav", "SAV"])
                                                        .pick_file()
                                                    {
                                                        if let Ok(raw) = fs::read(&picked) {
                                                            if raw.len() >= 0x20000 {
                                                                let _ = fs::create_dir_all(&save_dir);
                                                                if fs::write(&sav_file, &raw[..0x20000]).is_ok() {
                                                                    *toast = Some((
                                                                        if fr { format!("Save GBA importée : {}", spec.short_name) } else { format!("GBA save imported: {}", spec.short_name) },
                                                                        std::time::Instant::now(),
                                                                    ));
                                                                }
                                                            } else {
                                                                *toast = Some((
                                                                    if fr { "Fichier .sav GBA invalide (128 Ko requis)".to_owned() } else { "Invalid GBA .sav file (128 KB required)".to_owned() },
                                                                    std::time::Instant::now(),
                                                                ));
                                                            }
                                                        }
                                                    }
                                                }
                                            });
                                        });
                                    });
                                    ui.add_space(10.0);

                                    // Custom / Auto-Downloaded Screen Border + Browse Library (GBA)
                                    draw_border_settings_card(
                                        ui,
                                        sw,
                                        tid,
                                        spec.short_name,
                                        &data_dir,
                                        true,
                                        fr,
                                        toast,
                                    );
                                } else if is_gb_title {
                                    // Dedicated clean GB / GBC configuration view (no 3DS Ultra Moon / .cia clutter!)
                                    let data_dir = crate::storage::active_data_dir()
                                        .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
                                    let compiled = rom
                                        .as_ref()
                                        .is_some_and(|rp| crate::gb_recomp::is_compiled_at(tid, rp, &data_dir));
                                    controller_ui::frosted_card(ui, sw, |ui, _| {
                                        controller_ui::section_title(
                                            ui,
                                            if fr { "Moteur Natif Game Boy / GBC" } else { "Game Boy / GBC Native AOT Runtime" },
                                            Some(if fr {
                                                "Recompilation statique en C (gb-recompiled) avec menu BlueOrb, blueprint manette et Fast Forward en toggle."
                                            } else {
                                                "Static AOT C recompilation (gb-recompiled) with BlueOrb pause menu, visual controller blueprint & Fast Forward toggle."
                                            }),
                                        );
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(if fr { "Compilation :" } else { "Build Status:" }).size(12.0).color(TEXT_SECONDARY));
                                            ui.label(
                                                RichText::new(if compiled {
                                                    if fr { "Prêt (binaire natif compilé)" } else { "Ready (native binary compiled)" }
                                                } else if fr {
                                                    "Non recompilé"
                                                } else {
                                                    "Not compiled yet"
                                                })
                                                .size(12.0)
                                                .strong()
                                                .color(if compiled { Color32::from_rgb(72, 224, 130) } else { TEXT_MUTED }),
                                            );
                                        });
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new(if fr {
                                                "Astuce : appuie sur Échap (ou le bouton Menu de la manette) en jeu pour ouvrir les réglages Vidéo, Audio, Manette et Save States."
                                            } else {
                                                "Tip: press Esc (or your controller Menu button) in-game for Video, Audio, Controller Blueprint & Save States."
                                            })
                                            .size(11.0)
                                            .color(TEXT_SECONDARY),
                                        );
                                    });
                                    ui.add_space(10.0);

                                    controller_ui::frosted_card(ui, sw, |ui, _| {
                                        controller_ui::section_title(ui, if fr { "ROM & Sauvegarde (.sav)" } else { "ROM & Save Data (.sav)" }, None);
                                        ui.horizontal(|ui| {
                                            let rom_txt = rom
                                                .as_ref()
                                                .and_then(|p| p.file_name())
                                                .map(|n| n.to_string_lossy().into_owned())
                                                .unwrap_or_else(|| if fr { "Aucune ROM sélectionnée".to_owned() } else { "No ROM selected".to_owned() });
                                            ui.label(RichText::new("ROM:").size(12.0).color(TEXT_SECONDARY));
                                            ui.label(
                                                RichText::new(controller_ui::truncate_label(&rom_txt, 30))
                                                    .size(12.0)
                                                    .monospace()
                                                    .color(TEXT_PRIMARY),
                                            );
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if controller_ui::secondary_button(ui, 118.0, 26.0, if fr { "Choisir ROM…" } else { "Select ROM…" }, true) {
                                                    let _ = pick_gb_rom(settings, tid);
                                                    actions.push(Action::Settings);
                                                    close_modal = true;
                                                }
                                            });
                                        });
                                        ui.add_space(8.0);
                                        let save_dir = crate::gb_recomp::save_dir_for_title(tid, &data_dir);
                                        let sav_file = save_dir.join(format!("gb_{tid:016X}.sav"));
                                        let has_save = sav_file.is_file()
                                            || fs::read_dir(&save_dir).ok().is_some_and(|rd| {
                                                rd.flatten().any(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("sav")))
                                            });
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(if fr { "Sauvegarde :" } else { "Save Data:" }).size(12.0).color(TEXT_SECONDARY));
                                            ui.label(
                                                RichText::new(if has_save {
                                                    if fr { "Présente (.sav)" } else { "Present (.sav)" }
                                                } else if fr {
                                                    "Aucune"
                                                } else {
                                                    "None"
                                                })
                                                .size(12.0)
                                                .monospace()
                                                .color(if has_save { Color32::from_rgb(72, 224, 130) } else { TEXT_MUTED }),
                                            );
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if has_save && controller_ui::danger_button(ui, 110.0, 26.0, if fr { "Supprimer…" } else { "Delete…" }) {
                                                    let confirm = rfd::MessageDialog::new()
                                                        .set_level(rfd::MessageLevel::Warning)
                                                        .set_title(format!("Delete Save — {}", spec.full_name))
                                                        .set_description(if fr {
                                                            format!("Supprimer la sauvegarde locale de {} ?", spec.full_name)
                                                        } else {
                                                            format!("Permanently delete the local save for {}?", spec.full_name)
                                                        })
                                                        .set_buttons(rfd::MessageButtons::YesNo)
                                                        .show();
                                                    if confirm == rfd::MessageDialogResult::Yes {
                                                        let _ = fs::remove_dir_all(&save_dir);
                                                        *toast = Some((
                                                            if fr { format!("Sauvegarde supprimée : {}", spec.short_name) } else { format!("Save deleted: {}", spec.short_name) },
                                                            std::time::Instant::now(),
                                                        ));
                                                    }
                                                }
                                                if controller_ui::secondary_button(ui, 118.0, 26.0, if fr { "Importer .sav…" } else { "Import .sav…" }, true) {
                                                    if let Some(picked) = rfd::FileDialog::new()
                                                        .add_filter("Game Boy Save", &["sav", "SAV"])
                                                        .pick_file()
                                                    {
                                                        if let Ok(raw) = fs::read(&picked) {
                                                            if raw.len() >= 32768 {
                                                                let _ = fs::create_dir_all(&save_dir);
                                                                // Trim any trailing 48-byte emulator RTC footer cleanly to 32 KiB
                                                                if fs::write(&sav_file, &raw[..32768]).is_ok() {
                                                                    *toast = Some((
                                                                        if fr { format!("Save importée : {}", spec.short_name) } else { format!("Save imported: {}", spec.short_name) },
                                                                        std::time::Instant::now(),
                                                                    ));
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            });
                                        });
                                    });
                                    ui.add_space(10.0);

                                    // Custom / Auto-Downloaded Screen Border + Browse Library (GB/GBC)
                                    draw_border_settings_card(
                                        ui,
                                        sw,
                                        tid,
                                        spec.short_name,
                                        &data_dir,
                                        false,
                                        fr,
                                        toast,
                                    );
                                } else if modal_tab == 0 {
                                    // TAB 0: Game Enhancements + ROM & Update (all 8 3DS Pokémon titles!)
                                    controller_ui::frosted_card(ui, sw, |ui, icw| {
                                        let (section_hdr, excl_title, excl_desc) = match tid {
                                            TITLE_AS => (
                                                "Game Enhancements & ROM Mods (Alpha Sapphire)",
                                                "Include Omega Ruby Exclusives",
                                                "Mixes Omega Ruby version-exclusive Pokémon into wild encounters.",
                                            ),
                                            TITLE_OR => (
                                                "Game Enhancements & ROM Mods (Omega Ruby)",
                                                "Include Alpha Sapphire Exclusives",
                                                "Mixes Alpha Sapphire version-exclusive Pokémon into wild encounters.",
                                            ),
                                            TITLE_X => (
                                                "Game Enhancements & ROM Mods (Pokémon X)",
                                                "Include Pokémon Y Exclusives",
                                                "Mixes Pokémon Y version-exclusive Pokémon into Kalos wild encounters.",
                                            ),
                                            TITLE_Y => (
                                                "Game Enhancements & ROM Mods (Pokémon Y)",
                                                "Include Pokémon X Exclusives",
                                                "Mixes Pokémon X version-exclusive Pokémon into Kalos wild encounters.",
                                            ),
                                            TITLE_SUN => (
                                                "Game Enhancements & ROM Mods (Pokémon Sun)",
                                                "Include Pokémon Moon Exclusives",
                                                "Mixes Pokémon Moon version-exclusive Pokémon into Alola wild encounters.",
                                            ),
                                            TITLE_MOON => (
                                                "Game Enhancements & ROM Mods (Pokémon Moon)",
                                                "Include Pokémon Sun Exclusives",
                                                "Mixes Pokémon Sun version-exclusive Pokémon into Alola wild encounters.",
                                            ),
                                            TITLE_USUN => (
                                                "Game Enhancements & ROM Mods (Ultra Sun)",
                                                "Include Ultra Moon Exclusives",
                                                "Mixes Ultra Moon version-exclusive Pokémon into Alola wild encounters.",
                                            ),
                                            _ => (
                                                "Game Enhancements & ROM Mods (Ultra Moon)",
                                                "Include Ultra Sun Exclusives",
                                                "Mixes Ultra Sun version-exclusive Pokémon into Alola wild encounters.",
                                            ),
                                        };
                                        controller_ui::section_title(
                                            ui,
                                            section_hdr,
                                            Some("Applied automatically at recompilation and launch; saves are never touched."),
                                        );
                                        let mut changed = false;
                                        changed |= controller_ui::toggle_row(
                                            ui,
                                            icw,
                                            excl_title,
                                            excl_desc,
                                            &mut settings.oras_include_omega_ruby,
                                        );
                                        ui.add_space(4.0);
                                        changed |= controller_ui::toggle_row(
                                            ui,
                                            icw,
                                            "Trade Evolutions -> Level Up",
                                            "Evolves trade Pokémon (Alakazam, Gengar, Scizor, Alolan Golem, etc.) by Level Up.",
                                            &mut settings.oras_level_trade_evos,
                                        );
                                        if changed {
                                            actions.push(Action::Settings);
                                        }
                                    });
                                    ui.add_space(10.0);

                                    controller_ui::frosted_card(ui, sw, |ui, _| {
                                        controller_ui::section_title(ui, "ROM & Game Update", None);
                                        ui.horizontal(|ui| {
                                            let rom_txt = rom
                                                .as_ref()
                                                .and_then(|p| p.file_name())
                                                .map(|n| n.to_string_lossy().into_owned())
                                                .unwrap_or_else(|| "No ROM selected".to_owned());
                                            ui.label(RichText::new("ROM:").size(12.0).color(TEXT_SECONDARY));
                                            ui.label(
                                                RichText::new(controller_ui::truncate_label(&rom_txt, 30))
                                                    .size(12.0)
                                                    .monospace()
                                                    .color(TEXT_PRIMARY),
                                            );
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if controller_ui::secondary_button(ui, 108.0, 26.0, "Select ROM…", !spec.wip) {
                                                    actions.push(Action::PickRomFile);
                                                    close_modal = true;
                                                }
                                            });
                                        });
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            let upd_txt = upd
                                                .as_ref()
                                                .and_then(|p| p.file_name())
                                                .map(|n| n.to_string_lossy().into_owned())
                                                .unwrap_or_else(|| "None".to_owned());
                                            ui.label(RichText::new("Update .cia:").size(12.0).color(TEXT_SECONDARY));
                                            ui.label(
                                                RichText::new(controller_ui::truncate_label(&upd_txt, 22))
                                                    .size(12.0)
                                                    .monospace()
                                                    .color(TEXT_PRIMARY),
                                            );
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if upd.is_some() && controller_ui::danger_button(ui, 56.0, 26.0, "Clear") {
                                                    actions.push(Action::ClearUpdateFile);
                                                }
                                                if controller_ui::secondary_button(ui, 108.0, 26.0, "Attach .cia…", !spec.wip) {
                                                    actions.push(Action::PickUpdateFile);
                                                    close_modal = true;
                                                }
                                            });
                                        });
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            let data_dir = crate::storage::active_data_dir()
                                                .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
                                            let save_dir = data_dir
                                                .join("user")
                                                .join("savedata")
                                                .join(title_key(tid));
                                            let has_save = save_dir.join("main").is_file() || save_dir.is_dir();
                                            ui.label(
                                                RichText::new(if fr { "Sauvegarde :" } else { "Save Data:" })
                                                    .size(12.0)
                                                    .color(TEXT_SECONDARY),
                                            );
                                            ui.label(
                                                RichText::new(if has_save {
                                                    if fr { "Présente" } else { "Present" }
                                                } else if fr {
                                                    "Aucune"
                                                } else {
                                                    "None"
                                                })
                                                .size(12.0)
                                                .monospace()
                                                .color(if has_save { TEXT_PRIMARY } else { TEXT_MUTED }),
                                            );
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                ui.spacing_mut().item_spacing.x = 6.0;
                                                let del_lbl = if fr { "Supprimer save…" } else { "Delete Save…" };
                                                if has_save && controller_ui::danger_button(ui, 126.0, 26.0, del_lbl) {
                                                    let confirm = rfd::MessageDialog::new()
                                                        .set_level(rfd::MessageLevel::Warning)
                                                        .set_title(if fr {
                                                            format!("Supprimer la sauvegarde — {}", spec.full_name)
                                                        } else {
                                                            format!("Delete Save Data — {}", spec.full_name)
                                                        })
                                                        .set_description(if fr {
                                                            format!(
                                                                "Supprimer définitivement la sauvegarde locale de {} ?\n\nLes autres jeux et la Pokémon Bank ne seront pas touchés.",
                                                                spec.full_name
                                                            )
                                                        } else {
                                                            format!(
                                                                "Permanently delete the local save data for {}?\n\nOther games and Pokémon Bank will not be touched.",
                                                                spec.full_name
                                                            )
                                                        })
                                                        .set_buttons(rfd::MessageButtons::YesNo)
                                                        .show();
                                                    if confirm == rfd::MessageDialogResult::Yes {
                                                        match fs::remove_dir_all(&save_dir) {
                                                            Ok(()) => {
                                                                *toast = Some((
                                                                    if fr {
                                                                        format!("Sauvegarde supprimée : {}", spec.short_name)
                                                                    } else {
                                                                        format!("Save deleted: {}", spec.short_name)
                                                                    },
                                                                    std::time::Instant::now(),
                                                                ));
                                                            }
                                                            Err(err) => {
                                                                *toast = Some((
                                                                    format!("Delete failed: {err}"),
                                                                    std::time::Instant::now(),
                                                                ));
                                                            }
                                                        }
                                                    }
                                                }
                                                let open_lbl = if fr { "Ouvrir dossier Save" } else { "Open Save Files" };
                                                if controller_ui::secondary_button(ui, 134.0, 26.0, open_lbl, true) {
                                                    let _ = fs::create_dir_all(&save_dir);
                                                    #[cfg(target_os = "macos")]
                                                    let _ = std::process::Command::new("open").arg(&save_dir).spawn();
                                                    #[cfg(target_os = "windows")]
                                                    let _ = std::process::Command::new("explorer").arg(&save_dir).spawn();
                                                    #[cfg(target_os = "linux")]
                                                    let _ = std::process::Command::new("xdg-open").arg(&save_dir).spawn();
                                                }
                                            });
                                        });
                                    });
                                } else {
                                    // TAB 1: Inline Per-Game Graphics, Aspect Ratio, Language & Enhancements
                                    let tkey = title_key(tid);
                                    let mut changed = false;

                                    controller_ui::frosted_card(ui, sw, |ui, icw| {
                                        controller_ui::section_title(
                                            ui,
                                            if fr { "Graphismes (ce jeu uniquement)" } else { "Graphics (This Game Only)" },
                                            Some(if fr {
                                                "Ces réglages ne modifient pas les autres jeux."
                                            } else {
                                                "Saved independently for this title."
                                            }),
                                        );
                                        let cur_res = settings
                                            .per_game
                                            .get(&tkey)
                                            .and_then(|g| g.resolution)
                                            .unwrap_or(settings.resolution);
                                        ui.label(RichText::new("Internal Resolution").size(12.0).color(TEXT_SECONDARY));
                                        ui.add_space(4.0);
                                        let res_opts = [(1u32, "1x"), (2, "2x"), (3, "3x"), (4, "4x"), (5, "5x"), (6, "6x")];
                                        if let Some(r) = controller_ui::segmented_pill(ui, icw, 28.0, cur_res, &res_opts, "per_game_res") {
                                            settings.per_game.entry(tkey.clone()).or_default().resolution = Some(r);
                                            changed = true;
                                        }

                                        ui.add_space(10.0);
                                        let cur_shape = settings
                                            .per_game
                                            .get(&tkey)
                                            .and_then(|g| g.top_shape)
                                            .unwrap_or(settings.top_shape);
                                        ui.label(RichText::new("Aspect Ratio").size(12.0).color(TEXT_SECONDARY));
                                        ui.add_space(4.0);
                                        let shape_opts = [
                                            (crate::settings::TopShape::Console, "5:3 Native"),
                                            (crate::settings::TopShape::Wide16x9, "16:9"),
                                            (crate::settings::TopShape::Wide21x9, "21:9"),
                                            (crate::settings::TopShape::Wide32x9, "32:9"),
                                        ];
                                        if let Some(s) = controller_ui::segmented_pill(ui, icw, 28.0, cur_shape, &shape_opts, "per_game_shape") {
                                            settings.per_game.entry(tkey.clone()).or_default().top_shape = Some(s);
                                            changed = true;
                                        }

                                        ui.add_space(10.0);
                                        let cur_lang = settings
                                            .per_game
                                            .get(&tkey)
                                            .and_then(|g| g.language)
                                            .unwrap_or(settings.language);
                                        ui.label(RichText::new("In-Game Language").size(12.0).color(TEXT_SECONDARY));
                                        ui.add_space(4.0);
                                        let lang_opts = [
                                            (crate::settings::Language::English, "EN"),
                                            (crate::settings::Language::French, "FR"),
                                            (crate::settings::Language::Japanese, "JP"),
                                            (crate::settings::Language::German, "DE"),
                                            (crate::settings::Language::Spanish, "ES"),
                                            (crate::settings::Language::Italian, "IT"),
                                        ];
                                        if let Some(l) = controller_ui::segmented_pill(ui, icw, 28.0, cur_lang, &lang_opts, "per_game_lang") {
                                            settings.per_game.entry(tkey.clone()).or_default().language = Some(l);
                                            changed = true;
                                        }
                                    });

                                    // Inline Cheat/Enhancement toggles (No Outlines HD, 60 FPS, etc. across ORAS / X&Y / Sun&Moon)
                                    let is_usum = tid == TITLE_USUN || tid == TITLE_UMOON;
                                    let has_update = update_for_title(settings, tid).is_some();
                                    let mut avail_enhs = Vec::new();
                                    for rev in ["rev3", "rev0", "update 1.4", "update 1.5", "update 1.2"] {
                                        avail_enhs = zakuro_core::enhancements::for_title(tid, rev);
                                        if !avail_enhs.is_empty() {
                                            break;
                                        }
                                    }
                                    if is_usum && !has_update {
                                        // Also ensure No Outlines (HD) isn't left enabled without Update 1.2
                                        if let Some(list) = settings.enhancements.get_mut(&tkey) {
                                            let before = list.len();
                                            list.retain(|n| !n.contains("No Outlines"));
                                            if list.len() != before {
                                                changed = true;
                                            }
                                        }
                                    }
                                    if !avail_enhs.is_empty() || (is_usum && !has_update) {
                                        ui.add_space(10.0);
                                        controller_ui::frosted_card(ui, sw, |ui, icw| {
                                            controller_ui::section_title(ui, "Built-in Patches & Cheats", None);
                                            if is_usum && !has_update {
                                                ui.add_enabled_ui(false, |ui| {
                                                    let mut off = false;
                                                    let msg = if fr {
                                                        "Nécessite l'Update 1.2 (.cia) — désactivé en v1.0 pour éviter les crashs. Installe l'Update 1.2 pour activer cette option."
                                                    } else {
                                                        "Requires Update 1.2 (.cia) — disabled on v1.0 (rev0) to prevent crashes. Please install Update 1.2 to enable."
                                                    };
                                                    let _ = controller_ui::toggle_row(ui, icw, "No Outlines (HD)", msg, &mut off);
                                                });
                                            }
                                            let mut seen: Vec<String> = Vec::new();
                                            for enh in avail_enhs {
                                                if seen.iter().any(|s| s == &enh.name) {
                                                    continue;
                                                }
                                                if is_usum && !has_update && enh.name.contains("No Outlines") {
                                                    continue;
                                                }
                                                seen.push(enh.name.clone());
                                                let mut on = settings
                                                    .enhancements
                                                    .get(&tkey)
                                                    .is_some_and(|list| list.iter().any(|n| n == &enh.name));
                                                if controller_ui::toggle_row(ui, icw, &enh.name, &enh.note, &mut on) {
                                                    let list = settings.enhancements.entry(tkey.clone()).or_default();
                                                    if on {
                                                        if !list.iter().any(|n| n == &enh.name) {
                                                            list.push(enh.name.clone());
                                                        }
                                                    } else {
                                                        list.retain(|n| n != &enh.name);
                                                    }
                                                    changed = true;
                                                }
                                            }
                                        });
                                    }

                                    if changed {
                                        actions.push(Action::Settings);
                                    }
                                }
                            });

                        // Cleanly anchored bottom bar (even widths, zero floating buttons!)
                        ui.add_space(10.0);
                        let sep_rect = ui.available_rect_before_wrap();
                        ui.painter().line_segment(
                            [Pos2::new(sep_rect.left(), sep_rect.top()), Pos2::new(sep_rect.right(), sep_rect.top())],
                            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
                        );
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            if is_nds_title {
                                let data_dir = crate::storage::active_data_dir()
                                    .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
                                if let Some(ref rom_path) = rom {
                                    let half = ((cw - 10.0) * 0.5).floor();
                                    if controller_ui::primary_button(ui, half, 34.0, if fr { "Recompiler & Jouer" } else { "Recompile & Play" }) {
                                        let out_dir = crate::nds_recomp::recomp_dir(tid, &data_dir);
                                        let _ = fs::remove_file(out_dir.join("rom.sha256"));
                                        crate::nds_recomp::start_background_recompile(
                                            tid,
                                            spec.full_name.to_owned(),
                                            rom_path.clone(),
                                            data_dir.clone(),
                                            data_dir.clone(),
                                        );
                                        close_modal = true;
                                    }
                                    if controller_ui::secondary_button(ui, half, 34.0, if fr { "Ouvrir dossier Save" } else { "Open Save Folder" }, true) {
                                        let sdir = crate::nds_recomp::save_dir_for_title(tid, &data_dir);
                                        let _ = fs::create_dir_all(&sdir);
                                        #[cfg(target_os = "macos")]
                                        let _ = std::process::Command::new("open").arg(&sdir).spawn();
                                        #[cfg(target_os = "windows")]
                                        let _ = std::process::Command::new("explorer").arg(&sdir).spawn();
                                        #[cfg(target_os = "linux")]
                                        let _ = std::process::Command::new("xdg-open").arg(&sdir).spawn();
                                    }
                                } else if controller_ui::primary_button(ui, cw, 34.0, if fr { "Choisir ROM .nds…" } else { "Select .nds ROM…" }) {
                                    let _ = pick_nds_rom(settings, tid);
                                    actions.push(Action::Settings);
                                    close_modal = true;
                                }
                            } else if is_gba_title {
                                let data_dir = crate::storage::active_data_dir()
                                    .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
                                if let Some(ref rom_path) = rom {
                                    let half = ((cw - 10.0) * 0.5).floor();
                                    if controller_ui::primary_button(ui, half, 34.0, if fr { "Recompiler & Jouer" } else { "Recompile & Play" }) {
                                        let out_dir = crate::gba_recomp::recomp_dir(tid, &data_dir);
                                        let _ = fs::remove_file(out_dir.join("recomp.sha256"));
                                        crate::gba_recomp::start_background_recompile(
                                            tid,
                                            spec.full_name.to_owned(),
                                            rom_path.clone(),
                                            data_dir.clone(),
                                            data_dir.clone(),
                                        );
                                        close_modal = true;
                                    }
                                    if controller_ui::secondary_button(ui, half, 34.0, if fr { "Ouvrir dossier Save" } else { "Open Save Folder" }, true) {
                                        let sdir = crate::gba_recomp::save_dir_for_title(tid, &data_dir);
                                        let _ = fs::create_dir_all(&sdir);
                                        #[cfg(target_os = "macos")]
                                        let _ = std::process::Command::new("open").arg(&sdir).spawn();
                                        #[cfg(target_os = "windows")]
                                        let _ = std::process::Command::new("explorer").arg(&sdir).spawn();
                                        #[cfg(target_os = "linux")]
                                        let _ = std::process::Command::new("xdg-open").arg(&sdir).spawn();
                                    }
                                } else if controller_ui::primary_button(ui, cw, 34.0, if fr { "Choisir ROM .gba…" } else { "Select .gba ROM…" }) {
                                    let _ = pick_gba_rom(settings, tid);
                                    actions.push(Action::Settings);
                                    close_modal = true;
                                }
                            } else if is_gb_title {
                                let data_dir = crate::storage::active_data_dir()
                                    .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
                                if let Some(ref rom_path) = rom {
                                    let half = ((cw - 10.0) * 0.5).floor();
                                    if controller_ui::primary_button(ui, half, 34.0, if fr { "Recompiler en C" } else { "Recompile to C" }) {
                                        if let Ok(mut g) = gb_recomp_modal().lock() {
                                            *g = Some((tid, rom_path.clone(), data_dir.clone()));
                                        }
                                        close_modal = true;
                                    }
                                    if controller_ui::secondary_button(ui, half, 34.0, if fr { "Ouvrir dossier Save" } else { "Open Save Folder" }, true) {
                                        let sdir = crate::gb_recomp::save_dir_for_title(tid, &data_dir);
                                        let _ = fs::create_dir_all(&sdir);
                                        #[cfg(target_os = "macos")]
                                        let _ = std::process::Command::new("open").arg(&sdir).spawn();
                                        #[cfg(target_os = "windows")]
                                        let _ = std::process::Command::new("explorer").arg(&sdir).spawn();
                                        #[cfg(target_os = "linux")]
                                        let _ = std::process::Command::new("xdg-open").arg(&sdir).spawn();
                                    }
                                } else if controller_ui::primary_button(ui, cw, 34.0, if fr { "Choisir ROM .gb / .gbc…" } else { "Select .gb / .gbc ROM…" }) {
                                    let _ = pick_gb_rom(settings, tid);
                                    actions.push(Action::Settings);
                                    close_modal = true;
                                }
                            } else if let Some(ref rom_path) = rom {
                                let half = ((cw - 10.0) * 0.5).floor();
                                if controller_ui::primary_button(ui, half, 34.0, "Mods Manager (GameBanana)") {
                                    *mods_open = true;
                                    close_modal = true;
                                }
                                if controller_ui::secondary_button(ui, half, 34.0, "Recompile Game", true) {
                                    actions.push(Action::ForceRecompileRom(rom_path.clone()));
                                    close_modal = true;
                                }
                            } else if controller_ui::primary_button(ui, cw, 34.0, "Open Mods Manager (GameBanana)") {
                                *mods_open = true;
                                close_modal = true;
                            }
                        });
                    });
            });

        if close_modal || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if let Ok(mut modal) = game_settings_modal().lock() {
                *modal = None;
            }
        } else if let Ok(mut modal) = game_settings_modal().lock() {
            *modal = Some((tid, modal_tab));
        }
    }

    // Pokémon Bank Modal & direct CLI launch hooks (`--pokebank`, `--gb-title=... --gb-rom=...`)
    let bank_data_dir = crate::storage::active_data_dir()
        .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
    {
        static AUTO_CLI_HANDLED: std::sync::atomic::AtomicBool =
            std::sync::atomic::AtomicBool::new(false);
        if !AUTO_CLI_HANDLED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            let cli_args: Vec<String> = std::env::args().collect();
            if cli_args.iter().any(|a| a == "--pokebank") {
                crate::pokebank::open_pokebank(&bank_data_dir, selected_tid);
            } else if let (Some(tid_hex), Some(gb_rom_str)) = (
                cli_args.iter().find_map(|a| a.strip_prefix("--gb-title=")),
                cli_args.iter().find_map(|a| a.strip_prefix("--gb-rom=")),
            ) {
                if let Ok(gb_tid) = u64::from_str_radix(tid_hex.trim(), 16) {
                    let gb_rom = PathBuf::from(gb_rom_str);
                    if gb_rom.is_file() {
                        settings.blueorb_library_roms.insert(title_key(gb_tid), gb_rom.clone());
                        actions.push(Action::Settings);
                        let gspec = spec_for_title(gb_tid);
                        if crate::gb_recomp::is_compiled_at(gb_tid, &gb_rom, &bank_data_dir) {
                            match crate::gb3d::open_gb3d(gb_tid, gspec.full_name, &gb_rom, &bank_data_dir) {
                                Ok(()) => actions.push(Action::Quit),
                                Err(err) => *toast = Some((err, std::time::Instant::now())),
                            }
                        } else {
                            crate::gb_recomp::start_background_recompile(
                                gb_tid,
                                gspec.full_name.to_owned(),
                                gb_rom,
                                bank_data_dir.clone(),
                                bank_data_dir.clone(),
                            );
                        }
                    }
                }
            } else if let (Some(tid_hex), Some(gba_rom_str)) = (
                cli_args.iter().find_map(|a| a.strip_prefix("--gba-title=")),
                cli_args.iter().find_map(|a| a.strip_prefix("--gba-rom=")),
            ) {
                if let Ok(gba_tid) = u64::from_str_radix(tid_hex.trim(), 16) {
                    let gba_rom = PathBuf::from(gba_rom_str);
                    if gba_rom.is_file() {
                        settings.blueorb_library_roms.insert(title_key(gba_tid), gba_rom.clone());
                        actions.push(Action::Settings);
                        let gspec = spec_for_title(gba_tid);
                        if crate::gba_recomp::is_compiled_at(gba_tid, &gba_rom, &bank_data_dir) {
                            match crate::gba_recomp::launch_compiled(gba_tid, gspec.full_name, &gba_rom, &bank_data_dir) {
                                Ok(()) => actions.push(Action::Quit),
                                Err(err) => *toast = Some((err, std::time::Instant::now())),
                            }
                        } else {
                            crate::gba_recomp::start_background_recompile(
                                gba_tid,
                                gspec.full_name.to_owned(),
                                gba_rom,
                                bank_data_dir.clone(),
                                bank_data_dir.clone(),
                            );
                        }
                    }
                }
            } else if let (Some(tid_hex), Some(nds_rom_str)) = (
                cli_args.iter().find_map(|a| a.strip_prefix("--nds-title=")),
                cli_args.iter().find_map(|a| a.strip_prefix("--nds-rom=")),
            ) {
                if let Ok(nds_tid) = u64::from_str_radix(tid_hex.trim(), 16) {
                    let nds_rom = PathBuf::from(nds_rom_str);
                    if nds_rom.is_file() {
                        settings.blueorb_library_roms.insert(title_key(nds_tid), nds_rom.clone());
                        actions.push(Action::Settings);
                        let nspec = spec_for_title(nds_tid);
                        if crate::nds_recomp::is_compiled_at(nds_tid, &nds_rom, &bank_data_dir) {
                            match crate::nds_recomp::launch_compiled(nds_tid, nspec.full_name, &nds_rom, &bank_data_dir, &bank_data_dir) {
                                Ok(()) => actions.push(Action::Quit),
                                Err(err) => *toast = Some((err, std::time::Instant::now())),
                            }
                        } else {
                            crate::nds_recomp::start_background_recompile(
                                nds_tid,
                                nspec.full_name.to_owned(),
                                nds_rom,
                                bank_data_dir.clone(),
                                bank_data_dir.clone(),
                            );
                        }
                    }
                }
            }
        }
    }
    crate::pokebank::draw_pokebank_modal(ui.ctx(), icons, &bank_data_dir, settings.app_language);

    // Game Boy Gen 1 AOT C Recompile Folder Picker Modal (same flow as 3DS games)
    let gb_prompt = gb_recomp_modal().lock().ok().and_then(|g| g.clone());
    if let Some((gtid, grom, mut gdir)) = gb_prompt {
        let mut close_gb = false;
        let mut start_compile = false;
        let gspec = spec_for_title(gtid);
        let ctx = ui.ctx().clone();
        let screen = ctx.content_rect();

        egui::Area::new(egui::Id::new("blueorb_gb_recomp_scrim"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .interactable(true)
            .show(&ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(r, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(4, 6, 10, 178));
                if resp.clicked() {
                    close_gb = true;
                }
            });

        let win_w = (screen.width() - 40.0).clamp(360.0, 560.0);
        let win_h = 296.0;
        egui::Area::new(egui::Id::new("blueorb_gb_recomp_modal"))
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(&ctx, |ui| {
                ui.set_min_size(Vec2::new(win_w, win_h));
                ui.set_max_size(Vec2::new(win_w, win_h));
                let rect = Rect::from_min_size(ui.max_rect().min, Vec2::new(win_w, win_h));
                ui.painter().rect_filled(rect, CornerRadius::same(16), Color32::from_rgba_unmultiplied(20, 22, 30, 248));
                ui.painter().rect_stroke(rect, CornerRadius::same(16), Stroke::new(1.0, BORDER_STRONG), StrokeKind::Inside);

                ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink(20.0)), |ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(if fr {
                                format!("Recompiler {} en C", gspec.short_name)
                            } else {
                                format!("Recompile {} to C", gspec.short_name)
                            })
                            .size(17.0)
                            .strong()
                            .color(Color32::WHITE),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(if fr {
                                "Choisis le dossier où générer le projet C natif et l'exécutable compilé."
                            } else {
                                "Choose where to generate the native C project and compiled executable."
                            })
                            .size(12.0)
                            .color(TEXT_SECONDARY),
                        );
                        ui.add_space(14.0);

                        let target_preview = crate::gb_recomp::recomp_dir(gtid, &gdir);
                        controller_ui::frosted_card(ui, ui.available_width(), |ui, _icw| {
                            ui.label(RichText::new(if fr { "Dossier de recompilation" } else { "Recompilation Folder" }).size(11.0).color(TEXT_MUTED));
                            ui.add_space(3.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(target_preview.to_string_lossy().into_owned())
                                        .size(11.5)
                                        .monospace()
                                        .color(Color32::from_rgb(200, 222, 255)),
                                )
                                .truncate(),
                            );
                        });
                        ui.add_space(10.0);

                        if controller_ui::secondary_button(ui, ui.available_width(), 32.0, if fr { "Choisir un dossier…" } else { "Choose Folder…" }, true) {
                            if let Some(picked) = rfd::FileDialog::new()
                                .set_title(if fr { "Dossier de recompilation Game Boy" } else { "Game Boy Recompilation Folder" })
                                .set_directory(&gdir)
                                .pick_folder()
                            {
                                gdir = picked;
                            }
                        }

                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            let half = (ui.available_width() - 10.0) * 0.5;
                            if controller_ui::secondary_button(ui, half, 34.0, if fr { "Annuler" } else { "Cancel" }, true) {
                                close_gb = true;
                            }
                            if controller_ui::primary_button(ui, half, 34.0, if fr { "Recompiler & Jouer" } else { "Recompile & Play" }) {
                                start_compile = true;
                            }
                        });
                    });
                });
            });

        if start_compile {
            let save_dir = crate::storage::active_data_dir()
                .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
            let out_dir = crate::gb_recomp::recomp_dir(gtid, &gdir);
            let _ = fs::remove_file(out_dir.join("recomp.sha256"));
            crate::gb_recomp::start_background_recompile(
                gtid,
                gspec.full_name.to_owned(),
                grom.clone(),
                gdir.clone(),
                save_dir,
            );
            close_gb = true;
        }
        if close_gb || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if let Ok(mut g) = gb_recomp_modal().lock() {
                *g = None;
            }
        } else if let Ok(mut g) = gb_recomp_modal().lock() {
            *g = Some((gtid, grom, gdir));
        }
    }

    // Game Boy Gen 1 Native Viewport (Red / Green / Blue / Yellow)
    if crate::gb3d::draw_gb3d_viewport(ui.ctx(), settings) {
        actions.push(Action::Settings);
    }

    actions
}

#[allow(clippy::too_many_arguments)]
fn draw_border_settings_card(
    ui: &mut Ui,
    sw: f32,
    tid: u64,
    short_name: &str,
    data_dir: &Path,
    is_gba: bool,
    fr: bool,
    toast: &mut Option<(String, std::time::Instant)>,
) {
    controller_ui::frosted_card(ui, sw, |ui, _| {
        controller_ui::section_title(
            ui,
            if fr {
                "Bordure d'écran (Personnalisée / En ligne)"
            } else {
                "Screen Border (Custom / Online)"
            },
            Some(if is_gba {
                if fr {
                    "Affiche une bordure personnalisée ou communautaire autour de l'écran GBA 240×160 (modifiable aussi via Échap en jeu)."
                } else {
                    "Frames the 240×160 GBA screen with a custom or community bezel (also editable via Esc in-game)."
                }
            } else if fr {
                "Affiche une bordure autour du jeu tout en gardant les couleurs natives GBC (modifiable aussi via Échap en jeu)."
            } else {
                "Frames the 160×144 screen while keeping native GBC colors (also editable via Esc in-game)."
            }),
        );
        let has_border = crate::gb_recomp::has_custom_border(tid, data_dir);
        let has_online = crate::gb_recomp::community_border_url(tid).is_some();
        let lib_items = crate::gb_recomp::list_border_library(data_dir);
        let browser_id = egui::Id::new(("blueorb_launcher_border_browser", tid));
        let mut browser_open = ui.data(|d| d.get_temp::<bool>(browser_id).unwrap_or(false));

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(if fr { "Statut :" } else { "Status:" })
                    .size(12.0)
                    .color(TEXT_SECONDARY),
            );
            ui.label(
                RichText::new(if has_border {
                    if fr {
                        "Bordure personnalisée active"
                    } else {
                        "Custom border active"
                    }
                } else if is_gba {
                    if fr {
                        "Aucune (plein écran 3:2)"
                    } else {
                        "None (full 3:2 screen)"
                    }
                } else if fr {
                    "Par défaut (SGB ROM auto)"
                } else {
                    "Default (SGB ROM auto)"
                })
                .size(12.0)
                .monospace()
                .color(if has_border {
                    Color32::from_rgb(72, 224, 130)
                } else {
                    TEXT_MUTED
                }),
            );
        });

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if has_online
                && controller_ui::primary_button(
                    ui,
                    130.0,
                    26.0,
                    if fr {
                        "Télécharger auto"
                    } else {
                        "Auto-Download"
                    },
                )
            {
                match crate::gb_recomp::download_community_border(tid, data_dir) {
                    Ok(_) => {
                        *toast = Some((
                            if fr {
                                format!("Bordure téléchargée : {short_name}")
                            } else {
                                format!("Border downloaded: {short_name}")
                            },
                            std::time::Instant::now(),
                        ));
                    }
                    Err(e) => {
                        *toast = Some((e, std::time::Instant::now()));
                    }
                }
            }
            if controller_ui::secondary_button(
                ui,
                122.0,
                26.0,
                if fr {
                    "Importer image…"
                } else {
                    "Import Image…"
                },
                true,
            ) {
                if let Some(picked) = rfd::FileDialog::new()
                    .add_filter(
                        "Border Image",
                        &["png", "PNG", "jpg", "jpeg", "bmp", "webp"],
                    )
                    .pick_file()
                {
                    match crate::gb_recomp::import_custom_border_from_file(tid, &picked, data_dir) {
                        Ok(_) => {
                            *toast = Some((
                                if fr {
                                    format!("Bordure importée : {short_name}")
                                } else {
                                    format!("Border imported: {short_name}")
                                },
                                std::time::Instant::now(),
                            ));
                        }
                        Err(e) => {
                            *toast = Some((e, std::time::Instant::now()));
                        }
                    }
                }
            }
            let browse_lbl = if fr {
                format!("Voir bordures ({})", lib_items.len() + 1)
            } else {
                format!("Browse Borders ({})", lib_items.len() + 1)
            };
            if controller_ui::secondary_button(ui, 146.0, 26.0, &browse_lbl, true) {
                browser_open = !browser_open;
                ui.data_mut(|d| d.insert_temp(browser_id, browser_open));
            }
            if has_border
                && controller_ui::danger_button(
                    ui,
                    92.0,
                    26.0,
                    if fr { "Supprimer" } else { "Remove" },
                )
            {
                match crate::gb_recomp::clear_custom_border(tid, data_dir) {
                    Ok(()) => {
                        *toast = Some((
                            if fr {
                                format!("Bordure retirée : {short_name}")
                            } else {
                                format!("Border removed: {short_name}")
                            },
                            std::time::Instant::now(),
                        ));
                    }
                    Err(e) => {
                        *toast = Some((e, std::time::Instant::now()));
                    }
                }
            }
        });

        if browser_open {
            let ctx = ui.ctx().clone();
            let screen = ctx.content_rect();
            let gal_w = (screen.width() - 48.0).clamp(360.0, 590.0);
            let gal_h = (screen.height() - 48.0).clamp(300.0, 460.0);
            let mut close_gal = false;

            egui::Area::new(egui::Id::new(("blueorb_launcher_bdr_gal_scrim", tid)))
                .order(egui::Order::Foreground)
                .fixed_pos(screen.min)
                .show(&ctx, |ui| {
                    let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                    ui.painter()
                        .rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 150));
                    if resp.clicked() {
                        close_gal = true;
                    }
                });

            let panel_pos = Pos2::new(
                screen.center().x - gal_w * 0.5,
                screen.center().y - gal_h * 0.5,
            );
            egui::Area::new(egui::Id::new(("blueorb_launcher_bdr_gal_win", tid)))
                .order(egui::Order::Foreground)
                .fixed_pos(panel_pos)
                .show(&ctx, |ui| {
                    egui::Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(22, 24, 30, 248))
                        .stroke(Stroke::new(1.5, Color32::from_rgb(10, 132, 255)))
                        .corner_radius(CornerRadius::same(14))
                        .inner_margin(egui::Margin::same(16))
                        .show(ui, |ui| {
                            ui.set_min_size(Vec2::new(gal_w - 32.0, gal_h - 32.0));
                            ui.set_max_size(Vec2::new(gal_w - 32.0, gal_h - 32.0));

                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(if fr {
                                        "Galerie de bordures"
                                    } else {
                                        "Border Gallery"
                                    })
                                    .size(16.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                                );
                                ui.label(
                                    RichText::new(if fr {
                                        "— Clique sur un aperçu carré pour l'appliquer"
                                    } else {
                                        "— Click any square preview to apply"
                                    })
                                    .size(12.0)
                                    .color(TEXT_SECONDARY),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if controller_ui::secondary_button(
                                        ui,
                                        76.0,
                                        26.0,
                                        if fr { "Fermer" } else { "Close" },
                                        true,
                                    ) {
                                        close_gal = true;
                                    }
                                });
                            });
                            ui.add_space(8.0);
                            ui.separator();
                            ui.add_space(8.0);

                            let cols = 3usize;
                            let gap = 12.0_f32;
                            let avail_w = (gal_w - 40.0).max(260.0);
                            let tile_w =
                                ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
                            let img_sz = (tile_w - 16.0).max(64.0);
                            let tile_h = img_sz + 36.0;

                            egui::ScrollArea::vertical()
                                .id_salt(("blueorb_launcher_border_lib_scroll", tid))
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    let total = 1 + lib_items.len();
                                    let rows = total.div_ceil(cols);
                                    for row in 0..rows {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = gap;
                                            for col in 0..cols {
                                                let idx = row * cols + col;
                                                if idx >= total {
                                                    break;
                                                }
                                                let (rect, resp) = ui.allocate_exact_size(
                                                    Vec2::new(tile_w, tile_h),
                                                    Sense::click(),
                                                );
                                                let hovered = resp.hovered();
                                                let p = ui.painter();
                                                p.rect_filled(
                                                    rect,
                                                    10.0,
                                                    if hovered {
                                                        Color32::from_rgba_unmultiplied(
                                                            48, 54, 68, 245,
                                                        )
                                                    } else {
                                                        Color32::from_rgba_unmultiplied(
                                                            34, 37, 46, 235,
                                                        )
                                                    },
                                                );
                                                p.rect_stroke(
                                                    rect,
                                                    10.0,
                                                    Stroke::new(
                                                        if hovered { 2.0 } else { 1.0 },
                                                        if hovered {
                                                            Color32::from_rgb(10, 132, 255)
                                                        } else {
                                                            Color32::from_rgba_unmultiplied(
                                                                255, 255, 255, 28,
                                                            )
                                                        },
                                                    ),
                                                    egui::StrokeKind::Inside,
                                                );
                                                let img_rect = Rect::from_min_size(
                                                    Pos2::new(rect.min.x + 8.0, rect.min.y + 8.0),
                                                    Vec2::splat(img_sz),
                                                );
                                                p.rect_filled(
                                                    img_rect,
                                                    7.0,
                                                    Color32::from_rgba_unmultiplied(
                                                        14, 16, 22, 255,
                                                    ),
                                                );

                                                if idx == 0 {
                                                    let bw = img_sz * 0.68;
                                                    let bh = if is_gba {
                                                        bw * (2.0 / 3.0)
                                                    } else {
                                                        bw * 0.9
                                                    };
                                                    let box_r = Rect::from_center_size(
                                                        img_rect.center(),
                                                        Vec2::new(bw, bh),
                                                    );
                                                    p.rect_filled(
                                                        box_r,
                                                        6.0,
                                                        Color32::from_rgb(38, 50, 68),
                                                    );
                                                    p.rect_stroke(
                                                        box_r,
                                                        6.0,
                                                        Stroke::new(
                                                            1.5,
                                                            Color32::from_rgb(100, 181, 255),
                                                        ),
                                                        egui::StrokeKind::Inside,
                                                    );
                                                    p.text(
                                                        img_rect.center(),
                                                        Align2::CENTER_CENTER,
                                                        if is_gba { "3:2" } else { "SGB" },
                                                        FontId::proportional(16.0),
                                                        TEXT_PRIMARY,
                                                    );
                                                    let def_lbl = if is_gba {
                                                        if fr {
                                                            "Défaut (Plein écran)"
                                                        } else {
                                                            "Default (Full Screen)"
                                                        }
                                                    } else if fr {
                                                        "Défaut (SGB ROM)"
                                                    } else {
                                                        "Default (SGB ROM)"
                                                    };
                                                    p.text(
                                                        Pos2::new(
                                                            rect.center().x,
                                                            img_rect.max.y + 14.0,
                                                        ),
                                                        Align2::CENTER_CENTER,
                                                        def_lbl,
                                                        FontId::proportional(11.5),
                                                        TEXT_PRIMARY,
                                                    );
                                                    if resp.clicked() {
                                                        let _ =
                                                            crate::gb_recomp::clear_custom_border(
                                                                tid, data_dir,
                                                            );
                                                        *toast = Some((
                                                            if fr {
                                                                format!(
                                                                    "Bordure par défaut : {short_name}"
                                                                )
                                                            } else {
                                                                format!(
                                                                    "Default border set: {short_name}"
                                                                )
                                                            },
                                                            std::time::Instant::now(),
                                                        ));
                                                        close_gal = true;
                                                    }
                                                } else {
                                                    let (ref name, ref path) = lib_items[idx - 1];
                                                    if let Some((tex_id, sz)) =
                                                        get_or_load_launcher_border_thumb(
                                                            &ctx, path,
                                                        )
                                                    {
                                                        let s = (img_sz / sz[0].max(1) as f32)
                                                            .min(img_sz / sz[1].max(1) as f32);
                                                        let dst = Rect::from_center_size(
                                                            img_rect.center(),
                                                            Vec2::new(
                                                                sz[0] as f32 * s,
                                                                sz[1] as f32 * s,
                                                            ),
                                                        );
                                                        ui.painter().image(
                                                            tex_id,
                                                            dst,
                                                            Rect::from_min_max(
                                                                Pos2::ZERO,
                                                                Pos2::new(1.0, 1.0),
                                                            ),
                                                            Color32::WHITE,
                                                        );
                                                    }
                                                    let short_lbl: String =
                                                        if name.chars().count() > 20 {
                                                            format!(
                                                                "{}…",
                                                                name.chars()
                                                                    .take(19)
                                                                    .collect::<String>()
                                                            )
                                                        } else {
                                                            name.clone()
                                                        };
                                                    ui.painter().text(
                                                        Pos2::new(
                                                            rect.center().x,
                                                            img_rect.max.y + 14.0,
                                                        ),
                                                        Align2::CENTER_CENTER,
                                                        short_lbl,
                                                        FontId::proportional(11.5),
                                                        TEXT_PRIMARY,
                                                    );

                                                    let del_rect = Rect::from_min_size(
                                                        Pos2::new(
                                                            rect.max.x - 26.0,
                                                            rect.min.y + 6.0,
                                                        ),
                                                        Vec2::splat(20.0),
                                                    );
                                                    let del_resp = ui.interact(
                                                        del_rect,
                                                        ui.id().with(("lnch_bdr_del", tid, idx)),
                                                        Sense::click(),
                                                    );
                                                    ui.painter().rect_filled(
                                                        del_rect,
                                                        5.0,
                                                        if del_resp.hovered() {
                                                            Color32::from_rgb(255, 96, 86)
                                                        } else {
                                                            Color32::from_rgba_unmultiplied(
                                                                210, 48, 48, 210,
                                                            )
                                                        },
                                                    );
                                                    ui.painter().text(
                                                        del_rect.center(),
                                                        Align2::CENTER_CENTER,
                                                        "×",
                                                        FontId::proportional(13.0),
                                                        Color32::WHITE,
                                                    );
                                                    if del_resp.clicked() {
                                                        let _ = crate::gb_recomp::delete_border_from_library(path);
                                                        evict_launcher_border_thumb(path);
                                                    } else if resp.clicked() && !del_resp.hovered() {
                                                        match crate::gb_recomp::apply_border_from_library(
                                                            tid, path, data_dir,
                                                        ) {
                                                            Ok(_) => {
                                                                *toast = Some((
                                                                    if fr {
                                                                        format!("Bordure appliquée : {name}")
                                                                    } else {
                                                                        format!("Border applied: {name}")
                                                                    },
                                                                    std::time::Instant::now(),
                                                                ));
                                                                close_gal = true;
                                                            }
                                                            Err(e) => {
                                                                *toast = Some((
                                                                    e,
                                                                    std::time::Instant::now(),
                                                                ));
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        });
                                        ui.add_space(gap);
                                    }
                                });
                        });
                });

            if close_gal {
                ui.data_mut(|d| d.insert_temp(browser_id, false));
            }
        }
    });
}

thread_local! {
    static LAUNCHER_BORDER_THUMBS: std::cell::RefCell<
        HashMap<PathBuf, (egui::TextureHandle, [usize; 2])>,
    > = std::cell::RefCell::new(HashMap::new());
}

fn evict_launcher_border_thumb(path: &Path) {
    LAUNCHER_BORDER_THUMBS.with(|m| {
        m.borrow_mut().remove(path);
    });
}

fn get_or_load_launcher_border_thumb(
    ctx: &egui::Context,
    path: &Path,
) -> Option<(egui::TextureId, [usize; 2])> {
    if let Some(hit) = LAUNCHER_BORDER_THUMBS.with(|m| {
        m.borrow()
            .get(path)
            .map(|(h, sz)| (h.id(), *sz))
    }) {
        return Some(hit);
    }
    let bytes = fs::read(path).ok()?;
    if bytes.len() < 28 || &bytes[0..4] != b"BOB1" {
        return None;
    }
    let w = u32::from_le_bytes(bytes[4..8].try_into().ok()?) as usize;
    let h = u32::from_le_bytes(bytes[8..12].try_into().ok()?) as usize;
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        return None;
    }
    let expected = 28usize.checked_add(w.checked_mul(h)?.checked_mul(4)?)?;
    if bytes.len() < expected {
        return None;
    }
    let rgba = &bytes[28..expected];
    let (tw, th) = if w > 160 || h > 160 {
        if w >= h {
            (160usize, (h * 160 / w).max(1))
        } else {
            ((w * 160 / h).max(1), 160usize)
        }
    } else {
        (w, h)
    };
    let mut small = Vec::with_capacity(tw * th * 4);
    for y in 0..th {
        let sy = y * h / th;
        for x in 0..tw {
            let sx = x * w / tw;
            let off = (sy * w + sx) * 4;
            small.extend_from_slice(&rgba[off..off + 4]);
        }
    }
    let img = egui::ColorImage::from_rgba_unmultiplied([tw, th], &small);
    let handle = ctx.load_texture(
        format!("lnch_bdr_thumb_{}", path.display()),
        img,
        egui::TextureOptions::LINEAR,
    );
    let id = handle.id();
    LAUNCHER_BORDER_THUMBS.with(|m| {
        m.borrow_mut().insert(path.to_path_buf(), (handle, [tw, th]));
    });
    Some((id, [tw, th]))
}
