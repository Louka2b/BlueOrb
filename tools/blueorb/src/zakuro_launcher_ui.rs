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
pub const TITLE_BANK: u64 = 0x0004_0000_000C_9B00;
const POKEBANK_ICON_URL: &str = "https://www.pokepedia.fr/images/7/7c/Ic%C3%B4ne_Banque_Pok%C3%A9mon_HOME.png";
const POKEBANK_ICON_FALLBACK_URL: &str = "https://archives.bulbagarden.net/media/upload/f/f7/HOME_Bank_icon.png";

static GAME_SETTINGS_MODAL: OnceLock<Mutex<Option<(u64, u8)>>> = OnceLock::new();
static COVER_CACHE_GEN: AtomicU64 = AtomicU64::new(0);
static LAST_SEEN_COVER_GEN: AtomicU64 = AtomicU64::new(0);
/// Tracks `(program_id, compile_start_instant, baseline_done_after_cache)` for accurate ETA even on resumed builds.
static BUILD_ETA_STATE: OnceLock<Mutex<Option<(u64, std::time::Instant, usize)>>> = OnceLock::new();
static BANK_FOCUSED: AtomicBool = AtomicBool::new(false);
static PENDING_GAMEPAD_ACTIONS: OnceLock<Mutex<Vec<Action>>> = OnceLock::new();
static LAST_STICK_NAV: OnceLock<Mutex<Option<std::time::Instant>>> = OnceLock::new();

fn push_gamepad_action(action: Action) {
    if let Ok(mut q) = PENDING_GAMEPAD_ACTIONS.get_or_init(|| Mutex::new(Vec::new())).lock() {
        q.push(action);
    }
}

fn move_launcher_selection(settings: &mut Settings, dx: i32, dy: i32) {
    let cur_tid = active_selected_title(settings);
    let cur_idx = POKEMON_3DS_GAMES
        .iter()
        .position(|g| g.title_id == cur_tid)
        .unwrap_or(0) as i32;
    let in_bank = BANK_FOCUSED.load(Ordering::Relaxed);

    if in_bank {
        if dy < 0 {
            BANK_FOCUSED.store(false, Ordering::Relaxed);
            let col = cur_idx % 4;
            let next = (4 + col) as usize;
            let spec = &POKEMON_3DS_GAMES[next];
            settings.selected_title_id = spec.title_id;
            settings.blueorb_rom = rom_for_title(settings, spec.title_id);
        }
        return;
    }

    let mut row = cur_idx / 4;
    let mut col = cur_idx % 4;
    if dx != 0 {
        col = (col + dx).rem_euclid(4);
    }
    if dy > 0 {
        if row == 1 {
            BANK_FOCUSED.store(true, Ordering::Relaxed);
            return;
        }
        row = 1;
    } else if dy < 0 && row == 1 {
        row = 0;
    }

    let next_idx = (row * 4 + col) as usize;
    if let Some(spec) = POKEMON_3DS_GAMES.get(next_idx) {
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
            if BANK_FOCUSED.load(Ordering::Relaxed) {
                let data_dir = crate::storage::active_data_dir()
                    .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
                crate::pokebank::open_pokebank(&data_dir, tid);
            } else if let Some(rom) = rom_for_title(settings, tid) {
                push_gamepad_action(Action::Play(rom));
            } else {
                push_gamepad_action(Action::PickRomFile);
            }
        }
        Button::West => {
            // X / Square -> Per-Game Settings modal (same as right-click)
            let tid = active_selected_title(settings);
            BANK_FOCUSED.store(false, Ordering::Relaxed);
            if let Ok(mut gm) = game_settings_modal().lock() {
                *gm = Some((tid, 0));
            }
        }
        Button::North => {
            // Y / Triangle -> Mods Manager (GameBanana)
            *mods_open = true;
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

pub fn is_any_modal_open() -> bool {
    let game_open = game_settings_modal().lock().ok().is_some_and(|g| g.is_some());
    game_open || crate::pokebank::is_pokebank_open()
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

pub fn spec_for_title(title_id: u64) -> &'static PokemonTitleSpec {
    POKEMON_3DS_GAMES
        .iter()
        .find(|g| g.title_id == title_id)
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
    if POKEMON_3DS_GAMES.iter().any(|g| g.title_id == settings.selected_title_id) {
        return settings.selected_title_id;
    }
    for g in &POKEMON_3DS_GAMES {
        if rom_for_title(settings, g.title_id).is_some() {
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

fn fetch_url_bytes(url: &str) -> Option<Vec<u8>> {
    let prog = if cfg!(windows) { "curl.exe" } else { "curl" };
    let mut cmd = Command::new(prog);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd
        .args([
            "-fsSL",
            "--connect-timeout",
            "8",
            "--max-time",
            "15",
            "-H",
            "User-Agent: BlueOrb/1.0",
            url,
        ])
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.len() < 128 {
        return None;
    }
    Some(out.stdout)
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
    let code = spec.gametdb_code;
    let dir = covers_dir();
    let ctx_clone = ctx.clone();

    std::thread::Builder::new()
        .name(format!("blueorb-cover-{code}"))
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
            let url = format!("https://art.gametdb.com/3ds/coverM/US/{code}.jpg");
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

    // Centered Apple-style frosted "WIP" pill
    let pill = Rect::from_center_size(cover_rect.center(), Vec2::new(62.0, 24.0));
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
        "WIP",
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
                            RichText::new("3DS POKÉMON")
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
            let configured_count = POKEMON_3DS_GAMES
                .iter()
                .filter(|g| rom_for_title(settings, g.title_id).is_some())
                .count();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(if fr { "Bibliothèque 3DS" } else { "3DS Library" })
                        .size(14.0 * ui_scale.max(0.85))
                        .strong()
                        .color(Color32::from_rgb(240, 244, 252)),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(if fr {
                        "·  Clic droit sur un jeu pour ses paramètres  ·  Les 8 jeux Pokémon 3DS prêts"
                    } else {
                        "·  Right-click any game for settings  ·  All 8 3DS Pokémon Games Ready"
                    })
                    .size(11.5 * ui_scale.max(0.85))
                    .color(TEXT_MUTED),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(if fr {
                            format!("{configured_count} / 8 ROMs ajoutées")
                        } else {
                            format!("{configured_count} / 8 ROMs added")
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
            let avail_h = (grid_bottom - ui.cursor().top() - bank_bar_h - bank_gap).max(110.0);
            // Always keep 4x2 so shrinking the window scales everything proportionally
            let cols = 4usize;
            let rows = 2usize;
            let gap = (12.0 * ui_scale).round().max(6.0);
            let footer_h = (34.0 * ui_scale).round().max(24.0);
            let pad_in = (6.0 * ui_scale).round().max(3.0);

            // Exact 3DS boxart aspect ratio (400 / 352 = 1.13636) inside each card so ZERO cropping & ZERO side-bars
            const BOXART_RATIO: f32 = 400.0 / 352.0;
            let max_card_w = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32).floor().max(68.0);
            let max_card_h = ((avail_h - gap * (rows as f32 - 1.0)) / rows as f32).floor().max(68.0);
            let max_cover_h = (max_card_h - footer_h - pad_in * 2.0).max(34.0);
            let max_cover_w = (max_card_w - pad_in * 2.0).max(40.0);
            let cover_w = max_cover_w.min((max_cover_h * BOXART_RATIO).floor());
            let cover_h = (cover_w / BOXART_RATIO).floor();
            let card_w = (cover_w + pad_in * 2.0).floor();
            let card_h = (cover_h + footer_h + pad_in * 2.0).floor();
            let total_row_w = card_w * cols as f32 + gap * (cols as f32 - 1.0);
            let left_offset = ((avail_w - total_row_w) * 0.5).max(0.0);

            for row in 0..rows {
                ui.horizontal(|ui| {
                    if left_offset > 0.5 {
                        ui.add_space(left_offset);
                    }
                    ui.spacing_mut().item_spacing.x = gap;
                    for col in 0..cols {
                        let idx = row * cols + col;
                        let Some(spec) = POKEMON_3DS_GAMES.get(idx) else { continue };
                        let rom = rom_for_title(settings, spec.title_id);
                        let meta = find_game_meta(spec.title_id, rom.as_ref());
                        let is_recompiled = meta.is_some_and(|g| g.recompiled)
                            || zakuro_core::recompiled::installed(spec.title_id).is_some();
                        let is_selected = selected_tid == spec.title_id;

                        let cover_tex = get_or_request_cover(ui.ctx(), icons, spec, allow_covers);

                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
                        if resp.clicked() {
                            BANK_FOCUSED.store(false, Ordering::Relaxed);
                            settings.selected_title_id = spec.title_id;
                            if let Some(ref rom_path) = rom {
                                settings.blueorb_rom = Some(rom_path.clone());
                            }
                            actions.push(Action::Settings);
                            if spec.wip {
                                *toast = Some((
                                    format!("{} — Work in Progress (Coming Soon)", spec.full_name),
                                    std::time::Instant::now(),
                                ));
                            } else if resp.double_clicked() {
                                if let Some(ref rom_path) = rom {
                                    actions.push(Action::Play(rom_path.clone()));
                                } else {
                                    actions.push(Action::PickRomFile);
                                }
                            }
                        }
                        if resp.secondary_clicked() {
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
                            // Soft game-tinted gradient backdrop behind the uncropped boxart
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
                                (Color32::from_rgb(255, 159, 10), "WIP · Soon", Color32::from_rgb(218, 178, 118))
                            } else if rom.is_some() && is_recompiled {
                                (Color32::from_rgb(48, 209, 88), "Ready to Play", Color32::from_rgb(166, 238, 186))
                            } else if rom.is_some() {
                                (spec.accent, "Ready to Compile", Color32::from_rgb(200, 222, 255))
                            } else {
                                (TEXT_MUTED, "Add ROM", TEXT_SECONDARY)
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
                ui.add_space(if row + 1 < rows { gap } else { bank_gap });
            }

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
                    "Transfer & store Pokémon across all 8 3DS titles",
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

                        if let Some(job) = active_job {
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
                                                        RichText::new("WIP")
                                                            .size(10.0)
                                                            .strong()
                                                            .monospace()
                                                            .color(Color32::from_rgb(255, 198, 106)),
                                                    );
                                                });
                                        }
                                    });
                                    let subtitle = if selected_spec.wip && selected_rom.is_none() {
                                        format!("{}  ·  Work in Progress — Coming Soon (you can still test a .3ds ROM)", selected_spec.generation)
                                    } else if selected_rom.is_some() && is_recompiled {
                                        format!("{}  ·  Ready to Play  ·  Native HD & Ultrawide", selected_spec.generation)
                                    } else if selected_rom.is_some() {
                                        format!("{}  ·  ROM Added  ·  Click Play to Compile Natively", selected_spec.generation)
                                    } else {
                                        format!("{}  ·  Drop a decrypted .3ds ROM or click Add ROM", selected_spec.generation)
                                    };
                                    ui.add(
                                        egui::Label::new(RichText::new(subtitle).size(12.0).color(TEXT_SECONDARY)).truncate(),
                                    );
                                });

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    if let Some(ref rom) = selected_rom {
                                        if accent_cta_button(ui, 134.0, 40.0, "Play", selected_spec.accent) {
                                            actions.push(Action::Play(rom.clone()));
                                        }
                                        if secondary_dock_button(ui, 104.0, 40.0, "Recompile") {
                                            actions.push(Action::ForceRecompileRom(rom.clone()));
                                        }
                                        if secondary_dock_button(ui, 94.0, 40.0, "Change…") {
                                            actions.push(Action::PickRomFile);
                                        }
                                    } else if selected_spec.wip {
                                        if secondary_dock_button(ui, 168.0, 40.0, "WIP · Coming Soon") {
                                            *toast = Some((
                                                format!("{} — Work in Progress (Coming Soon)", selected_spec.full_name),
                                                std::time::Instant::now(),
                                            ));
                                        }
                                    } else if accent_cta_button(ui, 168.0, 40.0, "Add .3ds ROM…", selected_spec.accent) {
                                        actions.push(Action::PickRomFile);
                                    }
                                });
                            });

                            if selected_rom.is_some() {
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
                        Vec2::new((full_rect.width() - 64.0).clamp(260.0, 460.0), 168.0),
                    );
                    ui.painter().rect_filled(drop_card, CornerRadius::same(16), Color32::from_rgba_unmultiplied(22, 24, 34, 240));
                    ui.painter().rect_stroke(drop_card, CornerRadius::same(16), Stroke::new(1.8, selected_spec.accent), StrokeKind::Inside);
                    paint_orb_badge(ui.painter(), Pos2::new(drop_card.center().x, drop_card.top() + 44.0), 20.0, selected_spec.accent);
                    ui.painter().text(
                        Pos2::new(drop_card.center().x, drop_card.center().y + 10.0),
                        Align2::CENTER_CENTER,
                        "Drop any 3DS Pokémon ROM (.3ds / .cia)",
                        FontId::proportional(18.5),
                        Color32::WHITE,
                    );
                    ui.painter().text(
                        Pos2::new(drop_card.center().x, drop_card.center().y + 38.0),
                        Align2::CENTER_CENTER,
                        "Auto-detects Alpha Sapphire, Omega Ruby, X, Y, Sun, Moon, Ultra Sun & Ultra Moon",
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

                        // Clean 2-tab Apple segmented pill (no separate ugly popup window!)
                        let tabs = [
                            (0u8, if fr { "Jeu & ROM" } else { "Game & ROM" }),
                            (1u8, if fr { "Graphismes & Langue" } else { "Graphics & Language" }),
                        ];
                        if let Some(t) = controller_ui::segmented_pill(ui, cw, 30.0, modal_tab, &tabs, "game_cfg_tabs") {
                            modal_tab = t;
                        }
                        ui.add_space(12.0);

                        // Scrollable middle area so footer stays neatly anchored strictly inside the rounded border
                        let scroll_h = (win_h - 208.0).max(150.0);
                        egui::ScrollArea::vertical()
                            .id_salt("blueorb_game_cfg_scroll")
                            .max_height(scroll_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let sw = (ui.available_width() - 4.0).max(240.0);
                                if modal_tab == 0 {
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
                                    let mut avail_enhs = Vec::new();
                                    for rev in ["rev3", "rev0", "update 1.4", "update 1.5", "update 1.2"] {
                                        avail_enhs = zakuro_core::enhancements::for_title(tid, rev);
                                        if !avail_enhs.is_empty() {
                                            break;
                                        }
                                    }
                                    if !avail_enhs.is_empty() {
                                        ui.add_space(10.0);
                                        controller_ui::frosted_card(ui, sw, |ui, icw| {
                                            controller_ui::section_title(ui, "Built-in Patches & Cheats", None);
                                            let mut seen: Vec<String> = Vec::new();
                                            for enh in avail_enhs {
                                                if seen.iter().any(|s| s == &enh.name) {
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
                            if let Some(ref rom_path) = rom {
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

    // Pokémon Bank Modal (PC Boxes <-> Local Bank with backward-transfer conflict resolver)
    let bank_data_dir = crate::storage::active_data_dir()
        .unwrap_or_else(|| PathBuf::from("BlueOrbData"));
    crate::pokebank::draw_pokebank_modal(ui.ctx(), icons, &bank_data_dir, settings.app_language);

    actions
}
