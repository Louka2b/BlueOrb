//! BlueOrb Mod Manager & GameBanana API v11 Browser.
//!
//! Manages per-game LayeredFS/texture mods for all 8 mainline Nintendo 3DS Pokémon titles
//! (X, Y, Omega Ruby, Alpha Sapphire, Sun, Moon, Ultra Sun, Ultra Moon) and connects
//! directly to GameBanana's public API v11 for each game's catalog.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const AS_TITLE_ID: u64 = 0x0004_0000_0011_C500;
pub const OR_TITLE_ID: u64 = 0x0004_0000_0011_C400;
pub const ALL_POKEMON_3DS_TITLES: [u64; 8] = [
    0x0004_0000_0005_5D00, // Pokémon X
    0x0004_0000_0005_5E00, // Pokémon Y
    0x0004_0000_0011_C400, // Pokémon Omega Ruby
    0x0004_0000_0011_C500, // Pokémon Alpha Sapphire
    0x0004_0000_0016_4800, // Pokémon Sun
    0x0004_0000_0017_5E00, // Pokémon Moon
    0x0004_0000_001B_5000, // Pokémon Ultra Sun
    0x0004_0000_001B_5100, // Pokémon Ultra Moon
];
const DEFAULT_GAMEBANANA_GAME_ID: u64 = 5877; // Pokemon Omega Ruby and Alpha Sapphire

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModInfo {
    pub id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub source_url: String,
    #[serde(default)]
    pub thumbnail_url: String,
    #[serde(default)]
    pub enabled: bool,
    #[serde(skip)]
    pub install_path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct OnlineMod {
    pub id: u64,
    pub name: String,
    pub author: String,
    pub category: String,
    pub profile_url: String,
    pub thumbnail_url: String,
    pub likes: u64,
    pub views: u64,
    pub has_files: bool,
}

#[derive(Debug, Clone, Default)]
pub struct CatalogPage {
    pub mods: Vec<OnlineMod>,
    #[allow(dead_code)]
    pub page: u32,
    pub total_count: u64,
    pub is_complete: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum CatalogState {
    #[default]
    Idle,
    Loading,
    Loaded,
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum InstallJobState {
    #[default]
    Idle,
    Working { mod_id: String, label: String, percent: Option<u8> },
    Done(String),
    Error(String),
}

pub struct ModsRuntime {
    pub active_title_id: u64,
    pub active_gamebanana_id: u64,
    pub last_external_title_id: Option<u64>,
    pub installed: Vec<ModInfo>,
    pub loaded_for_dir: Option<PathBuf>,
    pub loaded_for_title: Option<u64>,
    pub search_query: String,
    pub active_query: String,
    pub page: u32,
    pub active_tab: u8, // 0 = Installed, 1 = Browse Online (GameBanana)
    pub catalog: Arc<Mutex<CatalogPage>>,
    pub catalog_state: Arc<Mutex<CatalogState>>,
    catalog_gen: Arc<AtomicU64>,
    pub install_state: Arc<Mutex<InstallJobState>>,
    pub needs_reload: Arc<Mutex<bool>>,
    icon_textures: HashMap<String, egui::TextureHandle>,
    pending_icons: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    requested_icons: HashSet<String>,
}

impl Default for ModsRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl ModsRuntime {
    pub fn new() -> Self {
        Self {
            active_title_id: AS_TITLE_ID,
            active_gamebanana_id: DEFAULT_GAMEBANANA_GAME_ID,
            last_external_title_id: None,
            installed: Vec::new(),
            loaded_for_dir: None,
            loaded_for_title: None,
            search_query: String::new(),
            active_query: String::new(),
            page: 1,
            active_tab: 0,
            catalog: Arc::new(Mutex::new(CatalogPage::default())),
            catalog_state: Arc::new(Mutex::new(CatalogState::Idle)),
            catalog_gen: Arc::new(AtomicU64::new(0)),
            install_state: Arc::new(Mutex::new(InstallJobState::Idle)),
            needs_reload: Arc::new(Mutex::new(false)),
            icon_textures: HashMap::new(),
            pending_icons: Arc::new(Mutex::new(HashMap::new())),
            requested_icons: HashSet::new(),
        }
    }

    /// Syncs the modal's default game when the launcher/in-game selection changes externally,
    /// while still letting the user switch freely between all 8 games inside the Mods modal.
    pub fn sync_external_game(&mut self, title_id: u64, gamebanana_id: u64) {
        if self.last_external_title_id != Some(title_id) {
            self.last_external_title_id = Some(title_id);
            self.set_active_game(title_id, gamebanana_id);
        }
    }

    pub fn set_active_game(&mut self, title_id: u64, gamebanana_id: u64) {
        if self.active_title_id != title_id {
            self.active_title_id = title_id;
            self.loaded_for_title = None;
        }
        if self.active_gamebanana_id != gamebanana_id {
            self.active_gamebanana_id = gamebanana_id;
            self.page = 1;
            self.active_query.clear();
            self.catalog_gen.fetch_add(1, Ordering::SeqCst);
            if let Ok(mut st) = self.catalog_state.lock() {
                *st = CatalogState::Idle;
            }
            if let Ok(mut c) = self.catalog.lock() {
                *c = CatalogPage::default();
            }
        }
    }

    /// Returns a cached square egui texture for a mod icon (loading from local disk or fetching
    /// asynchronously from GameBanana's preview image URL without ever blocking the UI).
    pub fn mod_icon_id(
        &mut self,
        ctx: &egui::Context,
        key: &str,
        local_dir: Option<&Path>,
        url: Option<&str>,
    ) -> Option<egui::TextureId> {
        // Drain any newly fetched icon bytes into egui textures
        if let Ok(mut pending) = self.pending_icons.try_lock() {
            if !pending.is_empty() {
                for (k, bytes) in pending.drain() {
                    if let Some(img) = decode_square_thumbnail(&bytes) {
                        let tex = ctx.load_texture(format!("mod_icon_{k}"), img, egui::TextureOptions::LINEAR);
                        self.icon_textures.insert(k, tex);
                    }
                }
            }
        }

        if let Some(tex) = self.icon_textures.get(key) {
            return Some(tex.id());
        }

        if self.requested_icons.contains(key) {
            return None;
        }
        self.requested_icons.insert(key.to_owned());

        // 1. Try local cached icon inside the installed mod folder first
        if let Some(dir) = local_dir {
            let local_icon = dir.join("icon.img");
            if let Ok(bytes) = fs::read(&local_icon) {
                if let Some(img) = decode_square_thumbnail(&bytes) {
                    let tex = ctx.load_texture(format!("mod_icon_{key}"), img, egui::TextureOptions::LINEAR);
                    let id = tex.id();
                    self.icon_textures.insert(key.to_owned(), tex);
                    return Some(id);
                }
            }
        }

        // 2. Otherwise fetch asynchronously from the thumbnail URL
        let Some(url_str) = url.filter(|u| !u.trim().is_empty()) else {
            return None;
        };
        let url_owned = url_str.to_owned();
        let key_owned = key.to_owned();
        let pending = self.pending_icons.clone();
        let ctx_clone = ctx.clone();
        let save_to = local_dir.map(|d| d.join("icon.img"));

        std::thread::Builder::new()
            .name("blueorb-mod-icon".into())
            .spawn(move || {
                if let Some(bytes) = http_get_bytes(&url_owned) {
                    if let Some(dest) = save_to {
                        let _ = fs::write(dest, &bytes);
                    }
                    if let Ok(mut map) = pending.lock() {
                        map.insert(key_owned, bytes);
                    }
                    ctx_clone.request_repaint();
                }
            })
            .ok();
        None
    }

    pub fn ensure_loaded(&mut self, data_dir: &Path, title_id: u64) {
        let should_reload = self.loaded_for_dir.as_deref() != Some(data_dir)
            || self.loaded_for_title != Some(title_id)
            || self.needs_reload.lock().is_ok_and(|mut f| {
                let v = *f;
                *f = false;
                v
            });
        if should_reload {
            self.installed = load_installed_mods_for_title(data_dir, title_id);
            self.loaded_for_dir = Some(data_dir.to_path_buf());
            self.loaded_for_title = Some(title_id);
        }
    }

    pub fn reload(&mut self, data_dir: &Path, title_id: u64) {
        self.installed = load_installed_mods_for_title(data_dir, title_id);
        self.loaded_for_dir = Some(data_dir.to_path_buf());
        self.loaded_for_title = Some(title_id);
    }

    pub fn is_online_mod_installed(&self, gb_id: u64) -> bool {
        let target = format!("gb_{gb_id}");
        self.installed.iter().any(|m| m.id == target)
    }

    pub fn catalog_state(&self) -> CatalogState {
        self.catalog_state.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn catalog_snapshot(&self) -> CatalogPage {
        self.catalog.lock().map(|c| c.clone()).unwrap_or_default()
    }

    pub fn install_state(&self) -> InstallJobState {
        self.install_state.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn is_busy_installing(&self) -> bool {
        matches!(self.install_state(), InstallJobState::Working { .. })
    }

    pub fn fetch_catalog(&mut self, query: String, page: u32) {
        if matches!(self.catalog_state(), CatalogState::Loading) {
            return;
        }
        self.active_query = query.trim().to_owned();
        self.page = page.max(1);
        if let Ok(mut st) = self.catalog_state.lock() {
            *st = CatalogState::Loading;
        }

        let catalog = self.catalog.clone();
        let state = self.catalog_state.clone();
        let gen_arc = self.catalog_gen.clone();
        let req_gen = gen_arc.fetch_add(1, Ordering::SeqCst) + 1;
        let q = self.active_query.clone();
        let p = self.page;
        let gb_game_id = self.active_gamebanana_id;

        std::thread::Builder::new()
            .name("blueorb-mods-catalog".into())
            .spawn(move || {
                let res = fetch_gamebanana_catalog(gb_game_id, &q, p);
                if gen_arc.load(Ordering::SeqCst) != req_gen {
                    return;
                }
                match res {
                    Ok(result) => {
                        if let Ok(mut c) = catalog.lock() {
                            *c = result;
                        }
                        if let Ok(mut st) = state.lock() {
                            *st = CatalogState::Loaded;
                        }
                    }
                    Err(err) => {
                        if let Ok(mut st) = state.lock() {
                            *st = CatalogState::Error(err);
                        }
                    }
                }
            })
            .ok();
    }

    pub fn start_install_gamebanana(&mut self, item: OnlineMod, data_dir: PathBuf, title_id: u64) {
        if self.is_busy_installing() {
            return;
        }
        let mod_id = format!("gb_{}", item.id);
        if let Ok(mut st) = self.install_state.lock() {
            *st = InstallJobState::Working {
                mod_id: mod_id.clone(),
                label: format!("Fetching download info for {}…", item.name),
                percent: None,
            };
        }

        let state = self.install_state.clone();
        let needs_reload = self.needs_reload.clone();

        std::thread::Builder::new()
            .name("blueorb-mods-install".into())
            .spawn(move || {
                let res = install_gamebanana_mod(&item, &data_dir, title_id, &state);
                if let Ok(mut st) = state.lock() {
                    match res {
                        Ok(msg) => {
                            if let Ok(mut f) = needs_reload.lock() {
                                *f = true;
                            }
                            *st = InstallJobState::Done(msg);
                        }
                        Err(err) => *st = InstallJobState::Error(err),
                    }
                }
            })
            .ok();
    }

    pub fn import_local_archive(&mut self, archive: PathBuf, data_dir: PathBuf, title_id: u64) {
        if self.is_busy_installing() {
            return;
        }
        let fname = archive
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "mod.zip".to_owned());
        if let Ok(mut st) = self.install_state.lock() {
            *st = InstallJobState::Working {
                mod_id: "local".to_owned(),
                label: format!("Importing {fname}…"),
                percent: None,
            };
        }

        let state = self.install_state.clone();
        let needs_reload = self.needs_reload.clone();

        std::thread::Builder::new()
            .name("blueorb-mods-import".into())
            .spawn(move || {
                let res = install_local_archive(&archive, &data_dir, title_id);
                if let Ok(mut st) = state.lock() {
                    match res {
                        Ok(msg) => {
                            if let Ok(mut f) = needs_reload.lock() {
                                *f = true;
                            }
                            *st = InstallJobState::Done(msg);
                        }
                        Err(err) => *st = InstallJobState::Error(err),
                    }
                }
            })
            .ok();
    }
}

/// Active LayeredFS/textures directory read by Zakuro for a given 3DS Title ID.
pub fn active_mods_dir(data_dir: &Path, title_id: u64) -> PathBuf {
    zakuro_core::mods::dir(data_dir, title_id)
}

/// Root library folder where installed mods are stored.
pub fn mods_library_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("mods").join("library")
}

/// Per-title library folder where each installed mod is stored separately so it can be toggled on/off cleanly.
pub fn mods_library_dir_for_title(data_dir: &Path, title_id: u64) -> PathBuf {
    mods_library_dir(data_dir).join(format!("{title_id:016X}"))
}

fn is_title_id_folder_name(name: &str) -> bool {
    name.len() == 16 && name.bytes().all(|b| b.is_ascii_hexdigit())
}

fn read_mods_in_dir(dir: &Path, skip_title_id_dirs: bool) -> Vec<ModInfo> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut mods = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            continue;
        };
        if skip_title_id_dirs && is_title_id_folder_name(&name) {
            continue;
        }
        let meta_path = path.join("mod.toml");
        if let Ok(text) = fs::read_to_string(&meta_path) {
            if let Ok(mut info) = toml::from_str::<ModInfo>(&text) {
                info.install_path = path;
                mods.push(info);
                continue;
            }
        }
        mods.push(ModInfo {
            id: name.clone(),
            name,
            author: "Local".to_owned(),
            version: "1.0".to_owned(),
            description: String::new(),
            source_url: String::new(),
            thumbnail_url: String::new(),
            enabled: true,
            install_path: path,
        });
    }
    mods
}

pub fn load_installed_mods_for_title(data_dir: &Path, title_id: u64) -> Vec<ModInfo> {
    let mut mods = read_mods_in_dir(&mods_library_dir_for_title(data_dir, title_id), false);
    // Keep backward compatibility with legacy flat `mods/library/<mod_id>` for ORAS
    if title_id == AS_TITLE_ID || title_id == OR_TITLE_ID {
        let legacy = read_mods_in_dir(&mods_library_dir(data_dir), true);
        for m in legacy {
            if !mods.iter().any(|existing| existing.id == m.id) {
                mods.push(m);
            }
        }
    }
    mods.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
    mods
}

pub fn save_mod_metadata(info: &ModInfo) -> Result<(), String> {
    let text = toml::to_string_pretty(info).map_err(|e| format!("Failed to serialize mod metadata: {e}"))?;
    fs::write(info.install_path.join("mod.toml"), text)
        .map_err(|e| format!("Failed to write mod.toml: {e}"))
}

pub fn set_mod_enabled(data_dir: &Path, title_id: u64, info: &mut ModInfo, enabled: bool) -> Result<(), String> {
    info.enabled = enabled;
    save_mod_metadata(info)?;
    sync_active_mods_for_title(data_dir, title_id)
}

pub fn remove_installed_mod(data_dir: &Path, title_id: u64, info: &ModInfo) -> Result<(), String> {
    if info.install_path.is_dir() {
        fs::remove_dir_all(&info.install_path)
            .map_err(|e| format!("Failed to remove mod folder: {e}"))?;
    }
    sync_active_mods_for_title(data_dir, title_id)
}

/// Synchronizes all enabled mods for `title_id` into `<data_dir>/mods/<TITLE_ID_HEX>/`,
/// tracking managed files so disabling a mod cleans them up without touching manual user files.
pub fn sync_active_mods_for_title(data_dir: &Path, title_id: u64) -> Result<(), String> {
    let mods = load_installed_mods_for_title(data_dir, title_id);
    let active_dir = zakuro_core::mods::dir(data_dir, title_id);
    fs::create_dir_all(active_dir.join("romfs")).map_err(|e| e.to_string())?;
    fs::create_dir_all(active_dir.join("textures")).map_err(|e| e.to_string())?;

    let manifest_path = active_dir.join(".blueorb_managed_mods.txt");
    if let Ok(prev) = fs::read_to_string(&manifest_path) {
        for rel in prev.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let target = active_dir.join(rel);
            if target.is_file() {
                let _ = fs::remove_file(&target);
            }
        }
    }

    let mut written_files: Vec<String> = Vec::new();
    for m in mods.iter().filter(|m| m.enabled) {
        let payload = m.install_path.join("payload");
        let src_root = if payload.is_dir() { payload } else { m.install_path.clone() };
        copy_mod_payload(&src_root, &active_dir, &active_dir, &mut written_files)
            .map_err(|e| format!("Failed syncing mod '{}': {e}", m.name))?;
    }

    written_files.sort();
    written_files.dedup();
    fs::write(&manifest_path, written_files.join("\n"))
        .map_err(|e| format!("Failed writing managed mods manifest: {e}"))?;
    Ok(())
}

/// Synchronizes all configured 3DS Pokémon titles that have installed mods.
#[allow(dead_code)]
pub fn sync_active_mods(data_dir: &Path) -> Result<(), String> {
    for title_id in ALL_POKEMON_3DS_TITLES {
        let has_dir = mods_library_dir_for_title(data_dir, title_id).is_dir();
        if has_dir || title_id == AS_TITLE_ID || title_id == OR_TITLE_ID {
            sync_active_mods_for_title(data_dir, title_id)?;
        }
    }
    Ok(())
}

fn copy_mod_payload(
    src_dir: &Path,
    dst_dir: &Path,
    active_root: &Path,
    written: &mut Vec<String>,
) -> std::io::Result<()> {
    if !src_dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(src_dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str == "mod.toml" || name_str.starts_with('.') {
            continue;
        }
        let src_path = entry.path();
        let dst_path = dst_dir.join(&name);
        if src_path.is_dir() {
            fs::create_dir_all(&dst_path)?;
            copy_mod_payload(&src_path, &dst_path, active_root, written)?;
        } else if src_path.is_file() {
            if let Some(parent) = dst_path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&src_path, &dst_path)?;
            if let Ok(rel) = dst_path.strip_prefix(active_root) {
                written.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    Ok(())
}

fn curl_program() -> &'static str {
    if cfg!(windows) { "curl.exe" } else { "curl" }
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

pub fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn http_get_bytes(url: &str) -> Option<Vec<u8>> {
    let out = silent_command(curl_program())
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
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    Some(out.stdout)
}

fn decode_square_thumbnail(bytes: &[u8]) -> Option<egui::ColorImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return None;
    }
    let side = w.min(h);
    let x = (w - side) / 2;
    let y = (h - side) / 2;
    let cropped = img.crop_imm(x, y, side, side);
    let resized = cropped.resize_exact(84, 84, image::imageops::FilterType::Triangle).to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied([84, 84], resized.as_raw()))
}

fn http_get_text(url: &str) -> Result<String, String> {
    let out = silent_command(curl_program())
        .args([
            "-fsSL",
            "--connect-timeout",
            "10",
            "--max-time",
            "20",
            "-H",
            "User-Agent: BlueOrb/1.0",
            url,
        ])
        .output()
        .map_err(|e| format!("Could not run curl: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Network request failed ({}): {}", out.status, stderr.trim()));
    }
    String::from_utf8(out.stdout).map_err(|_| "Response was not valid UTF-8.".to_owned())
}

pub fn fetch_gamebanana_catalog(gamebanana_id: u64, query: &str, page: u32) -> Result<CatalogPage, String> {
    let mut url = format!(
        "https://gamebanana.com/apiv11/Game/{gamebanana_id}/Subfeed?_nPage={page}&_sModelName=Mod&_nPerpage=15"
    );
    let q = query.trim();
    if !q.is_empty() {
        url.push_str("&_sName=");
        url.push_str(&url_encode(q));
    }
    let body = http_get_text(&url)?;
    parse_gamebanana_catalog(&body, page)
        .ok_or_else(|| "Could not parse GameBanana catalog response.".to_owned())
}

#[derive(Debug, Clone)]
struct GameBananaFile {
    filename: String,
    download_url: String,
    filesize: u64,
    version: String,
    archived: bool,
}

fn fetch_gamebanana_files(mod_id: u64) -> Result<Vec<GameBananaFile>, String> {
    let url = format!("https://gamebanana.com/apiv11/Mod/{mod_id}/DownloadPage");
    let body = http_get_text(&url)?;
    let files = parse_gamebanana_files(&body);
    if files.is_empty() {
        return Err("No downloadable files found for this mod on GameBanana.".to_owned());
    }
    Ok(files)
}

fn install_gamebanana_mod(
    item: &OnlineMod,
    data_dir: &Path,
    title_id: u64,
    state: &Arc<Mutex<InstallJobState>>,
) -> Result<String, String> {
    let files = fetch_gamebanana_files(item.id)?;
    let chosen = files
        .iter()
        .find(|f| !f.archived && f.filename.to_ascii_lowercase().ends_with(".zip"))
        .or_else(|| files.iter().find(|f| f.filename.to_ascii_lowercase().ends_with(".zip")))
        .ok_or_else(|| {
            "This GameBanana mod only provides .rar/.7z archives. Currently .zip archives are supported for automatic install.".to_owned()
        })?;

    let safe_filename = Path::new(&chosen.filename)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty() && n != "." && n != "..")
        .unwrap_or_else(|| format!("mod_{}.zip", item.id));

    let mod_id = format!("gb_{}", item.id);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let work_dir = std::env::temp_dir().join(format!("blueorb_mod_dl_{}_{}", std::process::id(), stamp));
    fs::create_dir_all(&work_dir).map_err(|e| format!("Cannot create temp folder: {e}"))?;
    let archive_path = work_dir.join(&safe_filename);

    let mut child = silent_command(curl_program())
        .args([
            "-fL",
            "--silent",
            "--show-error",
            "--connect-timeout",
            "15",
            "--max-time",
            "600",
            "-H",
            "User-Agent: BlueOrb/1.0",
            "-o",
        ])
        .arg(&archive_path)
        .arg(&chosen.download_url)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to start mod download: {e}"))?;

    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    let _ = fs::remove_dir_all(&work_dir);
                    return Err(format!("Download failed ({status})."));
                }
                break;
            }
            Ok(None) => {
                let pct = if chosen.filesize > 0 {
                    fs::metadata(&archive_path)
                        .ok()
                        .map(|m| ((m.len() * 100) / chosen.filesize).min(99) as u8)
                } else {
                    None
                };
                if let Ok(mut st) = state.lock() {
                    *st = InstallJobState::Working {
                        mod_id: mod_id.clone(),
                        label: format!("Downloading {}…", chosen.filename),
                        percent: pct,
                    };
                }
                std::thread::sleep(std::time::Duration::from_millis(120));
            }
            Err(e) => {
                let _ = fs::remove_dir_all(&work_dir);
                return Err(format!("Download error: {e}"));
            }
        }
    }

    if let Ok(mut st) = state.lock() {
        *st = InstallJobState::Working {
            mod_id: mod_id.clone(),
            label: format!("Extracting {}…", item.name),
            percent: Some(100),
        };
    }

    let res = extract_and_register_mod(
        &archive_path,
        data_dir,
        title_id,
        &mod_id,
        &item.name,
        &item.author,
        if chosen.version.is_empty() { "1.0" } else { &chosen.version },
        &item.profile_url,
        &item.thumbnail_url,
    );
    let _ = fs::remove_dir_all(&work_dir);
    res
}

fn install_local_archive(archive_path: &Path, data_dir: &Path, title_id: u64) -> Result<String, String> {
    let stem = archive_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "CustomMod".to_owned());
    let clean_id: String = stem
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    let trimmed = clean_id.trim_matches('_');
    let mod_id = if trimmed.is_empty() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        format!("local_mod_{stamp}")
    } else {
        format!("local_{trimmed}")
    };
    extract_and_register_mod(archive_path, data_dir, title_id, &mod_id, &stem, "Local Import", "1.0", "", "")
}

#[allow(clippy::too_many_arguments)]
fn extract_and_register_mod(
    archive_path: &Path,
    data_dir: &Path,
    title_id: u64,
    mod_id: &str,
    name: &str,
    author: &str,
    version: &str,
    source_url: &str,
    thumbnail_url: &str,
) -> Result<String, String> {
    let lower = archive_path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if !lower.ends_with(".zip") {
        return Err(format!(
            "Unsupported archive format '{}'. Currently .zip archives are supported for automatic install.",
            archive_path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()
        ));
    }

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let extract_dir = std::env::temp_dir().join(format!("blueorb_mod_extract_{}_{}", std::process::id(), stamp));
    fs::create_dir_all(&extract_dir).map_err(|e| format!("Cannot create extract dir: {e}"))?;

    if let Err(err) = extract_zip_archive(archive_path, &extract_dir) {
        let _ = fs::remove_dir_all(&extract_dir);
        return Err(err);
    }

    let mod_dir = mods_library_dir_for_title(data_dir, title_id).join(mod_id);
    if mod_dir.exists() {
        let _ = fs::remove_dir_all(&mod_dir);
    }
    let payload_dir = mod_dir.join("payload");
    fs::create_dir_all(&payload_dir).map_err(|e| format!("Cannot create mod folder: {e}"))?;

    if let Err(err) = normalize_extracted_mod(&extract_dir, &payload_dir, title_id) {
        let _ = fs::remove_dir_all(&extract_dir);
        let _ = fs::remove_dir_all(&mod_dir);
        return Err(err);
    }
    let _ = fs::remove_dir_all(&extract_dir);

    let info = ModInfo {
        id: mod_id.to_owned(),
        name: name.to_owned(),
        author: if author.is_empty() { "Unknown".to_owned() } else { author.to_owned() },
        version: version.to_owned(),
        description: String::new(),
        source_url: source_url.to_owned(),
        thumbnail_url: thumbnail_url.to_owned(),
        enabled: true,
        install_path: mod_dir.clone(),
    };
    if !thumbnail_url.is_empty() {
        if let Some(bytes) = http_get_bytes(thumbnail_url) {
            let _ = fs::write(mod_dir.join("icon.img"), bytes);
        }
    }
    save_mod_metadata(&info)?;
    sync_active_mods_for_title(data_dir, title_id)?;
    Ok(format!("Installed '{name}'!"))
}

fn extract_zip_archive(zip_path: &Path, dest: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        if silent_command("tar.exe")
            .arg("-xf")
            .arg(zip_path)
            .arg("-C")
            .arg(dest)
            .status()
            .is_ok_and(|s| s.success())
        {
            return Ok(());
        }
        let ps = format!(
            "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
            zip_path.display().to_string().replace('\'', "''"),
            dest.display().to_string().replace('\'', "''")
        );
        let ok = silent_command("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
            .status()
            .is_ok_and(|s| s.success());
        if ok {
            return Ok(());
        }
        return Err("Could not extract .zip archive (tar.exe / PowerShell Expand-Archive failed).".to_owned());
    }

    #[cfg(target_os = "macos")]
    {
        let ok = Command::new("ditto")
            .args(["-x", "-k"])
            .arg(zip_path)
            .arg(dest)
            .status()
            .is_ok_and(|s| s.success());
        if ok {
            return Ok(());
        }
        return Err("Could not extract .zip archive with ditto.".to_owned());
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        if Command::new("unzip")
            .args(["-oq"])
            .arg(zip_path)
            .arg("-d")
            .arg(dest)
            .status()
            .is_ok_and(|s| s.success())
        {
            return Ok(());
        }
        if Command::new("python3")
            .args(["-m", "zipfile", "-e"])
            .arg(zip_path)
            .arg(dest)
            .status()
            .is_ok_and(|s| s.success())
        {
            return Ok(());
        }
        Err("Could not extract .zip archive (install unzip or python3).".to_owned())
    }
}

/// Detects common 3DS / Luma3DS / Citra mod archive structures and normalizes them into
/// `<payload_dir>/{romfs,exefs,textures,code.ips,...}` for any of the 8 3DS Pokémon titles.
pub fn normalize_extracted_mod(extracted: &Path, payload_dir: &Path, title_id: u64) -> Result<(), String> {
    let target_tid = format!("{title_id:016x}");
    if let Some(title_root) = find_named_dir(extracted, &target_tid, 5) {
        return copy_dir_all(&title_root, payload_dir).map_err(|e| e.to_string());
    }
    for tid in ALL_POKEMON_3DS_TITLES {
        let tid_str = format!("{tid:016x}");
        if let Some(title_root) = find_named_dir(extracted, &tid_str, 5) {
            return copy_dir_all(&title_root, payload_dir).map_err(|e| e.to_string());
        }
    }
    if let Some(mod_root) = find_mod_structure_root(extracted, 4) {
        return copy_dir_all(&mod_root, payload_dir).map_err(|e| e.to_string());
    }
    if let Some(a_dir) = find_named_dir(extracted, "a", 4) {
        let target = payload_dir.join("romfs").join("a");
        fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        return copy_dir_all(&a_dir, &target).map_err(|e| e.to_string());
    }
    // Fallback: copy extracted tree into payload_dir/romfs
    let romfs = payload_dir.join("romfs");
    fs::create_dir_all(&romfs).map_err(|e| e.to_string())?;
    copy_dir_all(extracted, &romfs).map_err(|e| e.to_string())
}

fn find_named_dir(dir: &Path, target_lower: &str, depth: usize) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name == "__macosx" {
            continue;
        }
        if name == target_lower {
            return Some(p);
        }
        if depth > 0 {
            if let Some(found) = find_named_dir(&p, target_lower, depth - 1) {
                return Some(found);
            }
        }
    }
    None
}

fn find_mod_structure_root(dir: &Path, depth: usize) -> Option<PathBuf> {
    let entries: Vec<_> = fs::read_dir(dir).ok()?.flatten().collect();
    let has_direct_marker = entries.iter().any(|e| {
        let name = e.file_name().to_string_lossy().to_ascii_lowercase();
        matches!(
            name.as_str(),
            "romfs" | "romfs_ext" | "exefs" | "textures" | "code.ips" | "code.bps" | "code.bin" | "exheader.bin"
        )
    });
    if has_direct_marker {
        return Some(dir.to_path_buf());
    }
    if depth == 0 {
        return None;
    }
    for entry in entries {
        let p = entry.path();
        if p.is_dir() && entry.file_name().to_string_lossy() != "__MACOSX" {
            if let Some(found) = find_mod_structure_root(&p, depth - 1) {
                return Some(found);
            }
        }
    }
    None
}

fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ft = entry.file_type()?;
        if ft.is_symlink() {
            continue;
        }
        let name = entry.file_name();
        if name.to_string_lossy() == "__MACOSX" {
            continue;
        }
        let src_path = entry.path();
        let dst_path = dst.join(name);
        if src_path.is_dir() {
            copy_dir_all(&src_path, &dst_path)?;
        } else if src_path.is_file() {
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Lightweight Zero-Dependency JSON Parser for GameBanana API v11
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum JsonVal {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(Vec<(String, JsonVal)>),
}

impl JsonVal {
    fn get(&self, key: &str) -> Option<&JsonVal> {
        match self {
            JsonVal::Obj(map) => map.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    fn as_str(&self) -> Option<&str> {
        match self {
            JsonVal::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }
    fn as_u64(&self) -> Option<u64> {
        match self {
            JsonVal::Num(n) if *n >= 0.0 => Some(*n as u64),
            _ => None,
        }
    }
    fn as_bool(&self) -> Option<bool> {
        match self {
            JsonVal::Bool(b) => Some(*b),
            _ => None,
        }
    }
    fn as_arr(&self) -> Option<&[JsonVal]> {
        match self {
            JsonVal::Arr(a) => Some(a.as_slice()),
            _ => None,
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(src: &'a str) -> Self {
        Self { bytes: src.as_bytes(), pos: 0 }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b' ' | b'\n' | b'\r' | b'\t') {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Option<JsonVal> {
        match self.peek()? {
            b'{' => self.parse_obj(),
            b'[' => self.parse_arr(),
            b'"' => self.parse_str().map(JsonVal::Str),
            b't' => self.expect_lit(b"true").map(|_| JsonVal::Bool(true)),
            b'f' => self.expect_lit(b"false").map(|_| JsonVal::Bool(false)),
            b'n' => self.expect_lit(b"null").map(|_| JsonVal::Null),
            b'-' | b'0'..=b'9' => self.parse_num().map(JsonVal::Num),
            _ => None,
        }
    }

    fn expect_lit(&mut self, lit: &[u8]) -> Option<()> {
        if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
            self.pos += lit.len();
            Some(())
        } else {
            None
        }
    }

    fn parse_str(&mut self) -> Option<String> {
        if self.peek()? != b'"' {
            return None;
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            if b == b'"' {
                return Some(out);
            }
            if b == b'\\' {
                let esc = *self.bytes.get(self.pos)?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hex = std::str::from_utf8(self.bytes.get(self.pos..self.pos + 4)?).ok()?;
                        self.pos += 4;
                        if let Ok(code) = u32::from_str_radix(hex, 16) {
                            if let Some(ch) = char::from_u32(code) {
                                out.push(ch);
                            }
                        }
                    }
                    other => out.push(other as char),
                }
            } else if b < 0x80 {
                out.push(b as char);
            } else {
                // Multi-byte UTF-8 sequence
                let start = self.pos - 1;
                let rest = std::str::from_utf8(&self.bytes[start..]).ok()?;
                let ch = rest.chars().next()?;
                out.push(ch);
                self.pos = start + ch.len_utf8();
            }
        }
        None
    }

    fn parse_num(&mut self) -> Option<f64> {
        let start = self.pos;
        if self.bytes.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        while self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-') {
            self.pos += 1;
        }
        std::str::from_utf8(&self.bytes[start..self.pos]).ok()?.parse::<f64>().ok()
    }

    fn parse_arr(&mut self) -> Option<JsonVal> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Some(JsonVal::Arr(items));
        }
        loop {
            items.push(self.parse_value()?);
            match self.peek()? {
                b',' => self.pos += 1,
                b']' => {
                    self.pos += 1;
                    return Some(JsonVal::Arr(items));
                }
                _ => return None,
            }
        }
    }

    fn parse_obj(&mut self) -> Option<JsonVal> {
        self.pos += 1; // '{'
        let mut entries = Vec::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Some(JsonVal::Obj(entries));
        }
        loop {
            let key = self.parse_str()?;
            if self.peek()? != b':' {
                return None;
            }
            self.pos += 1;
            let val = self.parse_value()?;
            entries.push((key, val));
            match self.peek()? {
                b',' => self.pos += 1,
                b'}' => {
                    self.pos += 1;
                    return Some(JsonVal::Obj(entries));
                }
                _ => return None,
            }
        }
    }
}

pub fn parse_gamebanana_catalog(json: &str, page: u32) -> Option<CatalogPage> {
    let root = JsonParser::new(json).parse_value()?;
    let meta = root.get("_aMetadata");
    let total_count = meta.and_then(|m| m.get("_nRecordCount")).and_then(JsonVal::as_u64).unwrap_or(0);
    let is_complete = meta.and_then(|m| m.get("_bIsComplete")).and_then(JsonVal::as_bool).unwrap_or(true);

    let mut mods = Vec::new();
    if let Some(records) = root.get("_aRecords").and_then(JsonVal::as_arr) {
        for rec in records {
            let Some(id) = rec.get("_idRow").and_then(JsonVal::as_u64) else { continue };
            let Some(name) = rec.get("_sName").and_then(JsonVal::as_str) else { continue };
            let profile_url = rec
                .get("_sProfileUrl")
                .and_then(JsonVal::as_str)
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| format!("https://gamebanana.com/mods/{id}"));
            let author = rec
                .get("_aSubmitter")
                .and_then(|s| s.get("_sName"))
                .and_then(JsonVal::as_str)
                .unwrap_or("Community")
                .to_owned();
            let category = rec
                .get("_aRootCategory")
                .and_then(|c| c.get("_sName"))
                .and_then(JsonVal::as_str)
                .unwrap_or("Mod")
                .to_owned();
            let likes = rec.get("_nLikeCount").and_then(JsonVal::as_u64).unwrap_or(0);
            let views = rec.get("_nViewCount").and_then(JsonVal::as_u64).unwrap_or(0);
            let has_files = rec.get("_bHasFiles").and_then(JsonVal::as_bool).unwrap_or(true);
            let thumbnail_url = rec
                .get("_aPreviewMedia")
                .and_then(|pm| pm.get("_aImages"))
                .and_then(JsonVal::as_arr)
                .and_then(|arr| arr.first())
                .and_then(|img| {
                    let base = img.get("_sBaseUrl").and_then(JsonVal::as_str)?;
                    let file = img
                        .get("_sFile100")
                        .and_then(JsonVal::as_str)
                        .or_else(|| img.get("_sFile220").and_then(JsonVal::as_str))
                        .or_else(|| img.get("_sFile").and_then(JsonVal::as_str))?;
                    Some(format!("{}/{file}", base.trim_end_matches('/')))
                })
                .unwrap_or_default();
            mods.push(OnlineMod {
                id,
                name: name.to_owned(),
                author,
                category,
                profile_url,
                thumbnail_url,
                likes,
                views,
                has_files,
            });
        }
    }

    Some(CatalogPage {
        mods,
        page,
        total_count,
        is_complete,
    })
}

fn parse_gamebanana_files(json: &str) -> Vec<GameBananaFile> {
    let Some(root) = JsonParser::new(json).parse_value() else {
        return Vec::new();
    };
    let Some(files) = root.get("_aFiles").and_then(JsonVal::as_arr) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for f in files {
        let Some(filename) = f.get("_sFile").and_then(JsonVal::as_str) else { continue };
        let Some(download_url) = f.get("_sDownloadUrl").and_then(JsonVal::as_str) else { continue };
        let filesize = f.get("_nFilesize").and_then(JsonVal::as_u64).unwrap_or(0);
        let version = f.get("_sVersion").and_then(JsonVal::as_str).unwrap_or("").to_owned();
        let archived = f.get("_bIsArchived").and_then(JsonVal::as_bool).unwrap_or(false);
        out.push(GameBananaFile {
            filename: filename.to_owned(),
            download_url: download_url.to_owned(),
            filesize,
            version,
            archived,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gamebanana_catalog_response() {
        let sample = r#"{
            "_aMetadata": { "_nRecordCount": 83, "_nPerpage": 15, "_bIsComplete": false },
            "_aRecords": [
                {
                    "_idRow": 486570,
                    "_sName": "Shiny Lock Removal",
                    "_sProfileUrl": "https:\/\/gamebanana.com\/mods\/486570",
                    "_bHasFiles": true,
                    "_nLikeCount": 42,
                    "_nViewCount": 1200,
                    "_aSubmitter": { "_sName": "TrainerAlex" },
                    "_aRootCategory": { "_sName": "Gameplay" },
                    "_aPreviewMedia": {
                        "_aImages": [
                            {
                                "_sBaseUrl": "https:\/\/images.gamebanana.com\/img\/ss\/mods",
                                "_sFile100": "100-90_preview.jpg"
                            }
                        ]
                    }
                }
            ]
        }"#;
        let page = parse_gamebanana_catalog(sample, 1).unwrap();
        assert_eq!(page.total_count, 83);
        assert!(!page.is_complete);
        assert_eq!(page.mods.len(), 1);
        assert_eq!(page.mods[0].id, 486570);
        assert_eq!(page.mods[0].name, "Shiny Lock Removal");
        assert_eq!(page.mods[0].author, "TrainerAlex");
        assert_eq!(page.mods[0].profile_url, "https://gamebanana.com/mods/486570");
        assert_eq!(page.mods[0].thumbnail_url, "https://images.gamebanana.com/img/ss/mods/100-90_preview.jpg");
    }

    #[test]
    fn parses_gamebanana_download_page() {
        let sample = r#"{
            "_aFiles": [
                {
                    "_idRow": 1935882,
                    "_sFile": "tanned_may.zip",
                    "_nFilesize": 45614035,
                    "_sDownloadUrl": "https:\/\/gamebanana.com\/dl\/1935882",
                    "_bIsArchived": false,
                    "_sVersion": "0.1"
                }
            ]
        }"#;
        let files = parse_gamebanana_files(sample);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].filename, "tanned_may.zip");
        assert_eq!(files[0].download_url, "https://gamebanana.com/dl/1935882");
        assert_eq!(files[0].filesize, 45614035);
    }

    #[test]
    fn url_encodes_search_queries() {
        assert_eq!(url_encode("Shiny Lock"), "Shiny+Lock");
        assert_eq!(url_encode("OR/AS 100%"), "OR%2FAS+100%25");
    }
}
