// Patchs BlueOrb :
// 1. Recompilation incrémentale C (`3dsrecomp`) + compilation pleine vitesse multi-cœurs
// 2. Améliorations Remaster HD Pokémon Saphir Alpha (Upscaling 4x Smooth-xBR, Anisotropie 16x, No Outlines HD)
// 3. Correction complète du clignotement 60 Hz / 60 FPS (désactivation par défaut de l'interpolation + protection des UV yeux/bouches)
// 4. Support Ultra-Wide Hor+ (16:9, 21:9, 32:9) & Double Fenêtre détachable (F7)
// 5. Assistant Premier Lancement ultra-simple (glisser-déposer / choisir la ROM .3ds -> recompilation auto -> lancement direct aux fois suivantes)

use std::fs;
use std::path::Path;

const LAUNCHER_BG_JPG: &[u8] = include_bytes!("launcher_bg.jpg");
const BLUEORB_COOP_RS: &str = include_str!("blueorb_coop.rs");
const BLUEORB_UPDATER_RS: &str = include_str!("blueorb_updater.rs");
const BLUEORB_PREPARE_RS: &str = include_str!("blueorb_prepare.rs");
const BLUEORB_DISCORD_RS: &str = include_str!("blueorb_discord.rs");
const BLUEORB_STEAM_CONTROLLER_RS: &str = include_str!("blueorb_steam_controller.rs");
const BLUEORB_MACOS_GC_RS: &str = include_str!("blueorb_macos_gc.rs");
const BLUEORB_ROM_MODS_RS: &str = include_str!("blueorb_rom_mods.rs");
const BLUEORB_CONTROLLER_UI_RS: &str = include_str!("blueorb_controller_ui.rs");
const BLUEORB_LAUNCHER_UI_RS: &str = include_str!("blueorb_launcher_ui.rs");
const BLUEORB_POKEBANK_RS: &str = include_str!("blueorb_pokebank.rs");
const BLUEORB_GB3D_RS: &str = include_str!("blueorb_gb3d.rs");
const BLUEORB_GB_RECOMP_RS: &str = include_str!("blueorb_gb_recomp.rs");
const BLUEORB_GBA_RECOMP_RS: &str = include_str!("blueorb_gba_recomp.rs");
const BLUEORB_NDS_RECOMP_RS: &str = include_str!("blueorb_nds_recomp.rs");
const BLUEORB_MODS_RS: &str = include_str!("mods.rs");
const BLUEORB_STORAGE_RS: &str = include_str!("blueorb_storage.rs");
const CTRL_STEAM_DECK_PNG: &[u8] = include_bytes!("controllers/steam_deck.png");
const CTRL_STEAM_CONTROLLER_PNG: &[u8] = include_bytes!("controllers/steam_controller.png");
const CTRL_PLAYSTATION_PNG: &[u8] = include_bytes!("controllers/playstation.png");
const CTRL_XBOX_PNG: &[u8] = include_bytes!("controllers/xbox.png");
const CTRL_SWITCH_PRO_PNG: &[u8] = include_bytes!("controllers/switch_pro.png");
const CTRL_GENERIC_PNG: &[u8] = include_bytes!("controllers/generic.png");

fn read_lf(path: &Path) -> Result<String, String> {
    fs::read_to_string(path)
        .map(|s| s.replace("\r\n", "\n"))
        .map_err(|e| e.to_string())
}

/// Version des patchs BlueOrb. Incrémenter cette valeur force le re-clonage
/// du SDK lors de la prochaine reconstruction (utile après un correctif de patch).
pub const BLUEORB_PATCH_VERSION: u32 = 26;

pub fn apply_sdk_enhancements(recomp_repo: &Path, zakuro_repo: &Path) -> Result<(), String> {
    patch_recomp_incremental(recomp_repo)?;
    patch_zakuro_workspace_local_recomp(zakuro_repo, recomp_repo)?;
    patch_zakuro_oras_enhancements(zakuro_repo)?;
    patch_zakuro_core_ultrawide_culling(zakuro_repo)?;
    patch_zakuro_core_coop_room(zakuro_repo)?;
    patch_zakuro_gpu_ultrawide_upscaler_antiflicker_and_dual_vulkan(zakuro_repo)?;
    patch_zakuro_frontend_onboarding_console_ui_and_dual_window(zakuro_repo)?;
    patch_recomplauncher_support(recomp_repo, zakuro_repo)?;
    Ok(())
}

/// Replaces `needle` in a patched SDK file, and fails the build when it isn't there (once): a silent miss here would
/// ship a build that writes outside the folder RecompLauncher gives it.
fn patch_required(path: &Path, edits: &[(&str, &str)]) -> Result<(), String> {
    let mut src = read_lf(path)?;
    if src.contains("BLUEORB_RECOMPLAUNCHER_V1") {
        return Ok(());
    }
    for (needle, replacement) in edits {
        if src.matches(needle).count() != 1 {
            return Err(format!(
                "RecompLauncher support: expected this code once in {}:\n{}",
                path.display(),
                needle
            ));
        }
        src = src.replacen(needle, replacement, 1);
    }
    src.push_str("\n// BLUEORB_RECOMPLAUNCHER_V1\n");
    fs::write(path, src).map_err(|e| e.to_string())
}

/// RecompLauncher support: `--prepare`, `--game`, `--update`, and everything BlueOrb writes kept in
/// `RECOMPLAUNCHER_DATA` when it is set. Without that variable every folder stays where it was.
fn patch_recomplauncher_support(recomp_repo: &Path, zakuro_repo: &Path) -> Result<(), String> {
    let zakuro_src = zakuro_repo.join("crates").join("zakuro").join("src");
    if !zakuro_src.is_dir() || !recomp_repo.join("Cargo.toml").exists() {
        return Ok(());
    }
    fs::write(zakuro_src.join("prepare.rs"), BLUEORB_PREPARE_RS).map_err(|e| e.to_string())?;
    fs::write(zakuro_src.join("storage.rs"), BLUEORB_STORAGE_RS).map_err(|e| e.to_string())?;

    // Compiled game, C build folder and zig's own caches
    patch_required(
        &recomp_repo.join("abi").join("src").join("lib.rs"),
        &[(
            "pub fn library_dir() -> Option<PathBuf> {\n",
            "pub fn library_dir() -> Option<PathBuf> {\n    if let Some(data) = std::env::var_os(\"RECOMPLAUNCHER_DATA\").filter(|dir| !dir.is_empty()).or_else(|| std::env::var_os(\"BLUEORB_DATA_DIR\").filter(|dir| !dir.is_empty())) {\n        return Some(PathBuf::from(data).join(\"build\"));\n    }\n",
        )],
    )?;
    patch_required(
        &recomp_repo.join("src").join("build.rs"),
        &[(
            "pub fn cache_dir(program_id: u64) -> PathBuf {\n",
            "pub fn cache_dir(program_id: u64) -> PathBuf {\n    if let Some(data) = std::env::var_os(\"RECOMPLAUNCHER_DATA\").filter(|dir| !dir.is_empty()).or_else(|| std::env::var_os(\"BLUEORB_DATA_DIR\").filter(|dir| !dir.is_empty())) {\n        return PathBuf::from(data).join(\"cache\").join(\"3dsrecomp\").join(format!(\"{program_id:016X}\"));\n    }\n",
        )],
    )?;
    patch_required(
        &recomp_repo.join("src").join("compile.rs"),
        &[(
            "        command.args(&self.leading);\n        command\n",
            "        command.args(&self.leading);\n        if let Some(data) = std::env::var_os(\"RECOMPLAUNCHER_DATA\").filter(|dir| !dir.is_empty()).or_else(|| std::env::var_os(\"BLUEORB_DATA_DIR\").filter(|dir| !dir.is_empty())) {\n            let zig = Path::new(&data).join(\"cache\").join(\"zig\");\n            command.env(\"ZIG_GLOBAL_CACHE_DIR\", &zig).env(\"ZIG_LOCAL_CACHE_DIR\", &zig);\n        }\n        command\n",
        )],
    )?;

    // Compiled GPU pipelines
    patch_required(
        &zakuro_repo.join("crates").join("zakuro-gpu").join("src").join("raster").join("hardware.rs"),
        &[(
            "    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(std::path::PathBuf::from);\n    let dir = if cfg!(windows) {\n        var(\"LOCALAPPDATA\")",
            "    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(std::path::PathBuf::from);\n    if let Some(data) = var(\"RECOMPLAUNCHER_DATA\").or_else(|| var(\"BLUEORB_DATA_DIR\")) {\n        return Some(data.join(\"cache\").join(\"pipelines\").join(format!(\"{title:016X}.bin\")));\n    }\n    let dir = if cfg!(windows) {\n        var(\"LOCALAPPDATA\")",
        )],
    )?;

    // Settings (with atomic write + portable/custom storage support), and the downloaded compiler
    patch_required(
        &zakuro_src.join("settings.rs"),
        &[
            (
                "fn write(path: &Path, text: &str) -> std::io::Result<()> {\n    if let Some(dir) = path.parent() {\n        std::fs::create_dir_all(dir)?;\n    }\n    std::fs::write(path, text)\n}",
                "fn write(path: &Path, text: &str) -> std::io::Result<()> {\n    if let Some(dir) = path.parent() {\n        std::fs::create_dir_all(dir)?;\n    }\n    let tmp = path.with_extension(\"toml.tmp\");\n    if std::fs::write(&tmp, text).is_ok() && std::fs::rename(&tmp, path).is_ok() {\n        return Ok(());\n    }\n    let _ = std::fs::remove_file(&tmp);\n    std::fs::write(path, text)\n}",
            ),
            (
                "        return Some(PathBuf::from(custom));\n    }\n",
                "        return Some(PathBuf::from(custom));\n    }\n    if let Some(data) = crate::prepare::launcher_data_dir() {\n        return Some(data.join(\"settings.toml\"));\n    }\n    if let Some(storage_path) = crate::storage::active_settings_path() {\n        return Some(storage_path);\n    }\n",
            ),
        ],
    )?;
    patch_required(
        &zakuro_src.join("zig.rs"),
        &[(
            "pub fn tools_dir(data_dir: Option<&Path>) -> Option<PathBuf> {\n",
            "pub fn tools_dir(data_dir: Option<&Path>) -> Option<PathBuf> {\n    if let Some(data) = crate::prepare::launcher_data_dir() {\n        return Some(data.join(\"cache\").join(\"tools\"));\n    }\n    if let Some(data) = std::env::var_os(\"BLUEORB_DATA_DIR\").filter(|dir| !dir.is_empty()) {\n        return Some(PathBuf::from(data).join(\"cache\").join(\"tools\"));\n    }\n",
        )],
    )?;

    // Command line
    patch_required(
        &zakuro_src.join("cli.rs"),
        &[
            (
                "    pub state_load: Option<String>,\n}",
                "    pub state_load: Option<String>,\n    /// the game to open like one picked in the launcher, straight into it when it's compiled already\n    pub game: Option<String>,\n    /// the game's update to build and play it with\n    pub update: Option<String>,\n    /// compile the game without a window, then exit\n    pub prepare: bool,\n    pub omega_ruby_exclusives: bool,\n    pub level_trade_evolutions: bool,\n}",
            ),
            (
                "        state_load: None,\n    };",
                "        state_load: None,\n        game: None,\n        update: None,\n        prepare: false,\n        omega_ruby_exclusives: false,\n        level_trade_evolutions: false,\n    };",
            ),
            (
                "            \"--profile\" => options.profile = true,",
                "            \"--game\" => options.game = Some(args.next().ok_or(\"--game needs a path\")?),\n            \"--update\" => options.update = Some(args.next().ok_or(\"--update needs a path\")?),\n            \"--prepare\" => options.prepare = true,\n            \"--omega-ruby-exclusives\" => options.omega_ruby_exclusives = true,\n            \"--level-trade-evolutions\" => options.level_trade_evolutions = true,\n            \"--pokebank\" => {}\n            other if other.starts_with(\"--gb-title=\") || other.starts_with(\"--gb-rom=\") => {}\n            other if other.starts_with(\"--game=\") => options.game = Some(other[\"--game=\".len()..].to_owned()),\n            other if other.starts_with(\"--update=\") => options.update = Some(other[\"--update=\".len()..].to_owned()),\n            \"--profile\" => options.profile = true,",
            ),
            (
                "  -h, --help                       show this message",
                "  --game <path>                    open this game (.3ds, .cci, .cxi), compiling it\n                                   first when it isn't compiled yet\n  --update <path>                  the game's decrypted update (.cia)\n  --prepare                        compile the game given with --game without a\n                                   window, print progress, and exit\n  --omega-ruby-exclusives          with --prepare, add Omega Ruby's exclusive Pokémon\n  --level-trade-evolutions         with --prepare, trade evolutions happen by level\n  -h, --help                       show this message",
            ),
        ],
    )?;

    // Start, setup step, and the build's record
    patch_required(
        &zakuro_src.join("lib.rs"),
        &[
            ("mod updater;\n", "mod updater;\nmod prepare;\nmod storage;\n"),
            (
                "    let mut settings = Settings::load();\n",
                "    let storage_state = storage::init(options.data.as_deref().map(Path::new));\n    let data_dir = Some(storage_state.root_dir.clone());\n    if options.prepare {\n        std::process::exit(prepare::run(&options, data_dir.as_deref()));\n    }\n    let mut settings = Settings::load();\n    // the launcher names the update on every start, none when the player has none\n    if options.update.is_some() || (options.game.is_some() && prepare::launcher_data_dir().is_some()) {\n        settings.blueorb_update = options.update.clone().map(PathBuf::from);\n    }\n",
            ),
            (
                "    let data_dir = options.data.clone().map(PathBuf::from).or_else(default_data_dir);\n    if let Some(dir) = &data_dir {\n        report::to_file(dir);\n        bring_saves(dir);\n    }\n",
                "    if let Some(dir) = &data_dir {\n        report::to_file(dir);\n        if prepare::launcher_data_dir().is_none() {\n            bring_saves(dir);\n        }\n    }\n",
            ),
            (
                "            let mut menus = Menus::default();\n            menus.slot = 1;\n            menus",
                "            let mut menus = Menus::default();\n            menus.slot = 1;\n            menus.install_loc_open = storage_state.needs_first_run_prompt;\n            menus",
            ),
            (
                "fn default_data_dir() -> Option<PathBuf> {\n",
                "#[allow(dead_code)]\nfn default_data_dir() -> Option<PathBuf> {\n    if let Some(data) = storage::active_data_dir() {\n        return Some(data);\n    }\n",
            ),
            (
                "        } else if let Some(rom) = self.options.rom.clone() {\n",
                "        } else if let Some(rom) = self.options.game.clone() {\n            self.accept_rom_file(PathBuf::from(rom), None);\n        } else if let Some(rom) = self.options.rom.clone() {\n",
            ),
            (
                "        for id in ids {\n            if let Some(lib)",
                "        for id in ids {\n            prepare::forget_build(id);\n            if let Some(lib)",
            ),
            (
                "                    if let Some(old_lib) = zakuro_core::recompiled::installed(pid) {",
                "                    prepare::forget_build(pid);\n                    if let Some(old_lib) = zakuro_core::recompiled::installed(pid) {",
            ),
            (
                "                    self.settings.last_recompiled_version = controller_ui::BLUEORB_RECOMP_VERSION;\n                    self.settings.save();\n                    self.library.recompiled(program_id);",
                "                    self.settings.last_recompiled_version = controller_ui::BLUEORB_RECOMP_VERSION;\n                    self.settings.save();\n                    prepare::remember_build(&self.settings);\n                    self.library.recompiled(program_id);",
            ),
            (
                "        if code == KeyCode::Tab && !event.repeat && !self.settings.keys.binds(KeyCode::Tab) {\n            // fast forward while it's held\n            self.fast_forward_key = pressed && self.game.is_some();\n        }",
                "        if code == KeyCode::Tab && !event.repeat && !self.settings.keys.binds(KeyCode::Tab) {\n            // Toggle fast forward on Tab press\n            if pressed && self.game.is_some() {\n                self.fast_forward_key = !self.fast_forward_key;\n                self.menus.toast = Some((\n                    if self.fast_forward_key {\n                        format!(\"Fast Forward: ON ({}x)\", self.active.fast_forward_speed.clamp(2, 6))\n                    } else {\n                        \"Fast Forward: OFF\".to_owned()\n                    },\n                    Instant::now(),\n                ));\n            }\n        }",
            ),
            (
                "        self.active = self.settings.for_game(program_id);\n        let started = self.start_game(path);",
                "        self.active = self.settings.for_game(program_id);\n        if let Some(dir) = self.data_dir.as_deref() {\n            let sync_res = match program_id {\n                Some(pid) => mods::sync_active_mods_for_title(dir, pid),\n                None => mods::sync_active_mods(dir),\n            };\n            if let Err(err) = sync_res {\n                log::warn!(\"mods sync skipped: {err}\");\n            }\n        }\n        if let Some(pid) = program_id {\n            if let Err(err) = rom_mods::sync_oras_save_language(self.data_dir.as_deref(), pid, self.active.language.code()) {\n                log::warn!(\"ORAS save language sync skipped: {err}\");\n            }\n        }\n        let started = self.start_game(path);",
            ),
        ],
    )
}

/// Ensures `zakuro/Cargo.toml` compiles against our locally patched `../3dsrecomp` (incremental + no Windows cmd popups).
fn patch_zakuro_workspace_local_recomp(zakuro_repo: &Path, recomp_repo: &Path) -> Result<(), String> {
    if !recomp_repo.join("Cargo.toml").exists() {
        return Ok(());
    }
    let cargo_toml = zakuro_repo.join("Cargo.toml");
    if !cargo_toml.exists() {
        return Ok(());
    }
    let mut src = read_lf(&cargo_toml).map_err(|e| e.to_string())?;
    if src.contains("BLUEORB_PATCH_LOCAL_RECOMP") {
        return Ok(());
    }
    src.push_str(
        "\n# BLUEORB_PATCH_LOCAL_RECOMP\n[patch.\"https://github.com/fearkov/3dsrecomp\"]\nrecomp3ds = { path = \"../3dsrecomp\" }\nrecomp-abi = { path = \"../3dsrecomp/abi\" }\n",
    );
    fs::write(&cargo_toml, src).map_err(|e| e.to_string())
}

/// Extends `zakuro-core/src/room.rs` with live overworld `PlayerPresence` synchronization alongside local wireless UDS packets.
fn patch_zakuro_core_coop_room(zakuro_repo: &Path) -> Result<(), String> {
    let room_rs = zakuro_repo.join("crates").join("zakuro-core").join("src").join("room.rs");
    if !room_rs.exists() {
        return Ok(());
    }
    let mut src = read_lf(&room_rs).map_err(|e| e.to_string())?;
    if src.contains("BLUEORB_COOP_ROOM_V3") {
        return Ok(());
    }

    if !src.contains("BLUEORB_COOP_ROOM_V1") {
        src = src.replace(
            "use std::collections::VecDeque;",
            "// BLUEORB_COOP_ROOM_V1\nuse std::collections::{HashMap, VecDeque};",
        );
        src = src.replace(
            "#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]\npub struct Member {",
            "#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]\npub struct PlayerPresence {\n    pub zone_id: u16,\n    pub x: f32,\n    pub y: f32,\n    pub z: f32,\n    pub yaw: f32,\n    pub speed: f32,\n    pub avatar_style: u8,\n    pub in_battle: bool,\n}\n\n#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]\npub struct RemotePlayer {\n    pub mac: Mac,\n    pub nickname: String,\n    pub presence: PlayerPresence,\n}\n\n#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]\npub struct Member {",
        );
        src = src.replace(
            "    Packet { to: Mac, body: Vec<u8> },\n}",
            "    Packet { to: Mac, body: Vec<u8> },\n    Presence(PlayerPresence),\n}",
        );
        src = src.replace(
            "    Packet { from: Mac, body: Vec<u8> },\n}",
            "    Packet { from: Mac, body: Vec<u8> },\n    PresenceUpdate(RemotePlayer),\n    PresenceLeft(Mac),\n}",
        );
        src = src.replace(
            "    /// last part of the next MAC handed out\n    next: u32,\n}",
            "    /// last part of the next MAC handed out\n    next: u32,\n    presences: HashMap<Mac, PlayerPresence>,\n}",
        );
        src = src.replace(
            "            taken: Vec::new(),\n            next: 1,",
            "            taken: Vec::new(),\n            next: 1,\n            presences: HashMap::new(),",
        );
        src = src.replace(
            "        room.taken.push((Member { nickname: nickname.clone(), mac, game: String::new() }, writer));\n        room.announce();\n        mac",
            "        let existing_presences: Vec<FromRoom> = room\n            .taken\n            .iter()\n            .filter_map(|(m, _)| {\n                room.presences.get(&m.mac).map(|p| FromRoom::PresenceUpdate(RemotePlayer {\n                    mac: m.mac,\n                    nickname: m.nickname.clone(),\n                    presence: p.clone(),\n                }))\n            })\n            .collect();\n        for pmsg in existing_presences {\n            let _ = write(&mut stream, &pmsg);\n        }\n        room.taken.push((Member { nickname: nickname.clone(), mac, game: String::new() }, writer));\n        room.announce();\n        mac",
        );
        src = src.replace(
            "            ToRoom::Hello { .. } => {}\n        }",
            "            ToRoom::Presence(presence) => {\n                room.presences.insert(mac, presence.clone());\n                let sender_nick = room\n                    .taken\n                    .iter()\n                    .find(|(m, _)| m.mac == mac)\n                    .map(|(m, _)| m.nickname.clone())\n                    .unwrap_or_default();\n                let update = FromRoom::PresenceUpdate(RemotePlayer {\n                    mac,\n                    nickname: sender_nick,\n                    presence,\n                });\n                for (member, stream) in &room.taken {\n                    if member.mac != mac {\n                        if let Ok(mut stream) = stream.lock() {\n                            let _ = write(&mut *stream, &update);\n                        }\n                    }\n                }\n            }\n            ToRoom::Hello { .. } => {}\n        }",
        );
        src = src.replace(
            "    if let Ok(mut room) = seats.lock() {\n        room.taken.retain(|(member, _)| member.mac != mac);\n        room.announce();\n    }",
            "    if let Ok(mut room) = seats.lock() {\n        room.taken.retain(|(member, _)| member.mac != mac);\n        room.presences.remove(&mac);\n        let left_msg = FromRoom::PresenceLeft(mac);\n        for (_, stream) in &room.taken {\n            if let Ok(mut stream) = stream.lock() {\n                let _ = write(&mut *stream, &left_msg);\n            }\n        }\n        room.announce();\n    }",
        );
        src = src.replace(
            "    inbox: Mutex<VecDeque<(Mac, Vec<u8>)>>,\n}",
            "    inbox: Mutex<VecDeque<(Mac, Vec<u8>)>>,\n    presences: Mutex<HashMap<Mac, (RemotePlayer, std::time::Instant)>>,\n}",
        );
        src = src.replace(
            "            inbox: Mutex::new(VecDeque::new()),\n        });",
            "            inbox: Mutex::new(VecDeque::new()),\n            presences: Mutex::new(HashMap::new()),\n        });",
        );
        src = src.replace(
            "                inbox: Mutex::new(VecDeque::new()),\n            })",
            "                inbox: Mutex::new(VecDeque::new()),\n                presences: Mutex::new(HashMap::new()),\n            })",
        );
        src = src.replace(
            "                        FromRoom::Welcome { .. } | FromRoom::Refused(_) => {}",
            "                        FromRoom::PresenceUpdate(rp) => {\n                            if let Ok(mut map) = receiving.presences.lock() {\n                                map.insert(rp.mac, (rp, std::time::Instant::now()));\n                            }\n                        }\n                        FromRoom::PresenceLeft(mac) => {\n                            if let Ok(mut map) = receiving.presences.lock() {\n                                map.remove(&mac);\n                            }\n                        }\n                        FromRoom::Welcome { .. } | FromRoom::Refused(_) => {}",
        );
        src = src.replace(
            "    /// the console's way into the room, leaves what came b4 it",
            "    pub fn send_presence(&self, presence: PlayerPresence) {\n        let _ = self.outbox.send(ToRoom::Presence(presence));\n    }\n\n    pub fn remote_players(&self) -> Vec<RemotePlayer> {\n        let Ok(mut map) = self.shared.presences.lock() else {\n            return Vec::new();\n        };\n        map.retain(|_, (_, at)| at.elapsed() < Duration::from_secs(6));\n        map.values().map(|(rp, _)| rp.clone()).collect()\n    }\n\n    /// the console's way into the room, leaves what came b4 it",
        );
        src = src.replace(
            "        assert_eq!(server.members().len(), 1);\n    }\n}",
            "        assert_eq!(server.members().len(), 1);\n    }\n\n    #[test]\n    fn a_room_syncs_overworld_presences() {\n        let server = Server::start(0, \"coop\", \"\", 4).unwrap();\n        let address = format!(\"127.0.0.1:{}\", server.port());\n        let alice = Connection::join(&address, \"Alice\", \"\").unwrap();\n        let bob = Connection::join(&address, \"Bob\", \"\").unwrap();\n\n        alice.send_presence(PlayerPresence {\n            zone_id: 102,\n            x: 150.0,\n            y: 0.0,\n            z: -240.0,\n            yaw: 1.5,\n            speed: 1.0,\n            avatar_style: 3,\n            in_battle: false,\n        });\n        let mut seen = Vec::new();\n        for _ in 0..200 {\n            seen = bob.remote_players();\n            if !seen.is_empty() {\n                break;\n            }\n            std::thread::sleep(Duration::from_millis(5));\n        }\n        assert_eq!(seen.len(), 1);\n        assert_eq!(seen[0].nickname, \"Alice\");\n        assert_eq!(seen[0].presence.zone_id, 102);\n        assert!(alice.remote_players().is_empty());\n    }\n}",
        );
    }

    // Upgrade V1 -> V2: Party Leader (Chef), Zone Warp TP, Battle Sync, Real Party Summary
    if !src.contains("BLUEORB_COOP_ROOM_V2") {
        src = src.replace(
            "// BLUEORB_COOP_ROOM_V1",
            "// BLUEORB_COOP_ROOM_V1\n// BLUEORB_COOP_ROOM_V2",
        );
        src = src.replace(
            "#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]\npub struct Member {",
            "#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]\npub struct PartyMonSummary {\n    pub level: u8,\n    pub hp: u16,\n    pub max_hp: u16,\n}\n\n#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]\npub enum CoopEvent {\n    ZoneWarp { zone_id: u16, x: f32, y: f32, z: f32, yaw: f32 },\n    BattleStart { zone_id: u16, is_trainer: bool },\n    BattleEnd,\n    PartySync { party_count: u8, mons: Vec<PartyMonSummary> },\n}\n\n#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]\npub struct Member {",
        );
        src = src.replace(
            "    Presence(PlayerPresence),\n}",
            "    Presence(PlayerPresence),\n    SetLeader(Mac),\n    Coop(CoopEvent),\n}",
        );
        src = src.replace(
            "    PresenceLeft(Mac),\n}",
            "    PresenceLeft(Mac),\n    Leader(Option<Mac>),\n    Coop { from: Mac, event: CoopEvent },\n}",
        );
        src = src.replace(
            "    presences: HashMap<Mac, PlayerPresence>,\n}",
            "    presences: HashMap<Mac, PlayerPresence>,\n    leader: Option<Mac>,\n}",
        );
        src = src.replace(
            "            presences: HashMap::new(),",
            "            presences: HashMap::new(),\n            leader: None,",
        );
        src = src.replace(
            "        room.taken.push((Member { nickname: nickname.clone(), mac, game: String::new() }, writer));\n        room.announce();",
            "        let leader_changed = if room.leader.is_none() {\n            room.leader = Some(mac);\n            true\n        } else {\n            false\n        };\n        let _ = write(&mut stream, &FromRoom::Leader(room.leader));\n        room.taken.push((Member { nickname: nickname.clone(), mac, game: String::new() }, writer));\n        if leader_changed {\n            let lmsg = FromRoom::Leader(room.leader);\n            for (_, s) in &room.taken {\n                if let Ok(mut s) = s.lock() {\n                    let _ = write(&mut *s, &lmsg);\n                }\n            }\n        }\n        room.announce();",
        );
        src = src.replace(
            "            ToRoom::Hello { .. } => {}\n        }",
            "            ToRoom::SetLeader(target) => {\n                if room.leader == Some(mac) && room.taken.iter().any(|(m, _)| m.mac == target) {\n                    room.leader = Some(target);\n                    let lmsg = FromRoom::Leader(room.leader);\n                    for (_, stream) in &room.taken {\n                        if let Ok(mut stream) = stream.lock() {\n                            let _ = write(&mut *stream, &lmsg);\n                        }\n                    }\n                }\n            }\n            ToRoom::Coop(event) => {\n                let cmsg = FromRoom::Coop { from: mac, event };\n                for (member, stream) in &room.taken {\n                    if member.mac != mac {\n                        if let Ok(mut stream) = stream.lock() {\n                            let _ = write(&mut *stream, &cmsg);\n                        }\n                    }\n                }\n            }\n            ToRoom::Hello { .. } => {}\n        }",
        );
        src = src.replace(
            "        room.taken.retain(|(member, _)| member.mac != mac);\n        room.presences.remove(&mac);",
            "        room.taken.retain(|(member, _)| member.mac != mac);\n        room.presences.remove(&mac);\n        if room.leader == Some(mac) {\n            room.leader = room.taken.first().map(|(m, _)| m.mac);\n            let lmsg = FromRoom::Leader(room.leader);\n            for (_, stream) in &room.taken {\n                if let Ok(mut stream) = stream.lock() {\n                    let _ = write(&mut *stream, &lmsg);\n                }\n            }\n        }",
        );
        src = src.replace(
            "    presences: Mutex<HashMap<Mac, (RemotePlayer, std::time::Instant)>>,\n}",
            "    presences: Mutex<HashMap<Mac, (RemotePlayer, std::time::Instant)>>,\n    leader: Mutex<Option<Mac>>,\n    coop_events: Mutex<VecDeque<(Mac, CoopEvent)>>,\n}",
        );
        src = src.replace(
            "            presences: Mutex::new(HashMap::new()),\n        });",
            "            presences: Mutex::new(HashMap::new()),\n            leader: Mutex::new(None),\n            coop_events: Mutex::new(VecDeque::new()),\n        });",
        );
        src = src.replace(
            "                presences: Mutex::new(HashMap::new()),\n            })",
            "                presences: Mutex::new(HashMap::new()),\n                leader: Mutex::new(None),\n                coop_events: Mutex::new(VecDeque::new()),\n            })",
        );
        src = src.replace(
            "                        FromRoom::Welcome { .. } | FromRoom::Refused(_) => {}",
            "                        FromRoom::Leader(leader_mac) => {\n                            if let Ok(mut l) = receiving.leader.lock() {\n                                *l = leader_mac;\n                            }\n                        }\n                        FromRoom::Coop { from, event } => {\n                            if let Ok(mut q) = receiving.coop_events.lock() {\n                                if q.len() >= 256 {\n                                    q.pop_front();\n                                }\n                                q.push_back((from, event));\n                            }\n                        }\n                        FromRoom::Welcome { .. } | FromRoom::Refused(_) => {}",
        );
        src = src.replace(
            "    /// the console's way into the room, leaves what came b4 it",
            "    pub fn leader(&self) -> Option<Mac> {\n        self.shared.leader.lock().ok().and_then(|l| *l)\n    }\n\n    pub fn is_leader(&self) -> bool {\n        self.leader() == Some(self.shared.mac)\n    }\n\n    pub fn set_leader(&self, mac: Mac) {\n        let _ = self.outbox.send(ToRoom::SetLeader(mac));\n    }\n\n    pub fn send_coop(&self, event: CoopEvent) {\n        let _ = self.outbox.send(ToRoom::Coop(event));\n    }\n\n    pub fn drain_coop(&self) -> Vec<(Mac, CoopEvent)> {\n        self.shared\n            .coop_events\n            .lock()\n            .map(|mut q| q.drain(..).collect())\n            .unwrap_or_default()\n    }\n\n    /// the console's way into the room, leaves what came b4 it",
        );
        src = src.replace(
            "        assert!(alice.remote_players().is_empty());\n    }\n}",
            "        assert!(alice.remote_players().is_empty());\n    }\n\n    #[test]\n    fn a_room_tracks_leader_and_routes_coop_events() {\n        let server = Server::start(0, \"coop2\", \"\", 4).unwrap();\n        let address = format!(\"127.0.0.1:{}\", server.port());\n        let alice = Connection::join(&address, \"Alice\", \"\").unwrap();\n        let bob = Connection::join(&address, \"Bob\", \"\").unwrap();\n\n        for _ in 0..200 {\n            if alice.is_leader() && bob.leader() == Some(alice.mac()) {\n                break;\n            }\n            std::thread::sleep(Duration::from_millis(5));\n        }\n        assert!(alice.is_leader());\n        assert!(!bob.is_leader());\n\n        alice.send_coop(CoopEvent::ZoneWarp { zone_id: 42, x: 10.0, y: 0.0, z: -20.0, yaw: 0.5 });\n        let mut evs = Vec::new();\n        for _ in 0..200 {\n            evs = bob.drain_coop();\n            if !evs.is_empty() {\n                break;\n            }\n            std::thread::sleep(Duration::from_millis(5));\n        }\n        assert_eq!(evs.len(), 1);\n        assert!(matches!(evs[0].1, CoopEvent::ZoneWarp { zone_id: 42, .. }));\n\n        alice.set_leader(bob.mac());\n        for _ in 0..200 {\n            if bob.is_leader() && !alice.is_leader() {\n                break;\n            }\n            std::thread::sleep(Duration::from_millis(5));\n        }\n        assert!(bob.is_leader());\n\n        drop(bob);\n        for _ in 0..200 {\n            if alice.is_leader() {\n                break;\n            }\n            std::thread::sleep(Duration::from_millis(5));\n        }\n        assert!(alice.is_leader());\n    }\n}",
        );
    }

    // Upgrade V2 -> V3: Cutscene synchronization barrier (`CutsceneState(bool)`)
    if !src.contains("BLUEORB_COOP_ROOM_V3") {
        src = src.replace(
            "// BLUEORB_COOP_ROOM_V2",
            "// BLUEORB_COOP_ROOM_V2\n// BLUEORB_COOP_ROOM_V3",
        );
        src = src.replace(
            "    BattleEnd,\n    PartySync { party_count: u8, mons: Vec<PartyMonSummary> },",
            "    BattleEnd,\n    CutsceneState(bool),\n    PartySync { party_count: u8, mons: Vec<PartyMonSummary> },",
        );
        src = src.replace(
            "        assert_eq!(evs.len(), 1);\n        assert!(matches!(evs[0].1, CoopEvent::ZoneWarp { zone_id: 42, .. }));",
            "        assert_eq!(evs.len(), 1);\n        assert!(matches!(evs[0].1, CoopEvent::ZoneWarp { zone_id: 42, .. }));\n\n        alice.send_coop(CoopEvent::CutsceneState(true));\n        let mut cut_evs = Vec::new();\n        for _ in 0..200 {\n            cut_evs = bob.drain_coop();\n            if !cut_evs.is_empty() {\n                break;\n            }\n            std::thread::sleep(Duration::from_millis(5));\n        }\n        assert_eq!(cut_evs.len(), 1);\n        assert!(matches!(cut_evs[0].1, CoopEvent::CutsceneState(true)));",
        );
    }

    fs::write(&room_rs, src).map_err(|e| e.to_string())
}

/// 1. Rend la compilation C de `3dsrecomp` incrémentale et masque les fenêtres console cmd sous Windows.
fn patch_recomp_incremental(recomp_repo: &Path) -> Result<(), String> {
    let compile_rs = recomp_repo.join("src").join("compile.rs");
    if compile_rs.exists() {
        let mut src = read_lf(&compile_rs).map_err(|e| e.to_string())?;
        if !src.contains("BLUEORB_FAST_COMPILE_V1") {
            // -O1 compiles 2-3x faster with ~50% less peak RAM than -O2 while keeping full 60+ FPS AOT speed
            src = src.replace(
                "const FLAGS: &[&str] = &[\"-O2\", \"-ffp-contract=off\", \"-fno-math-errno\", \"-w\"];",
                "// BLUEORB_FAST_COMPILE_V1\nconst FLAGS: &[&str] = &[\"-O1\", \"-ffp-contract=off\", \"-fno-math-errno\", \"-w\"];",
            );
            // Lower per-file RAM estimate (tuned for -O1) so more CPU cores compile in parallel
            src = src.replace(
                "const MEMORY_PER_BYTE: u64 = 600;",
                "const MEMORY_PER_BYTE: u64 = 280;",
            );
            fs::write(&compile_rs, &src).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_INCREMENTAL_OBJ") {
            let needle = "                let path = dir.join(source);\n                let mut command = compiler.command();";
            let replacement = r#"                let path = dir.join(source);
                // BLUEORB_INCREMENTAL_OBJ: réutiliser l'objet .o déjà compilé s'il est à jour (reprise auto après interruption)
                let obj_path = path.with_extension("o");
                let obj_tmp = path.with_extension("o.tmp");
                let _ = std::fs::remove_file(&obj_tmp);
                let up_to_date = std::fs::metadata(&obj_path)
                    .and_then(|om| Ok((om.len(), om.modified()?)))
                    .and_then(|(olen, otime)| Ok(olen > 64 && otime >= std::fs::metadata(&path)?.modified()?))
                    .unwrap_or(false);
                if up_to_date {
                    if !progress(done.fetch_add(1, Ordering::Relaxed) + 1, sources.len()) {
                        stopped.store(true, Ordering::Relaxed);
                    }
                    let mut state = state.lock().unwrap();
                    state.1 -= needs[index];
                    state.2 -= 1;
                    freed.notify_all();
                    continue;
                }
                let mut command = compiler.command();"#;

            if src.contains(needle) {
                src = src.replace(needle, replacement);
                // Write to .o.tmp and atomically rename to .o on success so killed builds never corrupt .o cache
                src = src.replace(
                    "                    .arg(\"-o\")\n                    .arg(path.with_extension(\"o\"))\n                    .status();\n                if !status.is_ok_and(|s| s.success()) {",
                    "                    .arg(\"-o\")\n                    .arg(&obj_tmp)\n                    .status();\n                let ok = status.is_ok_and(|s| s.success()) && std::fs::rename(&obj_tmp, &obj_path).is_ok();\n                if !ok {\n                    let _ = std::fs::remove_file(&obj_tmp);",
                );
                fs::write(&compile_rs, &src).map_err(|e| e.to_string())?;
            }
        }

        if !src.contains("BLUEORB_WIN_NO_WINDOW") {
            src = src.replace(
                "        let mut command = Command::new(&self.program);\n        command.args(&self.leading);",
                "        // BLUEORB_WIN_NO_WINDOW\n        let mut command = Command::new(&self.program);\n        #[cfg(windows)]\n        {\n            use std::os::windows::process::CommandExt;\n            command.creation_flags(0x0800_0000);\n        }\n        command.args(&self.leading);",
            );
            src = src.replace(
                "    command.creation_flags(BELOW_NORMAL_PRIORITY_CLASS);",
                "    command.creation_flags(BELOW_NORMAL_PRIORITY_CLASS | 0x0800_0000);",
            );
            src = src.replace(
                "    let mut command = Command::new(&ar);",
                "    let mut command = Command::new(&ar);\n    #[cfg(windows)]\n    {\n        use std::os::windows::process::CommandExt;\n        command.creation_flags(0x0800_0000);\n    }",
            );
            fs::write(&compile_rs, src).map_err(|e| e.to_string())?;
        }
    }

    // Parallelize ARM/CRO discovery across CPU cores and skip rewriting identical .c files so .o cache stays valid
    let build_rs = recomp_repo.join("src").join("build.rs");
    if build_rs.exists() {
        let mut src = read_lf(&build_rs).map_err(|e| e.to_string())?;
        if !src.contains("BLUEORB_FAST_BUILD_V1") {
            src = src.replace(
                "    let mut analyses: Vec<Analysis> = programs.iter().map(|(_, program)| discover::analyze(program)).collect();",
                r#"    // BLUEORB_FAST_BUILD_V1: parallelize discovery across CPU cores
    let mut analyses: Vec<Analysis> = {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let slots: Vec<std::sync::Mutex<Option<Analysis>>> = (0..programs.len()).map(|_| std::sync::Mutex::new(None)).collect();
        let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).min(programs.len().max(1));
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if i >= programs.len() {
                        break;
                    }
                    let result = discover::analyze(&programs[i].1);
                    *slots[i].lock().unwrap() = Some(result);
                });
            }
        });
        slots.into_iter().map(|s| s.into_inner().unwrap().unwrap()).collect()
    };"#,
            );
            src = src.replace(
                "    let write = |path: &Path, contents: &[u8]| {\n        std::fs::write(path, contents).map_err(|error| format!(\"could not write {}, {error}\", path.display()))\n    };",
                "    let write = |path: &Path, contents: &[u8]| {\n        if std::fs::read(path).ok().as_deref() == Some(contents) {\n            return Ok(());\n        }\n        std::fs::write(path, contents).map_err(|error| format!(\"could not write {}, {error}\", path.display()))\n    };",
            );
            fs::write(&build_rs, src).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// 2. Ajoute l'amélioration vérifiée "No Outlines (HD)" pour Pokémon Saphir Alpha USA Rev 2 (`rev3`) et Omega Ruby.
fn patch_zakuro_oras_enhancements(zakuro_repo: &Path) -> Result<(), String> {
    let enh_path = zakuro_repo
        .join("crates")
        .join("zakuro-core")
        .join("src")
        .join("enhancements.txt");
    if !enh_path.exists() {
        return Ok(());
    }
    let src = read_lf(&enh_path).map_err(|e| e.to_string())?;
    if src.contains("No Outlines (HD)") {
        return Ok(());
    }

    let target_or = "= 000400000011C400 Pokémon Omega Ruby (USA)\n60 FPS | rev3 | Reshiban | The whole game runs twice as fast with it.\n28C650C1 00000000";
    let updated_or = "= 000400000011C400 Pokémon Omega Ruby (USA)\n\
No Outlines (HD) | rev3 | BlueOrb | Removes black cel-shading outlines around 3D models for clean HD rendering.\n\
D3000000 00000000\n\
00379EB4 00000000\n\
00379EB8 00000000\n\
D2000000 00000000\n\
No Outlines (HD) | update 1.4 | BlueOrb | Removes black cel-shading outlines around 3D models for clean HD rendering (Update 1.4).\n\
D3000000 00000000\n\
0037A140 00000000\n\
0037A144 00000000\n\
D2000000 00000000\n\
60 FPS | rev3 | Reshiban | The whole game runs twice as fast with it.\n\
28C650C1 00000000";

    let target = "= 000400000011C500 Pokémon Alpha Sapphire (USA)\n60 FPS | rev3 | Reshiban | The whole game runs twice as fast with it.\n28C650C1 00000000";
    let updated = "= 000400000011C500 Pokémon Alpha Sapphire (USA)\n\
No Outlines (HD) | rev3 | BlueOrb | Removes black cel-shading outlines around 3D models for clean HD rendering.\n\
D3000000 00000000\n\
00379EB4 00000000\n\
00379EB8 00000000\n\
D2000000 00000000\n\
No Outlines (HD) | update 1.4 | BlueOrb | Removes black cel-shading outlines around 3D models for clean HD rendering (Update 1.4).\n\
D3000000 00000000\n\
0037A140 00000000\n\
0037A144 00000000\n\
D2000000 00000000\n\
60 FPS | rev3 | Reshiban | Runs game logic at 2x speed.\n\
28C650C1 00000000";

    let target_x = "= 0004000000055D00 Pokémon X (USA)\n60 FPS | rev0 | Reshiban | The whole game runs twice as fast with it.\n28C61A85 00000000";
    let updated_x = "= 0004000000055D00 Pokémon X (USA)\n\
No Outlines (HD) | rev0 | BlueOrb | Removes black cel-shading outlines around 3D models for clean HD rendering.\n\
D3000000 00000000\n\
00361D34 00000000\n\
00361D38 00000000\n\
D2000000 00000000\n\
No Outlines (HD) | update 1.5 | BlueOrb | Removes black cel-shading outlines around 3D models for clean HD rendering (Update 1.5).\n\
D3000000 00000000\n\
00362ED8 00000000\n\
00362EDC 00000000\n\
D2000000 00000000\n\
60 FPS | rev0 | Reshiban | The whole game runs twice as fast with it.\n\
28C61A85 00000000";

    let target_y = "= 0004000000055E00 Pokémon Y (USA)\n60 FPS | rev0 | Reshiban | The whole game runs twice as fast with it.\n28C61A85 00000000";
    let updated_y = "= 0004000000055E00 Pokémon Y (USA)\n\
No Outlines (HD) | rev0 | BlueOrb | Removes black cel-shading outlines around 3D models for clean HD rendering.\n\
D3000000 00000000\n\
00361D34 00000000\n\
00361D38 00000000\n\
D2000000 00000000\n\
No Outlines (HD) | update 1.5 | BlueOrb | Removes black cel-shading outlines around 3D models for clean HD rendering (Update 1.5).\n\
D3000000 00000000\n\
00362ED8 00000000\n\
00362EDC 00000000\n\
D2000000 00000000\n\
60 FPS | rev0 | Reshiban | The whole game runs twice as fast with it.\n\
28C61A85 00000000";

    let target_sun = "= 0004000000164800 Pokémon Sun (USA)\n60 FPS | rev0 | Reshiban | The whole game runs twice as fast with it.\nD3000000 30000000\n2417E569 00000000\nD2000000 00000000";
    let updated_sun = "= 0004000000164800 Pokémon Sun (USA)\n\
No Outlines (HD) | rev0 | BlueOrb | Removes black cel-shading outlines around 3D models for clean HD rendering.\n\
D3000000 00000000\n\
0041B748 E320F000\n\
D2000000 00000000\n\
No Outlines (HD) | update 1.2 | BlueOrb | Removes black cel-shading outlines around 3D models for clean HD rendering (Update 1.1/1.2).\n\
D3000000 00000000\n\
0041CFCC E320F000\n\
D2000000 00000000\n\
60 FPS | rev0 | Reshiban | The whole game runs twice as fast with it.\n\
D3000000 30000000\n\
2417E569 00000000\n\
D2000000 00000000\n\n\
= 0004000000175E00 Pokémon Moon (USA)\n\
No Outlines (HD) | rev0 | BlueOrb | Removes black cel-shading outlines around 3D models for clean HD rendering.\n\
D3000000 00000000\n\
0041B748 E320F000\n\
D2000000 00000000\n\
No Outlines (HD) | update 1.2 | BlueOrb | Removes black cel-shading outlines around 3D models for clean HD rendering (Update 1.1/1.2).\n\
D3000000 00000000\n\
0041CFCC E320F000\n\
D2000000 00000000\n\
60 FPS | rev0 | Reshiban | The whole game runs twice as fast with it.\n\
D3000000 30000000\n\
2417E569 00000000\n\
D2000000 00000000";

    let target_usun = "= 00040000001B5000 Pokémon Ultra Sun (USA)\n60 FPS | rev0 | Reshiban | The whole game runs twice as fast with it.\nD3000000 30000000\n23F67FE9 00000000\nD2000000 00000000";
    let updated_usun = "= 00040000001B5000 Pokémon Ultra Sun (USA)\n\
No Outlines (HD) | update 1.2 | BlueOrb | Removes black cel-shading outlines around 3D models (requires Update 1.2).\n\
D3000000 00000000\n\
0042FBA4 E320F000\n\
D2000000 00000000\n\
60 FPS | rev0 | Reshiban | The whole game runs twice as fast with it.\n\
D3000000 30000000\n\
23F67FE9 00000000\n\
D2000000 00000000";

    let target_umoon = "= 00040000001B5100 Pokémon Ultra Moon (USA)\n60 FPS | rev0 | Reshiban | The whole game runs twice as fast with it.\nD3000000 30000000\n23F67FE9 00000000\nD2000000 00000000";
    let updated_umoon = "= 00040000001B5100 Pokémon Ultra Moon (USA)\n\
No Outlines (HD) | update 1.2 | BlueOrb | Removes black cel-shading outlines around 3D models (requires Update 1.2).\n\
D3000000 00000000\n\
0042FBA8 E320F000\n\
D2000000 00000000\n\
60 FPS | rev0 | Reshiban | The whole game runs twice as fast with it.\n\
D3000000 30000000\n\
23F67FE9 00000000\n\
D2000000 00000000";

    let mut next = src;
    if next.contains(target_x) {
        next = next.replace(target_x, updated_x);
    }
    if next.contains(target_y) {
        next = next.replace(target_y, updated_y);
    }
    if next.contains(target_sun) {
        next = next.replace(target_sun, updated_sun);
    }
    if next.contains(target_usun) {
        next = next.replace(target_usun, updated_usun);
    }
    if next.contains(target_umoon) {
        next = next.replace(target_umoon, updated_umoon);
    }
    if next.contains(target_or) {
        next = next.replace(target_or, updated_or);
    }
    if next.contains(target) {
        next = next.replace(target, updated);
    }
    fs::write(&enh_path, next).map_err(|e| e.to_string())?;
    Ok(())
}

/// 2b. Désactive automatiquement le frustum culling 5:3 de Pokémon Saphir Alpha / Rubis Oméga
/// (`Frustum::IsCulled(AABB)` à `0x004C9C50` sur Rev 2 / scanné par signature sur v1.4)
/// dès que le mode Ultrawide (16:9, 21:9, 32:9) est actif, pour empêcher les portes et PNJ
/// de disparaître sur les bords de l'écran. Restaure le code natif en mode 5:3.
fn patch_zakuro_core_ultrawide_culling(zakuro_repo: &Path) -> Result<(), String> {
    let cheats_rs = zakuro_repo.join("crates").join("zakuro-core").join("src").join("cheats.rs");
    if !cheats_rs.exists() {
        return Ok(());
    }
    let mut src = read_lf(&cheats_rs).map_err(|e| e.to_string())?;
    if src.contains("BLUEORB_UW_FRUSTUM_CULL_V1") {
        return Ok(());
    }

    let needle = "pub fn run(system: &mut System) {\n    if !system.cheats.iter().any(|cheat| cheat.enabled || !cheat.overwrote.is_empty()) {\n        return;\n    }";
    let replacement = r#"// BLUEORB_UW_FRUSTUM_CULL_V1
fn sync_ultrawide_frustum_culling(system: &mut System) {
    use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
    const ORAS_AS: u64 = 0x0004_0000_0011_C500;
    const ORAS_OR: u64 = 0x0004_0000_0011_C400;
    const ORIG_W0: u32 = 0xEC91_0A03; // vldmia r1, {s0-s2}
    const ORIG_W1: u32 = 0xE3A0_2000; // mov r2, #0
    const SIG_W2: u32 = 0xEDD1_2A03;  // vldr s5, [r1, #12]
    const SIG_W3: u32 = 0xED91_2A04;  // vldr s4, [r1, #16]
    const PATCH_W0: u32 = 0xE3A0_0000; // mov r0, #0 (visible / not culled)
    const PATCH_W1: u32 = 0xE12F_FF1E; // bx lr
    const FAST_ADDR: u32 = 0x004C_9C50;

    let Some(title) = system.title.as_ref() else {
        return;
    };
    let program_id = title.program_id();
    if program_id != ORAS_AS && program_id != ORAS_OR {
        return;
    }
    let text_start = title.exheader.text.address;
    let text_end = text_start.saturating_add(title.exheader.text.num_pages * PAGE_SIZE);
    if text_end <= text_start + 16 {
        return;
    }

    static CACHED_TITLE: AtomicU64 = AtomicU64::new(0);
    static CACHED_ADDR: AtomicU32 = AtomicU32::new(0);

    let mut addr = if CACHED_TITLE.load(Ordering::Relaxed) == program_id {
        CACHED_ADDR.load(Ordering::Relaxed)
    } else {
        0
    };

    if addr == u32::MAX {
        return;
    }
    if addr == 0 {
        let matches_at = |sys: &mut System, a: u32| -> bool {
            if a < text_start || a + 16 > text_end || !mapped(sys, a, 16) {
                return false;
            }
            let w0 = sys.memory.read32(a);
            let w1 = sys.memory.read32(a + 4);
            let w2 = sys.memory.read32(a + 8);
            let w3 = sys.memory.read32(a + 12);
            w2 == SIG_W2 && w3 == SIG_W3 && ((w0 == ORIG_W0 && w1 == ORIG_W1) || (w0 == PATCH_W0 && w1 == PATCH_W1))
        };
        let found = if matches_at(system, FAST_ADDR) {
            Some(FAST_ADDR)
        } else {
            let mut cur = text_start;
            let mut hit = None;
            while cur + 16 <= text_end {
                if matches_at(system, cur) {
                    hit = Some(cur);
                    break;
                }
                cur += 4;
            }
            hit
        };
        addr = found.unwrap_or(u32::MAX);
        CACHED_TITLE.store(program_id, Ordering::Relaxed);
        CACHED_ADDR.store(addr, Ordering::Relaxed);
        if addr == u32::MAX {
            return;
        }
    }

    if !mapped(system, addr, 16) {
        return;
    }
    let want_patch = zakuro_gpu::top_aspect_scale() < 0.999;
    let w0 = system.memory.read32(addr);
    let w1 = system.memory.read32(addr + 4);
    let w2 = system.memory.read32(addr + 8);
    let w3 = system.memory.read32(addr + 12);
    if w2 != SIG_W2 || w3 != SIG_W3 {
        return;
    }

    if want_patch && w0 == ORIG_W0 && w1 == ORIG_W1 {
        system.memory.write32(addr, PATCH_W0);
        system.memory.write32(addr + 4, PATCH_W1);
        if let Some(library) = system.recompiled.as_mut() {
            if library.checks_itself() {
                let stale = library.check(&mut system.memory);
                log::info!(
                    "BlueOrb: disabled ORAS 5:3 frustum culling at {addr:#010X} for Ultrawide ({stale} functions in interpreter)"
                );
            }
        }
    } else if !want_patch && w0 == PATCH_W0 && w1 == PATCH_W1 {
        system.memory.write32(addr, ORIG_W0);
        system.memory.write32(addr + 4, ORIG_W1);
        if let Some(library) = system.recompiled.as_mut() {
            if library.checks_itself() {
                let stale = library.check(&mut system.memory);
                log::info!(
                    "BlueOrb: restored native ORAS frustum culling at {addr:#010X} for 5:3 ({stale} functions in interpreter)"
                );
            }
        }
    }
}

pub fn run(system: &mut System) {
    sync_ultrawide_frustum_culling(system);
    if !system.cheats.iter().any(|cheat| cheat.enabled || !cheat.overwrote.is_empty()) {
        return;
    }"#;

    if !src.contains(needle) {
        return Err("Failed to locate cheats::run in zakuro-core/src/cheats.rs".to_string());
    }
    src = src.replace(needle, replacement);
    fs::write(&cheats_rs, src).map_err(|e| e.to_string())
}

/// 3. Patchs `zakuro-gpu` :
///    - Correction anti-clignotement 60 FPS dans `interpolation.rs` (ne jamais interpoler les uniformes d'atlas UV yeux/bouches/eau)
///    - Projection 3D Hor+ Ultra-Wide (`16:9`, `21:9`, `32:9`) sans étirement
///    - Upscaler de textures 4x Smooth-xBR/EPX + Mipmaps trilinéaires + Anisotropie 16x
///    - `VulkanPresenter::new_secondary` zéro-copie pour l'écran tactile détaché
fn patch_zakuro_gpu_ultrawide_upscaler_antiflicker_and_dual_vulkan(zakuro_repo: &Path) -> Result<(), String> {
    // 3a. `zakuro-gpu/src/interpolation.rs` : suppression du clignotement 60 Hz sur les textures/yeux/transitions
    let interp_rs = zakuro_repo.join("crates").join("zakuro-gpu").join("src").join("interpolation.rs");
    if interp_rs.exists() {
        let mut src = read_lf(&interp_rs).map_err(|e| e.to_string())?;
        if !src.contains("BLUEORB_ANTIFLICKER_60HZ") {
            // Détecter tous les pas d'atlas UV (yeux, bouches, expressions NPC/Pokémon 3DS) et protéger les textures multi-unités
            src = src.replace(
                "fn steps(before: f32, now: f32) -> bool {\n    let round = |value: f32| (value * 64.0).fract() == 0.0;\n    round(before) && round(now)\n}",
                "// BLUEORB_ANTIFLICKER_60HZ\nfn steps(before: f32, now: f32) -> bool {\n    let round = |value: f32| {\n        if !value.is_finite() || value.abs() > 8.0 {\n            return false;\n        }\n        for denom in [16.0f32, 24.0, 32.0, 64.0, 128.0, 256.0] {\n            let s = value * denom;\n            if (s - s.round()).abs() < 1e-4 {\n                return true;\n            }\n        }\n        false\n    };\n    round(before) && round(now)\n}",
            );
            src = src.replace(
                "                if !block_moves {\n                    *out = *now;\n                    continue;\n                }",
                "                // Only lerp a jumping shared uniform if it looks like a 3x4 bone matrix row\n                // (2+ non-trivial components), never a 1-component UV atlas offset.\n                let nontrivial = now.iter().filter(|&&v| v.abs() > 1e-4 && (v.abs() - 1.0).abs() > 1e-4).count();\n                if !block_moves || nontrivial < 2 {\n                    *out = *now;\n                    continue;\n                }",
            );
            src = src.replace(
                "        REG_COLOR_BUFFER_ADDRESS,\n        REG_DEPTH_BUFFER_ADDRESS,\n        REG_TEXTURE0_ADDRESS,\n    ];",
                "        REG_COLOR_BUFFER_ADDRESS,\n        REG_DEPTH_BUFFER_ADDRESS,\n        REG_TEXTURE_CONFIG,\n        REG_TEXTURE0_ADDRESS,\n        REG_TEXTURE0_DIMENSIONS,\n        REG_TEXTURE0_FORMAT,\n        0x0095,\n        0x009D,\n    ];",
            );
            src = src.replace(
                "        self.moved > 0 && self.matched * 2 >= self.draws && self.jumped * 4 <= self.matched",
                "        self.moved > 0 && self.matched * 4 >= self.draws * 3 && self.jumped * 8 <= self.matched",
            );
            fs::write(&interp_rs, src).map_err(|e| e.to_string())?;
        }
    }

    // 3b. `zakuro-gpu/src/lib.rs`
    let gpu_lib_rs = zakuro_repo.join("crates").join("zakuro-gpu").join("src").join("lib.rs");
    if gpu_lib_rs.exists() {
        let src = read_lf(&gpu_lib_rs).map_err(|e| e.to_string())?;
        if !src.contains("BLUEORB_TOP_ASPECT_SCALE") {
            let addition = r#"
static BLUEORB_TOP_ASPECT_SCALE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3F80_0000);

pub fn set_top_aspect_scale(top_width: f32) {
    let scale = if top_width > 400.5 { (400.0 / top_width).clamp(0.25, 1.0) } else { 1.0 };
    BLUEORB_TOP_ASPECT_SCALE.store(scale.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

#[inline]
pub fn top_aspect_scale() -> f32 {
    f32::from_bits(BLUEORB_TOP_ASPECT_SCALE.load(std::sync::atomic::Ordering::Relaxed))
}
"#;
            fs::write(&gpu_lib_rs, format!("{}{}", src, addition)).map_err(|e| e.to_string())?;
        }
    }

    // 3c. `zakuro-gpu/src/raster.rs`
    let raster_rs = zakuro_repo.join("crates").join("zakuro-gpu").join("src").join("raster.rs");
    if raster_rs.exists() {
        let src = read_lf(&raster_rs).map_err(|e| e.to_string())?;
        if !src.contains("BLUEORB_ULTRAWIDE_PLACE") {
            let needle = "fn place(registers: &[u32], shaded: &[Vertex], order: Option<&[usize]>, viewport: (f32, f32, f32, f32)) -> Placement {";
            let replacement = r#"fn place(registers: &[u32], shaded_in: &[Vertex], order: Option<&[usize]>, viewport: (f32, f32, f32, f32)) -> Placement {
    // BLUEORB_ULTRAWIDE_PLACE
    let aspect_scale = crate::top_aspect_scale();
    let uw_storage: Vec<Vertex>;
    let shaded: &[Vertex] = if aspect_scale < 0.999 && (viewport.2 - 240.0).abs() < 1.0 && (viewport.3 - 400.0).abs() < 1.0 {
        let is_fullscreen_2d_quad = shaded_in.len() <= 6
            && shaded_in.iter().all(|v| (v.clip[3] - 1.0).abs() < 1e-3 && v.clip[0].abs() >= 0.99 && v.clip[1].abs() >= 0.99);
        if is_fullscreen_2d_quad {
            shaded_in
        } else {
            uw_storage = shaded_in
                .iter()
                .copied()
                .map(|mut v| {
                    v.clip[1] *= aspect_scale;
                    v
                })
                .collect();
            &uw_storage
        }
    } else {
        shaded_in
    };"#;
            if src.contains(needle) {
                fs::write(&raster_rs, src.replace(needle, replacement)).map_err(|e| e.to_string())?;
            }
        }
    }

    // 3d. `zakuro-gpu/src/shader/glsl.rs`
    let glsl_rs = zakuro_repo.join("crates").join("zakuro-gpu").join("src").join("shader").join("glsl.rs");
    if glsl_rs.exists() {
        let src = read_lf(&glsl_rs).map_err(|e| e.to_string())?;
        if !src.contains("BLUEORB_GLSL_ULTRAWIDE") {
            let needle = "const EPILOGUE: &str = r#\"    if (position.w > 1e-5) {";
            let replacement = r#"const EPILOGUE: &str = r#"    // BLUEORB_GLSL_ULTRAWIDE
    float aspect_scale = uintBitsToFloat(pad[0]);
    if (aspect_scale > 0.1 && aspect_scale < 0.999 && abs(viewport.z - 240.0) < 1.0 && abs(viewport.w - 400.0) < 1.0) {
        if (!(abs(position.w - 1.0) < 1e-3 && abs(position.x) >= 0.99 && abs(position.y) >= 0.99)) {
            position.y *= aspect_scale;
        }
    }
    if (position.w > 1e-5) {"#;
            if src.contains(needle) {
                fs::write(&glsl_rs, src.replace(needle, replacement)).map_err(|e| e.to_string())?;
            }
        }
    }

    // 3e. `zakuro-gpu/src/raster/hardware.rs`
    let hw_rs = zakuro_repo.join("crates").join("zakuro-gpu").join("src").join("raster").join("hardware.rs");
    if hw_rs.exists() {
        let mut src = read_lf(&hw_rs).map_err(|e| e.to_string())?;
        if !src.contains("BLUEORB_HD_UPSCALE") {
            src = src.replace(
                "    max_bias: f32,\n",
                "    max_bias: f32,\n    max_anisotropy: f32,\n",
            );
            src = src.replace(
                "                max_bias: properties.limits.max_sampler_lod_bias,\n",
                "                max_bias: properties.limits.max_sampler_lod_bias,\n                max_anisotropy: if instance.get_physical_device_features(physical).sampler_anisotropy == vk::TRUE { properties.limits.max_sampler_anisotropy.min(16.0) } else { 1.0 },\n",
            );
            src = src.replace(
                "    let features = vk::PhysicalDeviceFeatures::default()\n        .depth_clamp(true)\n        .logic_op(logic_ops)\n        .pipeline_statistics_query(statistics);",
                "    let features = vk::PhysicalDeviceFeatures::default()\n        .depth_clamp(true)\n        .logic_op(logic_ops)\n        .sampler_anisotropy(supported.sampler_anisotropy == vk::TRUE)\n        .pipeline_statistics_query(statistics);",
            );
            src = src.replace(
                "            .min_lod(filtering.levels.0 as f32)\n            .max_lod(filtering.levels.1 as f32);",
                "            .anisotropy_enable(self.max_anisotropy > 1.0 && filtering.magnify && filtering.minify)\n            .max_anisotropy(if self.max_anisotropy > 1.0 && filtering.magnify && filtering.minify { self.max_anisotropy } else { 1.0 })\n            .min_lod(filtering.levels.0 as f32)\n            .max_lod(filtering.levels.1 as f32);",
            );
            src = src.replace(
                "                        None => {\n                            let (view, picture) = self.texture(bound)?;",
                "                        None => {\n                            let (view, picture) = self.texture_hd(bound)?;",
            );
            let target_fn = "    fn texture(&mut self, bound: &BoundTexture) -> Result<(vk::ImageView, Option<u32>), String> {";
            let hd_fn_and_orig = r#"    // BLUEORB_HD_UPSCALE: Upscaling temps-réel 4x Smooth-xBR/EPX + Mipmaps trilinéaires
    fn texture_hd(&mut self, bound: &BoundTexture) -> Result<(vk::ImageView, Option<u32>), String> {
        let size = (bound.width, bound.height);
        if let Some((view, smallest)) = bound.replacement.as_ref().and_then(|material| self.replacement(material, size)) {
            return Ok((view, Some(smallest)));
        }
        let can_upscale = self.scale >= 2
            && bound.levels == 1
            && bound.width >= 8
            && bound.height >= 8
            && bound.width <= 128
            && bound.height <= 128
            && (bound.width * 4) <= self.max_image_size
            && (bound.height * 4) <= self.max_image_size
            && std::env::var_os("BLUEORB_NO_TEX_UPSCALE").is_none();

        if can_upscale {
            let hd_key = (Arc::as_ptr(&bound.texels) as *const u8 as usize) | 1usize;
            if let Some(texture) = self.textures.get_mut(&hd_key) {
                texture.used = self.batch;
                return Ok((texture.image.view, Some(2)));
            }
            let pic = blueorb_upscale_4x_mipmapped(bound.width, bound.height, &bound.texels);
            if let Ok(image) = self.upload_picture(&pic) {
                let view = image.view;
                self.textures.insert(hd_key, Texture { image, _texels: bound.texels.clone(), used: self.batch });
                return Ok((view, Some(2)));
            }
        }
        self.texture(bound)
    }

    fn texture(&mut self, bound: &BoundTexture) -> Result<(vk::ImageView, Option<u32>), String> {"#;
            src = src.replace(target_fn, hd_fn_and_orig);
            src.push_str(UPSCALE_HELPERS_RS);
        }
        if !src.contains("crate::top_aspect_scale().to_bits()") {
            src = src.replace(
                "words.extend([unit.bool_uniforms as u32, unit.entry_point, 0, 0]);",
                "words.extend([unit.bool_uniforms as u32, unit.entry_point, crate::top_aspect_scale().to_bits(), 0]);",
            );
        }
        // Enable GPU vertex shading on Apple Silicon (unified high-bandwidth memory)
        if !src.contains("starts_with(\"Apple \")") {
            src = src.replace(
                "(None, None) => properties.device_type != vk::PhysicalDeviceType::INTEGRATED_GPU,",
                "(None, None) => properties.device_type != vk::PhysicalDeviceType::INTEGRATED_GPU || properties.device_name_as_c_str().ok().and_then(|s| s.to_str().ok()).is_some_and(|n| n.starts_with(\"Apple \")),",
            );
        }
        fs::write(&hw_rs, src).map_err(|e| e.to_string())?;
    }

    // 3f. `zakuro-gpu/src/backend/vulkan.rs`
    let vk_rs = zakuro_repo.join("crates").join("zakuro-gpu").join("src").join("backend").join("vulkan.rs");
    if vk_rs.exists() {
        let mut src = read_lf(&vk_rs).map_err(|e| e.to_string())?;
        if !src.contains("pub fn new_secondary(") {
            src = src.replace(
                "    stale: bool,\n}",
                "    stale: bool,\n    secondary: bool,\n}",
            );
            src = src.replace(
                "            stale: false,\n        };",
                "            stale: false,\n            secondary: false,\n        };",
            );
            src = src.replace(
                "_ => vec![vk::PresentModeKHR::MAILBOX, vk::PresentModeKHR::FIFO],",
                "_ if self.secondary => vec![vk::PresentModeKHR::MAILBOX, vk::PresentModeKHR::IMMEDIATE, vk::PresentModeKHR::FIFO],\n            _ => vec![vk::PresentModeKHR::MAILBOX, vk::PresentModeKHR::FIFO],",
            );

            let sec_ctor = r#"    pub fn new_secondary(
        window: &(impl HasDisplayHandle + HasWindowHandle),
        size: (u32, u32),
        shared_dev: Arc<SharedDevice>,
    ) -> Result<VulkanPresenter, PresentError> {
        let entry = shared_dev._entry.clone();
        let instance = shared_dev.instance.clone();
        let physical_device = shared_dev.physical;
        let queue_family = shared_dev.family;
        let device = shared_dev.device.clone();
        let queue = shared_dev.queue;

        let display = window.display_handle().map_err(|e| fail(format!("no display handle: {e}")))?;
        let window_handle = window.window_handle().map_err(|e| fail(format!("no window handle: {e}")))?;
        let surface_instance = ash::khr::surface::Instance::new(&entry, &instance);
        let surface = unsafe {
            ash_window::create_surface(&entry, &instance, display.as_raw(), window_handle.as_raw(), None)
        }.map_err(vk_fail("creating secondary surface"))?;
        // BLUEORB_DUAL_WIN_VK_SUPPORT_V1
        let supported = unsafe {
            surface_instance.get_physical_device_surface_support(physical_device, queue_family, surface)
        }.map_err(vk_fail("querying secondary surface support"))?;
        if !supported {
            unsafe { surface_instance.destroy_surface(surface, None) };
            return Err(fail("secondary surface is not supported by the active Vulkan queue"));
        }

        let memory_properties = unsafe { instance.get_physical_device_memory_properties(physical_device) };
        let swapchain_device = ash::khr::swapchain::Device::new(&instance, &device);
        let surface_format = choose_format(&surface_instance, physical_device, surface)?;
        let render_pass = create_render_pass(&device, surface_format.format)?;
        let descriptor_layout = create_descriptor_layout(&device, 1)?;
        let (pipeline_layout, pipeline) = create_pipeline(&device, render_pass, descriptor_layout, FRAGMENT_SPIRV, CONSTANTS)?;
        let stereo_layout = create_descriptor_layout(&device, 2)?;
        let (stereo_pipeline_layout, stereo_pipeline) = create_pipeline(&device, render_pass, stereo_layout, STEREO_FRAGMENT_SPIRV, STEREO_CONSTANTS)?;
        let srgb = matches!(surface_format.format, vk::Format::B8G8R8A8_SRGB | vk::Format::R8G8B8A8_SRGB);
        let overlay = OverlayPainter::new(&device, render_pass, FRAMES_IN_FLIGHT, srgb)?;

        let sampler = unsafe {
            device.create_sampler(
                &vk::SamplerCreateInfo::default()
                    .mag_filter(vk::Filter::LINEAR)
                    .min_filter(vk::Filter::LINEAR)
                    .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE),
                None,
            )
        }.map_err(vk_fail("creating secondary sampler"))?;

        let descriptor_pool = unsafe {
            let sets = 6 + 4 * FRAMES_IN_FLIGHT as u32;
            let sizes = [vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .descriptor_count(6 + 5 * FRAMES_IN_FLIGHT as u32)];
            device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .flags(vk::DescriptorPoolCreateFlags::FREE_DESCRIPTOR_SET)
                    .pool_sizes(&sizes)
                    .max_sets(sets),
                None,
            )
        }.map_err(vk_fail("creating secondary descriptor pool"))?;

        let gpu_sets = unsafe {
            let layouts = [descriptor_layout; 3 * FRAMES_IN_FLIGHT];
            device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default().descriptor_pool(descriptor_pool).set_layouts(&layouts),
            )
        }.map_err(vk_fail("allocating secondary descriptor sets"))?
        .chunks(3)
        .map(|s| [s[0], s[1], s[2]])
        .collect();

        let stereo_sets = unsafe {
            let layouts = [stereo_layout; FRAMES_IN_FLIGHT];
            device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default().descriptor_pool(descriptor_pool).set_layouts(&layouts),
            )
        }.map_err(vk_fail("allocating secondary stereo sets"))?;

        let command_pool = unsafe {
            device.create_command_pool(
                &vk::CommandPoolCreateInfo::default()
                    .queue_family_index(queue_family)
                    .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER),
                None,
            )
        }.map_err(vk_fail("creating secondary command pool"))?;

        let command_buffers = unsafe {
            device.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(command_pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(FRAMES_IN_FLIGHT as u32),
            )
        }.map_err(vk_fail("allocating secondary command buffers"))?;

        let mut image_available = Vec::with_capacity(FRAMES_IN_FLIGHT);
        let mut render_finished = Vec::with_capacity(FRAMES_IN_FLIGHT);
        let mut in_flight = Vec::with_capacity(FRAMES_IN_FLIGHT);
        for _ in 0..FRAMES_IN_FLIGHT {
            let sem_info = vk::SemaphoreCreateInfo::default();
            image_available.push(unsafe { device.create_semaphore(&sem_info, None) }.map_err(vk_fail("creating semaphore"))?);
            render_finished.push(unsafe { device.create_semaphore(&sem_info, None) }.map_err(vk_fail("creating semaphore"))?);
            in_flight.push(unsafe {
                device.create_fence(&vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED), None)
            }.map_err(vk_fail("creating fence"))?);
        }

        let screens = [
            Screen::new(&device, &memory_properties, descriptor_pool, descriptor_layout, sampler, 400, 240)?,
            Screen::new(&device, &memory_properties, descriptor_pool, descriptor_layout, sampler, 320, 240)?,
            Screen::new(&device, &memory_properties, descriptor_pool, descriptor_layout, sampler, 400, 240)?,
        ];

        let mut presenter = VulkanPresenter {
            _entry: entry,
            instance,
            surface_instance,
            surface,
            physical_device,
            memory_properties,
            device,
            queue_family,
            queue,
            swapchain_device,
            swapchain: vk::SwapchainKHR::null(),
            surface_format,
            extent: vk::Extent2D { width: size.0, height: size.1 },
            image_views: Vec::new(),
            framebuffers: Vec::new(),
            render_pass,
            descriptor_layout,
            descriptor_pool,
            pipeline_layout,
            pipeline,
            stereo_layout,
            stereo_pipeline_layout,
            stereo_pipeline,
            stereo_sets,
            sampler,
            gpu_sets,
            shared: Some(shared_dev),
            waits: false,
            command_pool,
            command_buffers,
            image_available,
            render_finished,
            in_flight,
            frame: 0,
            screens,
            overlay: Some(overlay),
            window: size,
            arrangement: ScreenLayout::BottomOnly,
            orientation: ScreenOrientation::default(),
            top_width: super::TOP_WIDTH,
            filter: ScreenFilter::default(),
            integer: false,
            stereo: Stereo::default(),
            stale: false,
            secondary: true,
        };
        presenter.build_swapchain()?;
        Ok(presenter)
    }

    pub fn new("#;

            src = src.replace("    pub fn new(", sec_ctor);
            fs::write(&vk_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if src.contains("pub fn new_secondary(") && !src.contains("BLUEORB_DUAL_WIN_VK_SUPPORT_V1") {
            src = src.replace(
                "        let surface = unsafe {\n            ash_window::create_surface(&entry, &instance, display.as_raw(), window_handle.as_raw(), None)\n        }.map_err(vk_fail(\"creating secondary surface\"))?;",
                "        let surface = unsafe {\n            ash_window::create_surface(&entry, &instance, display.as_raw(), window_handle.as_raw(), None)\n        }.map_err(vk_fail(\"creating secondary surface\"))?;\n        // BLUEORB_DUAL_WIN_VK_SUPPORT_V1\n        let supported = unsafe {\n            surface_instance.get_physical_device_surface_support(physical_device, queue_family, surface)\n        }.map_err(vk_fail(\"querying secondary surface support\"))?;\n        if !supported {\n            unsafe { surface_instance.destroy_surface(surface, None) };\n            return Err(fail(\"secondary surface is not supported by the active Vulkan queue\"));\n        }",
            );
            fs::write(&vk_rs, src).map_err(|e| e.to_string())?;
        }
    }

    // 3g. `zakuro-gpu/src/backend/vulkan_overlay.rs`: bump overlay descriptor pool capacity (256 -> 4096)
    // so browsing large Pokémon Bank Living Dexes (807+ sprites) never hits ERROR_OUT_OF_POOL_MEMORY.
    let vk_overlay_rs = zakuro_repo
        .join("crates")
        .join("zakuro-gpu")
        .join("src")
        .join("backend")
        .join("vulkan_overlay.rs");
    if vk_overlay_rs.exists() {
        let src = read_lf(&vk_overlay_rs).map_err(|e| e.to_string())?;
        if src.contains("const MAX_TEXTURES: u32 = 256;") {
            let next = src.replace(
                "const MAX_TEXTURES: u32 = 256;",
                "const MAX_TEXTURES: u32 = 4096;",
            );
            fs::write(&vk_overlay_rs, next).map_err(|e| e.to_string())?;
        }
    }

    // Preserve overlay DPI / coordinate space when dragging between displays (Retina 2x <-> 1080p 1x)
    let zakuro_gpu = zakuro_repo.join("crates").join("zakuro-gpu");
    let gpu_mod_rs = zakuro_gpu.join("src").join("backend").join("mod.rs");
    if gpu_mod_rs.exists() {
        let mut src = read_lf(&gpu_mod_rs).map_err(|e| e.to_string())?;
        if !src.contains("pub screen_size: [u32; 2]") {
            src = src.replace(
                "    pub free: Vec<u64>,\n}",
                "    pub free: Vec<u64>,\n    pub screen_size: [u32; 2],\n}",
            );
            fs::write(&gpu_mod_rs, src).map_err(|e| e.to_string())?;
        }
    }

    let vk_overlay_rs = zakuro_gpu.join("src").join("backend").join("vulkan_overlay.rs");
    if vk_overlay_rs.exists() {
        let mut src = read_lf(&vk_overlay_rs).map_err(|e| e.to_string())?;
        if !src.contains("overlay.screen_size") {
            src = src.replace(
                "let push = Push { size: [extent.width as f32, extent.height as f32], srgb: self.srgb as u32, _pad: 0 };",
                "let (src_w, src_h) = if overlay.screen_size[0] > 0 && overlay.screen_size[1] > 0 {\n            (overlay.screen_size[0] as f32, overlay.screen_size[1] as f32)\n        } else {\n            (extent.width as f32, extent.height as f32)\n        };\n        let sx = extent.width as f32 / src_w;\n        let sy = extent.height as f32 / src_h;\n        let push = Push { size: [src_w, src_h], srgb: self.srgb as u32, _pad: 0 };",
            );
            src = src.replace(
                "            let [left, top, right, bottom] = mesh.clip;\n            let (right, bottom) = (right.min(extent.width), bottom.min(extent.height));",
                "            let [raw_l, raw_t, raw_r, raw_b] = mesh.clip;\n            let left = ((raw_l as f32 * sx).floor().max(0.0) as u32).min(extent.width);\n            let top = ((raw_t as f32 * sy).floor().max(0.0) as u32).min(extent.height);\n            let right = ((raw_r as f32 * sx).ceil().max(0.0) as u32).min(extent.width);\n            let bottom = ((raw_b as f32 * sy).ceil().max(0.0) as u32).min(extent.height);",
            );
            fs::write(&vk_overlay_rs, src).map_err(|e| e.to_string())?;
        }
    }

    let gl_rs = zakuro_gpu.join("src").join("backend").join("gl.rs");
    if gl_rs.exists() {
        let mut src = read_lf(&gl_rs).map_err(|e| e.to_string())?;
        if !src.contains("overlay.screen_size") {
            src = src.replace(
                "                if let Some(location) = gl.get_uniform_location(self.program, \"size\") {\n                    gl.uniform_2_f32(Some(&location), window.0 as f32, window.1 as f32);\n                }",
                "                let (src_w, src_h) = if overlay.screen_size[0] > 0 && overlay.screen_size[1] > 0 {\n                    (overlay.screen_size[0] as f32, overlay.screen_size[1] as f32)\n                } else {\n                    (window.0 as f32, window.1 as f32)\n                };\n                let sx = window.0 as f32 / src_w;\n                let sy = window.1 as f32 / src_h;\n                if let Some(location) = gl.get_uniform_location(self.program, \"size\") {\n                    gl.uniform_2_f32(Some(&location), src_w, src_h);\n                }",
            );
            src = src.replace(
                "                    let [left, top, right, bottom] = mesh.clip;\n                    let (right, bottom) = (right.min(window.0), bottom.min(window.1));",
                "                    let [raw_l, raw_t, raw_r, raw_b] = mesh.clip;\n                    let left = ((raw_l as f32 * sx).floor().max(0.0) as u32).min(window.0);\n                    let top = ((raw_t as f32 * sy).floor().max(0.0) as u32).min(window.1);\n                    let right = ((raw_r as f32 * sx).ceil().max(0.0) as u32).min(window.0);\n                    let bottom = ((raw_b as f32 * sy).ceil().max(0.0) as u32).min(window.1);",
            );
            fs::write(&gl_rs, src).map_err(|e| e.to_string())?;
        }
    }

    Ok(())
}

/// 4. Assistant Premier Lancement ultra-intuitif + Interface Console Large + Double Fenêtre
fn patch_zakuro_frontend_onboarding_console_ui_and_dual_window(zakuro_repo: &Path) -> Result<(), String> {
    let zakuro_crate = zakuro_repo.join("crates").join("zakuro");
    let zakuro_src = zakuro_crate.join("src");

    // Rename runtime log file to blue_orb.log / blue_orb.previous.log
    {
        let report_rs = zakuro_src.join("report.rs");
        if report_rs.exists() {
            let mut src = read_lf(&report_rs).map_err(|e| e.to_string())?;
            let mut changed = false;
            if src.contains("\"zakuro.log\"") {
                src = src
                    .replace("\"zakuro.log\"", "\"blue_orb.log\"")
                    .replace("\"zakuro.previous.log\"", "\"blue_orb.previous.log\"")
                    .replace("\"Zakuro version\"", "\"BlueOrb version\"");
                changed = true;
            }
            if !src.contains("BLUEORB_FULL_DIAGNOSTICS_V1") {
                src = src.replace(
                    "        shown(info);\n    }));\n}",
                    "        shown(info);\n    }));\n    install_windows_crash_logger();\n}\n\n// BLUEORB_WIN_CRASH_LOG_V1\n// BLUEORB_FULL_DIAGNOSTICS_V1\n#[cfg(unix)]\nstatic CRASH_LOG_FD: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);\n\n#[cfg(windows)]\nfn install_windows_crash_logger() {\n    #[repr(C)]\n    struct ExceptionRecord { code: u32, flags: u32, next: *const ExceptionRecord, address: *const std::ffi::c_void, num_params: u32, params: [usize; 15] }\n    #[repr(C)]\n    struct ExceptionPointers { record: *const ExceptionRecord, _context: *const std::ffi::c_void }\n    unsafe extern \"system\" { fn SetUnhandledExceptionFilter(filter: Option<unsafe extern \"system\" fn(*const ExceptionPointers) -> i32>) -> *const std::ffi::c_void; }\n    unsafe extern \"system\" fn handler(ep: *const ExceptionPointers) -> i32 {\n        if !ep.is_null() {\n            let rec = unsafe { (*ep).record };\n            if !rec.is_null() {\n                let (code, addr, nparams, p0, p1) = unsafe { ((*rec).code, (*rec).address as usize, (*rec).num_params, (*rec).params[0], (*rec).params[1]) };\n                let kind = match code { 0xC0000005 => \"ACCESS_VIOLATION\", 0xC00000FD => \"STACK_OVERFLOW\", 0xC000001D => \"ILLEGAL_INSTRUCTION\", 0xC0000094 => \"INT_DIVIDE_BY_ZERO\", 0xC0000096 => \"PRIV_INSTRUCTION\", 0x80000003 => \"BREAKPOINT\", 0xC0000409 => \"STACK_BUFFER_OVERRUN\", _ => \"UNKNOWN_EXCEPTION\" };\n                let detail = if code == 0xC0000005 && nparams >= 2 { let op = match p0 { 0 => \"READ\", 1 => \"WRITE\", 8 => \"DEP_EXEC\", _ => \"ACCESS\" }; format!(\" ({op} at mem 0x{p1:016X})\") } else { String::new() };\n                let line = format!(\"[CRASH] unhandled Windows exception {kind} (0x{code:08X}) at IP 0x{addr:016X}{detail}\");\n                if let Ok(mut sink) = SINK.try_lock() { if let Some(file) = &mut sink.file { let _ = writeln!(file, \"{line}\"); let _ = file.flush(); } }\n                eprintln!(\"{line}\");\n            }\n        }\n        0\n    }\n    unsafe { SetUnhandledExceptionFilter(Some(handler)); }\n}\n\n#[cfg(unix)]\nfn install_windows_crash_logger() {\n    unsafe extern \"C\" { fn signal(sig: i32, handler: usize) -> usize; fn write(fd: i32, buf: *const std::ffi::c_void, count: usize) -> isize; fn _exit(status: i32) -> !; }\n    extern \"C\" fn unix_crash_handler(sig: i32) {\n        let fd = CRASH_LOG_FD.load(std::sync::atomic::Ordering::Relaxed);\n        let msg: &[u8] = match sig { 11 => b\"\\n[CRASH] fatal signal 11 (SIGSEGV)\\n\", 10 | 7 => b\"\\n[CRASH] fatal signal (SIGBUS)\\n\", 4 => b\"\\n[CRASH] fatal signal 4 (SIGILL)\\n\", 6 => b\"\\n[CRASH] fatal signal 6 (SIGABRT)\\n\", 8 => b\"\\n[CRASH] fatal signal 8 (SIGFPE)\\n\", _ => b\"\\n[CRASH] fatal signal\\n\" };\n        if fd >= 0 { unsafe { let _ = write(fd, msg.as_ptr().cast(), msg.len()); } }\n        unsafe { let _ = write(2, msg.as_ptr().cast(), msg.len()); _exit(128 + sig); }\n    }\n    let h = unix_crash_handler as *const () as usize;\n    unsafe { for &sig in &[11i32, 4, 6, 8] { signal(sig, h); } #[cfg(target_os = \"macos\")] signal(10, h); #[cfg(target_os = \"linux\")] signal(7, h); }\n}\n\n#[cfg(not(any(windows, unix)))]\nfn install_windows_crash_logger() {}",
                );
                src = src.replace(
                    "    let Ok(mut file) = File::create(&path) else { return };\n    let mut sink = SINK.lock().unwrap_or_else(PoisonError::into_inner);\n    for line in &sink.recent {\n        let _ = writeln!(file, \"{line}\");\n    }\n    sink.file = Some(file);",
                    "    let Ok(mut file) = File::create(&path) else { return };\n    #[cfg(unix)] { use std::os::unix::io::AsRawFd; CRASH_LOG_FD.store(file.as_raw_fd(), std::sync::atomic::Ordering::Relaxed); }\n    let cpus = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0);\n    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| \"<unknown>\".into());\n    let args: Vec<String> = std::env::args().collect();\n    let steam_id = std::env::var(\"SteamGameId\").unwrap_or_else(|_| \"none\".into());\n    let steam_ov = std::env::var(\"SteamOverlayGameId\").unwrap_or_else(|_| \"none\".into());\n    let rl_data = std::env::var(\"RECOMPLAUNCHER_DATA\").unwrap_or_else(|_| \"none\".into());\n    let _ = writeln!(file, \"=== BlueOrb Diagnostic Log ===\\nversion: BlueOrb (core {}) | os={} arch={} cpus={}\\nexe: {}\\ndata_dir: {}\\nargs: {:?}\\nenv: SteamGameId={} SteamOverlayGameId={} RECOMPLAUNCHER_DATA={}\\n==============================\", env!(\"CARGO_PKG_VERSION\"), std::env::consts::OS, std::env::consts::ARCH, cpus, exe, dir.display(), args, steam_id, steam_ov, rl_data);\n    let mut sink = SINK.lock().unwrap_or_else(PoisonError::into_inner);\n    for line in &sink.recent { let _ = writeln!(file, \"{line}\"); }\n    let _ = file.flush();\n    sink.file = Some(file);",
                );
                changed = true;
            }
            if changed {
                fs::write(&report_rs, src).map_err(|e| e.to_string())?;
            }
        }
    }

    // Wire --gb-rpc headless Discord Rich Presence watcher before winit initializes
    {
        let lib_rs = zakuro_src.join("lib.rs");
        if lib_rs.exists() {
            let mut src = read_lf(&lib_rs).map_err(|e| e.to_string())?;
            if !src.contains("maybe_run_gb_rpc_watcher_from_args") {
                src = src.replacen(
                    "pub fn run_with(linked: Option<Linked>, overlay: Option<Box<dyn GameOverlay>>) {\n    report::init();",
                    "pub fn run_with(linked: Option<Linked>, overlay: Option<Box<dyn GameOverlay>>) {\n    if discord::maybe_run_gb_rpc_watcher_from_args() {\n        return;\n    }\n    report::init();",
                    1,
                );
                fs::write(&lib_rs, src).map_err(|e| e.to_string())?;
            }
        }
    }

    // 4a-bis. `build.rs` : embed AppIcon.ico into BlueOrb.exe on Windows MSVC when llvm-rc / rc is available
    let build_rs = zakuro_crate.join("build.rs");
    if build_rs.exists() {
        let src = read_lf(&build_rs).map_err(|e| e.to_string())?;
        if !src.contains("BLUEORB_EMBED_GBARECOMP") {
            let win_icon_hook = r#"
    // BLUEORB_WIN_ICON
    if windows && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let manifest_dir = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
        let ico = manifest_dir.join("AppIcon.ico");
        println!("cargo:rerun-if-changed={}", ico.display());
        if ico.is_file() {
            if let Ok(out_dir) = std::env::var("OUT_DIR") {
                let out = std::path::PathBuf::from(out_dir);
                let rc_file = out.join("blueorb_icon.rc");
                let res_file = out.join("blueorb_icon.res");
                let ico_escaped = ico.display().to_string().replace('\\', "/");
                let _ = std::fs::write(&rc_file, format!("1 ICON \"{ico_escaped}\"\n"));
                let try_llvm_rc = |bin: &str| {
                    std::process::Command::new(bin)
                        .args(["/FO"])
                        .arg(&res_file)
                        .arg(&rc_file)
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false)
                };
                let compiled = try_llvm_rc("llvm-rc")
                    || try_llvm_rc("C:/Program Files/LLVM/bin/llvm-rc.exe")
                    || std::process::Command::new("rc")
                        .args(["/nologo", "/fo"])
                        .arg(&res_file)
                        .arg(&rc_file)
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false);
                if compiled && res_file.is_file() {
                    println!("cargo:rustc-link-arg-bins={}", res_file.display());
                }
            }
        }
    }

    // BLUEORB_EMBED_GBRECOMP
    println!("cargo:rerun-if-env-changed=BLUEORB_EMBED_GBRECOMP_ZIP");
    if let Ok(out_dir) = std::env::var("OUT_DIR") {
        let dest = std::path::PathBuf::from(out_dir).join("embedded_gbrecomp.zip");
        let mut embedded = false;
        if let Ok(zip_path) = std::env::var("BLUEORB_EMBED_GBRECOMP_ZIP") {
            let src = std::path::PathBuf::from(zip_path.trim());
            if src.is_file() {
                println!("cargo:rerun-if-changed={}", src.display());
                if std::fs::copy(&src, &dest).is_ok() {
                    embedded = true;
                }
            }
        }
        if !embedded {
            let _ = std::fs::write(&dest, &[]);
        }
    }

    // BLUEORB_EMBED_GBARECOMP
    println!("cargo:rerun-if-env-changed=BLUEORB_EMBED_GBARECOMP_ZIP");
    if let Ok(out_dir) = std::env::var("OUT_DIR") {
        let dest = std::path::PathBuf::from(out_dir).join("embedded_gbarecomp.zip");
        let mut embedded = false;
        if let Ok(zip_path) = std::env::var("BLUEORB_EMBED_GBARECOMP_ZIP") {
            let src = std::path::PathBuf::from(zip_path.trim());
            if src.is_file() {
                println!("cargo:rerun-if-changed={}", src.display());
                if std::fs::copy(&src, &dest).is_ok() {
                    embedded = true;
                }
            }
        }
        if !embedded {
            let _ = std::fs::write(&dest, &[]);
        }
    }
}"#;
            let insert_at = src
                .find("\n    // BLUEORB_WIN_ICON")
                .or_else(|| src.rfind('}'));
            if let Some(pos) = insert_at {
                let mut patched = src[..pos].to_string();
                patched.push_str(win_icon_hook);
                patched.push('\n');
                fs::write(&build_rs, patched).map_err(|e| e.to_string())?;
            }
        }
    }

    // 4a. `main.rs` : no black console window on Windows + offer to move into /Applications on macOS
    let main_rs = zakuro_src.join("main.rs");
    if main_rs.exists() {
        let mut src = read_lf(&main_rs).map_err(|e| e.to_string())?;
        if !src.contains("windows_subsystem") {
            src = format!("#![cfg_attr(target_os = \"windows\", windows_subsystem = \"windows\")]\n{src}");
        }
        if !src.contains("BLUEORB_MOVE_TO_APPLICATIONS") {
            src = src.replace(
                "    zakuro::run(None);",
                "    #[cfg(target_os = \"macos\")]\n    blueorb_offer_move_to_applications();\n    zakuro::run(None);",
            );
            src.push_str(MOVE_TO_APPLICATIONS_RS);
        }
        fs::write(&main_rs, src).map_err(|e| e.to_string())?;
    }

    // 4b. `recompile.rs` : compiler à pleine vitesse sur les cœurs Performance (4x-5x plus rapide au 1er lancement !)
    let recompile_rs = zakuro_src.join("recompile.rs");
    if recompile_rs.exists() {
        let src = read_lf(&recompile_rs).map_err(|e| e.to_string())?;
        if src.contains("background: true") {
            fs::write(&recompile_rs, src.replace("background: true", "background: false"))
                .map_err(|e| e.to_string())?;
        }
    }

    // 4c. `gui.rs` : Thème sombre sobre & lisible + synchro DPI multi-écran
    let gui_rs = zakuro_src.join("gui.rs");
    if gui_rs.exists() {
        let mut src = read_lf(&gui_rs).map_err(|e| e.to_string())?;
        if !src.contains("BLUEORB_CONSOLE_THEME") {
            src = src.replace(
                "        ctx.set_fonts(fonts(system_fonts()));",
                "        ctx.set_fonts(fonts(system_fonts()));\n        apply_blueorb_console_theme(&ctx);",
            );
            src.push_str(CONSOLE_THEME_FN_RS);
            fs::write(&gui_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_OVERLAY_DPI_SYNC") {
            src = src.replace(
                "        let input = self.state.take_egui_input(window);\n        let mut output = self.ctx.run_ui(input, ui);\n        self.state.handle_platform_output(window, output.platform_output);\n        let pixels_per_point = output.pixels_per_point;\n        let size = window.inner_size();",
                "        // BLUEORB_OVERLAY_DPI_SYNC\n        let mut input = self.state.take_egui_input(window);\n        let scale = window.scale_factor() as f32;\n        let size = window.inner_size();\n        if scale > 0.0 && size.width > 0 && size.height > 0 {\n            if let Some(vp) = input.viewports.get_mut(&ViewportId::ROOT) {\n                vp.native_pixels_per_point = Some(scale);\n            }\n            input.screen_rect = Some(egui::Rect::from_min_size(\n                egui::Pos2::ZERO,\n                egui::vec2(size.width as f32 / scale, size.height as f32 / scale),\n            ));\n        }\n        let mut output = self.ctx.run_ui(input, ui);\n        self.state.handle_platform_output(window, output.platform_output);\n        let pixels_per_point = output.pixels_per_point;",
            );
            src = src.replace(
                "Overlay { textures, meshes, free }",
                "Overlay { textures, meshes, free, screen_size: [size.width, size.height] }",
            );
            fs::write(&gui_rs, src).map_err(|e| e.to_string())?;
        }
    }

    // 4d. `settings.rs` : `blueorb_rom`, valeurs par défaut optimales (Français, 5x 1440p, No Outlines HD, 0 clignotement)
    let settings_rs = zakuro_src.join("settings.rs");
    if settings_rs.exists() {
        let mut src = read_lf(&settings_rs).map_err(|e| e.to_string())?;
        if !src.contains("ZAKURO_SETTINGS_PATH") {
            src = src.replace(
                "fn path() -> Option<PathBuf> {",
                "fn path() -> Option<PathBuf> {\n    if let Some(custom) = std::env::var_os(\"ZAKURO_SETTINGS_PATH\").filter(|v| !v.is_empty()) {\n        return Some(PathBuf::from(custom));\n    }",
            );
        }
        if !src.contains("blueorb_rom") {
            src = src.replace(
                "    pub games: Option<PathBuf>,",
                "    pub games: Option<PathBuf>,\n    pub blueorb_rom: Option<PathBuf>,\n    #[serde(default)]\n    pub blueorb_rom_as: Option<PathBuf>,\n    #[serde(default)]\n    pub blueorb_rom_or: Option<PathBuf>,\n    #[serde(default)]\n    pub blueorb_update: Option<PathBuf>,\n    #[serde(default)]\n    pub blueorb_library_roms: std::collections::BTreeMap<String, PathBuf>,\n    #[serde(default)]\n    pub blueorb_library_updates: std::collections::BTreeMap<String, PathBuf>,\n    #[serde(default)]\n    pub selected_title_id: u64,\n    #[serde(default)]\n    pub app_language: u8,\n    #[serde(default = \"blueorb_true\")]\n    pub fetch_boxart_covers: bool,",
            );
            src = src.replace(
                "            games: None,\n            language: Language::English,\n            renderer: Renderer::Vulkan,\n            hardware_rasterizer: true,\n            resolution: 3,",
                "            games: None,\n            blueorb_rom: None,\n            blueorb_rom_as: None,\n            blueorb_rom_or: None,\n            blueorb_update: None,\n            blueorb_library_roms: std::collections::BTreeMap::new(),\n            blueorb_library_updates: std::collections::BTreeMap::new(),\n            selected_title_id: 0,\n            app_language: 0,\n            fetch_boxart_covers: true,\n            language: Language::English,\n            renderer: Renderer::Vulkan,\n            hardware_rasterizer: true,\n            resolution: 4,",
            );
            src = src.replace(
                "            filter: Filter::Smooth,",
                "            filter: Filter::Sharp,",
            );
            src = src.replace(
                "            enhancements: std::collections::BTreeMap::new(),",
                "            enhancements: std::collections::BTreeMap::from([\n                (\"000400000011C500\".to_owned(), vec![\"No Outlines (HD)\".to_owned()]),\n                (\"000400000011C400\".to_owned(), vec![\"No Outlines (HD)\".to_owned()]),\n                (\"0004000000055D00\".to_owned(), vec![\"No Outlines (HD)\".to_owned()]),\n                (\"0004000000055E00\".to_owned(), vec![\"No Outlines (HD)\".to_owned()]),\n                (\"0004000000164800\".to_owned(), vec![\"No Outlines (HD)\".to_owned()]),\n                (\"0004000000175E00\".to_owned(), vec![\"No Outlines (HD)\".to_owned()]),\n                (\"00040000001B5000\".to_owned(), vec![\"No Outlines (HD)\".to_owned()]),\n                (\"00040000001B5100\".to_owned(), vec![\"No Outlines (HD)\".to_owned()]),\n            ]),",
            );
        }
        if !src.contains("SeparateWindows") {
            src = src.replace(
                "    LargeTop,\n}",
                "    LargeTop,\n    SeparateWindows,\n}",
            );
            src = src.replace(
                "pub const ALL: [Screens; 5] = [Screens::Stacked, Screens::SideBySide, Screens::LargeTop, Screens::TopOnly, Screens::BottomOnly];",
                "pub const ALL: [Screens; 6] = [Screens::Stacked, Screens::SideBySide, Screens::LargeTop, Screens::SeparateWindows, Screens::TopOnly, Screens::BottomOnly];",
            );
            src = src.replace(
                "Screens::LargeTop => \"Big top screen, small bottom one\",",
                "Screens::LargeTop => \"Big top screen, small bottom one\",\n            Screens::SeparateWindows => \"Separate windows\",",
            );
            src = src.replace(
                "Screens::LargeTop => ScreenLayout::LargeTop,",
                "Screens::LargeTop => ScreenLayout::LargeTop,\n            Screens::SeparateWindows => ScreenLayout::TopOnly,",
            );
        }
        if !src.contains("Wide32x9") {
            src = src.replace(
                "    Wide21x9,\n}",
                "    Wide21x9,\n    Wide32x9,\n}",
            );
            src = src.replace(
                "pub const ALL: [TopShape; 3] = [TopShape::Console, TopShape::Wide16x9, TopShape::Wide21x9];",
                "pub const ALL: [TopShape; 4] = [TopShape::Console, TopShape::Wide16x9, TopShape::Wide21x9, TopShape::Wide32x9];",
            );
            src = src.replace(
                "TopShape::Wide21x9 => \"21:9\",",
                "TopShape::Wide21x9 => \"21:9 Ultrawide\",\n            TopShape::Wide32x9 => \"32:9 Super Ultrawide\",",
            );
            src = src.replace(
                "TopShape::Wide21x9 => 560.0,",
                "TopShape::Wide21x9 => 560.0,\n            TopShape::Wide32x9 => 240.0 * 32.0 / 9.0,",
            );
        }
        if !src.contains("coop_enabled") {
            src = src.replace(
                "    pub room_port: u16,\n}",
                "    pub room_port: u16,\n    #[serde(default = \"blueorb_true\")]\n    pub coop_enabled: bool,\n    #[serde(default = \"blueorb_true\")]\n    pub coop_show_hud: bool,\n    #[serde(default = \"blueorb_true\")]\n    pub coop_show_names: bool,\n    #[serde(default)]\n    pub coop_avatar_style: u8,\n}",
            );
            src = src.replace(
                "            room_port: zakuro_core::room::DEFAULT_PORT,\n        }",
                "            room_port: zakuro_core::room::DEFAULT_PORT,\n            coop_enabled: true,\n            coop_show_hud: true,\n            coop_show_names: true,\n            coop_avatar_style: 0,\n        }",
            );
            src = src.replace(
                "fn or_default<'de, D, T>(deserializer: D)",
                "fn blueorb_true() -> bool { true }\n\nfn or_default<'de, D, T>(deserializer: D)",
            );
        }
        if !src.contains("coop_follow_leader") {
            src = src.replace(
                "    #[serde(default)]\n    pub coop_avatar_style: u8,\n}",
                "    #[serde(default)]\n    pub coop_avatar_style: u8,\n    #[serde(default = \"blueorb_true\")]\n    pub coop_follow_leader: bool,\n    #[serde(default = \"blueorb_true\")]\n    pub coop_double_battle: bool,\n    #[serde(default)]\n    pub coop_force_unlock: bool,\n}",
            );
            src = src.replace(
                "            coop_avatar_style: 0,\n        }",
                "            coop_avatar_style: 0,\n            coop_follow_leader: true,\n            coop_double_battle: true,\n            coop_force_unlock: false,\n        }",
            );
        }
        if !src.contains("coop_sync_cutscenes") {
            src = src.replace(
                "    #[serde(default)]\n    pub coop_force_unlock: bool,\n}",
                "    #[serde(default)]\n    pub coop_force_unlock: bool,\n    #[serde(default = \"blueorb_true\")]\n    pub coop_sync_cutscenes: bool,\n}",
            );
            src = src.replace(
                "            coop_force_unlock: false,\n        }",
                "            coop_force_unlock: false,\n            coop_sync_cutscenes: true,\n        }",
            );
        }
        if !src.contains("auto_update") {
            src = src.replace(
                "    #[serde(default = \"blueorb_true\")]\n    pub coop_sync_cutscenes: bool,\n}",
                "    #[serde(default = \"blueorb_true\")]\n    pub coop_sync_cutscenes: bool,\n    #[serde(default = \"blueorb_true\")]\n    pub auto_update: bool,\n}",
            );
            src = src.replace(
                "            coop_sync_cutscenes: true,\n        }",
                "            coop_sync_cutscenes: true,\n            auto_update: true,\n        }",
            );
        }
        if !src.contains("discord_rpc") {
            src = src.replace(
                "    #[serde(default = \"blueorb_true\")]\n    pub auto_update: bool,\n}",
                "    #[serde(default = \"blueorb_true\")]\n    pub auto_update: bool,\n    #[serde(default = \"blueorb_true\")]\n    pub discord_rpc: bool,\n    #[serde(default)]\n    pub discord_client_id: String,\n}",
            );
            src = src.replace(
                "            auto_update: true,\n        }",
                "            auto_update: true,\n            discord_rpc: true,\n            discord_client_id: String::new(),\n        }",
            );
        }
        if !src.contains("fast_forward_speed") {
            src = src.replace(
                "    pub frame_interpolation: Option<bool>,",
                "    pub frame_interpolation: Option<bool>,\n    pub fast_forward_speed: Option<u32>,",
            );
            src = src.replace(
                "    pub frame_interpolation: bool,",
                "    pub frame_interpolation: bool,\n    #[serde(default = \"blueorb_default_ff_speed\")]\n    pub fast_forward_speed: u32,",
            );
            src = src.replace(
                "            frame_interpolation: false,",
                "            frame_interpolation: false,\n            fast_forward_speed: 3,",
            );
            src = src.replace(
                "fn blueorb_true() -> bool { true }",
                "fn blueorb_true() -> bool { true }\nfn blueorb_default_ff_speed() -> u32 { 3 }",
            );
            src = src.replace(
                "        settings.frame_interpolation = self.frame_interpolation.unwrap_or(settings.frame_interpolation);",
                "        settings.frame_interpolation = self.frame_interpolation.unwrap_or(settings.frame_interpolation);\n        settings.fast_forward_speed = self.fast_forward_speed.unwrap_or(settings.fast_forward_speed);",
            );
        }
        if !src.contains("BLUEORB_HOTKEYS_V1") {
            src = src.replace(
                "    #[serde(default)]\n    pub discord_client_id: String,\n}",
                "    #[serde(default)]\n    pub discord_client_id: String,\n    #[serde(default)]\n    pub hotkeys: Hotkeys,\n}",
            );
            src = src.replace(
                "            discord_client_id: String::new(),\n        }",
                "            discord_client_id: String::new(),\n            hotkeys: Hotkeys::default(),\n        }",
            );
            let hotkeys_def = r#"// BLUEORB_HOTKEYS_V1
/// the keys of the app's own shortcuts, remappable in the settings
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    pub pause: KeyCode,
    pub multiplayer: KeyCode,
    pub ultrawide: KeyCode,
    pub dual_screen: KeyCode,
    pub fullscreen: KeyCode,
    pub cycle_layout: KeyCode,
    pub swap_screen: KeyCode,
    pub save_state: KeyCode,
    pub load_state: KeyCode,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Hotkeys {
            pause: KeyCode::F1,
            multiplayer: KeyCode::F4,
            ultrawide: KeyCode::F6,
            dual_screen: KeyCode::F7,
            fullscreen: KeyCode::F11,
            cycle_layout: KeyCode::F9,
            swap_screen: KeyCode::F10,
            save_state: KeyCode::F5,
            load_state: KeyCode::F8,
        }
    }
}

impl Hotkeys {
    pub fn all_mut(&mut self) -> [(&'static str, &mut KeyCode); 9] {
        [
            ("Pause / Resume", &mut self.pause),
            ("Multiplayer & Co-op", &mut self.multiplayer),
            ("Top screen shape (Ultrawide)", &mut self.ultrawide),
            ("Dual window", &mut self.dual_screen),
            ("Fullscreen", &mut self.fullscreen),
            ("Screen layout", &mut self.cycle_layout),
            ("Top / bottom screen alone", &mut self.swap_screen),
            ("Save state", &mut self.save_state),
            ("Load state", &mut self.load_state),
        ]
    }
}

/// the controller buttons the console's buttons are on"#;
            src = src.replace("/// the controller buttons the console's buttons are on", hotkeys_def);
        }
        if !src.contains("BLUEORB_NO_MULTI_V1") {
            src = src.replace("// BLUEORB_HOTKEYS_V1", "// BLUEORB_HOTKEYS_V1\n// BLUEORB_NO_MULTI_V1");
            src = src.replace("            (\"Multiplayer & Co-op\", &mut self.multiplayer),\n", "");
            src = src.replace("[(&'static str, &mut KeyCode); 9]", "[(&'static str, &mut KeyCode); 8]");
        }
        if !src.contains("BLUEORB_ROM_MODS_V1") {
            src = src.replace(
                "    #[serde(default)]\n    pub hotkeys: Hotkeys,\n}",
                "    // BLUEORB_ROM_MODS_V1\n    #[serde(default)]\n    pub hotkeys: Hotkeys,\n    #[serde(default)]\n    pub oras_include_omega_ruby: bool,\n    #[serde(default)]\n    pub oras_level_trade_evos: bool,\n}",
            );
            src = src.replace(
                "            hotkeys: Hotkeys::default(),\n        }",
                "            hotkeys: Hotkeys::default(),\n            oras_include_omega_ruby: false,\n            oras_level_trade_evos: false,\n        }",
            );
        }
        if !src.contains("BLUEORB_CONTROLLER_UI_V1") {
            src = src.replace(
                "    #[serde(default)]\n    pub oras_level_trade_evos: bool,\n}",
                "    // BLUEORB_CONTROLLER_UI_V1\n    #[serde(default)]\n    pub oras_level_trade_evos: bool,\n    #[serde(default = \"blueorb_default_deadzone\")]\n    pub stick_deadzone: f32,\n    #[serde(default = \"blueorb_true\")]\n    pub vibration_enabled: bool,\n    #[serde(default = \"blueorb_default_vibration\")]\n    pub vibration_intensity: f32,\n    #[serde(default)]\n    pub glyph_style: u8,\n    #[serde(default)]\n    pub controller_profile: u8,\n    #[serde(default)]\n    pub controller_model_override: u8,\n    #[serde(default)]\n    pub active_controller_id: String,\n    #[serde(default)]\n    pub last_recompiled_version: u32,\n}",
            );
            src = src.replace(
                "            oras_level_trade_evos: false,\n        }",
                "            oras_level_trade_evos: false,\n            stick_deadzone: 0.15,\n            vibration_enabled: true,\n            vibration_intensity: 0.8,\n            glyph_style: 0,\n            controller_profile: 0,\n            controller_model_override: 0,\n            active_controller_id: String::new(),\n            last_recompiled_version: 0,\n        }",
            );
            src = src.replace(
                "fn blueorb_default_ff_speed() -> u32 { 3 }",
                "fn blueorb_default_ff_speed() -> u32 { 3 }\nfn blueorb_default_deadzone() -> f32 { 0.15 }\nfn blueorb_default_vibration() -> f32 { 0.8 }",
            );
        }
        fs::write(&settings_rs, src).map_err(|e| e.to_string())?;
    }

    // 4e. `menus.rs`, `coop.rs` & `updater.rs` : Assistant d'accueil + Auto-Updater + Co-op Multijoueur + Menu Pause accessible (`game`)
    fs::write(zakuro_src.join("launcher_bg.jpg"), LAUNCHER_BG_JPG).map_err(|e| e.to_string())?;
    fs::write(zakuro_src.join("coop.rs"), BLUEORB_COOP_RS).map_err(|e| e.to_string())?;
    let build_commit = std::env::var("GITHUB_SHA")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "dev".to_owned());
    fs::write(
        zakuro_src.join("updater.rs"),
        BLUEORB_UPDATER_RS.replacen("__BLUEORB_BUILD_COMMIT__", build_commit.trim(), 1),
    )
    .map_err(|e| e.to_string())?;
    fs::write(zakuro_src.join("discord.rs"), BLUEORB_DISCORD_RS).map_err(|e| e.to_string())?;
    fs::write(zakuro_src.join("steam_controller.rs"), BLUEORB_STEAM_CONTROLLER_RS).map_err(|e| e.to_string())?;
    fs::write(zakuro_src.join("macos_gc.rs"), BLUEORB_MACOS_GC_RS).map_err(|e| e.to_string())?;
    fs::write(zakuro_src.join("rom_mods.rs"), BLUEORB_ROM_MODS_RS).map_err(|e| e.to_string())?;
    let ctrl_dir = zakuro_src.join("controllers");
    fs::create_dir_all(&ctrl_dir).map_err(|e| e.to_string())?;
    fs::write(ctrl_dir.join("steam_deck.png"), CTRL_STEAM_DECK_PNG).map_err(|e| e.to_string())?;
    fs::write(ctrl_dir.join("steam_controller.png"), CTRL_STEAM_CONTROLLER_PNG).map_err(|e| e.to_string())?;
    fs::write(ctrl_dir.join("playstation.png"), CTRL_PLAYSTATION_PNG).map_err(|e| e.to_string())?;
    fs::write(ctrl_dir.join("xbox.png"), CTRL_XBOX_PNG).map_err(|e| e.to_string())?;
    fs::write(ctrl_dir.join("switch_pro.png"), CTRL_SWITCH_PRO_PNG).map_err(|e| e.to_string())?;
    fs::write(ctrl_dir.join("generic.png"), CTRL_GENERIC_PNG).map_err(|e| e.to_string())?;
    fs::write(zakuro_src.join("controller_ui.rs"), BLUEORB_CONTROLLER_UI_RS).map_err(|e| e.to_string())?;
    fs::write(zakuro_src.join("launcher_ui.rs"), BLUEORB_LAUNCHER_UI_RS).map_err(|e| e.to_string())?;
    fs::write(zakuro_src.join("pokebank.rs"), BLUEORB_POKEBANK_RS).map_err(|e| e.to_string())?;
    fs::write(zakuro_src.join("gb3d.rs"), BLUEORB_GB3D_RS).map_err(|e| e.to_string())?;
    fs::write(zakuro_src.join("gb_recomp.rs"), BLUEORB_GB_RECOMP_RS).map_err(|e| e.to_string())?;
    fs::write(zakuro_src.join("gba_recomp.rs"), BLUEORB_GBA_RECOMP_RS).map_err(|e| e.to_string())?;
    fs::write(zakuro_src.join("nds_recomp.rs"), BLUEORB_NDS_RECOMP_RS).map_err(|e| e.to_string())?;
    fs::write(zakuro_src.join("mods.rs"), BLUEORB_MODS_RS).map_err(|e| e.to_string())?;

    let zakuro_pkg_toml = zakuro_repo.join("crates").join("zakuro").join("Cargo.toml");
    if zakuro_pkg_toml.exists() {
        let mut ctoml = read_lf(&zakuro_pkg_toml).map_err(|e| e.to_string())?;
        if !ctoml.contains("BLUEORB_STEAM_CONTROLLER_HIDAPI") {
            ctoml.push_str("\n# BLUEORB_STEAM_CONTROLLER_HIDAPI\n[target.'cfg(not(target_os = \"macos\"))'.dependencies]\nhidapi = \"2.6.7\"\n");
            fs::write(&zakuro_pkg_toml, ctoml).map_err(|e| e.to_string())?;
        }
    }

    let gamepad_rs = zakuro_src.join("gamepad.rs");
    if gamepad_rs.exists() {
        let mut gsrc = read_lf(&gamepad_rs).map_err(|e| e.to_string())?;
        if !gsrc.contains("BLUEORB_STEAM_CONTROLLER_V1") {
            gsrc = gsrc.replace(
                "use crate::pro_controller::{is_pro_controller, Controllers, Report};",
                "// BLUEORB_STEAM_CONTROLLER_V1\nuse crate::pro_controller::{is_pro_controller, Controllers, Report};\nuse crate::steam_controller::{is_steam_controller, SteamControllers};",
            );
            gsrc = gsrc.replace(
                "    pro_held: Vec<Button>,\n}",
                "    pro_held: Vec<Button>,\n    steam: SteamControllers,\n    steam_held: Vec<Button>,\n}",
            );
            gsrc = gsrc.replace(
                "fn left_out(pad: &Gamepad, reports: &[Report]) -> bool {\n    !reports.is_empty() && is_pro_controller(pad.vendor_id(), pad.product_id(), pad.name())\n}",
                "fn left_out(pad: &Gamepad, reports: &[Report], steam_reports: &[Report]) -> bool {\n    (!reports.is_empty() && is_pro_controller(pad.vendor_id(), pad.product_id(), pad.name()))\n        || (!steam_reports.is_empty() && is_steam_controller(pad.vendor_id(), pad.product_id(), pad.name()))\n}",
            );
            gsrc = gsrc.replace(
                "Gamepads { gilrs, buttons, pro: Controllers::new(), pro_held: Vec::new() }",
                "Gamepads { gilrs, buttons, pro: Controllers::new(), pro_held: Vec::new(), steam: SteamControllers::new(), steam_held: Vec::new() }",
            );
            gsrc = gsrc.replace(
                "        let reports = self.pro.reports();\n        if let Some(gilrs) = &mut self.gilrs {",
                "        let reports = self.pro.reports();\n        let steam_reports = self.steam.reports();\n        if let Some(gilrs) = &mut self.gilrs {",
            );
            gsrc = gsrc.replace(
                "!left_out(&gilrs.gamepad(event.id), &reports)",
                "!left_out(&gilrs.gamepad(event.id), &reports, &steam_reports)",
            );
            gsrc = gsrc.replace(
                "        self.pro_held = held;\n        pressed",
                "        self.pro_held = held;\n        let s_held: Vec<Button> = steam_reports.iter().flat_map(|report| report.buttons.iter().copied()).collect();\n        pressed.extend(s_held.iter().filter(|button| !self.steam_held.contains(button)));\n        self.steam_held = s_held;\n        pressed",
            );
            gsrc = gsrc.replace(
                "        let reports = self.pro.reports();\n        reports.iter().any(|report| report.buttons.contains(&button))",
                "        let reports = self.pro.reports();\n        let steam_reports = self.steam.reports();\n        reports.iter().chain(steam_reports.iter()).any(|report| report.buttons.contains(&button))",
            );
            gsrc = gsrc.replace(
                "!left_out(&pad, &reports) && pad.is_pressed(button)",
                "!left_out(&pad, &reports, &steam_reports) && pad.is_pressed(button)",
            );
            gsrc = gsrc.replace(
                "        let reports = self.pro.reports();\n        for report in &reports {",
                "        let reports = self.pro.reports();\n        let steam_reports = self.steam.reports();\n        for report in reports.iter().chain(steam_reports.iter()) {",
            );
            gsrc = gsrc.replace(
                "            if left_out(&pad, &reports) {",
                "            if left_out(&pad, &reports, &steam_reports) {",
            );
            fs::write(&gamepad_rs, gsrc.clone()).map_err(|e| e.to_string())?;
        }
        if !gsrc.contains("BLUEORB_CONTROLLER_UI_V1") {
            gsrc = gsrc.replace(
                "// BLUEORB_STEAM_CONTROLLER_V1",
                "// BLUEORB_STEAM_CONTROLLER_V1\n// BLUEORB_CONTROLLER_UI_V1",
            );
            gsrc = gsrc.replace(
                "    steam: SteamControllers,\n    steam_held: Vec<Button>,\n}",
                "    steam: SteamControllers,\n    steam_held: Vec<Button>,\n    gc: crate::macos_gc::MacGameControllers,\n    gc_held: Vec<Button>,\n    deadzone: f32,\n    active_device_id: String,\n    axis_held: Vec<Button>,\n    gilrs_held: Vec<Button>,\n}",
            );
            gsrc = gsrc.replace(
                "        let gilrs = Gilrs::new()",
                "        let extra_mappings = \"030000005e040000000b000017050000,Xbox Elite Series 2 Controller,a:b0,b:b1,back:b10,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,dpup:h0.1,guide:b12,leftshoulder:b6,leftstick:b13,lefttrigger:a5,leftx:a0,lefty:a1,rightshoulder:b7,rightstick:b14,righttrigger:a4,rightx:a2,righty:a3,start:b11,x:b3,y:b4,platform:Mac OS X,\";\n        let gilrs = gilrs::GilrsBuilder::new().add_mappings(extra_mappings).build()",
            );
            gsrc = gsrc.replace(
                "Gamepads { gilrs, buttons, pro: Controllers::new(), pro_held: Vec::new(), steam: SteamControllers::new(), steam_held: Vec::new() }",
                "Gamepads { gilrs, buttons, pro: Controllers::new(), pro_held: Vec::new(), steam: SteamControllers::new(), steam_held: Vec::new(), gc: crate::macos_gc::MacGameControllers::new(), gc_held: Vec::new(), deadzone: DEADZONE, active_device_id: String::new(), axis_held: Vec::new(), gilrs_held: Vec::new() }",
            );
            gsrc = gsrc.replace(
                "    pub fn set_buttons(&mut self, buttons: PadButtons) {\n        self.buttons = buttons;\n    }",
                "    pub fn set_buttons(&mut self, buttons: PadButtons) {\n        self.buttons = buttons;\n    }\n\n    pub fn set_deadzone(&mut self, deadzone: f32) {\n        self.deadzone = deadzone.clamp(0.05, 0.45);\n    }\n\n    pub fn set_active_device(&mut self, id: String) {\n        self.active_device_id = id;\n    }\n\n    fn device_allowed(&self, id: &str) -> bool {\n        if self.active_device_id == \"none\" {\n            return false;\n        }\n        if self.active_device_id.is_empty() || self.active_device_id == id {\n            return true;\n        }\n        // If saved active_device_id no longer matches any connected pad, fall back to allowing all\n        !self.connected_devices().iter().any(|d| d.id == self.active_device_id)\n    }\n\n    pub fn connected_devices(&self) -> Vec<crate::controller_ui::ConnectedController> {\n        let mut out = Vec::new();\n        let gc_reports = self.gc.reports();\n        let reports = self.pro.reports();\n        let steam_reports = self.steam.reports();\n        let mut player = 1usize;\n        for g in &gc_reports {\n            let probe = format!(\"{} {}\", g.name, g.category);\n            let kind = crate::controller_ui::ControllerKind::detect(None, None, &probe);\n            out.push(crate::controller_ui::ConnectedController {\n                id: g.id.clone(),\n                name: g.name.clone(),\n                kind,\n                player_index: player,\n                active: true,\n            });\n            player += 1;\n        }\n        if let Some(gilrs) = &self.gilrs {\n            for (gid, pad) in gilrs.gamepads() {\n                if !pad.is_connected() || left_out(&pad, &reports, &steam_reports) {\n                    continue;\n                }\n                let name = pad.name().trim();\n                let display = if name.is_empty() { \"Controller\".to_owned() } else { name.to_owned() };\n                let kind = crate::controller_ui::ControllerKind::detect(pad.vendor_id(), pad.product_id(), &display);\n                // Avoid duplicating macOS GameController devices already handled by GCController\n                if !gc_reports.is_empty() && out.iter().any(|d| d.id.starts_with(\"gc-\") && (d.kind == kind || display == \"Controller\")) {\n                    continue;\n                }\n                out.push(crate::controller_ui::ConnectedController {\n                    id: format!(\"gilrs-{gid:?}\"),\n                    name: display,\n                    kind,\n                    player_index: player,\n                    active: true,\n                });\n                player += 1;\n            }\n        }\n        for (i, _) in reports.iter().enumerate() {\n            if !gc_reports.is_empty() && out.iter().any(|d| d.id.starts_with(\"gc-\") && d.kind == crate::controller_ui::ControllerKind::NintendoSwitch) {\n                continue;\n            }\n            out.push(crate::controller_ui::ConnectedController {\n                id: format!(\"pro-{i}\"),\n                name: \"Nintendo Switch Pro Controller\".to_owned(),\n                kind: crate::controller_ui::ControllerKind::NintendoSwitch,\n                player_index: player,\n                active: true,\n            });\n            player += 1;\n        }\n        let steam_count = self.steam.connected_count().max(steam_reports.len());\n        for i in 0..steam_count {\n            out.push(crate::controller_ui::ConnectedController {\n                id: format!(\"steam-{i}\"),\n                name: \"Valve Steam Controller\".to_owned(),\n                kind: crate::controller_ui::ControllerKind::SteamController,\n                player_index: player,\n                active: true,\n            });\n            player += 1;\n        }\n        out\n    }",
            );
            gsrc = gsrc.replace(
                "    pub fn poll(&mut self) -> Vec<Button> {",
                "    #[allow(dead_code)]\n    pub fn poll(&mut self) -> Vec<Button> {\n        self.poll_with_rebind(false)\n    }\n\n    pub fn poll_with_rebind(&mut self, any_device: bool) -> Vec<Button> {",
            );
            gsrc = gsrc.replace(
                "                    EventType::ButtonPressed(button, _) if !left_out(&gilrs.gamepad(event.id), &reports, &steam_reports) => pressed.push(button),",
                "                    EventType::ButtonPressed(button, _) if !left_out(&gilrs.gamepad(event.id), &reports, &steam_reports) && (any_device || self.active_device_id.is_empty() || self.active_device_id == format!(\"gilrs-{:?}\", event.id)) => {\n                        if !pressed.contains(&button) { pressed.push(button); }\n                    }\n                    EventType::ButtonChanged(button, val, _) if val > 0.5 && !self.gilrs_held.contains(&button) && !left_out(&gilrs.gamepad(event.id), &reports, &steam_reports) && (any_device || self.active_device_id.is_empty() || self.active_device_id == format!(\"gilrs-{:?}\", event.id)) => {\n                        if !pressed.contains(&button) { pressed.push(button); }\n                    }",
            );
            gsrc = gsrc.replace(
                "        let held: Vec<Button> = reports.iter().flat_map(|report| report.buttons.iter().copied()).collect();",
                "        const ALL_BTNS: [Button; 19] = [\n            Button::South, Button::East, Button::North, Button::West,\n            Button::C, Button::Z,\n            Button::LeftTrigger, Button::LeftTrigger2, Button::RightTrigger, Button::RightTrigger2,\n            Button::Select, Button::Start, Button::Mode,\n            Button::LeftThumb, Button::RightThumb,\n            Button::DPadUp, Button::DPadDown, Button::DPadLeft, Button::DPadRight,\n        ];\n        let mut gilrs_now = Vec::new();\n        let mut axis_now = Vec::new();\n        if let Some(gilrs) = &self.gilrs {\n            for (gid, pad) in gilrs.gamepads() {\n                if !pad.is_connected() || left_out(&pad, &reports, &steam_reports) || (!any_device && !self.device_allowed(&format!(\"gilrs-{gid:?}\"))) {\n                    continue;\n                }\n                for b in ALL_BTNS {\n                    if pad.is_pressed(b) || pad.button_data(b).is_some_and(|d| d.value() > 0.5) {\n                        if !gilrs_now.contains(&b) { gilrs_now.push(b); }\n                    }\n                }\n                if pad.value(Axis::DPadX) > 0.5 { axis_now.push(Button::DPadRight); }\n                if pad.value(Axis::DPadX) < -0.5 { axis_now.push(Button::DPadLeft); }\n                if pad.value(Axis::DPadY) > 0.5 { axis_now.push(Button::DPadUp); }\n                if pad.value(Axis::DPadY) < -0.5 { axis_now.push(Button::DPadDown); }\n                if pad.value(Axis::LeftZ) > 0.5 { axis_now.push(Button::LeftTrigger2); }\n                if pad.value(Axis::RightZ) > 0.5 { axis_now.push(Button::RightTrigger2); }\n            }\n        }\n        for b in &gilrs_now {\n            if !self.gilrs_held.contains(b) && !pressed.contains(b) {\n                pressed.push(*b);\n            }\n        }\n        self.gilrs_held = gilrs_now;\n        for b in &axis_now {\n            if !self.axis_held.contains(b) && !pressed.contains(b) {\n                pressed.push(*b);\n            }\n        }\n        self.axis_held = axis_now;\n        let held: Vec<Button> = reports.iter().enumerate().filter(|(i, _)| any_device || self.device_allowed(&format!(\"pro-{i}\"))).flat_map(|(_, report)| report.buttons.iter().copied()).collect();",
            );
            gsrc = gsrc.replace(
                "        let s_held: Vec<Button> = steam_reports.iter().flat_map(|report| report.buttons.iter().copied()).collect();",
                "        let gc_reports = self.gc.reports();\n        let gc_now: Vec<Button> = gc_reports.iter().filter(|g| any_device || self.device_allowed(&g.id)).flat_map(|g| g.report.buttons.iter().copied()).collect();\n        for b in &gc_now {\n            if !self.gc_held.contains(b) && !pressed.contains(b) {\n                pressed.push(*b);\n            }\n        }\n        self.gc_held = gc_now;\n        let s_held: Vec<Button> = steam_reports.iter().enumerate().filter(|(i, _)| any_device || self.device_allowed(&format!(\"steam-{i}\"))).flat_map(|(_, report)| report.buttons.iter().copied()).collect();",
            );
            gsrc = gsrc.replace(
                "        reports.iter().chain(steam_reports.iter()).any(|report| report.buttons.contains(&button))",
                "        self.gc.reports().iter().any(|g| self.device_allowed(&g.id) && g.report.buttons.contains(&button))\n            || reports.iter().chain(steam_reports.iter()).any(|report| report.buttons.contains(&button))",
            );
            gsrc = gsrc.replace(
                "        for report in reports.iter().chain(steam_reports.iter()) {",
                "        for g in self.gc.reports() {\n            if !self.device_allowed(&g.id) { continue; }\n            for (button, bound) in self.buttons.map() {\n                if g.report.buttons.contains(&bound) {\n                    state.buttons.set(button, true);\n                }\n            }\n            sticks(&mut state, g.report.left, g.report.right, self.deadzone);\n        }\n        for (i, report) in reports.iter().enumerate() {\n            if !self.device_allowed(&format!(\"pro-{i}\")) { continue; }\n            for (button, bound) in self.buttons.map() {\n                if report.buttons.contains(&bound) {\n                    state.buttons.set(button, true);\n                }\n            }\n            sticks(&mut state, report.left, report.right, self.deadzone);\n        }\n        for (i, report) in steam_reports.iter().enumerate() {\n            if !self.device_allowed(&format!(\"steam-{i}\")) { continue; }\n            for (button, bound) in self.buttons.map() {\n                if report.buttons.contains(&bound) {\n                    state.buttons.set(button, true);\n                }\n            }\n            sticks(&mut state, report.left, report.right, self.deadzone);\n        }\n        for report in std::iter::empty::<&Report>() {",
            );
            gsrc = gsrc.replace(
                "        for (_, pad) in gilrs.gamepads() {\n            if left_out(&pad, &reports, &steam_reports) {\n                continue;\n            }",
                "        for (gid, pad) in gilrs.gamepads() {\n            if left_out(&pad, &reports, &steam_reports) || !self.device_allowed(&format!(\"gilrs-{gid:?}\")) {\n                continue;\n            }",
            );
            gsrc = gsrc.replace(
                "sticks(&mut state, report.left, report.right);",
                "sticks(&mut state, report.left, report.right, self.deadzone);",
            );
            gsrc = gsrc.replace(
                "sticks(&mut state, left, right);",
                "sticks(&mut state, left, right, self.deadzone);",
            );
            gsrc = gsrc.replace(
                "fn sticks(state: &mut InputState, [x, y]: [f32; 2], [cx, cy]: [f32; 2]) {\n    if x.hypot(y) > DEADZONE {",
                "fn sticks(state: &mut InputState, [x, y]: [f32; 2], [cx, cy]: [f32; 2], deadzone: f32) {\n    if x.hypot(y) > deadzone {",
            );
            gsrc = gsrc.replace("if cx.hypot(cy) > DEADZONE {", "if cx.hypot(cy) > deadzone {");
            fs::write(&gamepad_rs, gsrc.clone()).map_err(|e| e.to_string())?;
        }
        if !gsrc.contains("BLUEORB_DUALSENSE_HID_V1") {
            gsrc = gsrc.replace(
                "// BLUEORB_CONTROLLER_UI_V1\nuse crate::pro_controller::{is_pro_controller, Controllers, Report};\nuse crate::steam_controller::{is_steam_controller, SteamControllers};",
                "// BLUEORB_CONTROLLER_UI_V1\n// BLUEORB_DUALSENSE_HID_V1\n// BLUEORB_STEAMDECK_DEDUP_V1\nuse crate::pro_controller::{is_pro_controller, Controllers, Report};\nuse crate::steam_controller::{is_sony_hid_controller, is_steam_controller, is_steam_deck_raw_pad, is_steam_virtual_gamepad, SonyHidControllers, SonyHidEntry, SteamControllers};",
            );
            gsrc = gsrc.replace(
                "    steam: SteamControllers,\n    steam_held: Vec<Button>,\n    gc: crate::macos_gc::MacGameControllers,",
                "    steam: SteamControllers,\n    steam_held: Vec<Button>,\n    sony: SonyHidControllers,\n    sony_held: Vec<Button>,\n    gc: crate::macos_gc::MacGameControllers,",
            );
            gsrc = gsrc.replace(
                "fn left_out(pad: &Gamepad, reports: &[Report], steam_reports: &[Report]) -> bool {\n    (!reports.is_empty() && is_pro_controller(pad.vendor_id(), pad.product_id(), pad.name()))\n        || (!steam_reports.is_empty() && is_steam_controller(pad.vendor_id(), pad.product_id(), pad.name()))\n}",
                "fn left_out(pad: &Gamepad, reports: &[Report], steam_reports: &[Report], sony_reports: &[SonyHidEntry], has_steam_virtual: bool) -> bool {\n    (!reports.is_empty() && is_pro_controller(pad.vendor_id(), pad.product_id(), pad.name()))\n        || (!steam_reports.is_empty() && is_steam_controller(pad.vendor_id(), pad.product_id(), pad.name()))\n        || (!sony_reports.is_empty() && is_sony_hid_controller(pad.vendor_id(), pad.product_id(), pad.name()))\n        || (has_steam_virtual && is_steam_deck_raw_pad(pad.vendor_id(), pad.product_id(), pad.name()))\n}\n\nfn gilrs_has_steam_virtual(gilrs: &Gilrs) -> bool {\n    gilrs.gamepads().any(|(_, p)| p.is_connected() && is_steam_virtual_gamepad(p.name()))\n}",
            );
            gsrc = gsrc.replace(
                "steam: SteamControllers::new(), steam_held: Vec::new(), gc: crate::macos_gc::MacGameControllers::new()",
                "steam: SteamControllers::new(), steam_held: Vec::new(), sony: SonyHidControllers::new(), sony_held: Vec::new(), gc: crate::macos_gc::MacGameControllers::new()",
            );
            gsrc = gsrc.replace(
                "        let reports = self.pro.reports();\n        let steam_reports = self.steam.reports();\n        let mut player = 1usize;",
                "        let reports = self.pro.reports();\n        let steam_reports = self.steam.reports();\n        let sony_reports = self.sony.reports();\n        let mut player = 1usize;",
            );
            gsrc = gsrc.replace(
                "            out.push(crate::controller_ui::ConnectedController {\n                id: format!(\"steam-{i}\"),\n                name: \"Valve Steam Controller\".to_owned(),\n                kind: crate::controller_ui::ControllerKind::SteamController,\n                player_index: player,\n                active: true,\n            });\n            player += 1;\n        }\n        out\n    }",
                "            out.push(crate::controller_ui::ConnectedController {\n                id: format!(\"steam-{i}\"),\n                name: \"Valve Steam Controller\".to_owned(),\n                kind: crate::controller_ui::ControllerKind::SteamController,\n                player_index: player,\n                active: true,\n            });\n            player += 1;\n        }\n        for s in &sony_reports {\n            let kind = crate::controller_ui::ControllerKind::detect(Some(0x054C), None, &s.name);\n            out.push(crate::controller_ui::ConnectedController {\n                id: s.id.clone(),\n                name: s.name.clone(),\n                kind,\n                player_index: player,\n                active: true,\n            });\n            player += 1;\n        }\n        out\n    }",
            );
            gsrc = gsrc.replace(
                "        let reports = self.pro.reports();\n        let steam_reports = self.steam.reports();\n        if let Some(gilrs) = &mut self.gilrs {",
                "        let reports = self.pro.reports();\n        let steam_reports = self.steam.reports();\n        let sony_reports = self.sony.reports();\n        if let Some(gilrs) = &mut self.gilrs {",
            );
            gsrc = gsrc.replace(
                "        self.steam_held = s_held;\n        pressed",
                "        self.steam_held = s_held;\n        let sony_now: Vec<Button> = sony_reports.iter().filter(|s| any_device || self.device_allowed(&s.id)).flat_map(|s| s.report.buttons.iter().copied()).collect();\n        for b in &sony_now {\n            if !self.sony_held.contains(b) && !pressed.contains(b) {\n                pressed.push(*b);\n            }\n        }\n        self.sony_held = sony_now;\n        pressed",
            );
            gsrc = gsrc.replace(
                "    pub fn holding(&self, button: Button) -> bool {\n        let reports = self.pro.reports();\n        let steam_reports = self.steam.reports();\n        self.gc.reports().iter().any(|g| self.device_allowed(&g.id) && g.report.buttons.contains(&button))",
                "    pub fn holding(&self, button: Button) -> bool {\n        let reports = self.pro.reports();\n        let steam_reports = self.steam.reports();\n        let sony_reports = self.sony.reports();\n        self.gc.reports().iter().any(|g| self.device_allowed(&g.id) && g.report.buttons.contains(&button))\n            || sony_reports.iter().any(|s| self.device_allowed(&s.id) && s.report.buttons.contains(&button))",
            );
            gsrc = gsrc.replace(
                "    pub fn apply(&self, mut state: InputState) -> InputState {\n        let reports = self.pro.reports();\n        let steam_reports = self.steam.reports();",
                "    pub fn apply(&self, mut state: InputState) -> InputState {\n        let reports = self.pro.reports();\n        let steam_reports = self.steam.reports();\n        let sony_reports = self.sony.reports();\n        for s in &sony_reports {\n            if !self.device_allowed(&s.id) { continue; }\n            for (button, bound) in self.buttons.map() {\n                if s.report.buttons.contains(&bound) {\n                    state.buttons.set(button, true);\n                }\n            }\n            sticks(&mut state, s.report.left, s.report.right, self.deadzone);\n        }",
            );
            gsrc = gsrc.replace(
                "        if let Some(gilrs) = &self.gilrs {\n            for (gid, pad) in gilrs.gamepads() {",
                "        if let Some(gilrs) = &self.gilrs {\n            let has_sv = gilrs_has_steam_virtual(gilrs);\n            for (gid, pad) in gilrs.gamepads() {",
            );
            gsrc = gsrc.replace(
                "        if let Some(gilrs) = &mut self.gilrs {\n            while let Some(event) = gilrs.next_event() {",
                "        if let Some(gilrs) = &mut self.gilrs {\n            let has_sv = gilrs_has_steam_virtual(gilrs);\n            while let Some(event) = gilrs.next_event() {",
            );
            gsrc = gsrc.replace(
                "            || self.gilrs.as_ref().is_some_and(|gilrs| {\n                gilrs.gamepads().any(|(_, pad)| !left_out(&pad, &reports, &steam_reports) && pad.is_pressed(button))\n            })",
                "            || self.gilrs.as_ref().is_some_and(|gilrs| {\n                let has_sv = gilrs_has_steam_virtual(gilrs);\n                gilrs.gamepads().any(|(_, pad)| !left_out(&pad, &reports, &steam_reports, &sony_reports, has_sv) && pad.is_pressed(button))\n            })",
            );
            gsrc = gsrc.replace(
                "        let Some(gilrs) = &self.gilrs else { return state };\n        for (gid, pad) in gilrs.gamepads() {",
                "        let Some(gilrs) = &self.gilrs else { return state };\n        let has_sv = gilrs_has_steam_virtual(gilrs);\n        for (gid, pad) in gilrs.gamepads() {",
            );
            gsrc = gsrc.replace(
                "left_out(&pad, &reports, &steam_reports)",
                "left_out(&pad, &reports, &steam_reports, &sony_reports, has_sv)",
            );
            gsrc = gsrc.replace(
                "left_out(&gilrs.gamepad(event.id), &reports, &steam_reports)",
                "left_out(&gilrs.gamepad(event.id), &reports, &steam_reports, &sony_reports, has_sv)",
            );
            fs::write(&gamepad_rs, gsrc.clone()).map_err(|e| e.to_string())?;
        }
        if !gsrc.contains("BLUEORB_DOUBLE_INPUT_DEBOUNCE_V1") {
            gsrc = gsrc.replace(
                "// BLUEORB_STEAMDECK_DEDUP_V1\nuse crate::pro_controller::{is_pro_controller, Controllers, Report};\nuse crate::steam_controller::{is_sony_hid_controller, is_steam_controller, is_steam_deck_raw_pad, is_steam_virtual_gamepad, SonyHidControllers, SonyHidEntry, SteamControllers};\nuse crate::settings::PadButtons;",
                "// BLUEORB_STEAMDECK_DEDUP_V1\n// BLUEORB_DOUBLE_INPUT_DEBOUNCE_V1\nuse std::cell::RefCell;\nuse std::time::{Duration, Instant};\nuse crate::pro_controller::{is_pro_controller, Controllers, Report};\nuse crate::steam_controller::{is_sony_hid_controller, is_steam_controller, is_steam_deck_raw_pad, is_steam_virtual_gamepad_dev, SonyHidControllers, SonyHidEntry, SteamControllers};\nuse crate::settings::PadButtons;\n\nconst PAD_REPRESS_DEBOUNCE: Duration = Duration::from_millis(45);\n\n#[derive(Default)]\nstruct PadDebounce {\n    prev_out: PadState,\n    last_released: [Option<Instant>; 14],\n}\n\nimpl PadDebounce {\n    fn filter(&mut self, raw: PadState, now: Instant) -> PadState {\n        const BITS: [PadState; 14] = [\n            PadState::A, PadState::B, PadState::SELECT, PadState::START,\n            PadState::RIGHT, PadState::LEFT, PadState::UP, PadState::DOWN,\n            PadState::R, PadState::L, PadState::X, PadState::Y,\n            PadState::ZL, PadState::ZR,\n        ];\n        let mut out = raw;\n        for (i, &bit) in BITS.iter().enumerate() {\n            let was_down = self.prev_out.contains(bit);\n            let now_down = raw.contains(bit);\n            if was_down && !now_down {\n                self.last_released[i] = Some(now);\n            } else if !was_down && now_down {\n                if self.last_released[i].is_some_and(|t| now.saturating_duration_since(t) < PAD_REPRESS_DEBOUNCE) {\n                    out.set(bit, false);\n                }\n            }\n        }\n        self.prev_out = out;\n        out\n    }\n}",
            );
            gsrc = gsrc.replace(
                "    axis_held: Vec<Button>,\n    gilrs_held: Vec<Button>,\n}",
                "    axis_held: Vec<Button>,\n    gilrs_held: Vec<Button>,\n    debounce: RefCell<PadDebounce>,\n}",
            );
            gsrc = gsrc.replace(
                "fn gilrs_has_steam_virtual(gilrs: &Gilrs) -> bool {\n    gilrs.gamepads().any(|(_, p)| p.is_connected() && is_steam_virtual_gamepad(p.name()))\n}",
                "fn gilrs_has_steam_virtual(gilrs: &Gilrs) -> bool {\n    let mut has_raw_deck = false;\n    let mut has_other_pad = false;\n    for (_, p) in gilrs.gamepads() {\n        if !p.is_connected() { continue; }\n        if is_steam_virtual_gamepad_dev(p.vendor_id(), p.product_id(), p.name()) { return true; }\n        if is_steam_deck_raw_pad(p.vendor_id(), p.product_id(), p.name()) { has_raw_deck = true; } else { has_other_pad = true; }\n    }\n    has_raw_deck && has_other_pad\n}",
            );
            gsrc = gsrc.replace(
                "axis_held: Vec::new(), gilrs_held: Vec::new() }",
                "axis_held: Vec::new(), gilrs_held: Vec::new(), debounce: RefCell::new(PadDebounce::default()) }",
            );
            gsrc = gsrc.replace(
                "    pub fn apply(&self, mut state: InputState) -> InputState {\n        let reports = self.pro.reports();",
                "    pub fn apply(&self, mut state: InputState) -> InputState {\n        let mut pad_buttons = PadState::empty();\n        let reports = self.pro.reports();",
            );
            gsrc = gsrc.replace(
                "state.buttons.set(button, true);",
                "pad_buttons.set(button, true);",
            );
            gsrc = gsrc.replace(
                "        let Some(gilrs) = &self.gilrs else { return state };\n        let has_sv = gilrs_has_steam_virtual(gilrs);\n        for (gid, pad) in gilrs.gamepads() {",
                "        if let Some(gilrs) = &self.gilrs {\n        let has_sv = gilrs_has_steam_virtual(gilrs);\n        for (gid, pad) in gilrs.gamepads() {",
            );
            gsrc = gsrc.replace(
                "            sticks(&mut state, left, right, self.deadzone);\n        }\n        state\n    }",
                "            sticks(&mut state, left, right, self.deadzone);\n        }\n        }\n        let filtered = self.debounce.borrow_mut().filter(pad_buttons, Instant::now());\n        state.buttons |= filtered;\n        state\n    }",
            );
            fs::write(&gamepad_rs, gsrc).map_err(|e| e.to_string())?;
        }
    }
    let menus_rs = zakuro_src.join("menus.rs");
    if menus_rs.exists() {
        let mut src = read_lf(&menus_rs).map_err(|e| e.to_string())?;
        if src.contains("BLUEORB_WIDE_CONSOLE_MENU") && !src.contains("BLUEORB_LAUNCHER_UI_V3") {
            let _ = std::process::Command::new("git")
                .args(["-C", &zakuro_repo.to_string_lossy(), "checkout", "--", "crates/zakuro/src/menus.rs"])
                .status();
            src = read_lf(&menus_rs).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_WIDE_CONSOLE_MENU") {
            src = src.replace(
                "    CheatsFolder,\n}",
                "    CheatsFolder,\n    PickRomFile,\n    PickUpdateFile,\n    ClearUpdateFile,\n    CleanResiduals,\n    InstallToApplications,\n    ToggleDualWindows,\n    SetLayout(Screens),\n    SetTopShape(TopShape),\n    OpenMultiplayer,\n    JoinLanRoom(String),\n    SetInstallMode(crate::storage::InstallMode),\n    OpenDataDir,\n    ToggleCoopPreview,\n}",
            );
            src = src.replace(
                "    pub menu_open: bool,",
                "    pub menu_open: bool,\n    pub tab: u8,",
            );

            // Remplacement de `Menus::library` par l'Assistant Premier Lancement ultra-accessible
            let lib_start = "    /// the library, filling the window, waiting are the games waiting for their turn to recompile\n    pub fn library(";
            let game_start = "    /// what goes over a running game, the menu when it's open and the frame rate when asked for\n    #[allow(clippy::too_many_arguments)]\n    pub fn game(";
            let Some(i0) = src.find(lib_start) else {
                return Err("Impossible de localiser `Menus::library` dans `menus.rs`".into());
            };
            let Some(i1) = src.find(game_start) else {
                return Err("Impossible de localiser `Menus::game` dans `menus.rs`".into());
            };
            src.replace_range(i0..i1, ONBOARDING_LIBRARY_FN_RS);

            let old_game_fn = r#"    /// what goes over a running game, the menu when it's open and the frame rate when asked for
    #[allow(clippy::too_many_arguments)]
    pub fn game(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        program_id: Option<u64>,
        fps: Option<f32>,
        recompiled: bool,
        fast: bool,
        jobs: &[Job],
        waiting: usize,
        saved: Option<&str>,
    ) -> Vec<Action> {
        let mut actions = Vec::new();
        let ctx = ui.ctx().clone();
        if let Some((text, since)) = &self.toast {
            if since.elapsed() < std::time::Duration::from_millis(2500) {
                egui::Area::new(egui::Id::new("toast"))
                    .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, 8.0))
                    .interactable(false)
                    .show(&ctx, |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            ui.label(text);
                        });
                    });
                ctx.request_repaint();
            } else {
                self.toast = None;
            }
        }
        if fast {
            egui::Area::new(egui::Id::new("fast forward"))
                .anchor(egui::Align2::RIGHT_TOP, Vec2::new(-8.0, 8.0))
                .interactable(false)
                .show(&ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.label(RichText::new("» fast forward").monospace());
                    });
                });
        }
        if let Some(fps) = fps {
            // clicks go thru to the screen under it
            egui::Area::new(egui::Id::new("fps")).fixed_pos(egui::pos2(8.0, 8.0)).interactable(false).show(&ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.label(RichText::new(format!("{fps:.0} fps")).monospace());
                });
            });
        }
        if !self.menu_open {
            return actions;
        }
        egui::Window::new("Paused")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(&ctx, |ui| {
                ui.label(RichText::new(name).strong());
                ui.label(RichText::new(if recompiled { "running its recompiled code" } else { "interpreted" }).weak());
                ui.add_space(6.0);
                let wide = |ui: &mut egui::Ui, text: &str| ui.add_sized([200.0, 28.0], egui::Button::new(text)).clicked();
                if wide(ui, "Resume") {
                    actions.push(Action::Resume);
                }
                if wide(ui, "Reset") {
                    actions.push(Action::Reset);
                }
                if wide(ui, "Fullscreen") {
                    actions.push(Action::Fullscreen);
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut self.slot).range(1..=9).prefix("Slot "));
                    ui.label(RichText::new(saved.unwrap_or("empty")).weak());
                });
                ui.horizontal(|ui| {
                    if ui.add_sized([98.0, 28.0], egui::Button::new("Save state")).on_hover_text("F5 saves to this slot while playing.").clicked() {
                        actions.push(Action::SaveState);
                    }
                    if ui
                        .add_enabled(saved.is_some(), egui::Button::new("Load state").min_size(Vec2::new(98.0, 28.0)))
                        .on_hover_text("F8 loads this slot while playing.")
                        .clicked()
                    {
                        actions.push(Action::LoadState);
                    }
                });
                ui.add_space(4.0);
                if wide(ui, "Settings") {
                    self.settings_open = true;
                }
                if let Some(program_id) = program_id.filter(|_| wide(ui, "Settings for this game")) {
                    self.game_settings = Some((program_id, name.to_owned()));
                }
                if wide(ui, "Cheats") {
                    self.cheats_open = true;
                }
                if wide(ui, "Multiplayer") {
                    self.multiplayer_open = true;
                }
                if ui
                    .add_sized([200.0, 28.0], egui::Button::new("Show the camera a picture"))
                    .on_hover_text("Pick a picture for the console's cameras to see, a QR code's say, in place of the computer's camera.")
                    .clicked()
                {
                    actions.push(Action::ChooseCameraPicture);
                }
                if wide(ui, "Copy info for a report") {
                    actions.push(Action::CopyReport);
                }
                if wide(ui, "Back to the library") {
                    actions.push(Action::Library);
                }
                if wide(ui, "Quit") {
                    actions.push(Action::Quit);
                }
                for job in jobs.iter().filter(|job| !job.stage().finished()) {
                    ui.separator();
                    ui.label(&job.name);
                    progress(ui, job);
                }
                if waiting > 0 {
                    ui.label(RichText::new(format!("{waiting} more waiting to recompile")).weak());
                }
            });
        actions
    }"#;

            if !src.contains(old_game_fn) {
                return Err("Impossible de localiser le corps de `Menus::game` dans `menus.rs`".into());
            }
            src = src.replace(old_game_fn, WIDE_CONSOLE_GAME_MENU_RS);
            src.push_str(WIDE_CONSOLE_WIDGET_HELPERS_RS);
            fs::write(&menus_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_COOP_ACTIONS_V2") {
            src = src.replace(
                "    ToggleCoopPreview,\n}",
                "    // BLUEORB_COOP_ACTIONS_V2\n    ToggleCoopPreview,\n    SetCoopLeader(zakuro_core::room::Mac),\n    TeleportToLeader,\n}",
            );
            fs::write(&menus_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("DeleteCheat(usize)") {
            src = src.replace(
                "    AddCheat(String, String),",
                "    AddCheat(String, String),\n    DeleteCheat(usize),",
            );
            fs::write(&menus_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_UPDATER_UI_V1") {
            src = src.replace(
                "    TeleportToLeader,\n}",
                "    // BLUEORB_UPDATER_UI_V1\n    TeleportToLeader,\n    CheckUpdates,\n    InstallUpdate,\n}",
            );
            src = src.replace(
                "    pub room_password: String,",
                "    pub room_password: String,\n    pub update_status: crate::updater::UpdateStatus,",
            );
            src = src.replace(
                "                        if show_install_apps && launcher_glass_button(ui, \"Install to /Applications\", true) {\n                            actions.push(Action::InstallToApplications);\n                        }\n                    });",
                "                        if show_install_apps && launcher_glass_button(ui, \"Install to /Applications\", true) {\n                            actions.push(Action::InstallToApplications);\n                        }\n                        if let Some(upd_act) = crate::updater::draw_launcher_update_bar(ui, &self.update_status) {\n                            actions.push(upd_act);\n                        }\n                    });",
            );
            src = src.replace(
                "                if console_secondary_button(ui, width, 32.0, \"Clean Residual Build Files…\", true) {\n                    actions.push(Action::CleanResiduals);\n                }",
                "                if console_secondary_button(ui, width, 32.0, \"Clean Residual Build Files…\", true) {\n                    actions.push(Action::CleanResiduals);\n                }\n                ui.add_space(10.0);\n                console_card(ui, width, |ui, _| {\n                    actions.extend(crate::updater::draw_pause_update_section(ui, &self.update_status, &mut settings.auto_update));\n                });",
            );
            fs::write(&menus_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_DISCORD_UI_V1") {
            src = src.replace(
                "    pub update_status: crate::updater::UpdateStatus,",
                "    // BLUEORB_DISCORD_UI_V1\n    pub update_status: crate::updater::UpdateStatus,\n    pub discord_state: crate::discord::RpcConnectionState,",
            );
            src = src.replace(
                "                console_card(ui, width, |ui, _| {\n                    actions.extend(crate::updater::draw_pause_update_section(ui, &self.update_status, &mut settings.auto_update));\n                });",
                "                console_card(ui, width, |ui, _| {\n                    actions.extend(crate::updater::draw_pause_update_section(ui, &self.update_status, &mut settings.auto_update));\n                });\n                ui.add_space(10.0);\n                console_card(ui, width, |ui, _| {\n                    crate::discord::draw_discord_rpc_section(ui, &mut settings.discord_rpc, &mut settings.discord_client_id, self.discord_state);\n                });\n                ui.add_space(10.0);\n                console_card(ui, width, |ui, cw| {\n                    ui.label(RichText::new(\"Recompilation Mods (ORAS)\").size(14.5).strong().color(Color32::from_rgb(236, 240, 248)));\n                    ui.add_space(6.0);\n                    console_toggle_row(\n                        ui,\n                        cw,\n                        \"Include Omega Ruby Pokémon\",\n                        \"Mixes Omega Ruby exclusives (Seedot, Mawile, Zangoose, Solrock, etc.) into Alpha Sapphire wild encounters.\",\n                        &mut settings.oras_include_omega_ruby,\n                    );\n                    ui.add_space(4.0);\n                    console_toggle_row(\n                        ui,\n                        cw,\n                        \"Trade Evolutions -> Level Up\",\n                        \"Replaces trade evolutions (Alakazam, Gengar, Scizor, etc.) with Level Up (Lv. 36 / Lv. 30).\",\n                        &mut settings.oras_level_trade_evos,\n                    );\n                });",
            );
            fs::write(&menus_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("fast_forward_seg") {
            src = src.replace(
                "                    if own.frame_interpolation.is_some() {\n                        own.frame_interpolation = Some(settings.frame_interpolation);\n                    }",
                "                    if own.frame_interpolation.is_some() {\n                        own.frame_interpolation = Some(settings.frame_interpolation);\n                    }\n                    if own.fast_forward_speed.is_some() {\n                        own.fast_forward_speed = Some(settings.fast_forward_speed);\n                    }",
            );
            src = src.replace(
                "                    console_toggle_row(\n                        ui,\n                        cw,\n                        \"Frame Interpolation (60 Hz)\",\n                        \"Interpolates slow camera motion between 30 FPS frames.\",\n                        &mut settings.frame_interpolation,\n                    );",
                "                    console_toggle_row(\n                        ui,\n                        cw,\n                        \"Frame Interpolation (60 Hz)\",\n                        \"Interpolates slow camera motion between 30 FPS frames.\",\n                        &mut settings.frame_interpolation,\n                    );\n\n                    ui.add_space(8.0);\n                    ui.separator();\n                    ui.add_space(6.0);\n                    ui.label(RichText::new(\"Fast Forward Max Speed (Tab)\").size(13.5).strong().color(Color32::from_rgb(232, 232, 238)));\n                    ui.add_space(6.0);\n                    let ff_opts = [\n                        (2u32, \"2x\"),\n                        (3, \"3x (Default)\"),\n                        (4, \"4x\"),\n                        (6, \"6x\"),\n                    ];\n                    if let Some(ff) = console_segmented(ui, cw, 32.0, settings.fast_forward_speed.clamp(2, 6), &ff_opts, \"fast_forward_seg\") {\n                        settings.fast_forward_speed = ff;\n                    }",
            );
            fs::write(&menus_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_MULTI_NO_PAUSE_V1") {
            src = src.replace(
                "    TeleportToLeader,\n",
                "    // BLUEORB_MULTI_NO_PAUSE_V1\n    TeleportToLeader,\n    TeleportToPeer(zakuro_core::room::Mac),\n",
            );
            src = src.replace(
                "                    if console_secondary_button(ui, half, 32.0, \"Multiplayer & Co-op (F4)\", true) {\n                        self.multiplayer_open = true;\n                    }",
                "                    if console_secondary_button(ui, half, 32.0, \"Multiplayer & Co-op (F4)\", true) {\n                        self.multiplayer_open = true;\n                        self.menu_open = false;\n                    }",
            );
            fs::write(&menus_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_MAC_HINTS_V1") {
            src = src.replace(
                "// BLUEORB_MULTI_NO_PAUSE_V1",
                "// BLUEORB_MULTI_NO_PAUSE_V1\n    // BLUEORB_MAC_HINTS_V1",
            );
            src = src.replace(
                "                        launcher_key_hint(ui, \"F4\", \"Multiplayer\");\n                        launcher_key_hint(ui, \"F6\", \"Ultrawide\");\n                        launcher_key_hint(ui, \"F7\", \"Dual Screen\");\n                        launcher_key_hint(ui, \"F11\", \"Fullscreen\");",
                "                        launcher_key_hint(ui, if cfg!(target_os = \"macos\") { \"⌘4\" } else { \"F4\" }, \"Multiplayer\");\n                        launcher_key_hint(ui, if cfg!(target_os = \"macos\") { \"⌘6\" } else { \"F6\" }, \"Ultrawide\");\n                        launcher_key_hint(ui, if cfg!(target_os = \"macos\") { \"⌘7\" } else { \"F7\" }, \"Dual Screen\");\n                        launcher_key_hint(ui, if cfg!(target_os = \"macos\") { \"⌘⇧F\" } else { \"F11\" }, \"Fullscreen\");",
            );
            src = src.replace(
                "(Screens::SeparateWindows, \"Dual Window (F7)\", \"Detach touch screen into its own window\", 3),",
                "(Screens::SeparateWindows, if cfg!(target_os = \"macos\") { \"Dual Window (⌘7)\" } else { \"Dual Window (F7)\" }, \"Detach touch screen into its own window\", 3),",
            );
            src = src.replace(
                "console_secondary_button(ui, half, 32.0, \"Multiplayer & Co-op (F4)\", true)",
                "console_secondary_button(ui, half, 32.0, if cfg!(target_os = \"macos\") { \"Multiplayer & Co-op (⌘4)\" } else { \"Multiplayer & Co-op (F4)\" }, true)",
            );
            fs::write(&menus_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_NATIVE_NPC_V1") {
            src = src.replace(
                "    TeleportToPeer(zakuro_core::room::Mac),\n",
                "    // BLUEORB_NATIVE_NPC_V1\n    TeleportToPeer(zakuro_core::room::Mac),\n    ToggleNativeNpcSync,\n    ForceRecompileRom(PathBuf),\n    LaunchWithoutRecompile(PathBuf),\n",
            );
            fs::write(&menus_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_HOTKEYS_V1") {
            src = src.replace(
                "    // BLUEORB_NATIVE_NPC_V1",
                "    // BLUEORB_NATIVE_NPC_V1\n    // BLUEORB_HOTKEYS_V1",
            );
            src = src.replace(
                "    pub rebinding_pad: Option<usize>,",
                "    pub rebinding_pad: Option<usize>,\n    pub rebinding_hotkey: Option<usize>,",
            );
            src = src.replace(
                "                        settings.pad = PadButtons::default();\n                        self.rebinding = None;\n                        self.rebinding_pad = None;\n                    }",
                "                        settings.pad = PadButtons::default();\n                        settings.hotkeys = crate::settings::Hotkeys::default();\n                        self.rebinding = None;\n                        self.rebinding_pad = None;\n                        self.rebinding_hotkey = None;\n                    }",
            );
            let card = r#"                ui.add_space(12.0);

                console_card(ui, width, |ui, cw| {
                    ui.label(RichText::new("Shortcuts").size(14.0).strong().color(Color32::from_rgb(236, 236, 240)));
                    ui.add_space(6.0);
                    for (i, (hname, key)) in settings.hotkeys.all_mut().into_iter().enumerate() {
                        let waiting_this = self.rebinding_hotkey == Some(i);
                        let badge = if waiting_this { "Press key…".to_owned() } else { key_name(*key) };
                        if console_binding_row(ui, cw, hname, &badge, waiting_this) {
                            self.rebinding_hotkey = Some(i);
                            self.rebinding = None;
                            self.rebinding_pad = None;
                        }
                    }
                    ui.label(RichText::new("On Mac, Cmd/Ctrl + 4, 6, 7, Shift+F and P also work. Esc cancels.").size(11.0).weak());
                });
            }

            _ => {
                // TAB 4: SYSTEM & CHEATS"#;
            src = src.replace(
                "            }\n\n            _ => {\n                // TAB 4: SYSTEM & CHEATS",
                card,
            );
            let grid = r#"                ui.label(RichText::new("Shortcuts").strong());
                egui::Grid::new("hotkeys").num_columns(4).spacing([12.0, 4.0]).show(ui, |ui| {
                    for (i, (name, key)) in settings.hotkeys.all_mut().into_iter().enumerate() {
                        ui.label(name);
                        let text = if self.rebinding_hotkey == Some(i) { "press a key…".to_owned() } else { key_name(*key) };
                        if ui.add_sized([110.0, 20.0], egui::Button::new(text)).clicked() {
                            self.rebinding_hotkey = Some(i);
                            self.rebinding = None;
                            self.rebinding_pad = None;
                        }
                        if i % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });
                if ui.button("Default shortcuts").clicked() {
                    settings.hotkeys = crate::settings::Hotkeys::default();
                    self.rebinding_hotkey = None;
                }
                ui.label(RichText::new("Drag with the right mouse button to tilt the console, for games that use the motion sensors.").weak());"#;
            src = src.replace(
                "                ui.label(RichText::new(\"Drag with the right mouse button to tilt the console, for games that use the motion sensors.\").weak());",
                grid,
            );
            fs::write(&menus_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_NO_MULTI_V1") {
            src = src.replace("    // BLUEORB_HOTKEYS_V1", "    // BLUEORB_HOTKEYS_V1\n    // BLUEORB_NO_MULTI_V1");
            src = src.replace(
                "                    if console_secondary_button(ui, half, 32.0, if cfg!(target_os = \"macos\") { \"Multiplayer & Co-op (⌘4)\" } else { \"Multiplayer & Co-op (F4)\" }, true) {\n                        self.multiplayer_open = true;\n                        self.menu_open = false;\n                    }\n",
                "",
            );
            src = src.replace(
                "                        launcher_key_hint(ui, if cfg!(target_os = \"macos\") { \"⌘4\" } else { \"F4\" }, \"Multiplayer\");\n",
                "",
            );
            src = src.replace(
                "                        if ui.add_sized([110.0, 20.0], egui::Button::new(text)).clicked() {\n                            self.rebinding = Some(i);\n                            self.rebinding_pad = None;\n                        }",
                "                        if ui.add_sized([110.0, 20.0], egui::Button::new(text)).clicked() {\n                            self.rebinding = Some(i);\n                            self.rebinding_pad = None;\n                            self.rebinding_hotkey = None;\n                        }",
            );
            src = src.replace(
                "                        if ui.add_sized([110.0, 20.0], egui::Button::new(text)).clicked() {\n                            self.rebinding_pad = Some(i);\n                            self.rebinding = None;\n                        }",
                "                        if ui.add_sized([110.0, 20.0], egui::Button::new(text)).clicked() {\n                            self.rebinding_pad = Some(i);\n                            self.rebinding = None;\n                            self.rebinding_hotkey = None;\n                        }",
            );
            fs::write(&menus_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_CONTROLLER_UI_V2") {
            src = format!("#![allow(dead_code, unused_imports)]\n{src}");
            src = src.replace(
                "    pub discord_state: crate::discord::RpcConnectionState,",
                "    // BLUEORB_CONTROLLER_UI_V2\n    pub discord_state: crate::discord::RpcConnectionState,\n    pub settings_tab: u8,\n    pub feedback_open: bool,\n    pub feedback_copied_at: Option<std::time::Instant>,\n    pub mods_open: bool,\n    pub mods: crate::mods::ModsRuntime,\n    pub install_loc_open: bool,\n    pub install_loc_choice: u8,\n    pub install_loc_custom: Option<PathBuf>,\n    pub recompile_prompt: Option<(u64, PathBuf)>,\n    pub connected_controllers: Vec<crate::controller_ui::ConnectedController>,\n    pub controller_ui: crate::controller_ui::ControllerUiState,",
            );
            if let (Some(gstart), Some(gend)) = (
                src.find("    pub fn game(\n"),
                src.find("    /// the cheats window over a game, when open"),
            ) {
                let new_game_menu = r#"    pub fn game(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        program_id: Option<u64>,
        fps: Option<f32>,
        recompiled: bool,
        fast: bool,
        jobs: &[Job],
        waiting: usize,
        saved: Option<&str>,
        settings: &mut Settings,
        cheats: Option<&[(String, bool, String, bool)]>,
        active_layout: Screens,
        active_top_shape: TopShape,
    ) -> Vec<Action> {
        let mut actions = Vec::new();
        let before_settings = settings.clone();
        let ctx = ui.ctx().clone();

        let hud_frame = || {
            egui::Frame::NONE
                .fill(crate::controller_ui::GLASS_FILL)
                .stroke(egui::Stroke::new(1.0, crate::controller_ui::GLASS_BORDER))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(10, 5))
        };

        if let Some((text, since)) = &self.toast {
            if since.elapsed() < std::time::Duration::from_millis(2200) {
                egui::Area::new(egui::Id::new("toast"))
                    .order(egui::Order::Foreground)
                    .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, 12.0))
                    .interactable(false)
                    .show(&ctx, |ui| {
                        hud_frame().show(ui, |ui| {
                            ui.label(RichText::new(text).size(12.5).color(crate::controller_ui::TEXT_PRIMARY));
                        });
                    });
                ctx.request_repaint();
            } else {
                self.toast = None;
            }
        }
        if fast && !self.menu_open {
            egui::Area::new(egui::Id::new("fast forward"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::RIGHT_TOP, Vec2::new(-10.0, 10.0))
                .interactable(false)
                .show(&ctx, |ui| {
                    hud_frame().show(ui, |ui| {
                        ui.label(RichText::new("Fast Forward").size(12.0).monospace().color(crate::controller_ui::ACCENT_CYAN));
                    });
                });
        }
        if let Some(fps) = fps.filter(|_| !self.menu_open) {
            egui::Area::new(egui::Id::new("fps"))
                .order(egui::Order::Foreground)
                .fixed_pos(egui::pos2(10.0, 10.0))
                .interactable(false)
                .show(&ctx, |ui| {
                    hud_frame().show(ui, |ui| {
                        ui.label(RichText::new(format!("{fps:.0} FPS")).size(12.0).monospace().color(crate::controller_ui::TEXT_PRIMARY));
                    });
                });
        }
        if !self.menu_open {
            return actions;
        }

        let full = ctx.content_rect();
        egui::Area::new(egui::Id::new("pause_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(full.min)
            .interactable(true)
            .show(&ctx, |ui| {
                let (r, _) = ui.allocate_exact_size(full.size(), egui::Sense::click());
                ui.painter().rect_filled(r, egui::CornerRadius::ZERO, crate::controller_ui::SCRIM);
            });

        let panel_w = (full.width() - 36.0).clamp(360.0, 960.0);
        let panel_h = (full.height() - 32.0).clamp(280.0, 660.0);
        egui::Area::new(egui::Id::new("blueorb_pause_sheet"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(&ctx, |ui| {
                ui.set_min_size(Vec2::new(panel_w, panel_h));
                ui.set_max_size(Vec2::new(panel_w, panel_h));
                let sheet_rect = egui::Rect::from_min_size(ui.max_rect().min, Vec2::new(panel_w, panel_h));
                crate::controller_ui::paint_sapphire_backdrop(ui.painter(), sheet_rect, 10);

                egui::Frame::NONE.inner_margin(egui::Margin { left: 20, right: 20, top: 13, bottom: 16 }).show(ui, |ui| {
                    let inner_w = (panel_w - 40.0).max(300.0);
                    ui.set_min_width(inner_w);
                    ui.set_max_width(inner_w);

                    // ORAS Header Bar
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(name).size(17.5).strong().color(Color32::WHITE));
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(if recompiled { "NATIVE AOT" } else { "INTERPRETER" })
                                .size(10.5)
                                .monospace()
                                .color(Color32::from_rgb(196, 224, 255)),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if crate::controller_ui::primary_button(ui, 88.0, 30.0, "Resume") {
                                actions.push(Action::Resume);
                            }
                            ui.add_space(8.0);
                            if crate::controller_ui::secondary_button(ui, 84.0, 30.0, "Feedback", true) {
                                self.feedback_open = true;
                            }
                            ui.add_space(8.0);
                            let count = self.connected_controllers.len();
                            let status = if count == 0 { "Generic Pad".to_owned() } else { format!("{count} Connected") };
                            ui.label(RichText::new(status).size(11.5).color(Color32::from_rgb(208, 228, 250)));
                        });
                    });
                    ui.add_space(20.0);
                    let tabs = [(0u8, "Game"), (1, "Video"), (2, "Audio"), (3, "Controllers"), (4, "Cheats"), (5, "General")];
                    if let Some(t) = crate::controller_ui::segmented_pill(ui, inner_w, 32.0, self.tab, &tabs, "pause_nav_tabs") {
                        self.tab = t;
                    }
                    ui.add_space(14.0);

                    let scroll_h = (panel_h - 116.0).max(160.0);
                    let mut effective = settings.for_game(program_id);
                    let before_effective = effective.clone();
                    egui::ScrollArea::vertical()
                        .id_salt("blueorb_pause_scroll")
                        .max_height(scroll_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let body_w = (ui.available_width() - 8.0).max(280.0);
                            match self.tab {
                                0 => crate::controller_ui::draw_game_pause_tab(
                                    ui,
                                    body_w,
                                    program_id,
                                    jobs,
                                    waiting,
                                    saved,
                                    &mut self.slot,
                                    cheats,
                                    active_layout,
                                    active_top_shape,
                                    &mut actions,
                                ),
                                1 => crate::controller_ui::draw_video_tab(
                                    ui,
                                    body_w,
                                    &mut effective,
                                    active_layout,
                                    active_top_shape,
                                    true,
                                    cheats,
                                    &mut actions,
                                ),
                                2 => crate::controller_ui::draw_audio_tab(ui, body_w, &mut effective),
                                3 => crate::controller_ui::draw_controllers_tab(
                                    ui,
                                    body_w,
                                    &self.connected_controllers,
                                    &mut self.controller_ui,
                                    &mut effective,
                                    &mut self.rebinding,
                                    &mut self.rebinding_pad,
                                    &mut self.rebinding_hotkey,
                                    key_name,
                                ),
                                4 => {
                                    self.cheats_open = false;
                                    crate::controller_ui::draw_cheats_tab(
                                        ui,
                                        body_w,
                                        cheats,
                                        &mut self.cheat_name,
                                        &mut self.cheat_code,
                                        &mut actions,
                                    );
                                }
                                _ => crate::controller_ui::draw_general_tab(
                                    ui,
                                    body_w,
                                    &mut effective,
                                    &self.update_status,
                                    self.discord_state,
                                    &mut actions,
                                ),
                            }
                            ui.add_space(8.0);
                        });

                    if effective != before_effective {
                        if let Some(pid) = program_id {
                            // Save per-game video/language/engine overrides strictly to this title's profile
                            let own = settings.per_game.entry(game_key(pid)).or_default();
                            if effective.resolution != before_effective.resolution {
                                own.resolution = Some(effective.resolution);
                            }
                            if effective.hardware_rasterizer != before_effective.hardware_rasterizer {
                                own.hardware_rasterizer = Some(effective.hardware_rasterizer);
                            }
                            if effective.texture_packs != before_effective.texture_packs {
                                own.texture_packs = Some(effective.texture_packs);
                            }
                            if effective.frame_interpolation != before_effective.frame_interpolation {
                                own.frame_interpolation = Some(effective.frame_interpolation);
                            }
                            if effective.fast_forward_speed != before_effective.fast_forward_speed {
                                own.fast_forward_speed = Some(effective.fast_forward_speed);
                            }
                            if effective.scale != before_effective.scale {
                                own.scale = Some(effective.scale);
                            }
                            if effective.layout != before_effective.layout {
                                own.layout = Some(effective.layout);
                            }
                            if effective.orientation != before_effective.orientation {
                                own.orientation = Some(effective.orientation);
                            }
                            if effective.filter != before_effective.filter {
                                own.filter = Some(effective.filter);
                            }
                            if effective.integer_scale != before_effective.integer_scale {
                                own.integer_scale = Some(effective.integer_scale);
                            }
                            if effective.top_shape != before_effective.top_shape {
                                own.top_shape = Some(effective.top_shape);
                            }
                            if effective.stereo != before_effective.stereo {
                                own.stereo = Some(effective.stereo);
                            }
                            if effective.depth_3d != before_effective.depth_3d {
                                own.depth_3d = Some(effective.depth_3d);
                            }
                            if effective.language != before_effective.language {
                                own.language = Some(effective.language);
                            }
                            if effective.recompiled != before_effective.recompiled {
                                own.recompiled = Some(effective.recompiled);
                            }
                        }
                        // Propagate shared hardware/UI settings back to global settings
                        settings.renderer = effective.renderer;
                        settings.swap_eyes = effective.swap_eyes;
                        settings.volume = effective.volume;
                        settings.mute = effective.mute;
                        settings.show_fps = effective.show_fps;
                        settings.camera = effective.camera;
                        settings.camera_picture = effective.camera_picture;
                        settings.microphone = effective.microphone;
                        settings.keys = effective.keys;
                        settings.pad = effective.pad;
                        settings.hotkeys = effective.hotkeys;
                        settings.stick_deadzone = effective.stick_deadzone;
                        settings.vibration_enabled = effective.vibration_enabled;
                        settings.vibration_intensity = effective.vibration_intensity;
                        settings.glyph_style = effective.glyph_style;
                        settings.controller_profile = effective.controller_profile;
                        settings.controller_model_override = effective.controller_model_override;
                        settings.active_controller_id = effective.active_controller_id;
                        settings.auto_update = effective.auto_update;
                        settings.discord_rpc = effective.discord_rpc;
                        settings.discord_client_id = effective.discord_client_id;
                        settings.oras_include_omega_ruby = effective.oras_include_omega_ruby;
                        settings.oras_level_trade_evos = effective.oras_level_trade_evos;
                        actions.push(Action::Settings);
                    }
                });
            });

        let _ = before_settings;
        crate::controller_ui::draw_feedback_modal(&ctx, &mut self.feedback_open, &mut self.feedback_copied_at);
        let data_dir = crate::storage::active_data_dir().unwrap_or_else(|| std::path::PathBuf::from("BlueOrbData"));
        let active_tid = program_id.unwrap_or_else(|| crate::launcher_ui::active_selected_title(settings));
        let active_spec = crate::launcher_ui::spec_for_title(active_tid);
        crate::controller_ui::draw_mods_modal(
            &ctx,
            &mut self.mods_open,
            &mut self.mods,
            &data_dir,
            active_tid,
            active_spec.full_name,
            active_spec.gamebanana_id,
        );
        actions
    }

"#;
                src.replace_range(gstart..gend, new_game_menu);
            } else {
                return Err("Impossible de localiser pub fn game() dans menus.rs".to_owned());
            }
            if let (Some(start), Some(end)) = (
                src.find("    pub fn settings(&mut self, ctx: &egui::Context, settings: &mut Settings, own: bool) -> Vec<Action> {"),
                src.find("    /// the window of what a game has of its own, when open"),
            ) {
                let new_settings = r#"    pub fn settings(&mut self, ctx: &egui::Context, settings: &mut Settings, own: bool) -> Vec<Action> {
        let mut actions = Vec::new();
        if !self.settings_open {
            return actions;
        }
        let before = settings.clone();
        let mut close_requested = false;
        let screen = ctx.content_rect();
        let win_w = (screen.width() - 28.0).clamp(320.0, 960.0);
        let win_h = (screen.height() - 24.0).clamp(240.0, 640.0);

        egui::Area::new(egui::Id::new("settings_scrim"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .interactable(true)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(r, egui::CornerRadius::ZERO, crate::controller_ui::SCRIM);
                if resp.clicked() && self.rebinding.is_none() && self.rebinding_pad.is_none() && self.rebinding_hotkey.is_none() {
                    close_requested = true;
                }
            });

        egui::Area::new(egui::Id::new("settings"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_min_size(Vec2::new(win_w, win_h));
                ui.set_max_size(Vec2::new(win_w, win_h));
                let panel_rect = egui::Rect::from_min_size(ui.max_rect().min, Vec2::new(win_w, win_h));
                crate::controller_ui::paint_sapphire_backdrop(ui.painter(), panel_rect, 10);

                egui::Frame::NONE.inner_margin(egui::Margin { left: 18, right: 18, top: 12, bottom: 16 }).show(ui, |ui| {
                    let inner_w = (win_w - 36.0).max(280.0);
                    ui.set_min_width(inner_w);
                    ui.set_max_width(inner_w);

                    // Launcher App Settings Navigation Bar (App & Artwork + Controllers; in-game settings are per-game!)
                    if self.settings_tab != 0 && self.settings_tab != 3 {
                        self.settings_tab = 0;
                    }
                    let fr = settings.app_language == 1;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(if fr { "Paramètres BlueOrb" } else { "App Settings" })
                                .size(18.5)
                                .strong()
                                .color(Color32::WHITE),
                        );
                        ui.add_space(14.0);
                        let tabs = [
                            (0u8, if fr { "App & Jaquettes" } else { "App & Artwork" }),
                            (3u8, if fr { "Manettes" } else { "Controllers" }),
                        ];
                        let pill_w = (inner_w - 280.0).clamp(200.0, 320.0);
                        if let Some(t) = crate::controller_ui::segmented_pill(ui, pill_w, 32.0, self.settings_tab, &tabs, "top_settings_tabs") {
                            self.settings_tab = t;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if crate::controller_ui::secondary_button(ui, 72.0, 30.0, if fr { "Fermer" } else { "Done" }, true) {
                                close_requested = true;
                            }
                            ui.add_space(10.0);
                            let count = self.connected_controllers.len();
                            let status = if count == 0 { "Generic Pad".to_owned() } else { format!("{count} Connected") };
                            ui.label(RichText::new(status).size(11.5).color(Color32::from_rgb(208, 228, 250)));
                        });
                    });
                    if own {
                        ui.add_space(4.0);
                        ui.label(RichText::new("Per-game overrides are active for the running title.").size(11.5).color(crate::controller_ui::TEXT_SECONDARY));
                    }
                    ui.add_space(20.0);

                    let scroll_h = (win_h - 86.0).max(120.0);
                    egui::ScrollArea::vertical()
                        .id_salt("blueorb_settings_scroll")
                        .max_height(scroll_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let width = (ui.available_width() - 8.0).max(260.0);
                            match self.settings_tab {
                                0 => crate::controller_ui::draw_app_settings_tab(
                                    ui,
                                    width,
                                    settings,
                                    &self.update_status,
                                    self.discord_state,
                                    &mut actions,
                                ),
                                1 => crate::controller_ui::draw_video_tab(
                                    ui,
                                    width,
                                    settings,
                                    settings.layout,
                                    settings.top_shape,
                                    false,
                                    None,
                                    &mut actions,
                                ),
                                2 => crate::controller_ui::draw_audio_tab(ui, width, settings),
                                _ => crate::controller_ui::draw_controllers_tab(
                                    ui,
                                    width,
                                    &self.connected_controllers,
                                    &mut self.controller_ui,
                                    settings,
                                    &mut self.rebinding,
                                    &mut self.rebinding_pad,
                                    &mut self.rebinding_hotkey,
                                    key_name,
                                ),
                            }
                            ui.add_space(6.0);
                        });
                });
            });
        self.settings_open = !close_requested;
        if !self.settings_open {
            self.rebinding = None;
            self.rebinding_pad = None;
            self.rebinding_hotkey = None;
        }
        if *settings != before {
            // Keep Alpha Sapphire & Omega Ruby per-game overrides in sync when user changes main Settings
            for pid in [crate::rom_mods::AS_TITLE_ID, crate::rom_mods::OR_TITLE_ID] {
                if let Some(own) = settings.per_game.get_mut(&game_key(pid)) {
                    if settings.resolution != before.resolution && own.resolution.is_some() {
                        own.resolution = Some(settings.resolution);
                    }
                    if settings.language != before.language {
                        own.language = Some(settings.language);
                    }
                    if settings.frame_interpolation != before.frame_interpolation && own.frame_interpolation.is_some() {
                        own.frame_interpolation = Some(settings.frame_interpolation);
                    }
                    if settings.fast_forward_speed != before.fast_forward_speed && own.fast_forward_speed.is_some() {
                        own.fast_forward_speed = Some(settings.fast_forward_speed);
                    }
                    if settings.scale != before.scale && own.scale.is_some() {
                        own.scale = Some(settings.scale);
                    }
                    if settings.filter != before.filter && own.filter.is_some() {
                        own.filter = Some(settings.filter);
                    }
                    if settings.integer_scale != before.integer_scale && own.integer_scale.is_some() {
                        own.integer_scale = Some(settings.integer_scale);
                    }
                    if settings.hardware_rasterizer != before.hardware_rasterizer && own.hardware_rasterizer.is_some() {
                        own.hardware_rasterizer = Some(settings.hardware_rasterizer);
                    }
                    if settings.texture_packs != before.texture_packs && own.texture_packs.is_some() {
                        own.texture_packs = Some(settings.texture_packs);
                    }
                }
            }
            actions.push(Action::Settings);
        }
        actions
    }

"#;
                src.replace_range(start..end, new_settings);
            }
            fs::write(&menus_rs, src).map_err(|e| e.to_string())?;
        }
    }

    // 4f. `present.rs`
    let present_rs = zakuro_src.join("present.rs");
    if present_rs.exists() {
        let mut src = read_lf(&present_rs).map_err(|e| e.to_string())?;
        let sec_fn_resilient = r#"    pub fn create_secondary(
        event_loop: &ActiveEventLoop,
        attributes: WindowAttributes,
        shared: Option<std::sync::Arc<SharedDevice>>,
    ) -> Result<(Window, Backend), String> {
        // BLUEORB_DUAL_WIN_PRESENT_V1
        if let Some(shared_dev) = shared {
            let vk_attempt = event_loop
                .create_window(attributes.clone())
                .map_err(|e| e.to_string())
                .and_then(|window| {
                    let size = window.inner_size();
                    match VulkanPresenter::new_secondary(&window, (size.width.max(1), size.height.max(1)), shared_dev) {
                        Ok(mut presenter) => {
                            presenter.set_layout(ScreenLayout::BottomOnly);
                            Ok((window, Backend::Vulkan(presenter)))
                        }
                        Err(e) => Err(e.to_string()),
                    }
                });
            match vk_attempt {
                Ok(res) => return Ok(res),
                Err(vk_err) => {
                    log::warn!("secondary Vulkan window failed ({vk_err}), falling back to OpenGL");
                }
            }
        }
        let (window, mut backend) = create_opengl(event_loop, attributes.clone())
            .or_else(|gl_err| {
                log::warn!("secondary OpenGL window failed ({gl_err}), trying standalone Vulkan");
                create_vulkan(event_loop, attributes)
            })?;
        backend.set_layout(ScreenLayout::BottomOnly);
        Ok((window, backend))
    }

    pub fn shares_vulkan_device(&self) -> bool {
        matches!(self, Backend::Vulkan(p) if p.shared_device().is_some())
    }

    pub fn create("#;
        let mut changed = false;
        if !src.contains("pub fn create_secondary(") {
            src = src.replace("    pub fn create(", sec_fn_resilient);
            changed = true;
        }
        if !src.contains("BLUEORB_DUAL_WIN_PRESENT_V1") {
            let old_sec_fn = r#"    pub fn create_secondary(
        event_loop: &ActiveEventLoop,
        attributes: WindowAttributes,
        shared: Option<std::sync::Arc<SharedDevice>>,
    ) -> Result<(Window, Backend), String> {
        if let Some(shared_dev) = shared {
            let window = event_loop.create_window(attributes).map_err(|e| e.to_string())?;
            let size = window.inner_size();
            let mut presenter = VulkanPresenter::new_secondary(&window, (size.width.max(1), size.height.max(1)), shared_dev)
                .map_err(|e| e.to_string())?;
            presenter.set_layout(ScreenLayout::BottomOnly);
            return Ok((window, Backend::Vulkan(presenter)));
        }
        let (window, mut backend) = create_opengl(event_loop, attributes)?;
        backend.set_layout(ScreenLayout::BottomOnly);
        Ok((window, backend))
    }

    pub fn create("#;
            if src.contains(old_sec_fn) {
                src = src.replace(old_sec_fn, sec_fn_resilient);
            }
            src = src.replace(
                "            Backend::OpenGl {\n                presenter,\n                context,\n                surface,\n            } => {\n                presenter.resize(width, height);",
                "            Backend::OpenGl {\n                presenter,\n                context,\n                surface,\n            } => {\n                let _ = context.make_current(surface);\n                presenter.resize(width, height);",
            );
            src = src.replace(
                "            Backend::OpenGl {\n                presenter,\n                context,\n                surface,\n            } => {\n                presenter.present(top, bottom, right, overlay)?;",
                "            Backend::OpenGl {\n                presenter,\n                context,\n                surface,\n            } => {\n                context.make_current(surface).map_err(|e| PresentError::Backend(e.to_string()))?;\n                presenter.present(top, bottom, right, overlay)?;",
            );
            changed = true;
        }
        if changed {
            fs::write(&present_rs, src).map_err(|e| e.to_string())?;
        }
    }

    // 4g. `lib.rs` : auto-boot si déjà recompilé, recompilation auto dès sélection/glisser-déposer de la ROM, puis lancement auto !
    let lib_rs = zakuro_src.join("lib.rs");
    if lib_rs.exists() {
        let mut src = read_lf(&lib_rs).map_err(|e| e.to_string())?;
        if !src.contains("bottom_window") {
            src = src.replace(
                "        layout: settings.layout,",
                "        layout: settings.layout,\n        last_combined_layout: if settings.layout == Screens::SeparateWindows { Screens::Stacked } else { settings.layout },",
            );
            src = src.replace(
                "        backend: None,\n        window: None,",
                "        backend: None,\n        window: None,\n        bottom_backend: None,\n        bottom_window: None,\n        bottom_cursor: (0.0, 0.0),\n        bottom_mouse_down: false,\n        f7_held: false,\n        last_f7_press: None,\n        last_dual_toggle: None,",
            );
            src = src.replace(
                "    backend: Option<Backend>,\n    window: Option<Window>,",
                "    backend: Option<Backend>,\n    window: Option<Window>,\n    bottom_backend: Option<Backend>,\n    bottom_window: Option<Window>,\n    bottom_cursor: (f32, f32),\n    bottom_mouse_down: bool,\n    f7_held: bool,\n    last_f7_press: Option<Instant>,\n    last_dual_toggle: Option<Instant>,",
            );
            src = src.replace(
                "    layout: Screens,",
                "    layout: Screens,\n    last_combined_layout: Screens,",
            );

            // Toujours activer le profil matériel New 3DS pour Pokémon Saphir Alpha
            src = src.replace(
                "            new3ds: self.options.new3ds,",
                "            new3ds: true,",
            );

            // Démarrage intelligent : si une ROM a déjà été configurée, lancer tout de suite le jeu (ou reprendre la recompilation)
            let start_needle = r#"        } else if let Some(rom) = self.options.rom.clone() {
            if let Err(error) = self.play(Path::new(&rom)) {
                eprintln!("zakuro: {error}");
                std::process::exit(1);
            }
        }"#;
            let start_rep = r#"        } else if let Some(rom) = self.options.rom.clone() {
            if let Err(error) = self.play(Path::new(&rom)) {
                eprintln!("zakuro: {error}");
                std::process::exit(1);
            }
        } else if let Some(rom) = self.settings.blueorb_rom.clone().filter(|p| p.is_file()) {
            self.accept_rom_file(rom, None);
        }"#;
            src = src.replace(start_needle, start_rep);

            let set_layout_needle = "    fn set_layout(&mut self, layout: Screens) {";
            let set_layout_rep = r#"    fn accept_rom_file(&mut self, path: PathBuf, expected_title: Option<u64>) {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        if matches!(ext.as_str(), "gb" | "gbc" | "gba" | "nds") {
            let Some(handheld_tid) = launcher_ui::identify_handheld_rom_strict(&path) else {
                self.menus.message = Some(
                    "Unsupported or invalid ROM!\n\nThis file does not match any supported Pokémon Game Boy, GBC, GBA, or Nintendo DS title.".to_owned()
                );
                return;
            };
            if let Some(exp) = expected_title {
                if exp != handheld_tid {
                    let det_spec = launcher_ui::spec_for_title(handheld_tid);
                    let exp_spec = launcher_ui::spec_for_title(exp);
                    self.menus.message = Some(format!(
                        "Wrong ROM selected!\n\nYou selected {} ({}), but the active game slot is {}.\n\nPlease pick the matching ROM or select {} first.",
                        det_spec.full_name, det_spec.generation, exp_spec.full_name, det_spec.full_name
                    ));
                    return;
                }
            }
            let tid_hex = format!("{handheld_tid:016X}");
            self.settings.selected_title_id = handheld_tid;
            self.settings.blueorb_rom = Some(path.clone());
            self.settings.blueorb_library_roms.insert(tid_hex, path);
            self.settings.save();
            return;
        }

        let title = match zakuro_fs::Title::load(&path) {
            Ok(t) => t,
            Err(err) => {
                let err_s = err.to_string();
                if err_s.to_ascii_lowercase().contains("encrypt") {
                    self.menus.message = Some(format!(
                        "Encrypted 3DS ROM detected!\n\nThis ROM is still encrypted ({err_s}).\nBlueOrb requires a decrypted .3ds / .cci / .cxi ROM dump.\n\nPlease decrypt your ROM first (e.g. with GodMode9 on your 3DS or Batch CIA 3DS Decryptor) and select the decrypted file."
                    ));
                } else {
                    self.menus.message = Some(format!(
                        "Could not open ROM ({err_s}).\n\nPlease select a valid Pokémon ROM (.gb, .gbc, .gba, .nds, or decrypted .3ds / .cci / .cxi)."
                    ));
                }
                return;
            }
        };
        let raw_program_id = title.program_id();
        let program_id = match raw_program_id {
            launcher_ui::TITLE_PSMD_EUR | launcher_ui::TITLE_PSMD_JPN => launcher_ui::TITLE_PSMD,
            other => other,
        };
        let Some(spec) = launcher_ui::POKEMON_3DS_GAMES
            .iter()
            .chain(launcher_ui::LAUNCHER_WIP_GAMES.iter())
            .find(|g| g.title_id == program_id)
        else {
            self.menus.message = Some(format!(
                "Unsupported 3DS ROM (Title ID {raw_program_id:016X}).\n\nBlueOrb supports Pokémon X, Y, Omega Ruby, Alpha Sapphire, Sun, Moon, Ultra Sun, Ultra Moon & Super Mystery Dungeon (.3ds)."
            ));
            return;
        };
        if spec.wip {
            self.menus.message = Some(format!(
                "{} ({program_id:016X}) is Work in Progress and not yet supported.",
                spec.full_name
            ));
            return;
        }
        if let Some(exp) = expected_title {
            if exp != program_id {
                let exp_spec = launcher_ui::spec_for_title(exp);
                self.menus.message = Some(format!(
                    "Wrong ROM selected!\n\nYou selected {} ({program_id:016X}), but the active game slot is {} ({exp:016X}).\n\nPlease pick the matching ROM or select {} first.",
                    spec.full_name,
                    exp_spec.full_name,
                    spec.full_name,
                ));
                return;
            }
        }
        let tid_hex = format!("{program_id:016X}");
        self.settings.blueorb_rom = Some(path.clone());
        self.settings.selected_title_id = program_id;
        self.settings.blueorb_library_roms.insert(tid_hex.clone(), path.clone());
        if program_id == rom_mods::AS_TITLE_ID {
            self.settings.blueorb_rom_as = Some(path.clone());
        } else if program_id == rom_mods::OR_TITLE_ID {
            self.settings.blueorb_rom_or = Some(path.clone());
        }
        if let Some(parent) = path.parent() {
            if self.settings.games.is_none() {
                self.settings.games = Some(parent.to_path_buf());
            }
        }
        if launcher_ui::POKEMON_3DS_GAMES.iter().any(|g| g.title_id == program_id)
            && !self.settings.enhancements.contains_key(&tid_hex)
        {
            self.settings.enhancements.insert(tid_hex, vec!["No Outlines (HD)".to_owned()]);
        }
        self.settings.save();

        let already_recompiled = self.linked.is_some_and(|l| l.program_id() == program_id)
            || zakuro_core::recompiled::installed(program_id).is_some();

        if already_recompiled {
            self.apply_official_rom_icon(&path);
            let _ = rom_mods::sync_oras_mods(&path, program_id, self.data_dir.as_deref(), self.settings.oras_include_omega_ruby, self.settings.oras_level_trade_evos);
            if self.settings.last_recompiled_version < controller_ui::BLUEORB_RECOMP_VERSION {
                self.menus.recompile_prompt = Some((program_id, path));
            } else if let Err(error) = self.play(&path) {
                self.menus.message = Some(error);
            }
        } else {
            self.request_recompile(Wanted { program_id, path });
        }
    }

    fn request_recompile(&mut self, wanted: Wanted) {
        self.menus.menu_open = false;
        self.game = None;
        let st = storage::current_state();
        if prepare::managed_by_launcher() || !st.needs_first_run_prompt {
            self.recompile(vec![wanted], true);
        } else {
            self.menus.install_loc_choice = match st.mode {
                storage::InstallMode::Portable => 0,
                storage::InstallMode::Default => 1,
                storage::InstallMode::Custom(ref p) => {
                    self.menus.install_loc_custom = Some(p.clone());
                    2
                }
            };
            self.pending_recompile = Some(wanted);
            self.menus.install_loc_open = true;
        }
    }

    fn accept_update_file(&mut self, path: PathBuf) {
        let upd = match zakuro_fs::Update::load(&path) {
            Ok(u) => u,
            Err(err) => {
                let err_s = err.to_string();
                if err_s.to_ascii_lowercase().contains("encrypt") {
                    self.menus.message = Some(format!(
                        "Encrypted 3DS Update (.cia) detected!\n\nThis update .cia is still encrypted ({err_s}).\nBlueOrb requires a decrypted Nintendo 3DS Update (.cia), such as ORAS 1.4, X/Y 1.5, or Sun/Moon/USUM 1.2.\n\nPlease decrypt your .cia update first (e.g. with GodMode9 or Batch CIA 3DS Decryptor) and select the decrypted file."
                    ));
                } else {
                    self.menus.message = Some(format!(
                        "Could not open game update ({err_s}).\n\nPlease select a decrypted Nintendo 3DS Update (.cia), such as ORAS 1.4, X/Y 1.5, or Sun/Moon/USUM 1.2."
                    ));
                }
                return;
            }
        };
        let Some(spec) = launcher_ui::POKEMON_3DS_GAMES
            .iter()
            .find(|g| (g.title_id & 0xFFFF_FFFF) == (upd.title_id & 0xFFFF_FFFF))
        else {
            self.menus.message = Some(format!(
                "Unsupported game update ({:016X}).\n\nPlease select a decrypted update (.cia) for one of the 8 supported 3DS Pokémon games.",
                upd.title_id
            ));
            return;
        };
        let target_tid = spec.title_id;
        let ver = zakuro_fs::version_name(upd.version);
        let fname = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "update.cia".to_owned());
        self.settings
            .blueorb_library_updates
            .insert(launcher_ui::title_key(target_tid), path);
        self.settings.selected_title_id = target_tid;
        self.settings.save();
        self.menus.message = Some(format!(
            "{} update v{ver} ({fname}) attached.\n\nIf the game was already compiled, click Recompile to apply the update (your saves stay untouched).",
            spec.full_name
        ));
    }

    fn apply_official_rom_icon(&self, _rom_path: &Path) {
        // Multi-game launcher: keep BlueOrb's own app/window icon instead of overwriting it with a single game's icon.
    }

    /// Removes everything BlueOrb generated outside the app (native library, build cache, downloaded toolchain).
    /// Save files are never touched.
    fn clean_residual_files(&mut self) {
        let confirm = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Warning)
            .set_title("Clean Up Residual Files")
            .set_description(
                "This removes the recompiled native library, the C build cache and the downloaded compiler.\n\nYour save files are kept. The game will be recompiled the next time you launch it.",
            )
            .set_buttons(rfd::MessageButtons::OkCancel)
            .show();
        if confirm != rfd::MessageDialogResult::Ok {
            return;
        }
        if self.game.is_some() {
            self.back_to_library();
        }

        fn size_of(path: &Path) -> u64 {
            let Ok(meta) = std::fs::symlink_metadata(path) else { return 0 };
            if !meta.is_dir() {
                return meta.len();
            }
            std::fs::read_dir(path)
                .map(|entries| entries.flatten().map(|e| size_of(&e.path())).sum())
                .unwrap_or(0)
        }
        let mut freed = 0u64;
        let mut remove = |path: &Path| {
            if !path.exists() {
                return;
            }
            let bytes = size_of(path);
            let gone = if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
            match gone {
                Ok(()) => freed += bytes,
                Err(error) => log::warn!("could not remove {}: {error}", path.display()),
            }
        };

        let mut ids: Vec<u64> = launcher_ui::POKEMON_3DS_GAMES.iter().map(|g| g.title_id).collect();
        if let Some(rom) = self.settings.blueorb_rom.as_ref() {
            if let Ok(title) = zakuro_fs::Title::load(rom) {
                ids.push(title.program_id());
            }
        }
        ids.extend(self.library.games.iter().map(|game| game.program_id));
        ids.sort_unstable();
        ids.dedup();
        for id in ids {
            if let Some(lib) = zakuro_core::recompiled::installed(id) {
                remove(&lib);
            }
            remove(&recomp3ds::build::cache_dir(id));
        }
        if let Some(tools) = zig::tools_dir(self.data_dir.as_deref()) {
            remove(&tools);
        }

        self.menus.toast = Some((
            format!("Removed {:.1} MB of residual files", freed as f64 / (1024.0 * 1024.0)),
            Instant::now(),
        ));
    }

    fn toggle_dual_windows(&mut self) {
        let target = if self.active.layout == Screens::SeparateWindows {
            self.last_combined_layout
        } else {
            self.last_combined_layout = self.active.layout;
            Screens::SeparateWindows
        };
        self.set_layout(target);
        self.menus.toast = Some((
            if target == Screens::SeparateWindows {
                "Dual Window: On".to_owned()
            } else {
                "Dual Window: Off".to_owned()
            },
            Instant::now(),
        ));
    }

    fn set_top_shape(&mut self, shape: settings::TopShape) {
        let own = self.program_id().and_then(|id| self.settings.per_game.get_mut(&settings::game_key(id)));
        match own.filter(|o| o.top_shape.is_some()) {
            Some(o) => o.top_shape = Some(shape),
            None => self.settings.top_shape = shape,
        }
        self.settings.save();
        self.active = self.settings.for_game(self.program_id());
        self.apply_layout();
        self.menus.toast = Some((format!("Aspect Ratio: {}", shape.name()), Instant::now()));
    }

    fn set_layout(&mut self, layout: Screens) {
        if layout != Screens::SeparateWindows {
            self.last_combined_layout = layout;
        }"#;
            src = src.replace(set_layout_needle, set_layout_rep);

            // Allow `start_game` to use explicitly selected per-title `.cia` game update (never cross-contaminating other titles)
            let start_upd_needle = r#"        // a recording starts the clock at a known time, for playing it back"#;
            let start_upd_rep = r#"        if let Some(explicit_update) = zakuro_fs::Title::load(path)
            .ok()
            .and_then(|t| launcher_ui::update_for_title(&self.active, t.program_id()))
        {
            config.update = Some(explicit_update);
        }
        if let Some(ref upd_path) = config.update {
            if let Err(err) = zakuro_fs::Update::load(upd_path) {
                let err_s = err.to_string();
                if err_s.to_ascii_lowercase().contains("encrypt") {
                    log::warn!(
                        "Encrypted update .cia detected at launch: {} ({err_s})",
                        upd_path.display()
                    );
                    let fname = upd_path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| upd_path.display().to_string());
                    rfd::MessageDialog::new()
                        .set_level(rfd::MessageLevel::Warning)
                        .set_title("Encrypted 3DS Update (.cia) Detected")
                        .set_description(format!(
                            "Your update file \"{fname}\" is still encrypted ({err_s}) and cannot be loaded.\n\n\
                             BlueOrb will launch the base v1.0 game without the update, which may cause bugs or crashes.\n\n\
                             Please decrypt your .cia update first (e.g. using GodMode9 or Batch CIA 3DS Decryptor) and replace it."
                        ))
                        .set_buttons(rfd::MessageButtons::Ok)
                        .show();
                    config.update = None;
                }
            }
        }
        // a recording starts the clock at a known time, for playing it back"#;
            src = src.replace(start_upd_needle, start_upd_rep);

            // Allow `next_recompile` to compile a single `.3ds` file directly without folder scanning
            let next_recomp_needle = r#"        if let Some(game) = self.library.games.iter().find(|game| game.path == wanted.path) {
            let update = game.update.as_ref().map(|update| update.path.as_path());
            self.jobs.push(Job::start(&game.path, update, game.program_id, &game.name, self.data_dir.as_deref(), toolchain));
        }"#;
            let next_recomp_rep = r#"        let explicit_upd = launcher_ui::update_for_title(&self.settings, wanted.program_id);
        if let Some(game) = self.library.games.iter().find(|game| game.path == wanted.path) {
            let update = explicit_upd.as_deref().or_else(|| game.update.as_ref().map(|update| update.path.as_path()));
            self.jobs.push(Job::start(&game.path, update, game.program_id, &game.name, self.data_dir.as_deref(), toolchain));
        } else if wanted.path.is_file() {
            let addon_upd = explicit_upd.or_else(|| library::addons_beside(&wanted.path).and_then(|(u, _, _)| u.map(|x| x.path)));
            let gname = wanted
                .path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Pokémon Alpha Sapphire".to_owned());
            self.jobs.push(Job::start(
                &wanted.path,
                addon_upd.as_deref(),
                wanted.program_id,
                &gname,
                self.data_dir.as_deref(),
                toolchain,
            ));
        }"#;
            src = src.replace(next_recomp_needle, next_recomp_rep);

            // As soon as initial recompilation finishes (`Stage::Done`), apply the official Alpha Sapphire icon and auto-launch!
            let poll_done_needle = "                Stage::Done => {\n                    self.library.recompiled(program_id);";
            let poll_done_rep = r#"                Stage::Done => {
                    self.library.recompiled(program_id);
                    if self.game.is_none() {
                        if let Some(rom) = launcher_ui::rom_for_title(&self.settings, program_id)
                            .or_else(|| self.settings.blueorb_rom.clone().filter(|p| p.is_file()))
                        {
                            self.apply_official_rom_icon(&rom);
                            if let Err(error) = self.play(&rom) {
                                self.menus.message = Some(error);
                            }
                            continue;
                        }
                    }"#;
            src = src.replace(poll_done_needle, poll_done_rep);

            let win_ev_needle = "    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {";
            let win_ev_rep = r#"    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if self.bottom_window.as_ref().is_some_and(|w| w.id() == id) {
            match event {
                WindowEvent::CloseRequested => {
                    self.bottom_mouse_down = false;
                    self.keyboard.touch(None);
                    let restore = self.last_combined_layout;
                    self.set_layout(restore);
                }
                WindowEvent::Focused(false) => {
                    self.bottom_mouse_down = false;
                    self.keyboard.release();
                }
                WindowEvent::Resized(size) => {
                    if let Some(bot) = &mut self.bottom_backend {
                        bot.resize(size.width, size.height);
                    }
                }
                WindowEvent::KeyboardInput { event, .. } => self.key(event, false),
                WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                    self.bottom_mouse_down = state == ElementState::Pressed && self.game.is_some() && !self.menus.menu_open;
                    self.touch_bottom_window();
                }
                WindowEvent::CursorMoved { position, .. } => {
                    self.bottom_cursor = (position.x as f32, position.y as f32);
                    self.touch_bottom_window();
                }
                _ => {}
            }
            return;
        }"#;
            src = src.replace(win_ev_needle, win_ev_rep);

            // Glisser-déposer direct d'un fichier .3ds ou Update .cia sur la fenêtre principale !
            src = src.replace(
                "            WindowEvent::RedrawRequested => self.step(event_loop),",
                "            WindowEvent::DroppedFile(path) => {\n                if self.game.is_none() || self.menus.menu_open {\n                    let is_cia = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(\"cia\"));\n                    if is_cia {\n                        self.accept_update_file(path);\n                    } else {\n                        self.accept_rom_file(path, None);\n                    }\n                }\n            }\n            WindowEvent::RedrawRequested => self.step(event_loop),",
            );

            let key_needle = "                KeyCode::F9 => self.set_layout(self.active.layout.next()),";
            let key_rep = r#"                KeyCode::F6 => {
                    let shapes = settings::TopShape::ALL;
                    let idx = shapes.iter().position(|&s| s == self.active.top_shape).unwrap_or(0);
                    self.set_top_shape(shapes[(idx + 1) % shapes.len()]);
                }
                KeyCode::F7 => self.toggle_dual_windows(),
                KeyCode::F9 => self.set_layout(self.active.layout.next()),"#;
            src = src.replace(key_needle, key_rep);

            let touch_needle = "    fn touch(&mut self) {\n        let Some(window) = &self.window else { return };";
            let touch_rep = r#"    fn touch_bottom_window(&mut self) {
        let Some(window) = &self.bottom_window else { return };
        let size = window.inner_size();
        let (_, bottom) = layout(size.width, size.height, zakuro_gpu::ScreenLayout::BottomOnly, self.orientation.screen_orientation(), 400.0, self.active.integer_scale);
        let Some(bottom) = bottom else {
            self.keyboard.touch(None);
            return;
        };
        let x = self.bottom_cursor.0 - bottom.x;
        let y = self.bottom_cursor.1 - bottom.y;
        let inside = x >= 0.0 && y >= 0.0 && x < bottom.width && y < bottom.height;
        self.keyboard.touch((self.bottom_mouse_down && inside).then(|| {
            let (u, v) = (x / bottom.width, y / bottom.height);
            let (u, v) = match self.orientation {
                Orientation::North => (u, v),
                Orientation::East => (v, 1.0 - u),
                Orientation::South => (1.0 - u, 1.0 - v),
                Orientation::West => (1.0 - v, u),
            };
            (((u * 320.0) as u16).min(319), ((v * 240.0) as u16).min(239))
        }));
    }

    fn touch(&mut self) {
        if self.layout == Screens::SeparateWindows {
            return;
        }
        let Some(window) = &self.window else { return };"#;
            src = src.replace(touch_needle, touch_rep);

            let apply_needle = "    fn apply_layout(&mut self) {\n        if let Some(backend) = &mut self.backend {";
            let apply_rep = r#"    fn apply_layout(&mut self) {
        zakuro_gpu::set_top_aspect_scale(self.active.top_shape.width());
        if let Some(bot) = &mut self.bottom_backend {
            bot.set_scaling(self.active.filter.screens(), self.active.integer_scale);
            bot.set_orientation(self.orientation.screen_orientation());
        }
        if let Some(backend) = &mut self.backend {"#;
            src = src.replace(apply_needle, apply_rep);

            src = src.replace(
                "backend.set_top_width(self.active.top_shape.width());",
                "zakuro_gpu::set_top_aspect_scale(self.active.top_shape.width());\n                backend.set_top_width(self.active.top_shape.width());",
            );

            src = src.replace(
                "            Action::Quit => event_loop.exit(),",
                r#"            Action::PickRomFile => {
                let sel_tid = launcher_ui::active_selected_title(&self.settings);
                if self.game.is_none() && launcher_ui::is_gb_gen1_title(sel_tid) {
                    let _ = launcher_ui::pick_gb_rom(&mut self.settings, sel_tid);
                } else if self.game.is_none() && launcher_ui::is_gba_gen3_title(sel_tid) {
                    let _ = launcher_ui::pick_gba_rom(&mut self.settings, sel_tid);
                } else if self.game.is_none() && launcher_ui::is_nds_gen45_title(sel_tid) {
                    let _ = launcher_ui::pick_nds_rom(&mut self.settings, sel_tid);
                } else {
                    let picked = rfd::FileDialog::new()
                        .set_title("Select Decrypted Nintendo 3DS ROM (.3ds)")
                        .add_filter("Nintendo 3DS ROM (.3ds, .cci, .cxi)", &["3ds", "cci", "cxi"])
                        .pick_file();
                    if let Some(file) = picked {
                        let expected = if self.game.is_some() {
                            None
                        } else {
                            Some(sel_tid)
                        };
                        self.accept_rom_file(file, expected);
                    }
                }
            }
            Action::PickUpdateFile => {
                let picked = rfd::FileDialog::new()
                    .set_title("Select Decrypted 3DS Game Update (.cia)")
                    .add_filter("Nintendo 3DS Update (.cia)", &["cia"])
                    .pick_file();
                if let Some(file) = picked {
                    self.accept_update_file(file);
                }
            }
            Action::ClearUpdateFile => {
                let tid = launcher_ui::active_selected_title(&self.settings);
                self.settings.blueorb_library_updates.remove(&launcher_ui::title_key(tid));
                self.settings.blueorb_update = None;
                self.settings.save();
            }
            Action::CleanResiduals => self.clean_residual_files(),
            Action::InstallToApplications => {
                #[cfg(target_os = "macos")]
                blueorb_move_bundle_to_applications_now();
            }
            Action::ToggleDualWindows => self.toggle_dual_windows(),
            Action::SetLayout(layout) => self.set_layout(layout),
            Action::SetTopShape(shape) => self.set_top_shape(shape),
            Action::SetInstallMode(mode) => {
                match crate::storage::set_install_mode(mode) {
                    Ok(state) => {
                        self.data_dir = Some(state.root_dir.clone());
                        self.settings.save();
                        self.library = Library::new(self.data_dir.clone());
                        if let Some(folder) = self.settings.games.clone() {
                            self.library.scan(&folder);
                        }
                        self.menus.toast = Some((
                            format!("Install location set to {} ({})", state.mode.label(), state.root_dir.display()),
                            Instant::now(),
                        ));
                        if let Some(wanted) = self.pending_recompile.take() {
                            let _ = rom_mods::sync_oras_mods(
                                &wanted.path,
                                wanted.program_id,
                                self.data_dir.as_deref(),
                                self.settings.oras_include_omega_ruby,
                                self.settings.oras_level_trade_evos,
                            );
                            self.recompile(vec![wanted], true);
                        }
                    }
                    Err(err) => {
                        self.menus.message = Some(err);
                    }
                }
            }
            Action::OpenDataDir => {
                if let Some(dir) = &self.data_dir {
                    let _ = std::fs::create_dir_all(dir);
                    show_folder(dir);
                }
            }
            Action::Quit => event_loop.exit(),"#,
            );

            src = src.replace(
                "Some(game) => format!(\"Zakuro - {} - {}\", game.name, game.system.status_line()),\n                    None => \"Zakuro\".to_owned(),",
                "Some(game) => game.name.clone(),\n                    None => \"BlueOrb\".to_owned(),",
            );
            src = src.replace(
                "        let size = self.window_size();\n        let mut attributes = Window::default_attributes().with_title(\"Zakuro\")",
                "        let size = if self.game.is_none() && self.options.game.is_none() && self.options.rom.is_none() {\n            winit::dpi::LogicalSize::new(1080u32, 820u32).into()\n        } else {\n            self.window_size()\n        };\n        let mut attributes = Window::default_attributes().with_title(\"BlueOrb\").with_window_icon(blueorb_initial_window_icon(self.settings.blueorb_rom.as_deref()))",
            );
            src = src.replace(
                "        if started.is_err() {\n            self.active = self.settings.clone();\n        }\n        self.apply_layout();\n        started",
                "        if started.is_err() {\n            self.active = self.settings.clone();\n        }\n        self.apply_layout();\n        if started.is_ok() {\n            if let Some(window) = &self.window {\n                if window.fullscreen().is_none() && !window.is_maximized() {\n                    if let Some(phys) = window.request_inner_size(self.window_size()) {\n                        if let Some(backend) = &mut self.backend {\n                            backend.resize(phys.width, phys.height);\n                        }\n                    }\n                }\n            }\n        }\n        started",
            );
            src = src.replace(
                "                Some(window) if !window.is_maximized() => {\n                    let _ = window.request_inner_size(self.window_size());\n                }",
                "                Some(window) if !window.is_maximized() => {\n                    if let Some(phys) = window.request_inner_size(self.window_size()) {\n                        if let Some(backend) = &mut self.backend {\n                            backend.resize(phys.width, phys.height);\n                        }\n                    }\n                }",
            );
            src = src.replace(
                "        self.menus.menu_open = false;\n        self.active = self.settings.clone();",
                "        self.menus.menu_open = false;\n        self.active = self.settings.clone();\n        if let Some(window) = &self.window {\n            if window.fullscreen().is_none() && !window.is_maximized() {\n                if let Some(phys) = window.request_inner_size(winit::dpi::LogicalSize::new(1080u32, 820u32)) {\n                    if let Some(backend) = &mut self.backend {\n                        backend.resize(phys.width, phys.height);\n                    }\n                }\n            }\n        }",
            );
            src = src.replace(
                "    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {\n        if let Some(window) = &self.window {\n            window.request_redraw();\n        }\n    }",
                "    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {\n        if self.game.is_some() {\n            event_loop.set_control_flow(ControlFlow::Poll);\n        } else {\n            // Pace launcher at 60 Hz so resizing is silky-smooth and idle CPU/GPU stays near 0%\n            event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(16)));\n        }\n        if let Some(window) = &self.window {\n            window.request_redraw();\n        }\n    }",
            );
            src = src.replace(
                "Window::default_attributes().with_title(\"Zakuro\")",
                "Window::default_attributes().with_title(\"BlueOrb\").with_window_icon(blueorb_initial_window_icon(self.settings.blueorb_rom.as_deref()))",
            );

            src = src.replace(
                "        let cheats = self.game.as_ref().filter(|_| self.menus.cheats_open).map(|game| {",
                "        let cheats = self.game.as_ref().filter(|_| self.menus.cheats_open || self.menus.menu_open).map(|game| {",
            );
            src = src.replace(
                "        let (menus, library, settings, jobs, waiting) = (&mut self.menus, &self.library, &mut self.settings, &self.jobs, &self.waiting);",
                "        let (active_layout, active_top_shape) = (self.active.layout, self.active.top_shape);\n        let (menus, library, settings, jobs, waiting) = (&mut self.menus, &self.library, &mut self.settings, &self.jobs, &self.waiting);",
            );
            src = src.replace(
                "menus.game(ui, name, program_id, show_fps.then_some(*fps), *recompiled, fast, jobs, waiting.len(), saved.as_deref())",
                "menus.game(ui, name, program_id, show_fps.then_some(*fps), *recompiled, fast, jobs, waiting.len(), saved.as_deref(), settings, cheats.as_deref(), active_layout, active_top_shape)",
            );

            let present_needle = "    fn present(&mut self, event_loop: &ActiveEventLoop) {\n        let overlay = self.interface(event_loop);";
            let present_rep = r#"    fn sync_bottom_window(&mut self, event_loop: &ActiveEventLoop) {
        // BLUEORB_DUAL_WIN_FULLSCREEN_V2
        let wants_second = self.layout == Screens::SeparateWindows && self.game.is_some();
        if wants_second && self.bottom_window.is_none() {
            let main_full = self.window.as_ref().is_some_and(|w| w.fullscreen().is_some());
            let main_mon = self.window.as_ref().and_then(|w| w.current_monitor());
            let other_mon = main_mon.as_ref().and_then(|cur| {
                event_loop.available_monitors().find(|m| m.position() != cur.position())
            });
            let pip_mode = main_full && other_mon.is_none();
            let bot_scale = if pip_mode { 2 } else { self.scale.clamp(2, 4) };
            let bot_size = winit::dpi::LogicalSize::new(320 * bot_scale, 240 * bot_scale);
            let mut attrs = Window::default_attributes()
                .with_title("BlueOrb — Touch Screen")
                .with_window_icon(blueorb_initial_window_icon(self.settings.blueorb_rom.as_deref()))
                .with_inner_size(bot_size);
            if pip_mode {
                attrs = attrs.with_window_level(winit::window::WindowLevel::AlwaysOnTop);
            }
            let shared = self.backend.as_ref().and_then(Backend::shared_device);
            match Backend::create_secondary(event_loop, attrs, shared) {
                Ok((win, mut bot_backend)) => {
                    bot_backend.set_scaling(self.active.filter.screens(), self.active.integer_scale);
                    bot_backend.set_orientation(self.orientation.screen_orientation());
                    if pip_mode {
                        win.set_window_level(winit::window::WindowLevel::AlwaysOnTop);
                    }
                    if let Some(main_win) = &self.window {
                        let bot_outer = win.outer_size();
                        let sf = main_win.scale_factor();
                        let bot_w = if bot_outer.width > 0 {
                            bot_outer.width as i32
                        } else {
                            ((320 * bot_scale) as f64 * sf).round() as i32
                        };
                        let bot_h = if bot_outer.height > 0 {
                            bot_outer.height as i32
                        } else {
                            ((240 * bot_scale) as f64 * sf).round() as i32
                        };
                        if let Some(mon) = &main_mon {
                            let mpos = mon.position();
                            let msize = mon.size();
                            let mon_left = mpos.x;
                            let mon_top = mpos.y;
                            let mon_right = mpos.x + msize.width as i32;
                            let mon_bottom = mpos.y + msize.height as i32;
                            let pos = main_win.outer_position().unwrap_or(mpos);
                            let main_w = main_win.outer_size().width as i32;
                            let target_pos = if pip_mode {
                                winit::dpi::PhysicalPosition::new(
                                    (mon_right - bot_w - 24).clamp(mon_left, (mon_right - bot_w).max(mon_left)),
                                    (mon_bottom - bot_h - 48).clamp(mon_top, (mon_bottom - bot_h).max(mon_top)),
                                )
                            } else if !main_full && !main_win.is_maximized() && pos.x + main_w + 16 + bot_w <= mon_right {
                                winit::dpi::PhysicalPosition::new(
                                    pos.x + main_w + 16,
                                    pos.y.clamp(mon_top, (mon_bottom - bot_h).max(mon_top)),
                                )
                            } else if let Some(other) = &other_mon {
                                let opos = other.position();
                                winit::dpi::PhysicalPosition::new(opos.x + 48, opos.y + 48)
                            } else if !main_full && !main_win.is_maximized() && pos.x - bot_w - 16 >= mon_left {
                                winit::dpi::PhysicalPosition::new(
                                    pos.x - bot_w - 16,
                                    pos.y.clamp(mon_top, (mon_bottom - bot_h).max(mon_top)),
                                )
                            } else {
                                winit::dpi::PhysicalPosition::new(
                                    (mon_right - bot_w - 24).clamp(mon_left, (mon_right - bot_w).max(mon_left)),
                                    (mon_bottom - bot_h - 48).clamp(mon_top, (mon_bottom - bot_h).max(mon_top)),
                                )
                            };
                            win.set_outer_position(target_pos);
                        } else if let Ok(pos) = main_win.outer_position() {
                            win.set_outer_position(winit::dpi::PhysicalPosition::new(
                                (pos.x + 48).max(0),
                                (pos.y + 48).max(0),
                            ));
                        }
                    }
                    win.set_visible(true);
                    if !pip_mode {
                        win.focus_window();
                    }
                    self.bottom_window = Some(win);
                    self.bottom_backend = Some(bot_backend);
                }
                Err(err) => {
                    log::warn!("could not open secondary touch window: {err}");
                    self.menus.toast = Some((format!("Dual Window unavailable: {err}"), Instant::now()));
                    let restore = self.last_combined_layout;
                    self.set_layout(restore);
                }
            }
        } else if !wants_second && self.bottom_window.is_some() {
            self.bottom_mouse_down = false;
            self.bottom_backend = None;
            self.bottom_window = None;
        }
    }

    fn present(&mut self, event_loop: &ActiveEventLoop) {
        let overlay = self.interface(event_loop);
        self.sync_bottom_window(event_loop);"#;
            src = src.replace(present_needle, present_rep);

            let present_end_needle = r#"        match result {
            Ok(()) | Err(PresentError::OutOfDate) => {}
            Err(error) => {
                log::error!("presentation failed: {error}");
                event_loop.exit();
            }
        }
    }"#;
            let present_end_rep = r#"        match result {
            Ok(()) | Err(PresentError::OutOfDate) => {}
            Err(error) => {
                log::error!("presentation failed: {error}");
                event_loop.exit();
            }
        }
        let main_shared = self.backend.as_ref().and_then(Backend::shared_device);
        if let Some(bot_backend) = &mut self.bottom_backend {
            let empty_px: Vec<u8> = Vec::new();
            let empty_overlay = Overlay::default();
            let same_vk_device = bot_backend.shares_vulkan_device()
                && match (&main_shared, bot_backend.shared_device()) {
                    (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, &b),
                    _ => false,
                };
            let _ = bot_backend.present(
                ScreenImage { width: 400, height: 240, pixels: &empty_px, gpu: None },
                ScreenImage { width: bottom_width, height: bottom_height, pixels: &bottom, gpu: if same_vk_device { bottom_gpu } else { None } },
                ScreenImage { width: 400, height: 240, pixels: &empty_px, gpu: None },
                &empty_overlay,
            );
        }
    }"#;
            src = src.replace(present_end_needle, present_end_rep);
            src.push_str(OFFICIAL_ICON_UPDATER_RS);

            fs::write(&lib_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if src.contains("fn sync_bottom_window(") && !src.contains("BLUEORB_DUAL_WIN_FULLSCREEN_V2") {
            let old_sync_v0 = r#"    fn sync_bottom_window(&mut self, event_loop: &ActiveEventLoop) {
        let wants_second = self.layout == Screens::SeparateWindows && self.game.is_some();
        if wants_second && self.bottom_window.is_none() {
            let bot_scale = self.scale.clamp(2, 4);
            let bot_size = winit::dpi::LogicalSize::new(320 * bot_scale, 240 * bot_scale);
            let attrs = Window::default_attributes()
                .with_title("BlueOrb — Touch Screen")
                .with_window_icon(blueorb_initial_window_icon(self.settings.blueorb_rom.as_deref()))
                .with_inner_size(bot_size);
            let shared = self.backend.as_ref().and_then(Backend::shared_device);
            match Backend::create_secondary(event_loop, attrs, shared) {
                Ok((win, mut bot_backend)) => {
                    bot_backend.set_scaling(self.active.filter.screens(), self.active.integer_scale);
                    bot_backend.set_orientation(self.orientation.screen_orientation());
                    if let Some(main_win) = &self.window {
                        if let Ok(pos) = main_win.outer_position() {
                            let main_sz = main_win.outer_size();
                            win.set_outer_position(winit::dpi::PhysicalPosition::new(
                                pos.x + (main_sz.width as i32) + 16,
                                pos.y,
                            ));
                        }
                    }
                    self.bottom_window = Some(win);
                    self.bottom_backend = Some(bot_backend);
                }
                Err(err) => log::warn!("could not open secondary touch window: {err}"),
            }
        } else if !wants_second && self.bottom_window.is_some() {
            self.bottom_mouse_down = false;
            self.bottom_backend = None;
            self.bottom_window = None;
        }
    }"#;
            let old_sync_v1 = r#"    fn sync_bottom_window(&mut self, event_loop: &ActiveEventLoop) {
        // BLUEORB_DUAL_WIN_SYNC_V1
        let wants_second = self.layout == Screens::SeparateWindows && self.game.is_some();
        if wants_second && self.bottom_window.is_none() {
            let bot_scale = self.scale.clamp(2, 4);
            let bot_size = winit::dpi::LogicalSize::new(320 * bot_scale, 240 * bot_scale);
            let attrs = Window::default_attributes()
                .with_title("BlueOrb — Touch Screen")
                .with_window_icon(blueorb_initial_window_icon(self.settings.blueorb_rom.as_deref()))
                .with_inner_size(bot_size);
            let shared = self.backend.as_ref().and_then(Backend::shared_device);
            match Backend::create_secondary(event_loop, attrs, shared) {
                Ok((win, mut bot_backend)) => {
                    bot_backend.set_scaling(self.active.filter.screens(), self.active.integer_scale);
                    bot_backend.set_orientation(self.orientation.screen_orientation());
                    if let Some(main_win) = &self.window {
                        let bot_outer = win.outer_size();
                        let sf = main_win.scale_factor();
                        let bot_w = if bot_outer.width > 0 {
                            bot_outer.width as i32
                        } else {
                            ((320 * bot_scale) as f64 * sf).round() as i32
                        };
                        let bot_h = if bot_outer.height > 0 {
                            bot_outer.height as i32
                        } else {
                            ((240 * bot_scale) as f64 * sf).round() as i32
                        };
                        if let Ok(pos) = main_win.outer_position() {
                            let main_sz = main_win.outer_size();
                            let main_w = main_sz.width as i32;
                            if let Some(mon) = main_win.current_monitor() {
                                let mpos = mon.position();
                                let msize = mon.size();
                                let mon_left = mpos.x;
                                let mon_top = mpos.y;
                                let mon_right = mpos.x + msize.width as i32;
                                let mon_bottom = mpos.y + msize.height as i32;
                                let target_pos = if pos.x + main_w + 16 + bot_w <= mon_right {
                                    winit::dpi::PhysicalPosition::new(
                                        pos.x + main_w + 16,
                                        pos.y.clamp(mon_top, (mon_bottom - bot_h).max(mon_top)),
                                    )
                                } else if let Some(other) = event_loop
                                    .available_monitors()
                                    .find(|m| m.position() != mpos)
                                {
                                    let opos = other.position();
                                    winit::dpi::PhysicalPosition::new(opos.x + 48, opos.y + 48)
                                } else if pos.x - bot_w - 16 >= mon_left {
                                    winit::dpi::PhysicalPosition::new(
                                        pos.x - bot_w - 16,
                                        pos.y.clamp(mon_top, (mon_bottom - bot_h).max(mon_top)),
                                    )
                                } else {
                                    winit::dpi::PhysicalPosition::new(
                                        (pos.x + 48).clamp(mon_left, (mon_right - bot_w).max(mon_left)),
                                        (pos.y + 48).clamp(mon_top, (mon_bottom - bot_h).max(mon_top)),
                                    )
                                };
                                win.set_outer_position(target_pos);
                            } else {
                                win.set_outer_position(winit::dpi::PhysicalPosition::new(
                                    (pos.x + 48).max(0),
                                    (pos.y + 48).max(0),
                                ));
                            }
                        }
                    }
                    win.set_visible(true);
                    win.focus_window();
                    self.bottom_window = Some(win);
                    self.bottom_backend = Some(bot_backend);
                }
                Err(err) => {
                    log::warn!("could not open secondary touch window: {err}");
                    self.menus.toast = Some((format!("Dual Window unavailable: {err}"), Instant::now()));
                    let restore = self.last_combined_layout;
                    self.set_layout(restore);
                }
            }
        } else if !wants_second && self.bottom_window.is_some() {
            self.bottom_mouse_down = false;
            self.bottom_backend = None;
            self.bottom_window = None;
        }
    }"#;
            let new_sync = r#"    fn sync_bottom_window(&mut self, event_loop: &ActiveEventLoop) {
        // BLUEORB_DUAL_WIN_FULLSCREEN_V2
        let wants_second = self.layout == Screens::SeparateWindows && self.game.is_some();
        if wants_second && self.bottom_window.is_none() {
            let main_full = self.window.as_ref().is_some_and(|w| w.fullscreen().is_some());
            let main_mon = self.window.as_ref().and_then(|w| w.current_monitor());
            let other_mon = main_mon.as_ref().and_then(|cur| {
                event_loop.available_monitors().find(|m| m.position() != cur.position())
            });
            let pip_mode = main_full && other_mon.is_none();
            let bot_scale = if pip_mode { 2 } else { self.scale.clamp(2, 4) };
            let bot_size = winit::dpi::LogicalSize::new(320 * bot_scale, 240 * bot_scale);
            let mut attrs = Window::default_attributes()
                .with_title("BlueOrb — Touch Screen")
                .with_window_icon(blueorb_initial_window_icon(self.settings.blueorb_rom.as_deref()))
                .with_inner_size(bot_size);
            if pip_mode {
                attrs = attrs.with_window_level(winit::window::WindowLevel::AlwaysOnTop);
            }
            let shared = self.backend.as_ref().and_then(Backend::shared_device);
            match Backend::create_secondary(event_loop, attrs, shared) {
                Ok((win, mut bot_backend)) => {
                    bot_backend.set_scaling(self.active.filter.screens(), self.active.integer_scale);
                    bot_backend.set_orientation(self.orientation.screen_orientation());
                    if pip_mode {
                        win.set_window_level(winit::window::WindowLevel::AlwaysOnTop);
                    }
                    if let Some(main_win) = &self.window {
                        let bot_outer = win.outer_size();
                        let sf = main_win.scale_factor();
                        let bot_w = if bot_outer.width > 0 {
                            bot_outer.width as i32
                        } else {
                            ((320 * bot_scale) as f64 * sf).round() as i32
                        };
                        let bot_h = if bot_outer.height > 0 {
                            bot_outer.height as i32
                        } else {
                            ((240 * bot_scale) as f64 * sf).round() as i32
                        };
                        if let Some(mon) = &main_mon {
                            let mpos = mon.position();
                            let msize = mon.size();
                            let mon_left = mpos.x;
                            let mon_top = mpos.y;
                            let mon_right = mpos.x + msize.width as i32;
                            let mon_bottom = mpos.y + msize.height as i32;
                            let pos = main_win.outer_position().unwrap_or(mpos);
                            let main_w = main_win.outer_size().width as i32;
                            let target_pos = if pip_mode {
                                winit::dpi::PhysicalPosition::new(
                                    (mon_right - bot_w - 24).clamp(mon_left, (mon_right - bot_w).max(mon_left)),
                                    (mon_bottom - bot_h - 48).clamp(mon_top, (mon_bottom - bot_h).max(mon_top)),
                                )
                            } else if !main_full && !main_win.is_maximized() && pos.x + main_w + 16 + bot_w <= mon_right {
                                winit::dpi::PhysicalPosition::new(
                                    pos.x + main_w + 16,
                                    pos.y.clamp(mon_top, (mon_bottom - bot_h).max(mon_top)),
                                )
                            } else if let Some(other) = &other_mon {
                                let opos = other.position();
                                winit::dpi::PhysicalPosition::new(opos.x + 48, opos.y + 48)
                            } else if !main_full && !main_win.is_maximized() && pos.x - bot_w - 16 >= mon_left {
                                winit::dpi::PhysicalPosition::new(
                                    pos.x - bot_w - 16,
                                    pos.y.clamp(mon_top, (mon_bottom - bot_h).max(mon_top)),
                                )
                            } else {
                                winit::dpi::PhysicalPosition::new(
                                    (mon_right - bot_w - 24).clamp(mon_left, (mon_right - bot_w).max(mon_left)),
                                    (mon_bottom - bot_h - 48).clamp(mon_top, (mon_bottom - bot_h).max(mon_top)),
                                )
                            };
                            win.set_outer_position(target_pos);
                        } else if let Ok(pos) = main_win.outer_position() {
                            win.set_outer_position(winit::dpi::PhysicalPosition::new(
                                (pos.x + 48).max(0),
                                (pos.y + 48).max(0),
                            ));
                        }
                    }
                    win.set_visible(true);
                    if !pip_mode {
                        win.focus_window();
                    }
                    self.bottom_window = Some(win);
                    self.bottom_backend = Some(bot_backend);
                }
                Err(err) => {
                    log::warn!("could not open secondary touch window: {err}");
                    self.menus.toast = Some((format!("Dual Window unavailable: {err}"), Instant::now()));
                    let restore = self.last_combined_layout;
                    self.set_layout(restore);
                }
            }
        } else if !wants_second && self.bottom_window.is_some() {
            self.bottom_mouse_down = false;
            self.bottom_backend = None;
            self.bottom_window = None;
        }
    }"#;
            src = src.replace(old_sync_v1, new_sync);
            src = src.replace(old_sync_v0, new_sync);
            let old_bot_present = r#"        if let Some(bot_backend) = &mut self.bottom_backend {
            let empty_px: Vec<u8> = Vec::new();
            let empty_overlay = Overlay::default();
            let _ = bot_backend.present(
                ScreenImage { width: 400, height: 240, pixels: &empty_px, gpu: None },
                ScreenImage { width: bottom_width, height: bottom_height, pixels: &bottom, gpu: bottom_gpu },
                ScreenImage { width: 400, height: 240, pixels: &empty_px, gpu: None },
                &empty_overlay,
            );
        }"#;
            let new_bot_present = r#"        let main_shared = self.backend.as_ref().and_then(Backend::shared_device);
        if let Some(bot_backend) = &mut self.bottom_backend {
            let empty_px: Vec<u8> = Vec::new();
            let empty_overlay = Overlay::default();
            let same_vk_device = bot_backend.shares_vulkan_device()
                && match (&main_shared, bot_backend.shared_device()) {
                    (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, &b),
                    _ => false,
                };
            let _ = bot_backend.present(
                ScreenImage { width: 400, height: 240, pixels: &empty_px, gpu: None },
                ScreenImage { width: bottom_width, height: bottom_height, pixels: &bottom, gpu: if same_vk_device { bottom_gpu } else { None } },
                ScreenImage { width: 400, height: 240, pixels: &empty_px, gpu: None },
                &empty_overlay,
            );
        }"#;
            src = src.replace(old_bot_present, new_bot_present);
            fs::write(&lib_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_TOGGLE_FULLSCREEN_DUAL_V1") {
            src = src.replace(
                "                WindowEvent::Focused(false) => {\n                    self.bottom_mouse_down = false;\n                    self.keyboard.release();\n                }",
                "                WindowEvent::Focused(false) => {\n                    self.bottom_mouse_down = false;\n                    self.fast_forward_key = false;\n                    self.keyboard.release();\n                }",
            );
            fs::write(&lib_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_DUAL_WIN_FIX_V2") {
            if !src.contains("f7_held:") {
                src = src.replace(
                    "        bottom_mouse_down: false,",
                    "        bottom_mouse_down: false,\n        f7_held: false,\n        last_f7_press: None,\n        last_dual_toggle: None,",
                );
                src = src.replace(
                    "    bottom_mouse_down: bool,",
                    "    bottom_mouse_down: bool,\n    f7_held: bool,\n    last_f7_press: Option<Instant>,\n    last_dual_toggle: Option<Instant>,",
                );
            }
            src = src.replace(
                "        if pressed && !event.repeat {\n            match code {",
                "        // BLUEORB_DUAL_WIN_FIX_V2\n        if code == KeyCode::F7 {\n            if !pressed {\n                self.f7_held = false;\n            } else {\n                let still_holding = self.f7_held\n                    && self.last_f7_press.is_some_and(|t| t.elapsed() < Duration::from_millis(600));\n                self.last_f7_press = Some(Instant::now());\n                if !event.repeat && !still_holding {\n                    self.f7_held = true;\n                    let cooled = self.last_dual_toggle.is_none_or(|t| t.elapsed() >= Duration::from_millis(350));\n                    if cooled && self.game.is_some() {\n                        self.last_dual_toggle = Some(Instant::now());\n                        self.toggle_dual_windows();\n                    }\n                }\n            }\n            return;\n        }\n        if pressed && !event.repeat {\n            match code {",
            );
            src = src.replace("                KeyCode::F7 => self.toggle_dual_windows(),\n", "");

            let new_toggle_fullscreen = r#"    fn toggle_fullscreen(&mut self) {
        // BLUEORB_DUAL_WIN_FIX_V2
        let Some(full) = self.window.as_ref().map(|w| w.fullscreen().is_some()) else { return };
        let entering_full = !full;
        if entering_full {
            if let Some(window) = &self.window {
                self.maximized_before_full_screen = window.is_maximized();
                self.resize_after_full_screen = false;
            }
            if self.layout == Screens::SeparateWindows {
                let (other_pos, bot_same_mon) = match &self.window {
                    Some(window) => {
                        let main_mpos = window.current_monitor().map(|m| m.position());
                        let other_pos = window
                            .available_monitors()
                            .find(|m| Some(m.position()) != main_mpos)
                            .map(|m| m.position());
                        let bot_same = self.bottom_window.as_ref().is_some_and(|bw| {
                            match (main_mpos, bw.current_monitor().map(|m| m.position())) {
                                (Some(m), Some(b)) => m == b,
                                _ => true,
                            }
                        });
                        (other_pos, bot_same)
                    }
                    None => (None, false),
                };
                if let Some(opos) = other_pos {
                    if bot_same_mon {
                        if let Some(bot_win) = &self.bottom_window {
                            bot_win.set_window_level(winit::window::WindowLevel::Normal);
                            bot_win.set_outer_position(winit::dpi::PhysicalPosition::new(opos.x + 48, opos.y + 48));
                            bot_win.set_visible(true);
                        }
                    }
                } else {
                    let restore = self.last_combined_layout;
                    self.set_layout(restore);
                    self.bottom_mouse_down = false;
                    self.bottom_backend = None;
                    self.bottom_window = None;
                    self.menus.toast = Some(("Fullscreen: combined screens (1 monitor)".to_owned(), Instant::now()));
                }
            }
        }
        if let Some(window) = &self.window {
            window.set_fullscreen(entering_full.then_some(Fullscreen::Borderless(None)));
            if let Some(bot_win) = &self.bottom_window {
                bot_win.set_window_level(winit::window::WindowLevel::Normal);
            }
            if full && self.resize_after_full_screen && !self.maximized_before_full_screen {
                let _ = window.request_inner_size(self.window_size());
            }
        }
    }"#;
            let old_toggle_fs_v1 = r#"    fn toggle_fullscreen(&mut self) {
        if let Some(window) = &self.window {
            let full = window.fullscreen().is_some();
            if !full {
                self.maximized_before_full_screen = window.is_maximized();
                self.resize_after_full_screen = false;
            }
            // BLUEORB_TOGGLE_FULLSCREEN_DUAL_V1
            let entering_full = !full;
            window.set_fullscreen(entering_full.then_some(Fullscreen::Borderless(None)));
            if let Some(bot_win) = &self.bottom_window {
                let main_mon = window.current_monitor();
                let bot_mon = bot_win.current_monitor();
                let same_mon = match (&main_mon, &bot_mon) {
                    (Some(m), Some(b)) => m.position() == b.position(),
                    _ => true,
                };
                if entering_full && same_mon {
                    bot_win.set_window_level(winit::window::WindowLevel::AlwaysOnTop);
                    if let Some(mon) = &main_mon {
                        let mpos = mon.position();
                        let msize = mon.size();
                        let bsz = bot_win.outer_size();
                        let bw = (bsz.width as i32).max(320);
                        let bh = (bsz.height as i32).max(240);
                        let target_x = (mpos.x + msize.width as i32 - bw - 24).clamp(mpos.x, (mpos.x + msize.width as i32 - bw).max(mpos.x));
                        let target_y = (mpos.y + msize.height as i32 - bh - 48).clamp(mpos.y, (mpos.y + msize.height as i32 - bh).max(mpos.y));
                        bot_win.set_outer_position(winit::dpi::PhysicalPosition::new(target_x, target_y));
                    }
                    bot_win.set_visible(true);
                } else if !entering_full {
                    bot_win.set_window_level(winit::window::WindowLevel::Normal);
                }
            }
            // the layout may have changed meanwhile, full screen kept the window's size thru it
            // a window maximized b4 comes back maximized, resizing it would take it out of that
            if full && self.resize_after_full_screen && !self.maximized_before_full_screen {
                let _ = window.request_inner_size(self.window_size());
            }
        }
    }"#;
            let old_toggle_fs_orig = r#"    fn toggle_fullscreen(&mut self) {
        if let Some(window) = &self.window {
            let full = window.fullscreen().is_some();
            if !full {
                self.maximized_before_full_screen = window.is_maximized();
                self.resize_after_full_screen = false;
            }
            window.set_fullscreen((!full).then_some(Fullscreen::Borderless(None)));
            // the layout may have changed meanwhile, full screen kept the window's size thru it
            // a window maximized b4 comes back maximized, resizing it would take it out of that
            if full && self.resize_after_full_screen && !self.maximized_before_full_screen {
                let _ = window.request_inner_size(self.window_size());
            }
        }
    }"#;
            src = src.replace(old_toggle_fs_v1, new_toggle_fullscreen);
            src = src.replace(old_toggle_fs_orig, new_toggle_fullscreen);

            let new_sync_v2 = r#"    fn sync_bottom_window(&mut self, event_loop: &ActiveEventLoop) {
        let wants_second = self.layout == Screens::SeparateWindows && self.game.is_some();
        if wants_second && self.bottom_window.is_none() {
            let (main_full, main_mon, other_mon) = match &self.window {
                Some(main_win) => {
                    let full = main_win.fullscreen().is_some();
                    let cur = main_win.current_monitor();
                    let other = cur.as_ref().and_then(|c| {
                        event_loop.available_monitors().find(|m| m.position() != c.position())
                    });
                    (full, cur, other)
                }
                None => (false, None, None),
            };
            let exited_full_now = main_full && other_mon.is_none();
            if exited_full_now {
                if let Some(main_win) = &self.window {
                    main_win.set_fullscreen(None);
                    let _ = main_win.request_inner_size(self.window_size());
                    if let Some(mon) = &main_mon {
                        let mpos = mon.position();
                        main_win.set_outer_position(winit::dpi::PhysicalPosition::new(mpos.x + 24, mpos.y + 48));
                    }
                }
                self.menus.toast = Some(("Dual Window: On (exited fullscreen)".to_owned(), Instant::now()));
            }
            let bot_scale = self.scale.clamp(2, 4);
            let bot_size = winit::dpi::LogicalSize::new(320 * bot_scale, 240 * bot_scale);
            let attrs = Window::default_attributes()
                .with_title("BlueOrb — Touch Screen")
                .with_window_icon(blueorb_initial_window_icon(self.settings.blueorb_rom.as_deref()))
                .with_inner_size(bot_size);
            let shared = self.backend.as_ref().and_then(Backend::shared_device);
            match Backend::create_secondary(event_loop, attrs, shared) {
                Ok((win, mut bot_backend)) => {
                    bot_backend.set_scaling(self.active.filter.screens(), self.active.integer_scale);
                    bot_backend.set_orientation(self.orientation.screen_orientation());
                    win.set_window_level(winit::window::WindowLevel::Normal);
                    if let Some(main_win) = &self.window {
                        let bot_outer = win.outer_size();
                        let sf = main_win.scale_factor();
                        let bot_w = if bot_outer.width > 0 {
                            bot_outer.width as i32
                        } else {
                            ((320 * bot_scale) as f64 * sf).round() as i32
                        };
                        let bot_h = if bot_outer.height > 0 {
                            bot_outer.height as i32
                        } else {
                            ((240 * bot_scale) as f64 * sf).round() as i32
                        };
                        if main_full && !exited_full_now {
                            if let Some(other) = &other_mon {
                                let opos = other.position();
                                win.set_outer_position(winit::dpi::PhysicalPosition::new(opos.x + 48, opos.y + 48));
                            }
                        } else if let Some(mon) = &main_mon {
                            let mpos = mon.position();
                            let msize = mon.size();
                            let mon_left = mpos.x;
                            let mon_top = mpos.y;
                            let mon_right = mpos.x + msize.width as i32;
                            let mon_bottom = mpos.y + msize.height as i32;
                            let (pos, main_w) = if exited_full_now {
                                let logical = self.window_size().to_logical::<u32>(sf);
                                let mw = (logical.width as f64 * sf).round() as i32;
                                (winit::dpi::PhysicalPosition::new(mpos.x + 24, mpos.y + 48), mw)
                            } else {
                                (
                                    main_win.outer_position().unwrap_or(mpos),
                                    if !main_win.is_maximized() {
                                        main_win.outer_size().width as i32
                                    } else {
                                        0
                                    },
                                )
                            };
                            let target_pos = if main_w > 0 && pos.x + main_w + 16 + bot_w <= mon_right {
                                winit::dpi::PhysicalPosition::new(
                                    pos.x + main_w + 16,
                                    pos.y.clamp(mon_top, (mon_bottom - bot_h).max(mon_top)),
                                )
                            } else if let Some(other) = &other_mon {
                                let opos = other.position();
                                winit::dpi::PhysicalPosition::new(opos.x + 48, opos.y + 48)
                            } else if main_w > 0 && pos.x - bot_w - 16 >= mon_left {
                                winit::dpi::PhysicalPosition::new(
                                    pos.x - bot_w - 16,
                                    pos.y.clamp(mon_top, (mon_bottom - bot_h).max(mon_top)),
                                )
                            } else {
                                winit::dpi::PhysicalPosition::new(
                                    (pos.x + 48).clamp(mon_left, (mon_right - bot_w).max(mon_left)),
                                    (pos.y + 48).clamp(mon_top, (mon_bottom - bot_h).max(mon_top)),
                                )
                            };
                            win.set_outer_position(target_pos);
                        } else if let Ok(pos) = main_win.outer_position() {
                            win.set_outer_position(winit::dpi::PhysicalPosition::new(
                                (pos.x + 48).max(0),
                                (pos.y + 48).max(0),
                            ));
                        }
                    }
                    win.set_visible(true);
                    win.focus_window();
                    self.bottom_window = Some(win);
                    self.bottom_backend = Some(bot_backend);
                }
                Err(err) => {
                    log::warn!("could not open secondary touch window: {err}");
                    self.menus.toast = Some((format!("Dual Window unavailable: {err}"), Instant::now()));
                    let restore = self.last_combined_layout;
                    self.set_layout(restore);
                }
            }
        } else if !wants_second && self.bottom_window.is_some() {
            self.bottom_mouse_down = false;
            self.bottom_backend = None;
            self.bottom_window = None;
        }
    }"#;
            if let Some(start) = src.find("    fn sync_bottom_window(&mut self, event_loop: &ActiveEventLoop) {") {
                if let Some(rel_end) = src[start..].find("\n\n    fn present(&mut self, event_loop: &ActiveEventLoop)") {
                    src.replace_range(start..start + rel_end, new_sync_v2);
                }
            }
            fs::write(&lib_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_FAST_FORWARD_CAP_V1") {
            src = src.replace(
                "        if fast != self.fast_forwarding {\n            self.fast_forwarding = fast;\n            if !fast {\n                // back at the console's pace, w/ no sound piled up\n                if let Some(audio) = &self.audio {\n                    audio.clear();\n                }\n                self.next_frame = Instant::now();\n            }\n        }",
                "        if fast != self.fast_forwarding {\n            self.fast_forwarding = fast;\n            self.next_frame = Instant::now();\n            self.next_shown = Instant::now();\n            if !fast {\n                // back at the console's pace, w/ no sound piled up\n                if let Some(audio) = &self.audio {\n                    audio.clear();\n                }\n            }\n        }",
            );
            src = src.replace(
                "        self.next_frame += FRAME_TIME;\n        if fast {\n            // nothing to wait for\n            self.next_frame = Instant::now();\n        }",
                "        // BLUEORB_FAST_FORWARD_CAP_V1\n        let ff_mult = self.active.fast_forward_speed.clamp(2, 8);\n        self.next_frame += if fast { FRAME_TIME / ff_mult } else { FRAME_TIME };",
            );
            fs::write(&lib_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_SCALE_FACTOR_RESIZE") {
            src = src.replace(
                "                WindowEvent::Resized(size) => {\n                    if let Some(bot) = &mut self.bottom_backend {\n                        bot.resize(size.width, size.height);\n                    }\n                }",
                "                WindowEvent::Resized(size) => {\n                    if let Some(bot) = &mut self.bottom_backend {\n                        bot.resize(size.width, size.height);\n                    }\n                }\n                WindowEvent::ScaleFactorChanged { .. } => {\n                    if let (Some(bot), Some(bw)) = (&mut self.bottom_backend, &self.bottom_window) {\n                        let size = bw.inner_size();\n                        bot.resize(size.width, size.height);\n                    }\n                }",
            );
            src = src.replace(
                "            WindowEvent::Resized(size) => {\n                if let Some(backend) = &mut self.backend {\n                    backend.resize(size.width, size.height);\n                }\n            }",
                "            WindowEvent::Resized(size) => {\n                if let Some(backend) = &mut self.backend {\n                    backend.resize(size.width, size.height);\n                }\n            }\n            WindowEvent::ScaleFactorChanged { .. } => {\n                // BLUEORB_SCALE_FACTOR_RESIZE\n                if let (Some(backend), Some(window)) = (&mut self.backend, &self.window) {\n                    let size = window.inner_size();\n                    backend.resize(size.width, size.height);\n                }\n            }",
            );
            fs::write(&lib_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_COOP_MOD_V1") {
            src = src.replace("mod gui;", "// BLUEORB_COOP_MOD_V1\nmod coop;\nmod gui;");
            src = src.replace(
                "    room_server: Option<zakuro_core::room::Server>,\n    room: Option<zakuro_core::room::Connection>,",
                "    room_server: Option<zakuro_core::room::Server>,\n    room: Option<zakuro_core::room::Connection>,\n    coop: coop::CoopRuntime,",
            );
            src = src.replace(
                "        room_server: None,\n        room: None,",
                "        room_server: None,\n        room: None,\n        coop: coop::CoopRuntime::new(),",
            );
            src = src.replace(
                "        self.game = None;\n        self.overlay_corner = None;",
                "        self.game = None;\n        self.overlay_corner = None;\n        self.coop.reset_game();",
            );
            src = src.replace(
                "                KeyCode::F6 => {",
                "                KeyCode::F4 => self.menus.multiplayer_open = !self.menus.multiplayer_open,\n                KeyCode::F6 => {",
            );
            src = src.replace(
                "            Action::JoinRoom => {\n                let address = self.settings.room_address.clone();\n                self.join_room(&address);\n            }\n            Action::LeaveRoom => self.leave_room(),",
                "            Action::OpenMultiplayer => self.menus.multiplayer_open = true,\n            Action::JoinLanRoom(address) => {\n                self.settings.room_address = address.clone();\n                self.settings.save();\n                self.join_room(&address);\n            }\n            Action::ToggleCoopPreview => self.coop.preview_buddy = !self.coop.preview_buddy,\n            Action::JoinRoom => {\n                let address = self.settings.room_address.clone();\n                self.join_room(&address);\n            }\n            Action::LeaveRoom => self.leave_room(),",
            );
            src = src.replace(
                "        self.download_play();",
                "        self.download_play();\n        let hosting_info = self.room_server.as_ref().map(|srv| {\n            let rname = match self.settings.room_name.trim() {\n                \"\" => \"BlueOrb Room\",\n                n => n,\n            };\n            (rname, srv.port(), self.room.as_ref().map_or(1, |r| r.members().len().max(1)))\n        });\n        self.coop.tick(self.room.as_ref(), hosting_info, self.menus.multiplayer_open && self.room.is_none());",
            );
            src = src.replace(
                "        let outcome = game.system.run_frame();",
                "        let outcome = game.system.run_frame();\n        self.coop.sample_game(&mut game.system.memory, self.room.as_ref(), self.settings.coop_avatar_style);",
            );
            src = src.replace(
                "        let (menus, library, settings, jobs, waiting) = (&mut self.menus, &self.library, &mut self.settings, &self.jobs, &self.waiting);",
                "        let coop_frame = self.coop.build_frame();\n        let coop_ref = &self.coop;\n        let (menus, library, settings, jobs, waiting) = (&mut self.menus, &self.library, &mut self.settings, &self.jobs, &self.waiting);",
            );
            src = src.replace(
                "                    actions.extend(menus.game(ui, name, program_id, show_fps.then_some(*fps), *recompiled, fast, jobs, waiting.len(), saved.as_deref(), settings, cheats.as_deref(), active_layout, active_top_shape));",
                "                    actions.extend(menus.game(ui, name, program_id, show_fps.then_some(*fps), *recompiled, fast, jobs, waiting.len(), saved.as_deref(), settings, cheats.as_deref(), active_layout, active_top_shape));\n                    if !menus.menu_open && settings.coop_enabled {\n                        if let Some(top_rect) = coop::top_screen_rect_points(window, settings, active_layout, active_top_shape) {\n                            coop::render_overworld_coop(ui.ctx(), top_rect, &coop_frame, settings);\n                        }\n                    }",
            );
            src = src.replace(
                "            if menus.multiplayer_open {\n                actions.extend(menus.multiplayer(ui.ctx(), settings, room.as_ref()));\n            }",
                "            if menus.multiplayer_open {\n                actions.extend(coop::draw_multiplayer_window(ui.ctx(), &mut menus.multiplayer_open, &mut menus.room_password, settings, room.as_ref(), coop_ref));\n            }",
            );
            fs::write(&lib_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_COOP_MOD_V2") {
            src = src.replace(
                "// BLUEORB_COOP_MOD_V1",
                "// BLUEORB_COOP_MOD_V1\n// BLUEORB_COOP_MOD_V2",
            );
            src = src.replace(
                "            Action::ToggleCoopPreview => self.coop.preview_buddy = !self.coop.preview_buddy,",
                "            Action::ToggleCoopPreview => self.coop.preview_buddy = !self.coop.preview_buddy,\n            Action::SetCoopLeader(mac) => {\n                if let Some(room) = &self.room {\n                    room.set_leader(mac);\n                }\n            }\n            Action::TeleportToLeader => self.coop.request_manual_warp(),",
            );
            src = src.replace(
                "        self.coop.sample_game(&mut game.system.memory, self.room.as_ref(), self.settings.coop_avatar_style);",
                "        self.coop.sample_game(&mut game.system.memory, self.room.as_ref(), &self.settings);",
            );
            src = src.replace(
                "        let coop_frame = self.coop.build_frame();",
                "        let coop_frame = self.coop.build_frame(&self.settings);",
            );
            src = src.replace(
                "        let coop_ref = &self.coop;",
                "        let coop_ref = &self.coop;\n        let room_conn = self.room.as_ref();",
            );
            src = src.replace(
                "                actions.extend(coop::draw_multiplayer_window(ui.ctx(), &mut menus.multiplayer_open, &mut menus.room_password, settings, room.as_ref(), coop_ref));",
                "                actions.extend(coop::draw_multiplayer_window(ui.ctx(), &mut menus.multiplayer_open, &mut menus.room_password, settings, room.as_ref(), room_conn, coop_ref));",
            );
            fs::write(&lib_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_UPDATER_V1") {
            src = src.replace(
                "// BLUEORB_COOP_MOD_V1",
                "// BLUEORB_UPDATER_V1\n// BLUEORB_COOP_MOD_V1\nmod updater;",
            );
            src = src.replace(
                "    coop: coop::CoopRuntime,",
                "    coop: coop::CoopRuntime,\n    updater: updater::UpdaterRuntime,",
            );
            src = src.replace(
                "        coop: coop::CoopRuntime::new(),",
                "        coop: coop::CoopRuntime::new(),\n        updater: updater::UpdaterRuntime::new(),",
            );
            src = src.replace(
                "                // the game the command line names starts on the device the presenter may lend the renderer, once there's one\n                self.start();",
                "                // the game the command line names starts on the device the presenter may lend the renderer, once there's one\n                self.start();\n                self.updater.start_check(false);",
            );
            src = src.replace(
                "        self.poll_jobs();",
                "        self.poll_jobs();\n        self.menus.update_status = self.updater.status();\n        if self.updater.should_exit_for_restart() {\n            event_loop.exit();\n            return;\n        }\n        if self.settings.auto_update\n            && self.game.is_none()\n            && self.jobs.iter().all(|j| j.stage().finished())\n            && !self.updater.auto_started()\n            && matches!(self.updater.status(), updater::UpdateStatus::Available { .. })\n        {\n            self.updater.start_install(true);\n        }",
            );
            src = src.replace(
                "            Action::TeleportToLeader => self.coop.request_manual_warp(),",
                "            Action::TeleportToLeader => self.coop.request_manual_warp(),\n            Action::CheckUpdates => self.updater.start_check(true),\n            Action::InstallUpdate => self.updater.start_install(false),",
            );
            fs::write(&lib_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("Action::DeleteCheat(") {
            src = src.replace(
                "            Action::ReloadCheats => {",
                "            Action::DeleteCheat(index) => {\n                let Some(game) = &mut self.game else { return };\n                if index < game.system.cheats.len() && !game.system.cheats[index].builtin {\n                    let removed = game.system.cheats.remove(index);\n                    log::info!(\"cheat deleted: {}\", removed.name);\n                    self.save_cheats();\n                }\n            }\n            Action::ReloadCheats => {",
            );
            fs::write(&lib_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_DISCORD_V1") {
            src = src.replace(
                "// BLUEORB_UPDATER_V1",
                "// BLUEORB_DISCORD_V1\n// BLUEORB_UPDATER_V1\nmod discord;",
            );
            src = src.replace(
                "    updater: updater::UpdaterRuntime,",
                "    updater: updater::UpdaterRuntime,\n    discord: discord::DiscordRpcRuntime,",
            );
            src = src.replace(
                "        updater: updater::UpdaterRuntime::new(),",
                "        updater: updater::UpdaterRuntime::new(),\n        discord: discord::DiscordRpcRuntime::new(),",
            );
            src = src.replace(
                "        self.coop.tick(self.room.as_ref(), hosting_info, self.menus.multiplayer_open && self.room.is_none());",
                "        self.coop.tick(self.room.as_ref(), hosting_info, self.menus.multiplayer_open && self.room.is_none());\n        let rpc_frame = self.coop.build_frame(&self.settings, self.room.as_ref());\n        self.discord.update(\n            self.settings.discord_rpc,\n            &self.settings.discord_client_id,\n            discord::RpcSnapshot {\n                in_game: self.game.is_some(),\n                title_id: self.program_id(),\n                zone_id: rpc_frame.local_zone,\n                in_battle: rpc_frame.local_in_battle,\n                in_cutscene: rpc_frame.local_in_cutscene,\n                party_count: rpc_frame.local_party_count,\n                coop_members: self.room.as_ref().map_or(0, |r| r.members().len()),\n                is_leader: rpc_frame.local_is_leader,\n            },\n        );\n        self.menus.discord_state = self.discord.state();",
            );
            fs::write(&lib_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_COOP_MOD_V3") {
            src = src.replace(
                "// BLUEORB_COOP_MOD_V2",
                "// BLUEORB_COOP_MOD_V2\n// BLUEORB_COOP_MOD_V3",
            );
            src = src.replace(
                "                KeyCode::F4 => self.menus.multiplayer_open = !self.menus.multiplayer_open,",
                "                KeyCode::F4 => {\n                    self.menus.multiplayer_open = !self.menus.multiplayer_open;\n                    if self.menus.multiplayer_open {\n                        self.menus.menu_open = false;\n                    }\n                }",
            );
            src = src.replace(
                "            Action::OpenMultiplayer => self.menus.multiplayer_open = true,",
                "            Action::OpenMultiplayer => {\n                self.menus.multiplayer_open = true;\n                self.menus.menu_open = false;\n            }",
            );
            src = src.replace(
                "            Action::TeleportToLeader => self.coop.request_manual_warp(),",
                "            Action::TeleportToLeader => {\n                self.menus.menu_open = false;\n                self.paused = false;\n                self.coop.request_manual_warp();\n            }\n            Action::TeleportToPeer(mac) => {\n                self.menus.menu_open = false;\n                self.paused = false;\n                self.coop.request_warp_to_peer(mac);\n            }",
            );
            src = src.replace(
                "self.coop.build_frame(&self.settings)",
                "self.coop.build_frame(&self.settings, self.room.as_ref())",
            );
            src = src.replace(
                "                    if !menus.menu_open && settings.coop_enabled {\n                        if let Some(top_rect) = coop::top_screen_rect_points(window, settings, active_layout, active_top_shape) {\n                            coop::render_overworld_coop(ui.ctx(), top_rect, &coop_frame, settings);\n                        }\n                    }",
                "                    if settings.coop_enabled && (!menus.menu_open || coop_frame.room_connected || !coop_frame.peers.is_empty()) {\n                        if let Some(top_rect) = coop::top_screen_rect_points(window, settings, active_layout, active_top_shape) {\n                            coop::render_overworld_coop(ui.ctx(), top_rect, &coop_frame, settings);\n                        }\n                    }",
            );
            src = src.replace(
                "        match zakuro_core::room::Connection::join(address.trim(), &self.nickname(), &password) {\n            Ok(room) => {\n                self.room = Some(room);\n                self.link_room();\n            }\n            Err(error) => self.menus.message = Some(format!(\"Could not join the room, {error}.\")),\n        }",
                "        let addr = address.trim();\n        let base_nick = self.nickname();\n        let mut joined: Option<(zakuro_core::room::Connection, String)> = None;\n        let mut last_err = String::new();\n        for attempt in 0..8u32 {\n            let nick = if attempt == 0 {\n                base_nick.clone()\n            } else {\n                let max_prefix = base_nick.chars().take(8).collect::<String>();\n                format!(\"{max_prefix}{}\", attempt + 1)\n            };\n            match zakuro_core::room::Connection::join(addr, &nick, &password) {\n                Ok(room) => {\n                    joined = Some((room, nick));\n                    break;\n                }\n                Err(error) => {\n                    let dup = error.contains(\"has that nickname\");\n                    last_err = error;\n                    if !dup {\n                        break;\n                    }\n                }\n            }\n        }\n        match joined {\n            Some((room, used_nick)) => {\n                let room_title = room.room().to_owned();\n                let count = room.members().len().max(1);\n                self.room = Some(room);\n                self.link_room();\n                self.menus.toast = Some((\n                    format!(\"Connected to '{room_title}' as {used_nick} ({count} online)\"),\n                    Instant::now(),\n                ));\n            }\n            None => {\n                self.menus.message = Some(format!(\"Could not join the room, {last_err}.\"));\n            }\n        }",
            );
            fs::write(&lib_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_COOP_MOD_V4") {
            src = src.replace(
                "// BLUEORB_COOP_MOD_V3",
                "// BLUEORB_COOP_MOD_V3\n// BLUEORB_COOP_MOD_V4",
            );
            src = src.replace(
                "in_battle: !rpc_frame.in_overworld,",
                "in_battle: rpc_frame.local_in_battle,",
            );
            src = src.replace(
                "if settings.coop_enabled && (!menus.menu_open || coop_frame.room_connected)",
                "if settings.coop_enabled && (!menus.menu_open || coop_frame.room_connected || !coop_frame.peers.is_empty())",
            );
            fs::write(&lib_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_MAC_SHORTCUTS_V1") {
            src = src.replace(
                "// BLUEORB_COOP_MOD_V4",
                "// BLUEORB_COOP_MOD_V4\n// BLUEORB_MAC_SHORTCUTS_V1",
            );
            src = src.replace(
                "    discord: discord::DiscordRpcRuntime,",
                "    discord: discord::DiscordRpcRuntime,\n    modifiers: winit::keyboard::ModifiersState,\n    pending_recompile: Option<Wanted>,",
            );
            src = src.replace(
                "        discord: discord::DiscordRpcRuntime::new(),",
                "        discord: discord::DiscordRpcRuntime::new(),\n        modifiers: winit::keyboard::ModifiersState::empty(),\n        pending_recompile: None,",
            );
            src = src.replace(
                "                WindowEvent::Focused(false) => {\n                    self.bottom_mouse_down = false;\n                    self.fast_forward_key = false;\n                    self.keyboard.release();\n                }",
                "                WindowEvent::Focused(false) => {\n                    self.bottom_mouse_down = false;\n                    self.modifiers = winit::keyboard::ModifiersState::empty();\n                    self.keyboard.release();\n                }",
            );
            src = src.replace(
                "                WindowEvent::KeyboardInput { event, .. } => self.key(event, false),",
                "                WindowEvent::ModifiersChanged(mods) => self.modifiers = mods.state(),\n                WindowEvent::KeyboardInput { event, .. } => self.key(event, false),",
            );
            src = src.replace(
                "            WindowEvent::Focused(false) => {\n                self.fast_forward_key = false;\n                self.blow(false);\n                self.keyboard.release();\n            }",
                "            WindowEvent::Focused(false) => {\n                self.modifiers = winit::keyboard::ModifiersState::empty();\n                self.blow(false);\n                self.keyboard.release();\n            }",
            );
            src = src.replace(
                "            WindowEvent::KeyboardInput { event, .. } => self.key(event, consumed),",
                "            WindowEvent::ModifiersChanged(mods) => self.modifiers = mods.state(),\n            WindowEvent::KeyboardInput { event, .. } => self.key(event, consumed),",
            );
            src = src.replace(
                "        if pressed && !event.repeat {\n            match code {",
                "        if pressed && !event.repeat && (self.modifiers.super_key() || self.modifiers.control_key()) {\n            match code {\n                KeyCode::Digit4 => {\n                    self.menus.multiplayer_open = !self.menus.multiplayer_open;\n                    if self.menus.multiplayer_open {\n                        self.menus.menu_open = false;\n                    }\n                    return;\n                }\n                KeyCode::KeyM if self.modifiers.shift_key() => {\n                    self.menus.multiplayer_open = !self.menus.multiplayer_open;\n                    if self.menus.multiplayer_open {\n                        self.menus.menu_open = false;\n                    }\n                    return;\n                }\n                KeyCode::Digit6 => {\n                    let shapes = settings::TopShape::ALL;\n                    let idx = shapes.iter().position(|&s| s == self.active.top_shape).unwrap_or(0);\n                    self.set_top_shape(shapes[(idx + 1) % shapes.len()]);\n                    return;\n                }\n                KeyCode::Digit7 => {\n                    let cooled = self.last_dual_toggle.is_none_or(|t| t.elapsed() >= Duration::from_millis(350));\n                    if cooled && self.game.is_some() {\n                        self.last_dual_toggle = Some(Instant::now());\n                        self.toggle_dual_windows();\n                    }\n                    return;\n                }\n                KeyCode::KeyD if self.modifiers.shift_key() => {\n                    let cooled = self.last_dual_toggle.is_none_or(|t| t.elapsed() >= Duration::from_millis(350));\n                    if cooled && self.game.is_some() {\n                        self.last_dual_toggle = Some(Instant::now());\n                        self.toggle_dual_windows();\n                    }\n                    return;\n                }\n                KeyCode::KeyF if self.modifiers.shift_key() => {\n                    self.toggle_fullscreen();\n                    return;\n                }\n                KeyCode::KeyP => {\n                    self.paused = !self.paused;\n                    log::info!(\"{}\", if self.paused { \"paused\" } else { \"resumed\" });\n                    return;\n                }\n                _ => {}\n            }\n        }\n        if pressed && !event.repeat {\n            match code {",
            );
            fs::write(&lib_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_NATIVE_NPC_V1") {
            src = src.replace(
                "// BLUEORB_MAC_SHORTCUTS_V1",
                "// BLUEORB_MAC_SHORTCUTS_V1\n// BLUEORB_NATIVE_NPC_V1",
            );
            src = src.replace(
                "            Action::ToggleCoopPreview => self.coop.preview_buddy = !self.coop.preview_buddy,",
                "            Action::ToggleCoopPreview => self.coop.preview_buddy = !self.coop.preview_buddy,\n            Action::ToggleNativeNpcSync => self.coop.native_3d_npc_sync = !self.coop.native_3d_npc_sync,",
            );
            fs::write(&lib_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_HOTKEYS_V1") {
            src = src.replace(
                "// BLUEORB_NATIVE_NPC_V1",
                "// BLUEORB_NATIVE_NPC_V1\n// BLUEORB_HOTKEYS_V1",
            );
            let rebind = r#"        if !(self.menus.settings_open || self.menus.menu_open) {
            self.menus.rebinding_hotkey = None;
            self.menus.rebinding = None;
            self.menus.rebinding_pad = None;
        }
        if let (true, Some(index)) = (pressed, self.menus.rebinding_hotkey) {
            self.menus.rebinding_hotkey = None;
            if code != KeyCode::Escape {
                if let Some((_, key)) = self.settings.hotkeys.all_mut().into_iter().nth(index) {
                    *key = code;
                }
                self.apply_settings();
            }
            return;
        }
        // a binding waiting for a key takes it, Escape leaves it as it was"#;
            src = src.replace(
                "        // a binding waiting for a key takes it, Escape leaves it as it was",
                rebind,
            );
            src = src.replace("        if code == KeyCode::F7 {", "        if code == self.settings.hotkeys.dual_screen {");
            let old_arms = r#"                KeyCode::F1 => {
                    self.paused = !self.paused;
                    log::info!("{}", if self.paused { "paused" } else { "resumed" });
                }
                KeyCode::F4 => {
                    self.menus.multiplayer_open = !self.menus.multiplayer_open;
                    if self.menus.multiplayer_open {
                        self.menus.menu_open = false;
                    }
                }
                KeyCode::F6 => {
                    let shapes = settings::TopShape::ALL;
                    let idx = shapes.iter().position(|&s| s == self.active.top_shape).unwrap_or(0);
                    self.set_top_shape(shapes[(idx + 1) % shapes.len()]);
                }
                KeyCode::F9 => self.set_layout(self.active.layout.next()),
                KeyCode::F10 if self.active.layout.other_screen() != self.active.layout => self.set_layout(self.active.layout.other_screen()),
                KeyCode::F11 => self.toggle_fullscreen(),
                KeyCode::F5 if self.game.is_some() => self.save_state(),
                KeyCode::F8 if self.game.is_some() => self.load_state(),
"#;
            src = src.replace(old_arms, "");
            let dispatch = r#"        if pressed && !event.repeat {
            let hk = self.settings.hotkeys.clone();
            let mut handled = true;
            if code == hk.pause {
                self.paused = !self.paused;
                log::info!("{}", if self.paused { "paused" } else { "resumed" });
            } else if code == hk.multiplayer {
                self.menus.multiplayer_open = !self.menus.multiplayer_open;
                if self.menus.multiplayer_open {
                    self.menus.menu_open = false;
                }
            } else if code == hk.ultrawide {
                let shapes = settings::TopShape::ALL;
                let idx = shapes.iter().position(|&s| s == self.active.top_shape).unwrap_or(0);
                self.set_top_shape(shapes[(idx + 1) % shapes.len()]);
            } else if code == hk.cycle_layout {
                self.set_layout(self.active.layout.next());
            } else if code == hk.swap_screen && self.active.layout.other_screen() != self.active.layout {
                self.set_layout(self.active.layout.other_screen());
            } else if code == hk.fullscreen {
                self.toggle_fullscreen();
            } else if code == hk.save_state && self.game.is_some() {
                self.save_state();
            } else if code == hk.load_state && self.game.is_some() {
                self.load_state();
            } else {
                handled = false;
            }
            if handled {
                return;
            }
        }
        if pressed && !event.repeat {
            match code {
                KeyCode::Escape if self.game.is_some() => {"#;
            src = src.replace(
                "        if pressed && !event.repeat {\n            match code {\n                KeyCode::Escape if self.game.is_some() => {",
                dispatch,
            );
            fs::write(&lib_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_NO_MULTI_V1") {
            src = src.replace("// BLUEORB_HOTKEYS_V1", "// BLUEORB_HOTKEYS_V1\n// BLUEORB_NO_MULTI_V1");
            src = src.replace(
                "            } else if code == hk.multiplayer {\n                self.menus.multiplayer_open = !self.menus.multiplayer_open;\n                if self.menus.multiplayer_open {\n                    self.menus.menu_open = false;\n                }\n            } else if code == hk.ultrawide {",
                "            } else if code == hk.ultrawide {",
            );
            let two_arms = r#"                KeyCode::Digit4 => {
                    self.menus.multiplayer_open = !self.menus.multiplayer_open;
                    if self.menus.multiplayer_open {
                        self.menus.menu_open = false;
                    }
                    return;
                }
                KeyCode::KeyM if self.modifiers.shift_key() => {
                    self.menus.multiplayer_open = !self.menus.multiplayer_open;
                    if self.menus.multiplayer_open {
                        self.menus.menu_open = false;
                    }
                    return;
                }
"#;
            src = src.replace(two_arms, "");
            src = src.replace(
                "                KeyCode::Escape if self.game.is_some() => {",
                "                KeyCode::Escape if self.game.is_none() => {\n                    if self.menus.mods_open || self.menus.feedback_open || self.menus.install_loc_open || self.menus.recompile_prompt.is_some() || launcher_ui::is_any_modal_open() {\n                        return;\n                    }\n                    self.menus.settings_open = !self.menus.settings_open;\n                    return;\n                }\n                KeyCode::Escape if self.game.is_some() && !self.settings.keys.binds(KeyCode::Escape) => {",
            );
            src = src.replace(
                "if settings.coop_enabled && (!menus.menu_open || coop_frame.room_connected || !coop_frame.peers.is_empty()) {",
                "if false {",
            );
            src = src.replace(
                "            if menus.multiplayer_open {\n                actions.extend(coop::draw_multiplayer_window(",
                "            if false && menus.multiplayer_open {\n                actions.extend(coop::draw_multiplayer_window(",
            );
            fs::write(&lib_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_STEAM_CONTROLLER_V1") {
            src = src.replace(
                "mod pro_controller;",
                "// BLUEORB_STEAM_CONTROLLER_V1\nmod pro_controller;\nmod steam_controller;\nmod macos_gc;",
            );
            fs::write(&lib_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("mod rom_mods;") {
            src = src.replace("mod steam_controller;", "mod steam_controller;\nmod rom_mods;");
            fs::write(&lib_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("mod controller_ui;") {
            src = src.replace("mod rom_mods;", "mod rom_mods;\nmod controller_ui;\nmod launcher_ui;\nmod pokebank;\nmod gb_recomp;\nmod gba_recomp;\nmod nds_recomp;\nmod gb3d;\nmod mods;");
            src = src.replace(
                "        self.gamepads.set_buttons(self.settings.pad.clone());",
                "        self.gamepads.set_buttons(self.settings.pad.clone());\n        self.gamepads.set_deadzone(self.settings.stick_deadzone);\n        self.gamepads.set_active_device(self.settings.active_controller_id.clone());",
            );
            src = src.replace(
                "                self.start();",
                "                self.gamepads.set_deadzone(self.settings.stick_deadzone);\n                self.gamepads.set_active_device(self.settings.active_controller_id.clone());\n                self.start();",
            );
            src = src.replace(
                "        let withheld = tab && (in_game || (repeat && self.game.is_some()));",
                "        let rebinding_any = self.menus.rebinding.is_some() || self.menus.rebinding_hotkey.is_some() || self.menus.rebinding_pad.is_some();\n        let withheld = (tab && (in_game || (repeat && self.game.is_some()))) || (rebinding_any && matches!(event, WindowEvent::KeyboardInput { .. }));",
            );
            src = src.replace(
                "        let (menus, library, settings, jobs, waiting) = (&mut self.menus, &self.library, &mut self.settings, &self.jobs, &self.waiting);",
                "        self.menus.connected_controllers = self.gamepads.connected_devices();\n        let (menus, library, settings, jobs, waiting) = (&mut self.menus, &self.library, &mut self.settings, &self.jobs, &self.waiting);",
            );
            src = src.replace(
                "        for button in self.gamepads.poll() {\n            if let Some(index) = self.menus.rebinding_pad.take() {\n                if let Some((_, bound)) = self.settings.pad.all_mut().into_iter().nth(index) {\n                    *bound = button;\n                }\n                self.apply_settings();\n            } else if button == gilrs::Button::Mode && self.game.is_some() && !self.settings.pad.clone().all_mut().into_iter().any(|(_, b)| *b == button) {\n                self.menus.menu_open = !self.menus.menu_open;\n                self.keyboard.release();\n            }\n        }",
                "        let rebinding_pad_now = self.menus.rebinding_pad.is_some();\n        for button in self.gamepads.poll_with_rebind(rebinding_pad_now) {\n            if let Some(index) = self.menus.rebinding_pad.take() {\n                if let Some((action_name, bound)) = self.settings.pad.all_mut().into_iter().nth(index) {\n                    *bound = button;\n                    self.menus.toast = Some((format!(\"Bound {action_name} -> {}\", gamepad::button_name(button)), Instant::now()));\n                }\n                self.apply_settings();\n            } else if button == gilrs::Button::Mode && self.game.is_some() && !self.settings.pad.clone().all_mut().into_iter().any(|(_, b)| *b == button) {\n                self.menus.menu_open = !self.menus.menu_open;\n                self.keyboard.release();\n            } else if self.game.is_none() {\n                launcher_ui::handle_gamepad_button(\n                    button,\n                    &mut self.settings,\n                    &mut self.menus.settings_open,\n                    &mut self.menus.mods_open,\n                    &mut self.menus.feedback_open,\n                    &mut self.menus.install_loc_open,\n                );\n            }\n        }\n        if self.game.is_none() && !rebinding_pad_now {\n            let pad_state = self.gamepads.apply(zakuro_core::services::hid::InputState::default());\n            let modal_open = self.menus.settings_open || self.menus.mods_open || self.menus.feedback_open || self.menus.install_loc_open;\n            launcher_ui::handle_gamepad_stick(pad_state.circle_x, pad_state.circle_y, &mut self.settings, modal_open);\n        }",
            );
            src = src.replace(
                "                if let Some((_, key)) = self.settings.keys.all_mut().into_iter().nth(index) {\n                    *key = code;\n                }\n                self.apply_settings();",
                "                if let Some((action_name, key)) = self.settings.keys.all_mut().into_iter().nth(index) {\n                    *key = code;\n                    self.menus.toast = Some((format!(\"Bound {action_name} -> {code:?}\"), Instant::now()));\n                }\n                self.apply_settings();",
            );
            src = src.replace(
                "                if let Some((_, key)) = self.settings.hotkeys.all_mut().into_iter().nth(index) {\n                    *key = code;\n                }\n                self.apply_settings();",
                "                if let Some((action_name, key)) = self.settings.hotkeys.all_mut().into_iter().nth(index) {\n                    *key = code;\n                    self.menus.toast = Some((format!(\"Bound {action_name} -> {code:?}\"), Instant::now()));\n                }\n                self.apply_settings();",
            );
            fs::write(&lib_rs, src.clone()).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_ROM_MODS_V1") {
            src = src.replace(
                "            self.jobs.push(Job::start(&game.path, update, game.program_id, &game.name, self.data_dir.as_deref(), toolchain));",
                "            // BLUEORB_ROM_MODS_V1\n            let _ = rom_mods::sync_oras_mods(&game.path, game.program_id, self.data_dir.as_deref(), self.settings.oras_include_omega_ruby, self.settings.oras_level_trade_evos);\n            self.jobs.push(Job::start(&game.path, update, game.program_id, &game.name, self.data_dir.as_deref(), toolchain));",
            );
            src = src.replace(
                "            self.jobs.push(Job::start(&wanted.path, addon_upd.as_deref(), wanted.program_id, &gname, self.data_dir.as_deref(), toolchain));",
                "            let _ = rom_mods::sync_oras_mods(&wanted.path, wanted.program_id, self.data_dir.as_deref(), self.settings.oras_include_omega_ruby, self.settings.oras_level_trade_evos);\n            self.jobs.push(Job::start(&wanted.path, addon_upd.as_deref(), wanted.program_id, &gname, self.data_dir.as_deref(), toolchain));",
            );
            src = src.replace(
                "                Stage::Done => {\n                    self.library.recompiled(program_id);",
                "                Stage::Done => {\n                    self.settings.last_recompiled_version = controller_ui::BLUEORB_RECOMP_VERSION;\n                    self.settings.save();\n                    self.library.recompiled(program_id);",
            );
            src = src.replace(
                "            Action::Play(path) => {\n                if let Err(error) = self.play(&path) {\n                    self.menus.message = Some(error);\n                }\n            }",
                "            Action::Play(path) => {\n                let pid = self.library.games.iter().find(|g| g.path == path).map(|g| g.program_id)\n                    .or_else(|| zakuro_fs::Title::load(&path).ok().map(|t| t.program_id()));\n                if let Some(pid) = pid {\n                    let _ = rom_mods::sync_oras_mods(&path, pid, self.data_dir.as_deref(), self.settings.oras_include_omega_ruby, self.settings.oras_level_trade_evos);\n                    let already_recompiled = self.linked.is_some_and(|l| l.program_id() == pid)\n                        || zakuro_core::recompiled::installed(pid).is_some();\n                    if !already_recompiled {\n                        self.request_recompile(Wanted { program_id: pid, path });\n                    } else if self.settings.last_recompiled_version < controller_ui::BLUEORB_RECOMP_VERSION {\n                        self.menus.recompile_prompt = Some((pid, path));\n                    } else if let Err(error) = self.play(&path) {\n                        self.menus.message = Some(error);\n                    }\n                } else if let Err(error) = self.play(&path) {\n                    self.menus.message = Some(error);\n                }\n            }\n            Action::ForceRecompileRom(path) => {\n                let pid = self.library.games.iter().find(|g| g.path == path).map(|g| g.program_id)\n                    .or_else(|| zakuro_fs::Title::load(&path).ok().map(|t| t.program_id()));\n                if let Some(pid) = pid {\n                    if let Some(old_lib) = zakuro_core::recompiled::installed(pid) {\n                        let _ = std::fs::remove_file(&old_lib);\n                    }\n                    let _ = rom_mods::sync_oras_mods(&path, pid, self.data_dir.as_deref(), self.settings.oras_include_omega_ruby, self.settings.oras_level_trade_evos);\n                    self.request_recompile(Wanted { program_id: pid, path });\n                }\n            }\n            Action::LaunchWithoutRecompile(path) => {\n                self.settings.last_recompiled_version = controller_ui::BLUEORB_RECOMP_VERSION;\n                self.settings.save();\n                let pid = self.library.games.iter().find(|g| g.path == path).map(|g| g.program_id)\n                    .or_else(|| zakuro_fs::Title::load(&path).ok().map(|t| t.program_id()));\n                if let Some(pid) = pid {\n                    let _ = rom_mods::sync_oras_mods(&path, pid, self.data_dir.as_deref(), self.settings.oras_include_omega_ruby, self.settings.oras_level_trade_evos);\n                }\n                if let Err(error) = self.play(&path) {\n                    self.menus.message = Some(error);\n                }\n            }",
            );
            fs::write(&lib_rs, src).map_err(|e| e.to_string())?;
        }
    }

    // 4h. `zig.rs` : empêcher les fenêtres cmd Windows lors du téléchargement/extraction de Zig (`tar`/`curl`/`zig --version`)
    let zig_rs = zakuro_src.join("zig.rs");
    if zig_rs.exists() {
        let mut src = read_lf(&zig_rs).map_err(|e| e.to_string())?;
        if src.contains("let cmd = hidden_command(program);") {
            src = src.replace(
                "let cmd = hidden_command(program);",
                "let cmd = std::process::Command::new(program);",
            );
            fs::write(&zig_rs, &src).map_err(|e| e.to_string())?;
        }
        if !src.contains("BLUEORB_ZIG_NO_WINDOW") {
            src = src.replace("Command::new(program)", "hidden_command(program)");
            src = src.replace("Command::new(self.program())", "hidden_command(self.program())");
            src = src.replace("Command::new(\"tar\")", "hidden_command(\"tar\")");
            src = src.replace(
                "use recomp3ds::compile::Compiler;",
                "use recomp3ds::compile::Compiler;\n\n// BLUEORB_ZIG_NO_WINDOW\nfn hidden_command(program: &str) -> Command {\n    let cmd = std::process::Command::new(program);\n    #[cfg(windows)]\n    {\n        use std::os::windows::process::CommandExt;\n        let mut cmd = cmd;\n        cmd.creation_flags(0x0800_0000);\n        return cmd;\n    }\n    #[allow(unreachable_code)]\n    cmd\n}",
            );
            fs::write(&zig_rs, src).map_err(|e| e.to_string())?;
        }
    }

    Ok(())
}

/// Writes `settings.toml` (`frame_interpolation = false` and `language = "english"` by default).
pub fn write_remaster_settings_toml(
    settings_path: &Path,
    title_id: &str,
    internal_res: u32,
    no_outlines: bool,
    unlock_turbo_60: bool,
    language_code: u32,
    top_aspect: &str,
    dual_windows: bool,
    force_overwrite: bool,
) -> Result<(), String> {
    if settings_path.exists() && !force_overwrite {
        return Ok(());
    }
    if let Some(parent) = settings_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }

    let lang_name = match language_code {
        0 => "japanese",
        1 => "english",
        2 => "french",
        3 => "german",
        4 => "italian",
        5 => "spanish",
        _ => "english",
    };

    let layout_str = if dual_windows {
        "separate_windows"
    } else {
        "stacked"
    };

    let mut active_enhancements = Vec::new();
    if no_outlines {
        active_enhancements.push("\"No Outlines (HD)\"");
    }
    if unlock_turbo_60 {
        active_enhancements.push("\"60 FPS\"");
    }
    let enh_list = active_enhancements.join(", ");

    let toml_text = format!(
        r#"# Configuration BlueOrb (zéro clignotement 60 Hz par défaut)
language = "{lang}"
renderer = "vulkan"
hardware_rasterizer = true
resolution = {res}
texture_packs = true
frame_interpolation = false
recompiled = true
scale = 2
layout = "{layout}"
orientation = "north"
filter = "sharp"
integer_scale = false
top_shape = "{top_shape}"
stereo = "off"
depth_3d = 50
swap_eyes = false
volume = 1.0
mute = false
show_fps = false

[enhancements]
{tid} = [{enh}]
"#,
        lang = lang_name,
        res = internal_res.clamp(1, 10),
        layout = layout_str,
        top_shape = top_aspect,
        tid = title_id,
        enh = enh_list,
    );

    fs::write(settings_path, toml_text).map_err(|e| e.to_string())
}

const CONSOLE_THEME_FN_RS: &str = r#"
// BLUEORB_CONSOLE_THEME
fn apply_blueorb_console_theme(ctx: &egui::Context) {
    use egui::{Color32, CornerRadius, CursorIcon, FontFamily, FontId, Shadow, Stroke, TextStyle, Theme};
    ctx.set_theme(Theme::Dark);
    ctx.all_styles_mut(|style| {
        // Apple-style typography: SF Pro-like, clean and modern
        style.text_styles.insert(TextStyle::Small, FontId::new(11.5, FontFamily::Proportional));
        style.text_styles.insert(TextStyle::Body, FontId::new(13.0, FontFamily::Proportional));
        style.text_styles.insert(TextStyle::Button, FontId::new(13.0, FontFamily::Proportional));
        style.text_styles.insert(TextStyle::Heading, FontId::new(18.0, FontFamily::Proportional));
        style.text_styles.insert(TextStyle::Monospace, FontId::new(12.0, FontFamily::Monospace));

        // Generous spacing for Apple's clean aesthetic
        style.spacing.item_spacing = egui::vec2(10.0, 8.0);
        style.spacing.button_padding = egui::vec2(16.0, 8.0);
        style.spacing.window_margin = egui::Margin::same(16);

        let v = &mut style.visuals;
        v.dark_mode = true;
        // Apple's dark mode: deep blacks with subtle warmth
        v.window_fill = Color32::from_rgb(28, 28, 30);
        v.panel_fill = Color32::from_rgb(28, 28, 30);
        v.faint_bg_color = Color32::from_rgb(36, 36, 38);
        v.extreme_bg_color = Color32::from_rgb(18, 18, 20);
        v.code_bg_color = Color32::from_rgb(18, 18, 20);
        // Larger corner radius for Apple's rounded aesthetic
        v.window_corner_radius = CornerRadius::same(12);
        v.menu_corner_radius = CornerRadius::same(10);
        // Subtle borders
        v.window_stroke = Stroke::new(0.5, Color32::from_rgb(60, 60, 64));
        // Soft, diffused shadows like macOS
        v.window_shadow = Shadow {
            offset: [0, 12],
            blur: 32,
            spread: 0,
            color: Color32::from_black_alpha(100),
        };
        v.popup_shadow = Shadow {
            offset: [0, 6],
            blur: 20,
            spread: 0,
            color: Color32::from_black_alpha(80),
        };
        v.slider_trailing_fill = true;
        v.interact_cursor = Some(CursorIcon::PointingHand);
        // Apple's system blue accent
        v.selection.bg_fill = Color32::from_rgb(10, 132, 255);
        v.selection.stroke = Stroke::new(1.0, Color32::WHITE);

        // Non-interactive elements: subtle, elevated
        v.widgets.noninteractive.bg_fill = Color32::from_rgb(36, 36, 38);
        v.widgets.noninteractive.weak_bg_fill = Color32::from_rgb(36, 36, 38);
        v.widgets.noninteractive.bg_stroke = Stroke::new(0.5, Color32::from_rgb(56, 56, 60));
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, Color32::from_rgb(235, 235, 240));
        v.widgets.noninteractive.corner_radius = CornerRadius::same(10);

        // Inactive buttons: clean, minimal
        v.widgets.inactive.bg_fill = Color32::from_rgb(44, 44, 46);
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(44, 44, 46);
        v.widgets.inactive.bg_stroke = Stroke::new(0.5, Color32::from_rgb(64, 64, 68));
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, Color32::from_rgb(235, 235, 240));
        v.widgets.inactive.corner_radius = CornerRadius::same(8);

        // Hovered: subtle lift with Apple's signature brightness
        v.widgets.hovered.bg_fill = Color32::from_rgb(54, 54, 58);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(54, 54, 58);
        v.widgets.hovered.bg_stroke = Stroke::new(0.5, Color32::from_rgb(74, 74, 80));
        v.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
        v.widgets.hovered.corner_radius = CornerRadius::same(8);

        // Active: Apple's system blue
        v.widgets.active.bg_fill = Color32::from_rgb(10, 132, 255);
        v.widgets.active.weak_bg_fill = Color32::from_rgb(10, 132, 255);
        v.widgets.active.bg_stroke = Stroke::new(0.5, Color32::from_rgb(64, 156, 255));
        v.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
        v.widgets.active.corner_radius = CornerRadius::same(8);

        v.widgets.open = v.widgets.hovered;
    });
}
"#;

const ONBOARDING_LIBRARY_FN_RS: &str = r#"    /// Full-bleed Apple Dark Glass 8-game Nintendo 3DS Pokémon launcher.
    pub fn library(&mut self, ui: &mut egui::Ui, library: &Library, settings: &mut Settings, jobs: &[Job], waiting: &[Wanted]) -> Vec<Action> {
        // BLUEORB_LAUNCHER_UI_V3
        let mut actions = Vec::new();
        let _ = (
            self.background.get(ui.ctx(), None),
            idle(library.games.iter().map(Game::wanted), jobs, waiting),
        );

        let show_install_apps = can_install_to_applications();

        let ws_frame = egui::Frame::NONE
            .fill(Color32::from_rgb(12, 14, 20))
            .inner_margin(egui::Margin::ZERO);

        egui::CentralPanel::default().frame(ws_frame).show(ui, |ui| {
            let bg_tex = {
                let ocean_tex = self.icons.entry(PathBuf::from("__blueorb_ocean_bg__")).or_insert_with(|| {
                    let img = blueorb_load_ocean_scenery();
                    ui.ctx().load_texture("blueorb_ocean_bg", img, egui::TextureOptions::LINEAR)
                });
                Some((ocean_tex.id(), ocean_tex.size()))
            };

            let launcher_actions = crate::launcher_ui::draw_multi_pokemon_launcher(
                ui,
                bg_tex,
                library,
                &mut self.icons,
                settings,
                jobs,
                &self.update_status,
                &mut self.settings_open,
                &mut self.mods_open,
                &mut self.feedback_open,
                &mut self.game_settings,
                show_install_apps,
                &mut self.toast,
            );
            actions.extend(launcher_actions);

            // Feedback & Support modal
            crate::controller_ui::draw_feedback_modal(
                ui.ctx(),
                &mut self.feedback_open,
                &mut self.feedback_copied_at,
            );

            // Recompile prompt modal (after BlueOrb update)
            if let Some(recomp_act) = crate::controller_ui::draw_recompile_prompt_modal(
                ui.ctx(),
                &mut self.recompile_prompt,
                settings,
            ) {
                actions.push(recomp_act);
            }

            // First-launch Install Location modal (Portable / Default / Custom)
            if let Some(loc_act) = crate::controller_ui::draw_install_location_modal(
                ui.ctx(),
                &mut self.install_loc_open,
                &mut self.install_loc_choice,
                &mut self.install_loc_custom,
            ) {
                actions.push(loc_act);
            }

            // Per-game Mods modal (Installed + GameBanana API v11)
            let data_dir = crate::storage::active_data_dir().unwrap_or_else(|| std::path::PathBuf::from("BlueOrbData"));
            let active_tid = crate::launcher_ui::active_selected_title(settings);
            let active_spec = crate::launcher_ui::spec_for_title(active_tid);
            crate::controller_ui::draw_mods_modal(
                ui.ctx(),
                &mut self.mods_open,
                &mut self.mods,
                &data_dir,
                active_spec.title_id,
                active_spec.full_name,
                active_spec.gamebanana_id,
            );
        });
        actions
    }

"#;

const WIDE_CONSOLE_GAME_MENU_RS: &str = r#"    /// BLUEORB_WIDE_CONSOLE_MENU: Clean native desktop pause overlay (English by default)
    #[allow(clippy::too_many_arguments)]
    pub fn game(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        program_id: Option<u64>,
        fps: Option<f32>,
        recompiled: bool,
        fast: bool,
        jobs: &[Job],
        waiting: usize,
        saved: Option<&str>,
        settings: &mut Settings,
        cheats: Option<&[(String, bool, String, bool)]>,
        active_layout: Screens,
        active_top_shape: TopShape,
    ) -> Vec<Action> {
        let mut actions = Vec::new();
        let before_settings = settings.clone();
        let ctx = ui.ctx().clone();

        let hud_frame = || {
            egui::Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(17, 17, 20, 224))
                .stroke(egui::Stroke::new(1.0, Color32::from_rgb(54, 54, 62)))
                .corner_radius(egui::CornerRadius::same(4))
                .inner_margin(egui::Margin::symmetric(10, 5))
        };

        if let Some((text, since)) = &self.toast {
            if since.elapsed() < std::time::Duration::from_millis(2200) {
                egui::Area::new(egui::Id::new("toast"))
                    .order(egui::Order::Foreground)
                    .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, 12.0))
                    .interactable(false)
                    .show(&ctx, |ui| {
                        hud_frame().show(ui, |ui| {
                            ui.label(RichText::new(text).size(13.0).color(Color32::from_rgb(236, 236, 240)));
                        });
                    });
                ctx.request_repaint();
            } else {
                self.toast = None;
            }
        }
        if fast && !self.menu_open {
            egui::Area::new(egui::Id::new("fast forward"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::RIGHT_TOP, Vec2::new(-10.0, 10.0))
                .interactable(false)
                .show(&ctx, |ui| {
                    hud_frame().show(ui, |ui| {
                        ui.label(RichText::new("Fast Forward").size(12.0).monospace());
                    });
                });
        }
        if let Some(fps) = fps.filter(|_| !self.menu_open) {
            egui::Area::new(egui::Id::new("fps"))
                .order(egui::Order::Foreground)
                .fixed_pos(egui::pos2(10.0, 10.0))
                .interactable(false)
                .show(&ctx, |ui| {
                    hud_frame().show(ui, |ui| {
                        ui.label(RichText::new(format!("{fps:.0} FPS")).size(12.0).monospace());
                    });
                });
        }
        if !self.menu_open {
            return actions;
        }

        let nav_tabs: [(u8, &str); 5] = [
            (0, "Game"),
            (1, "Display"),
            (2, "Graphics & Audio"),
            (3, "Controls"),
            (4, "System & Cheats"),
        ];

        let total_w = ui.available_width();
        let wide_mode = total_w >= 540.0;

        if wide_mode {
            let sidebar_w = 196.0;
            let sidebar_frame = egui::Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(18, 18, 21, 248))
                .inner_margin(egui::Margin::symmetric(14, 18));

            egui::Panel::left("blueorb_pause_sidebar")
                .resizable(false)
                .exact_size(sidebar_w)
                .show_separator_line(true)
                .frame(sidebar_frame)
                .show(ui, |ui| {
                    let item_w = ui.available_width();

                    egui::Panel::bottom("blueorb_pause_sidebar_footer")
                        .resizable(false)
                        .show_separator_line(false)
                        .frame(egui::Frame::NONE.inner_margin(egui::Margin { left: 0, right: 0, top: 8, bottom: 0 }))
                        .show(ui, |ui| {
                            if console_primary_button(ui, item_w, 34.0, "Resume") {
                                actions.push(Action::Resume);
                            }
                            ui.add_space(6.0);
                            if console_danger_button(ui, item_w, 32.0, "Quit") {
                                actions.push(Action::Quit);
                            }
                        });

                    ui.label(RichText::new(name).size(14.5).strong().color(Color32::from_rgb(236, 236, 240)));
                    ui.label(
                        RichText::new(if recompiled { "Native AOT" } else { "Interpreter" })
                            .size(11.5)
                            .monospace()
                            .color(Color32::from_rgb(130, 130, 140)),
                    );
                    ui.add_space(14.0);

                    ui.spacing_mut().item_spacing.y = 4.0;
                    for (idx, title) in nav_tabs {
                        if console_nav_button(ui, item_w, title, self.tab == idx) {
                            self.tab = idx;
                        }
                    }
                });
        } else {
            let top_frame = egui::Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(18, 18, 21, 248))
                .inner_margin(egui::Margin::symmetric(10, 8));

            egui::Panel::top("blueorb_pause_topbar")
                .resizable(false)
                .show_separator_line(true)
                .frame(top_frame)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (idx, title) in nav_tabs {
                            let sel = self.tab == idx;
                            let btn = egui::Button::new(
                                RichText::new(title)
                                    .size(12.5)
                                    .color(if sel { Color32::WHITE } else { Color32::from_rgb(170, 170, 180) }),
                            )
                            .fill(if sel { Color32::from_rgb(56, 98, 154) } else { Color32::from_rgb(30, 30, 35) });
                            if ui.add(btn).clicked() {
                                self.tab = idx;
                            }
                        }
                    });
                });
        }

        let central_margin_x: i8 = if wide_mode { 24 } else { 14 };
        let central_frame = egui::Frame::NONE
            .fill(Color32::from_rgba_unmultiplied(24, 24, 27, 245))
            .inner_margin(egui::Margin::symmetric(central_margin_x, 18));

        egui::CentralPanel::default().frame(central_frame).show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("blueorb_pause_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let body_w = (ui.available_width() - 10.0).clamp(240.0, 680.0);
                    ui.set_max_width(body_w);
                    self.draw_console_tab_body(
                        ui,
                        body_w,
                        program_id,
                        jobs,
                        waiting,
                        saved,
                        settings,
                        cheats,
                        active_layout,
                        active_top_shape,
                        &mut actions,
                    );
                    ui.add_space(12.0);
                });
        });

        if *settings != before_settings {
            if let Some(pid) = program_id {
                if let Some(own) = settings.per_game.get_mut(&game_key(pid)) {
                    if own.resolution.is_some() {
                        own.resolution = Some(settings.resolution);
                    }
                    if own.frame_interpolation.is_some() {
                        own.frame_interpolation = Some(settings.frame_interpolation);
                    }
                    if own.scale.is_some() {
                        own.scale = Some(settings.scale);
                    }
                    if own.filter.is_some() {
                        own.filter = Some(settings.filter);
                    }
                    if own.integer_scale.is_some() {
                        own.integer_scale = Some(settings.integer_scale);
                    }
                    // Always apply language setting, even if not previously set
                    own.language = Some(settings.language);
                }
            }
            actions.push(Action::Settings);
        }
        actions
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_console_tab_body(
        &mut self,
        ui: &mut egui::Ui,
        width: f32,
        program_id: Option<u64>,
        jobs: &[Job],
        waiting: usize,
        saved: Option<&str>,
        settings: &mut Settings,
        cheats: Option<&[(String, bool, String, bool)]>,
        active_layout: Screens,
        active_top_shape: TopShape,
        actions: &mut Vec<Action>,
    ) {
        match self.tab {
            0 => {
                // TAB 0: GAME
                ui.label(RichText::new("Paused").size(18.0).strong().color(Color32::from_rgb(238, 238, 242)));
                let layout_desc = match active_layout {
                    Screens::Stacked => "Stacked",
                    Screens::LargeTop => "Large Top",
                    Screens::SideBySide => "Side by Side",
                    Screens::SeparateWindows => "Dual Window",
                    Screens::TopOnly => "Top Only",
                    Screens::BottomOnly => "Bottom Only",
                };
                let ratio_desc = match active_top_shape {
                    TopShape::Console => "5:3",
                    TopShape::Wide16x9 => "16:9",
                    TopShape::Wide21x9 => "21:9",
                    TopShape::Wide32x9 => "32:9",
                };
                ui.label(
                    RichText::new(format!("{ratio_desc}  ·  {layout_desc}"))
                        .size(12.5)
                        .monospace()
                        .color(Color32::from_rgb(136, 136, 146)),
                );
                ui.add_space(14.0);

                let third = (width - 16.0) / 3.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if console_primary_button(ui, third, 34.0, "Resume (Esc)") {
                        actions.push(Action::Resume);
                    }
                    if console_secondary_button(ui, third, 34.0, "Fullscreen (F11)", true) {
                        actions.push(Action::Fullscreen);
                    }
                    if console_secondary_button(ui, third, 34.0, "Reset", true) {
                        actions.push(Action::Reset);
                    }
                });

                ui.add_space(14.0);

                console_card(ui, width, |ui, cw| {
                    let state_info = saved.unwrap_or("Empty");
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Save States").size(14.0).strong().color(Color32::from_rgb(236, 236, 240)));
                        ui.label(RichText::new(format!("·  Slot {} ({state_info})", self.slot)).size(12.5).color(Color32::from_rgb(140, 140, 150)));
                    });
                    ui.add_space(8.0);

                    let slot_opts: [(u8, &str); 9] = [
                        (1, "1"), (2, "2"), (3, "3"), (4, "4"), (5, "5"), (6, "6"), (7, "7"), (8, "8"), (9, "9"),
                    ];
                    if let Some(s) = console_segmented(ui, cw, 32.0, self.slot, &slot_opts, "slots_seg") {
                        self.slot = s;
                    }

                    ui.add_space(10.0);
                    let half = (cw - 8.0) / 2.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if console_secondary_button(ui, half, 32.0, "Save State (F5)", true) {
                            actions.push(Action::SaveState);
                        }
                        if console_secondary_button(ui, half, 32.0, "Load State (F8)", saved.is_some()) {
                            actions.push(Action::LoadState);
                        }
                    });
                });

                ui.add_space(12.0);
                let half_bot = (width - 8.0) / 2.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if console_secondary_button(ui, half_bot, 32.0, "Change ROM…", true) {
                        actions.push(Action::PickRomFile);
                    }
                    if console_danger_button(ui, half_bot, 32.0, "Quit") {
                        actions.push(Action::Quit);
                    }
                });

                for job in jobs.iter().filter(|job| !job.stage().finished()) {
                    ui.add_space(8.0);
                    ui.label(&job.name);
                    progress(ui, job);
                }
                if waiting > 0 {
                    ui.label(RichText::new(format!("{waiting} queued")).weak());
                }
            }

            1 => {
                // TAB 1: DISPLAY
                ui.label(RichText::new("Display").size(18.0).strong().color(Color32::from_rgb(238, 238, 242)));
                ui.add_space(10.0);

                let card_w = (width - 10.0) / 2.0;
                let row1 = [
                    (Screens::Stacked, "Stacked (Default)", "Top screen above touch screen", 0u8),
                    (Screens::SeparateWindows, "Dual Window (F7)", "Detach touch screen into its own window", 3),
                ];
                let row2 = [
                    (Screens::LargeTop, "Large Top", "Main display with compact touch panel", 1u8),
                    (Screens::SideBySide, "Side by Side", "Horizontal dual-screen layout", 2),
                ];
                for row in [row1, row2] {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        for (lay, title, sub, icon_kind) in row {
                            let selected = active_layout == lay;
                            if console_screen_layout_card(ui, Vec2::new(card_w, 64.0), title, sub, icon_kind, selected) && !selected {
                                if lay == Screens::SeparateWindows {
                                    actions.push(Action::ToggleDualWindows);
                                } else {
                                    actions.push(Action::SetLayout(lay));
                                }
                            }
                        }
                    });
                    ui.add_space(8.0);
                }

                ui.add_space(6.0);
                console_card(ui, width, |ui, cw| {
                    ui.label(RichText::new("Top Screen Aspect Ratio (F6)").size(13.5).strong().color(Color32::from_rgb(232, 232, 238)));
                    ui.add_space(6.0);
                    let shape_opts = [
                        (TopShape::Console, "5:3 Native"),
                        (TopShape::Wide16x9, "16:9"),
                        (TopShape::Wide21x9, "21:9"),
                        (TopShape::Wide32x9, "32:9"),
                    ];
                    if let Some(chosen) = console_segmented(ui, cw, 32.0, active_top_shape, &shape_opts, "shape_seg") {
                        actions.push(Action::SetTopShape(chosen));
                    }

                    ui.add_space(12.0);
                    ui.label(RichText::new("Window Scale").size(13.5).strong().color(Color32::from_rgb(232, 232, 238)));
                    ui.add_space(6.0);
                    let scales = [(1u32, "1x"), (2, "2x"), (3, "3x"), (4, "4x")];
                    if let Some(s) = console_segmented(ui, cw, 32.0, settings.scale.clamp(1, 4), &scales, "scale_seg") {
                        settings.scale = s;
                        actions.push(Action::Settings);
                    }

                    ui.add_space(12.0);
                    ui.label(RichText::new("Scaling Filter").size(13.5).strong().color(Color32::from_rgb(232, 232, 238)));
                    ui.add_space(6.0);
                    let filters = [
                        (Filter::Sharp, "Sharp"),
                        (Filter::Smooth, "Bilinear"),
                        (Filter::Pixels, "Nearest"),
                    ];
                    if let Some(f) = console_segmented(ui, cw, 32.0, settings.filter, &filters, "filter_seg") {
                        settings.filter = f;
                        actions.push(Action::Settings);
                    }
                });
            }

            2 => {
                // TAB 2: GRAPHICS & AUDIO
                ui.label(RichText::new("Graphics & Audio").size(18.0).strong().color(Color32::from_rgb(238, 238, 242)));
                ui.add_space(10.0);

                console_card(ui, width, |ui, cw| {
                    ui.label(RichText::new("Internal 3D Resolution (applies on restart)").size(13.5).strong().color(Color32::from_rgb(232, 232, 238)));
                    ui.add_space(6.0);
                    let res_opts = [
                        (1u32, "1x (240p)"),
                        (3, "3x (720p)"),
                        (4, "4x (1080p)"),
                        (5, "5x (1440p)"),
                        (8, "8x (4K)"),
                    ];
                    let current_preset = match settings.resolution {
                        0..=2 => 1,
                        3 => 3,
                        4 => 4,
                        5..=6 => 5,
                        _ => 8,
                    };
                    if let Some(r) = console_segmented(ui, cw, 32.0, current_preset, &res_opts, "res_seg") {
                        settings.resolution = r;
                        actions.push(Action::Settings);
                    }

                    if let Some(cheat_list) = cheats {
                        for (idx, (cname, enabled, notes, builtin)) in cheat_list.iter().enumerate() {
                            if !*builtin {
                                continue;
                            }
                            ui.add_space(8.0);
                            ui.separator();
                            ui.add_space(6.0);
                            let mut current = *enabled;
                            let title_en = if cname.contains("No Outlines") {
                                "No Outlines (HD)"
                            } else if cname == "60 FPS" {
                                "60 FPS Speedup (2x)"
                            } else {
                                cname.as_str()
                            };
                            if console_toggle_row(ui, cw, title_en, notes.as_str(), &mut current) {
                                actions.push(Action::Cheat(idx, current));
                            }
                        }
                    }

                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(6.0);
                    let mut fi = settings.frame_interpolation;
                    if console_toggle_row(
                        ui,
                        cw,
                        "Frame Interpolation (60 Hz)",
                        "Interpolates slow camera motion between 30 FPS frames.",
                        &mut fi,
                    ) {
                        settings.frame_interpolation = fi;
                        actions.push(Action::Settings);
                    }

                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(6.0);
                    let mut tp = settings.texture_packs;
                    if console_toggle_row(
                        ui,
                        cw,
                        "Custom Texture Packs",
                        "Loads replacement PNG textures from the Mods folder.",
                        &mut tp,
                    ) {
                        settings.texture_packs = tp;
                        actions.push(Action::Settings);
                    }
                });

                ui.add_space(12.0);

                console_card(ui, width, |ui, cw| {
                    let pct = (settings.volume * 100.0).round() as i32;
                    ui.label(RichText::new(format!("Master Volume ({pct}%)")).size(13.5).strong().color(Color32::from_rgb(232, 232, 238)));
                    ui.add_space(4.0);
                    ui.spacing_mut().slider_width = cw;
                    let old_vol = settings.volume;
                    ui.add(egui::Slider::new(&mut settings.volume, 0.0..=1.0).show_value(false));
                    if (settings.volume - old_vol).abs() > 0.001 {
                        actions.push(Action::Settings);
                    }

                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(6.0);
                    let mut mute = settings.mute;
                    if console_toggle_row(ui, cw, "Mute Audio", "", &mut mute) {
                        settings.mute = mute;
                        actions.push(Action::Settings);
                    }

                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(6.0);
                    let mut sfps = settings.show_fps;
                    if console_toggle_row(ui, cw, "Show FPS Counter", "", &mut sfps) {
                        settings.show_fps = sfps;
                        actions.push(Action::Settings);
                    }

                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(8.0);
                    ui.label(RichText::new("System Language (applies on restart)").size(13.5).strong().color(Color32::from_rgb(232, 232, 238)));
                    ui.add_space(6.0);
                    let lang_opts = [
                        (Language::English, "English"),
                        (Language::French, "Français"),
                        (Language::Japanese, "日本語"),
                        (Language::German, "Deutsch"),
                        (Language::Spanish, "Español"),
                        (Language::Italian, "Italiano"),
                    ];
                    if let Some(l) = console_segmented(ui, cw, 32.0, settings.language, &lang_opts, "lang_seg") {
                        settings.language = l;
                        actions.push(Action::Settings);
                    }
                });
            }

            3 => {
                // TAB 3: CONTROLS
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Controls").size(18.0).strong().color(Color32::from_rgb(238, 238, 242)));
                    let rem = (ui.available_width() - 136.0).max(0.0);
                    ui.add_space(rem);
                    if console_secondary_button(ui, 132.0, 28.0, "Reset Defaults", true) {
                        settings.keys = Keys::default();
                        settings.pad = PadButtons::default();
                        self.rebinding = None;
                        self.rebinding_pad = None;
                    }
                });
                ui.add_space(10.0);

                console_card(ui, width, |ui, cw| {
                    ui.label(RichText::new("Keyboard").size(14.0).strong().color(Color32::from_rgb(236, 236, 240)));
                    ui.add_space(6.0);
                    for (i, (kname, key)) in settings.keys.all_mut().into_iter().enumerate() {
                        let waiting_this = self.rebinding == Some(i);
                        let badge = if waiting_this { "Press key…".to_owned() } else { key_name(*key) };
                        if console_binding_row(ui, cw, friendly_control_name(kname), &badge, waiting_this) {
                            self.rebinding = Some(i);
                            self.rebinding_pad = None;
                            self.rebinding_hotkey = None;
                        }
                    }
                });

                ui.add_space(12.0);

                console_card(ui, width, |ui, cw| {
                    ui.label(RichText::new("Controller").size(14.0).strong().color(Color32::from_rgb(236, 236, 240)));
                    ui.add_space(6.0);
                    for (i, (bname, button)) in settings.pad.all_mut().into_iter().enumerate() {
                        let waiting_this = self.rebinding_pad == Some(i);
                        let badge = if waiting_this { "Press button…" } else { button_name(*button) };
                        if console_binding_row(ui, cw, friendly_control_name(bname), badge, waiting_this) {
                            self.rebinding_pad = Some(i);
                            self.rebinding = None;
                            self.rebinding_hotkey = None;
                        }
                    }
                });
            }

            _ => {
                // TAB 4: SYSTEM & CHEATS
                ui.label(RichText::new("System & Cheats").size(18.0).strong().color(Color32::from_rgb(238, 238, 242)));
                ui.add_space(10.0);

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if console_secondary_button(ui, width, 32.0, "Load Camera Image / QR…", true) {
                        actions.push(Action::ChooseCameraPicture);
                    }
                });

                let half = (width - 8.0) / 2.0;
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    // Always show Mods button - use program_id if available, otherwise 0 for generic mods folder
                    let pid = program_id.unwrap_or(0);
                    if console_secondary_button(ui, half, 32.0, "Open Mods Folder", true) {
                        actions.push(Action::Mods(pid));
                    }
                    if console_secondary_button(ui, half, 32.0, "Open Cheats Folder", true) {
                        actions.push(Action::CheatsFolder);
                    }
                });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if console_secondary_button(ui, width, 32.0, "Back to Launcher", true) {
                        actions.push(Action::Library);
                    }
                });

                ui.add_space(8.0);
                if console_secondary_button(ui, width, 32.0, "Clean Residual Build Files…", true) {
                    actions.push(Action::CleanResiduals);
                }

                ui.add_space(12.0);

                console_card(ui, width, |ui, cw| {
                    ui.label(RichText::new("Action Replay Cheats").size(14.0).strong().color(Color32::from_rgb(236, 236, 240)));
                    ui.add_space(6.0);
                    let btn_half = (cw - 8.0) / 2.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if console_secondary_button(ui, btn_half, 30.0, "Reload Cheats", true) {
                            actions.push(Action::ReloadCheats);
                        }
                        if console_secondary_button(ui, btn_half, 30.0, "Open Cheats Folder", true) {
                            actions.push(Action::CheatsFolder);
                        }
                    });
                    ui.add_space(8.0);

                    if let Some(cheat_list) = cheats {
                        let user_cheats: Vec<_> = cheat_list.iter().enumerate().filter(|(_, c)| !c.3).collect();
                        if user_cheats.is_empty() {
                            ui.label(
                                RichText::new("No custom cheat codes configured.")
                                    .size(12.5)
                                    .color(Color32::from_rgb(138, 138, 148)),
                            );
                        } else {
                            for (idx, (cname, enabled, notes, _)) in user_cheats {
                                let mut on = *enabled;
                                if console_toggle_row(ui, cw, cname, notes, &mut on) {
                                    actions.push(Action::Cheat(idx, on));
                                }
                                ui.add_space(4.0);
                            }
                        }
                    }

                    ui.add_space(8.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.cheat_name)
                            .hint_text("Cheat name")
                            .margin(egui::Margin::symmetric(8, 6))
                            .desired_width(cw),
                    );
                    ui.add_space(6.0);
                    ui.add(
                        egui::TextEdit::multiline(&mut self.cheat_code)
                            .hint_text("00000000 00000000")
                            .margin(egui::Margin::symmetric(8, 6))
                            .desired_rows(3)
                            .desired_width(cw)
                            .font(egui::TextStyle::Monospace),
                    );
                    ui.add_space(6.0);
                    if console_primary_button(ui, 132.0, 30.0, "Add Cheat") && !self.cheat_code.trim().is_empty() {
                        actions.push(Action::AddCheat(
                            std::mem::take(&mut self.cheat_name),
                            std::mem::take(&mut self.cheat_code),
                        ));
                    }
                });
            }
        }
    }"#;

const WIDE_CONSOLE_WIDGET_HELPERS_RS: &str = r#"
fn friendly_control_name(raw: &str) -> &str {
    raw
}

fn can_install_to_applications() -> bool {
    #[cfg(target_os = "macos")]
    {
        if std::env::var_os("CI").is_some() || crate::prepare::managed_by_launcher() {
            return false;
        }
        let Ok(exe) = std::env::current_exe() else { return false };
        let Some(bundle) = exe.ancestors().nth(3) else { return false };
        if bundle.extension().and_then(|e| e.to_str()) != Some("app") {
            return false;
        }
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        !bundle.starts_with("/Applications") && !bundle.starts_with(home.join("Applications"))
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// Loads the embedded 16:9 hand-painted royalty-free twilight ocean illustration.
fn blueorb_load_ocean_scenery() -> egui::ColorImage {
    const BG_BYTES: &[u8] = include_bytes!("launcher_bg.jpg");
    if let Ok(img) = image::load_from_memory(BG_BYTES) {
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        return egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
    }
    egui::ColorImage::filled([2, 2], Color32::from_rgb(10, 20, 38))
}

#[allow(dead_code)]
fn paint_diveball_emblem(painter: &egui::Painter, center: egui::Pos2, r: f32) {
    // Clean geometric Dive-Ball vector icon painted directly via egui primitives
    painter.circle_filled(center, r, Color32::from_rgb(232, 238, 246));
    // Upper Sapphire hemisphere clip
    let top_clip = egui::Rect::from_min_max(
        egui::pos2(center.x - r - 1.0, center.y - r - 1.0),
        egui::pos2(center.x + r + 1.0, center.y - r * 0.04),
    );
    let tp = painter.with_clip_rect(top_clip);
    tp.circle_filled(center, r, Color32::from_rgb(24, 108, 218));
    // Aqua upper cap
    let cap_clip = egui::Rect::from_min_max(
        egui::pos2(center.x - r - 1.0, center.y - r - 1.0),
        egui::pos2(center.x + r + 1.0, center.y - r * 0.48),
    );
    painter.with_clip_rect(cap_clip).circle_filled(center, r, Color32::from_rgb(86, 184, 248));
    // White wave accent band
    let wave_clip = egui::Rect::from_min_max(
        egui::pos2(center.x - r - 1.0, center.y - r * 0.25),
        egui::pos2(center.x + r + 1.0, center.y - r * 0.14),
    );
    painter.with_clip_rect(wave_clip).circle_filled(center, r * 0.96, Color32::from_rgb(212, 242, 255));

    // Equatorial dark seam
    let seam_h = (r * 0.16).max(1.8);
    let ball_clip = egui::Rect::from_center_size(center, Vec2::splat(r * 2.0));
    painter.with_clip_rect(ball_clip).rect_filled(
        egui::Rect::from_center_size(center, Vec2::new(r * 2.0, seam_h)),
        egui::CornerRadius::ZERO,
        Color32::from_rgb(24, 28, 36),
    );
    painter.circle_stroke(center, r, egui::Stroke::new(1.0, Color32::from_rgb(20, 24, 32)));

    // Center clasp ring + sapphire button
    painter.circle_filled(center, r * 0.36, Color32::from_rgb(24, 28, 36));
    painter.circle_filled(center, r * 0.25, Color32::from_rgb(240, 244, 250));
    painter.circle_filled(center, r * 0.14, Color32::from_rgb(56, 182, 255));
}

#[allow(dead_code)]
fn paint_vertical_gradient(painter: &egui::Painter, rect: egui::Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

#[allow(dead_code)]
fn paint_horizontal_progress_bar(painter: &egui::Painter, rect: egui::Rect, fraction: f32) {
    let rounding = egui::CornerRadius::same(5);
    painter.rect_filled(rect, rounding, Color32::from_rgb(12, 24, 38));
    painter.rect_stroke(
        rect,
        rounding,
        egui::Stroke::new(1.2, Color32::from_rgb(42, 74, 112)),
        egui::StrokeKind::Inside,
    );
    let f = fraction.clamp(0.0, 1.0);
    if f <= 0.0 {
        return;
    }
    let inner = rect.shrink(2.0);
    let fill_w = (inner.width() * f).max(6.0).min(inner.width());
    let fill_rect = egui::Rect::from_min_size(inner.min, Vec2::new(fill_w, inner.height()));
    painter.rect_filled(fill_rect, egui::CornerRadius::same(3), Color32::from_rgb(30, 100, 180));
}

fn launcher_glass_button(ui: &mut egui::Ui, label: &str, enabled: bool) -> bool {
    // Apple-style button: clean, elevated, with subtle depth
    let font = egui::FontId::proportional(13.0);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE);
    let w = (galley.size().x + 32.0).max(84.0);
    let sense = if enabled { egui::Sense::click() } else { egui::Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 34.0), sense);
    if ui.is_rect_visible(rect) {
        let rounding = egui::CornerRadius::same(8);
        let down = enabled && resp.is_pointer_button_down_on();
        let face = if down {
            egui::Rect::from_min_max(egui::pos2(rect.left(), rect.top() + 1.0), rect.max)
        } else {
            egui::Rect::from_min_max(rect.min, egui::pos2(rect.right(), rect.bottom() - 1.0))
        };
        let (fill, stroke) = if !enabled {
            (Color32::from_rgb(28, 28, 30), Color32::from_rgb(48, 48, 52))
        } else if down {
            (Color32::from_rgb(8, 104, 216), Color32::from_rgb(64, 156, 255))
        } else if resp.hovered() {
            (Color32::from_rgb(32, 120, 232), Color32::from_rgb(64, 156, 255))
        } else {
            (Color32::from_rgb(10, 132, 255), Color32::from_rgb(10, 132, 255))
        };
        if !down && enabled {
            // Subtle shadow for depth
            ui.painter().rect_filled(rect, rounding, Color32::from_rgb(8, 100, 200));
        }
        ui.painter().rect_filled(face, rounding, fill);
        ui.painter().rect_stroke(face, rounding, egui::Stroke::new(0.5, stroke), egui::StrokeKind::Inside);
        let text_col = if enabled {
            Color32::WHITE
        } else {
            Color32::from_rgb(120, 120, 128)
        };
        ui.painter().text(face.center(), egui::Align2::CENTER_CENTER, label, font, text_col);
    }
    enabled && resp.clicked()
}

fn launcher_secondary_hero_button(ui: &mut egui::Ui, width: f32, height: f32, label: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let rounding = egui::CornerRadius::same(8);
        let down = resp.is_pointer_button_down_on();
        let face = if down {
            egui::Rect::from_min_max(egui::pos2(rect.left(), rect.top() + 3.0), rect.max)
        } else {
            egui::Rect::from_min_max(rect.min, egui::pos2(rect.right(), rect.bottom() - 3.0))
        };
        let (fill, stroke) = if down {
            (Color32::from_rgb(24, 44, 68), Color32::from_rgb(92, 164, 242))
        } else if resp.hovered() {
            (Color32::from_rgb(42, 74, 112), Color32::from_rgb(92, 164, 242))
        } else {
            (Color32::from_rgb(30, 54, 84), Color32::from_rgb(66, 108, 158))
        };
        if !down {
            ui.painter().rect_filled(rect, rounding, Color32::from_rgb(12, 24, 38));
        }
        ui.painter().rect_filled(face, rounding, fill);
        ui.painter().rect_stroke(face, rounding, egui::Stroke::new(1.3, stroke), egui::StrokeKind::Inside);
        ui.painter().text(
            face.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(13.5),
            Color32::from_rgb(240, 246, 252),
        );
    }
    resp.clicked()
}

fn launcher_hero_cta(ui: &mut egui::Ui, width: f32, height: f32, label: &str, with_play_icon: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let rounding = egui::CornerRadius::same(8);
        let down = resp.is_pointer_button_down_on();
        let face = if down {
            egui::Rect::from_min_max(egui::pos2(rect.left(), rect.top() + 3.0), rect.max)
        } else {
            egui::Rect::from_min_max(rect.min, egui::pos2(rect.right(), rect.bottom() - 4.0))
        };
        let (fill, stroke_col) = if down {
            (Color32::from_rgb(23, 80, 145), Color32::from_rgb(92, 164, 242))
        } else if resp.hovered() {
            (Color32::from_rgb(38, 117, 204), Color32::from_rgb(124, 186, 250))
        } else {
            (Color32::from_rgb(30, 100, 180), Color32::from_rgb(92, 164, 242))
        };
        if !down {
            ui.painter().rect_filled(rect, rounding, Color32::from_rgb(15, 54, 102));
        }
        ui.painter().rect_filled(face, rounding, fill);
        ui.painter().rect_stroke(face, rounding, egui::Stroke::new(1.4, stroke_col), egui::StrokeKind::Inside);

        let font = egui::FontId::proportional(15.5);
        if with_play_icon {
            let galley = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE);
            let total_w = 13.0 + 8.0 + galley.size().x;
            let start_x = face.center().x - total_w * 0.5;
            let cy = face.center().y;
            ui.painter().add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(start_x, cy - 6.0),
                    egui::pos2(start_x + 11.0, cy),
                    egui::pos2(start_x, cy + 6.0),
                ],
                Color32::WHITE,
                egui::Stroke::NONE,
            ));
            ui.painter().text(
                egui::pos2(start_x + 19.0, cy),
                egui::Align2::LEFT_CENTER,
                label,
                font,
                Color32::WHITE,
            );
        } else {
            ui.painter().text(face.center(), egui::Align2::CENTER_CENTER, label, font, Color32::WHITE);
        }
    }
    resp.clicked()
}

fn launcher_key_hint(ui: &mut egui::Ui, key: &str, desc: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        egui::Frame::NONE
            .fill(Color32::from_rgba_unmultiplied(24, 38, 64, 176))
            .stroke(egui::Stroke::new(1.0, Color32::from_rgba_unmultiplied(150, 200, 255, 48)))
            .corner_radius(egui::CornerRadius::same(4))
            .inner_margin(egui::Margin::symmetric(6, 1))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(key)
                        .size(10.5)
                        .strong()
                        .monospace()
                        .color(Color32::from_rgb(206, 224, 248)),
                );
            });
        ui.label(RichText::new(desc).size(11.5).color(Color32::from_rgb(154, 172, 198)));
    });
}

fn console_nav_button(ui: &mut egui::Ui, width: f32, label: &str, active: bool) -> bool {
    // Apple-style navigation button
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 36.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let bg = if active {
            Color32::from_rgb(44, 44, 46)
        } else if hovered {
            Color32::from_rgb(36, 36, 38)
        } else {
            Color32::TRANSPARENT
        };
        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, egui::CornerRadius::same(8), bg);
        }
        if active {
            // Apple-style accent bar
            let bar = egui::Rect::from_min_size(
                egui::pos2(rect.left() + 3.0, rect.top() + 8.0),
                Vec2::new(3.0, rect.height() - 16.0),
            );
            ui.painter().rect_filled(bar, egui::CornerRadius::same(2), Color32::from_rgb(10, 132, 255));
        }
        let text_col = if active || hovered {
            Color32::from_rgb(240, 240, 245)
        } else {
            Color32::from_rgb(152, 152, 160)
        };
        ui.painter().text(
            egui::pos2(rect.left() + 14.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(13.0),
            text_col,
        );
    }
    resp.clicked()
}

fn console_primary_button(ui: &mut egui::Ui, width: f32, height: f32, label: &str) -> bool {
    // Apple-style primary button
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let down = resp.is_pointer_button_down_on();
        let fill = if down {
            Color32::from_rgb(8, 104, 216)
        } else if resp.hovered() {
            Color32::from_rgb(32, 120, 232)
        } else {
            Color32::from_rgb(10, 132, 255)
        };
        ui.painter().rect_filled(rect, egui::CornerRadius::same(8), fill);
        ui.painter().rect_stroke(
            rect,
            egui::CornerRadius::same(8),
            egui::Stroke::new(0.5, Color32::from_rgb(64, 156, 255)),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(13.0),
            Color32::WHITE,
        );
    }
    resp.clicked()
}

fn console_secondary_button(ui: &mut egui::Ui, width: f32, height: f32, label: &str, enabled: bool) -> bool {
    let sense = if enabled { egui::Sense::click() } else { egui::Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), sense);
    if ui.is_rect_visible(rect) {
        let fill = if !enabled {
            Color32::from_rgb(28, 28, 32)
        } else if resp.is_pointer_button_down_on() {
            Color32::from_rgb(54, 54, 62)
        } else if resp.hovered() {
            Color32::from_rgb(46, 46, 53)
        } else {
            Color32::from_rgb(38, 38, 44)
        };
        ui.painter().rect_filled(rect, egui::CornerRadius::same(4), fill);
        ui.painter().rect_stroke(
            rect,
            egui::CornerRadius::same(4),
            egui::Stroke::new(1.0, Color32::from_rgb(62, 62, 71)),
            egui::StrokeKind::Inside,
        );
        let col = if enabled {
            Color32::from_rgb(232, 232, 238)
        } else {
            Color32::from_rgb(104, 104, 114)
        };
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(12.5),
            col,
        );
    }
    enabled && resp.clicked()
}

fn console_danger_button(ui: &mut egui::Ui, width: f32, height: f32, label: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if resp.hovered() {
            Color32::from_rgb(72, 32, 34)
        } else {
            Color32::from_rgb(46, 25, 27)
        };
        ui.painter().rect_filled(rect, egui::CornerRadius::same(4), fill);
        ui.painter().rect_stroke(
            rect,
            egui::CornerRadius::same(4),
            egui::Stroke::new(1.0, Color32::from_rgb(104, 50, 54)),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(12.5),
            Color32::from_rgb(244, 168, 168),
        );
    }
    resp.clicked()
}

fn console_card(ui: &mut egui::Ui, width: f32, body: impl FnOnce(&mut egui::Ui, f32)) {
    // Apple-style card: elevated, rounded, subtle border
    egui::Frame::NONE
        .fill(Color32::from_rgb(36, 36, 38))
        .stroke(egui::Stroke::new(0.5, Color32::from_rgb(56, 56, 60)))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            let cw = (width - 34.0).max(160.0);
            ui.set_min_width(cw);
            ui.set_max_width(cw);
            body(ui, cw);
        });
}

fn console_segmented<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    current: T,
    options: &[(T, &str)],
    id_salt: &str,
) -> Option<T> {
    // Apple-style segmented control: pill-shaped, clean
    let mut picked = None;
    let (outer_rect, _) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::hover());
    if ui.is_rect_visible(outer_rect) {
        // Subtle background container
        ui.painter().rect_filled(outer_rect, egui::CornerRadius::same(8), Color32::from_rgb(28, 28, 30));
        ui.painter().rect_stroke(
            outer_rect,
            egui::CornerRadius::same(8),
            egui::Stroke::new(0.5, Color32::from_rgb(56, 56, 60)),
            egui::StrokeKind::Inside,
        );
    }
    let inner = outer_rect.shrink(4.0);
    let n = options.len().max(1) as f32;
    let gap = 4.0;
    let item_w = ((inner.width() - gap * (n - 1.0)) / n).max(12.0);

    for (idx, &(val, label)) in options.iter().enumerate() {
        let x0 = inner.left() + (idx as f32) * (item_w + gap);
        let item_rect = egui::Rect::from_min_size(egui::pos2(x0, inner.top()), Vec2::new(item_w, inner.height()));
        let resp = ui.interact(item_rect, ui.make_persistent_id((id_salt, idx)), egui::Sense::click());
        let selected = val == current;
        if ui.is_rect_visible(item_rect) {
            if selected {
                // Apple's system blue for selected segment
                ui.painter().rect_filled(item_rect, egui::CornerRadius::same(6), Color32::from_rgb(10, 132, 255));
            } else if resp.hovered() {
                ui.painter().rect_filled(item_rect, egui::CornerRadius::same(6), Color32::from_rgb(44, 44, 46));
            }
            let col = if selected || resp.hovered() {
                Color32::WHITE
            } else {
                Color32::from_rgb(152, 152, 160)
            };
            ui.painter().text(
                item_rect.center(),
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional(12.0),
                col,
            );
        }
        if resp.clicked() && !selected {
            picked = Some(val);
        }
    }
    picked
}

fn console_toggle_row(ui: &mut egui::Ui, width: f32, title: &str, subtitle: &str, value: &mut bool) -> bool {
    // Apple-style toggle row: clean, iOS-like switch
    let row_h = if subtitle.is_empty() { 32.0 } else { 44.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, row_h), egui::Sense::click());
    let mut changed = false;
    if resp.clicked() {
        *value = !*value;
        changed = true;
    }
    if ui.is_rect_visible(rect) {
        // iOS-style switch: larger, more rounded
        let switch_w = 51.0;
        let switch_h = 31.0;
        let switch_rect = egui::Rect::from_min_size(
            egui::pos2(rect.right() - switch_w, rect.center().y - switch_h * 0.5),
            Vec2::new(switch_w, switch_h),
        );
        let track = if *value {
            Color32::from_rgb(48, 209, 88) // iOS green
        } else if resp.hovered() {
            Color32::from_rgb(88, 88, 92)
        } else {
            Color32::from_rgb(68, 68, 72)
        };
        ui.painter().rect_filled(switch_rect, egui::CornerRadius::same(16), track);
        // White knob with subtle shadow
        let knob_x = if *value { switch_rect.right() - 15.5 } else { switch_rect.left() + 15.5 };
        ui.painter().circle_filled(egui::pos2(knob_x, switch_rect.center().y), 13.5, Color32::WHITE);

        let text_clip = egui::Rect::from_min_max(rect.min, egui::pos2(switch_rect.left() - 16.0, rect.bottom()));
        let tp = ui.painter().with_clip_rect(text_clip);
        if subtitle.is_empty() {
            tp.text(
                egui::pos2(rect.left(), rect.center().y),
                egui::Align2::LEFT_CENTER,
                title,
                egui::FontId::proportional(13.0),
                Color32::from_rgb(235, 235, 240),
            );
        } else {
            tp.text(
                egui::pos2(rect.left(), rect.top() + 12.0),
                egui::Align2::LEFT_CENTER,
                title,
                egui::FontId::proportional(13.0),
                Color32::from_rgb(235, 235, 240),
            );
            tp.text(
                egui::pos2(rect.left(), rect.top() + 30.0),
                egui::Align2::LEFT_CENTER,
                subtitle,
                egui::FontId::proportional(11.5),
                Color32::from_rgb(142, 142, 150),
            );
        }
    }
    changed
}

fn console_binding_row(ui: &mut egui::Ui, width: f32, label: &str, badge: &str, active: bool) -> bool {
    // Apple-style binding row
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 34.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        if resp.hovered() {
            ui.painter().rect_filled(rect, egui::CornerRadius::same(8), Color32::from_rgb(44, 44, 46));
        }
        ui.painter().text(
            egui::pos2(rect.left() + 6.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(13.0),
            Color32::from_rgb(235, 235, 240),
        );
        let badge_rect = egui::Rect::from_min_size(
            egui::pos2(rect.right() - 124.0, rect.center().y - 13.0),
            Vec2::new(120.0, 26.0),
        );
        let fill = if active {
            Color32::from_rgb(10, 132, 255) // Apple system blue
        } else {
            Color32::from_rgb(28, 28, 30)
        };
        ui.painter().rect_filled(badge_rect, egui::CornerRadius::same(6), fill);
        ui.painter().rect_stroke(
            badge_rect,
            egui::CornerRadius::same(6),
            egui::Stroke::new(0.5, Color32::from_rgb(64, 64, 68)),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            badge_rect.center(),
            egui::Align2::CENTER_CENTER,
            badge,
            egui::FontId::monospace(11.5),
            Color32::WHITE,
        );
    }
    resp.clicked()
}

fn console_screen_layout_card(
    ui: &mut egui::Ui,
    size: Vec2,
    title: &str,
    subtitle: &str,
    kind: u8,
    selected: bool,
) -> bool {
    // Apple-style layout card: clean, elevated
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let bg = if selected {
            Color32::from_rgb(36, 48, 64) // Subtle blue tint for selected
        } else if resp.hovered() {
            Color32::from_rgb(44, 44, 46)
        } else {
            Color32::from_rgb(36, 36, 38)
        };
        let border = if selected {
            egui::Stroke::new(1.5, Color32::from_rgb(10, 132, 255)) // Apple blue
        } else if resp.hovered() {
            egui::Stroke::new(0.5, Color32::from_rgb(74, 74, 80))
        } else {
            egui::Stroke::new(0.5, Color32::from_rgb(56, 56, 60))
        };
        ui.painter().rect_filled(rect, egui::CornerRadius::same(12), bg);
        ui.painter().rect_stroke(rect, egui::CornerRadius::same(12), border, egui::StrokeKind::Inside);

        let cx = rect.left() + 36.0;
        let cy = rect.center().y;
        let top_fill = if selected {
            Color32::from_rgb(10, 132, 255) // Apple blue
        } else {
            Color32::from_rgb(142, 142, 150)
        };
        let bot_fill = if selected {
            Color32::from_rgba_unmultiplied(10, 132, 255, 165)
        } else {
            Color32::from_rgba_unmultiplied(142, 142, 150, 140)
        };

        match kind {
            0 => {
                let r_top = egui::Rect::from_center_size(egui::pos2(cx, cy - 10.0), Vec2::new(32.0, 16.0));
                let r_bot = egui::Rect::from_center_size(egui::pos2(cx, cy + 10.0), Vec2::new(24.0, 14.0));
                ui.painter().rect_filled(r_top, egui::CornerRadius::same(3), top_fill);
                ui.painter().rect_filled(r_bot, egui::CornerRadius::same(3), bot_fill);
            }
            1 => {
                let r_top = egui::Rect::from_center_size(egui::pos2(cx - 8.0, cy), Vec2::new(30.0, 20.0));
                let r_bot = egui::Rect::from_center_size(egui::pos2(cx + 15.0, cy + 4.0), Vec2::new(14.0, 12.0));
                ui.painter().rect_filled(r_top, egui::CornerRadius::same(3), top_fill);
                ui.painter().rect_filled(r_bot, egui::CornerRadius::same(3), bot_fill);
            }
            2 => {
                let r_top = egui::Rect::from_center_size(egui::pos2(cx - 12.0, cy), Vec2::new(22.0, 15.0));
                let r_bot = egui::Rect::from_center_size(egui::pos2(cx + 12.0, cy), Vec2::new(19.0, 15.0));
                ui.painter().rect_filled(r_top, egui::CornerRadius::same(3), top_fill);
                ui.painter().rect_filled(r_bot, egui::CornerRadius::same(3), bot_fill);
            }
            _ => {
                let w1 = egui::Rect::from_center_size(egui::pos2(cx - 8.0, cy - 4.0), Vec2::new(28.0, 18.0));
                let w2 = egui::Rect::from_center_size(egui::pos2(cx + 10.0, cy + 5.0), Vec2::new(23.0, 16.0));
                ui.painter().rect_filled(w1, egui::CornerRadius::same(3), top_fill);
                ui.painter().rect_filled(w2.expand(2.0), egui::CornerRadius::same(4), bg);
                ui.painter().rect_filled(w2, egui::CornerRadius::same(3), bot_fill);
            }
        }

        let text_clip = egui::Rect::from_min_max(
            egui::pos2(rect.left() + 68.0, rect.top() + 6.0),
            egui::pos2(rect.right() - 10.0, rect.bottom() - 6.0),
        );
        let tp = ui.painter().with_clip_rect(text_clip);
        tp.text(
            egui::pos2(rect.left() + 68.0, rect.center().y - 9.0),
            egui::Align2::LEFT_CENTER,
            title,
            egui::FontId::proportional(13.0),
            Color32::from_rgb(235, 235, 240),
        );
        tp.text(
            egui::pos2(rect.left() + 68.0, rect.center().y + 10.0),
            egui::Align2::LEFT_CENTER,
            subtitle,
            egui::FontId::proportional(11.5),
            Color32::from_rgb(142, 142, 150),
        );
    }
    resp.clicked()
}
"#;

const MOVE_TO_APPLICATIONS_RS: &str = r#"
// BLUEORB_MOVE_TO_APPLICATIONS
/// On first launch outside /Applications, offers to install the bundle there (like most Mac apps do).
#[cfg(target_os = "macos")]
fn blueorb_offer_move_to_applications() {
    use std::path::{Path, PathBuf};

    if std::env::var_os("CI").is_some()
        || std::env::var_os("RECOMPLAUNCHER").is_some()
        || std::env::args().skip(1).any(|a| a.starts_with('-'))
    {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    // .../BlueOrb.app/Contents/MacOS/BlueOrb
    let Some(bundle) = exe.ancestors().nth(3).map(Path::to_path_buf) else { return };
    if bundle.extension().and_then(|e| e.to_str()) != Some("app") {
        return;
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    if bundle.starts_with("/Applications") || bundle.starts_with(home.join("Applications")) {
        return;
    }
    let stamp_dir = home.join("Library/Application Support/BlueOrb");
    let stamp = stamp_dir.join(".skip_move_to_applications");
    if stamp.exists() {
        return;
    }

    let answer = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Info)
        .set_title("Move to Applications folder?")
        .set_description(
            "BlueOrb is not in your Applications folder.\n\nMove it there now so it appears in Launchpad and Spotlight?",
        )
        .set_buttons(rfd::MessageButtons::YesNo)
        .show();
    if answer != rfd::MessageDialogResult::Yes {
        let _ = std::fs::create_dir_all(&stamp_dir);
        let _ = std::fs::write(&stamp, b"1");
        return;
    }

    let name = bundle.file_name().map(|n| n.to_os_string()).unwrap_or_else(|| "BlueOrb.app".into());
    let copy_to = |dir: &Path| -> Option<PathBuf> {
        let dest = dir.join(&name);
        if dest.exists() && std::fs::remove_dir_all(&dest).is_err() {
            return None;
        }
        let ok = std::process::Command::new("/usr/bin/ditto")
            .arg(&bundle)
            .arg(&dest)
            .status()
            .is_ok_and(|s| s.success());
        ok.then_some(dest)
    };
    let user_apps = home.join("Applications");
    let dest = copy_to(Path::new("/Applications")).or_else(|| {
        let _ = std::fs::create_dir_all(&user_apps);
        copy_to(&user_apps)
    });
    let Some(dest) = dest else {
        let _ = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("Could not move BlueOrb")
            .set_description("BlueOrb could not be copied to your Applications folder. You can drag it there manually.")
            .set_buttons(rfd::MessageButtons::Ok)
            .show();
        return;
    };

    // a quarantined copy launched from a randomized read-only path can't be deleted, leave it alone
    if !bundle.to_string_lossy().contains("/AppTranslocation/") {
        let _ = std::fs::remove_dir_all(&bundle);
    }
    if std::process::Command::new("/usr/bin/open").arg("-n").arg(&dest).spawn().is_ok() {
        std::process::exit(0);
    }
}
"#;

const OFFICIAL_ICON_UPDATER_RS: &str = r#"
#[cfg(target_os = "macos")]
fn blueorb_move_bundle_to_applications_now() {
    let Ok(exe) = std::env::current_exe() else { return };
    let Some(bundle) = exe.ancestors().nth(3).map(Path::to_path_buf) else { return };
    if bundle.extension().and_then(|e| e.to_str()) != Some("app") {
        return;
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    if bundle.starts_with("/Applications") || bundle.starts_with(home.join("Applications")) {
        return;
    }
    let name = bundle.file_name().map(|n| n.to_os_string()).unwrap_or_else(|| "BlueOrb.app".into());
    let copy_to = |dir: &Path| -> Option<PathBuf> {
        let dest = dir.join(&name);
        if dest.exists() && std::fs::remove_dir_all(&dest).is_err() {
            return None;
        }
        let ok = std::process::Command::new("/usr/bin/ditto")
            .arg(&bundle)
            .arg(&dest)
            .status()
            .is_ok_and(|s| s.success());
        ok.then_some(dest)
    };
    let user_apps = home.join("Applications");
    let dest = copy_to(Path::new("/Applications")).or_else(|| {
        let _ = std::fs::create_dir_all(&user_apps);
        copy_to(&user_apps)
    });
    let Some(dest) = dest else {
        let _ = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("Could not move BlueOrb")
            .set_description("BlueOrb could not be copied to your Applications folder. You can drag it there manually.")
            .set_buttons(rfd::MessageButtons::Ok)
            .show();
        return;
    };
    if !bundle.to_string_lossy().contains("/AppTranslocation/") {
        let _ = std::fs::remove_dir_all(&bundle);
    }
    if std::process::Command::new("/usr/bin/open").arg("-n").arg(&dest).spawn().is_ok() {
        std::process::exit(0);
    }
}
/// Always returns BlueOrb's own launcher icon (never overwritten by a single game's ROM icon).
fn blueorb_initial_window_icon(_rom_path: Option<&Path>) -> Option<winit::window::Icon> {
    let rgba = blueorb_render_diveball_rgba(64);
    winit::window::Icon::from_rgba(rgba, 64, 64).ok()
}

fn blueorb_render_diveball_rgba(size: usize) -> Vec<u8> {
    let mut dst = vec![0u8; size * size * 4];
    let szf = size as f32;
    for y in 0..size {
        let uy = ((y as f32 + 0.5) / szf) * 2.0 - 1.0;
        for x in 0..size {
            let ux = ((x as f32 + 0.5) / szf) * 2.0 - 1.0;
            let idx = (y * size + x) * 4;
            let r_ball = 0.88f32;
            let d2 = ux * ux + uy * uy;
            if d2 > r_ball * r_ball {
                continue;
            }
            let d = d2.sqrt();
            let aa = ((r_ball - d) * szf * 0.5).clamp(0.0, 1.0);
            let nx = ux / r_ball;
            let ny = -uy / r_ball;
            let nz = (1.0 - (nx * nx + ny * ny).min(1.0)).sqrt();
            let py = ny * 0.98 - nz * (-0.19);
            let pz = ny * (-0.19) + nz * 0.98;
            let clasp_ang = pz.clamp(-1.0, 1.0).acos();
            let shade = (0.38 + 0.62 * (nx * -0.4 + ny * 0.56 + nz * 0.72).max(0.0)).clamp(0.0, 1.0);

            let (r, g, b) = if clasp_ang < 0.11 {
                (56.0, 189.0, 255.0)
            } else if clasp_ang < 0.21 {
                (238.0 * shade, 242.0 * shade, 248.0 * shade)
            } else if clasp_ang < 0.28 || py.abs() < 0.07 {
                (26.0, 30.0, 40.0)
            } else if py > 0.0 {
                let wave = 0.23 + 0.08 * (nx * 5.0).cos();
                if (py - wave).abs() < 0.05 {
                    (205.0, 240.0, 255.0)
                } else if py > 0.55 {
                    (64.0 * shade + 20.0, 168.0 * shade + 30.0, 248.0)
                } else {
                    (18.0 * shade + 8.0, 88.0 * shade + 24.0, 212.0 * shade + 40.0)
                }
            } else {
                (238.0 * shade, 242.0 * shade, 248.0 * shade)
            };
            dst[idx] = r.clamp(0.0, 255.0) as u8;
            dst[idx + 1] = g.clamp(0.0, 255.0) as u8;
            dst[idx + 2] = b.clamp(0.0, 255.0) as u8;
            dst[idx + 3] = (aa * 255.0) as u8;
        }
    }
    dst
}

/// Smooth 2x EPX + bilinear squircle upscaler turning the ROM's official 48x48 SMDH icon into crisp HD RGBA.
#[allow(dead_code)]
fn blueorb_upscale_smdh_rgba(src48: &[u8], out_size: usize) -> Vec<u8> {
    let sim = |a: &[u8], b: &[u8]| -> bool {
        (a[0] as i32 - b[0] as i32).abs() * 3
            + (a[1] as i32 - b[1] as i32).abs() * 4
            + (a[2] as i32 - b[2] as i32).abs() * 2
            < 160
    };
    let px48 = |x: usize, y: usize| -> [u8; 4] {
        let i = (y.min(47) * 48 + x.min(47)) * 4;
        [src48[i], src48[i + 1], src48[i + 2], 255]
    };
    let mut s96 = vec![[0u8; 4]; 96 * 96];
    for y in 0..48 {
        for x in 0..48 {
            let p = px48(x, y);
            let a = px48(x, y.saturating_sub(1));
            let b = px48(x + 1, y);
            let c = px48(x.saturating_sub(1), y);
            let d = px48(x, y + 1);
            let blend = |q: [u8; 4], r: [u8; 4]| [
                ((q[0] as u16 + r[0] as u16 + p[0] as u16 * 2) / 4) as u8,
                ((q[1] as u16 + r[1] as u16 + p[1] as u16 * 2) / 4) as u8,
                ((q[2] as u16 + r[2] as u16 + p[2] as u16 * 2) / 4) as u8,
                255,
            ];
            s96[(y * 2) * 96 + x * 2] = if sim(&c, &a) && !sim(&c, &d) && !sim(&a, &b) { blend(c, a) } else { p };
            s96[(y * 2) * 96 + x * 2 + 1] = if sim(&a, &b) && !sim(&c, &a) && !sim(&b, &d) { blend(a, b) } else { p };
            s96[(y * 2 + 1) * 96 + x * 2] = if sim(&d, &c) && !sim(&b, &d) && !sim(&c, &a) { blend(d, c) } else { p };
            s96[(y * 2 + 1) * 96 + x * 2 + 1] = if sim(&b, &d) && !sim(&a, &b) && !sim(&d, &c) { blend(b, d) } else { p };
        }
    }

    let mut dst = vec![0u8; out_size * out_size * 4];
    let szf = out_size as f32;
    let rad = szf * 0.22;
    for y in 0..out_size {
        let yf = y as f32 + 0.5;
        let gy = ((yf / szf) * 96.0 - 0.5).clamp(0.0, 95.0);
        let y0 = gy.floor() as usize;
        let y1 = (y0 + 1).min(95);
        let ty = gy - y0 as f32;
        for x in 0..out_size {
            let xf = x as f32 + 0.5;
            let gx = ((xf / szf) * 96.0 - 0.5).clamp(0.0, 95.0);
            let x0 = gx.floor() as usize;
            let x1 = (x0 + 1).min(95);
            let tx = gx - x0 as f32;

            let c00 = s96[y0 * 96 + x0];
            let c10 = s96[y0 * 96 + x1];
            let c01 = s96[y1 * 96 + x0];
            let c11 = s96[y1 * 96 + x1];

            let dx = if xf < rad { rad - xf } else if xf > szf - rad { xf - (szf - rad) } else { 0.0 };
            let dy = if yf < rad { rad - yf } else if yf > szf - rad { yf - (szf - rad) } else { 0.0 };
            let cd = (dx * dx + dy * dy).sqrt();
            let alpha = ((rad + 0.5 - cd) * 255.0).round().clamp(0.0, 255.0) as u8;

            let o = (y * out_size + x) * 4;
            for ch in 0..3 {
                let top = c00[ch] as f32 * (1.0 - tx) + c10[ch] as f32 * tx;
                let bot = c01[ch] as f32 * (1.0 - tx) + c11[ch] as f32 * tx;
                dst[o + ch] = (top * (1.0 - ty) + bot * ty).round().clamp(0.0, 255.0) as u8;
            }
            dst[o + 3] = alpha;
        }
    }
    dst
}

#[allow(dead_code)]
fn blueorb_encode_png(size: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    use image::ImageEncoder;
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new(&mut out)
        .write_image(rgba, size, size, image::ExtendedColorType::Rgba8)
        .ok()?;
    Some(out)
}

/// Replaces the bundle's placeholder icon on disk with the user's official ROM SMDH icon once recompiled.
#[allow(dead_code)]
fn blueorb_persist_official_bundle_icon(icon48: &[u8], game_title: &str) {
    // RecompLauncher replaces the program's own files on every update, nothing is written next to it
    if prepare::managed_by_launcher() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let Some(exe_dir) = exe.parent() else { return };

    let rgba256 = blueorb_upscale_smdh_rgba(icon48, 256);
    let Some(png256) = blueorb_encode_png(256, &rgba256) else { return };

    #[cfg(target_os = "macos")]
    {
        if exe_dir.ends_with("Contents/MacOS") {
            if let Some(contents) = exe_dir.parent() {
                let res_dir = contents.join("Resources");
                let stamp = res_dir.join(".official_icon_applied");
                let icns_path = res_dir.join("AppIcon.icns");
                if !stamp.is_file() && res_dir.is_dir() {
                    let rgba512 = blueorb_upscale_smdh_rgba(icon48, 512);
                    if let Some(png512) = blueorb_encode_png(512, &rgba512) {
                        let total = 8 + (8 + png256.len()) + (8 + png512.len());
                        let mut icns = Vec::with_capacity(total);
                        icns.extend_from_slice(b"icns");
                        icns.extend_from_slice(&(total as u32).to_be_bytes());
                        icns.extend_from_slice(b"ic08");
                        icns.extend_from_slice(&((8 + png256.len()) as u32).to_be_bytes());
                        icns.extend_from_slice(&png256);
                        icns.extend_from_slice(b"ic09");
                        icns.extend_from_slice(&((8 + png512.len()) as u32).to_be_bytes());
                        icns.extend_from_slice(&png512);
                        if std::fs::write(&icns_path, icns).is_ok() {
                            let _ = std::fs::write(&stamp, game_title.as_bytes());
                            if let Some(bundle) = contents.parent() {
                                let _ = std::process::Command::new("codesign")
                                    .args(["--force", "--deep", "--sign", "-"])
                                    .arg(bundle)
                                    .status();
                                let _ = std::process::Command::new("touch").arg(bundle).status();
                            }
                        }
                    }
                }
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        let ico_path = exe_dir.join("AppIcon.ico");
        let stamp = exe_dir.join(".official_icon_applied");
        if !stamp.is_file() {
            let mut ico = Vec::with_capacity(22 + png256.len());
            ico.extend_from_slice(&[0, 0, 1, 0, 1, 0, 0, 0, 0, 0]);
            ico.extend_from_slice(&1u16.to_le_bytes());
            ico.extend_from_slice(&32u16.to_le_bytes());
            ico.extend_from_slice(&(png256.len() as u32).to_le_bytes());
            ico.extend_from_slice(&22u32.to_le_bytes());
            ico.extend_from_slice(&png256);
            if std::fs::write(&ico_path, ico).is_ok() {
                let _ = std::fs::write(&stamp, game_title.as_bytes());
                let safe_name: String = game_title
                    .chars()
                    .filter(|c| !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
                    .collect();
                let lnk_path = exe_dir.join(format!("{}.lnk", if safe_name.is_empty() { "Pokemon Alpha Sapphire" } else { &safe_name }));
                let ps_script = format!(
                    "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');$s.TargetPath='{}';$s.WorkingDirectory='{}';$s.IconLocation='{}';$s.Save()",
                    lnk_path.display().to_string().replace('\'', "''"),
                    exe.display().to_string().replace('\'', "''"),
                    exe_dir.display().to_string().replace('\'', "''"),
                    ico_path.display().to_string().replace('\'', "''"),
                );
                let _ = std::process::Command::new("powershell")
                    .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &ps_script])
                    .status();
            }
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let png_path = exe_dir.join("AppIcon.png");
        let stamp = exe_dir.join(".official_icon_applied");
        if !stamp.is_file() && std::fs::write(&png_path, &png256).is_ok() {
            let _ = std::fs::write(&stamp, game_title.as_bytes());
            let desktop = format!(
                "[Desktop Entry]\nType=Application\nName={}\nExec=\"{}\"\nIcon={}\nCategories=Game;\nTerminal=false\n",
                game_title,
                exe.display(),
                png_path.display()
            );
            let _ = std::fs::write(exe_dir.join("BlueOrb.desktop"), desktop);
        }
    }
}
"#;

const UPSCALE_HELPERS_RS: &str = r#"
#[inline]
fn blueorb_color_similar(a: [u8; 4], b: [u8; 4]) -> bool {
    let da = (a[3] as i32 - b[3] as i32).abs();
    if a[3] < 16 && b[3] < 16 {
        return true;
    }
    if da > 48 {
        return false;
    }
    let dr = (a[0] as i32 - b[0] as i32).abs();
    let dg = (a[1] as i32 - b[1] as i32).abs();
    let db = (a[2] as i32 - b[2] as i32).abs();
    (dr * 3 + dg * 4 + db * 2) <= 360
}

#[inline]
fn blueorb_mix_rgba(p: [u8; 4], q: [u8; 4]) -> [u8; 4] {
    [
        ((p[0] as u16 * 3 + q[0] as u16 + 2) >> 2) as u8,
        ((p[1] as u16 * 3 + q[1] as u16 + 2) >> 2) as u8,
        ((p[2] as u16 * 3 + q[2] as u16 + 2) >> 2) as u8,
        ((p[3] as u16 * 3 + q[3] as u16 + 2) >> 2) as u8,
    ]
}

#[inline]
fn blueorb_avg_rgba(a: [u8; 4], b: [u8; 4]) -> [u8; 4] {
    [
        ((a[0] as u16 + b[0] as u16 + 1) >> 1) as u8,
        ((a[1] as u16 + b[1] as u16 + 1) >> 1) as u8,
        ((a[2] as u16 + b[2] as u16 + 1) >> 1) as u8,
        ((a[3] as u16 + b[3] as u16 + 1) >> 1) as u8,
    ]
}

fn blueorb_epx_smooth_2x(w: usize, h: usize, src: &[[u8; 4]]) -> Vec<[u8; 4]> {
    let dw = w * 2;
    let dh = h * 2;
    let mut dst = vec![[0u8; 4]; dw * dh];

    for y in 0..h {
        let ym1 = y.saturating_sub(1);
        let yp1 = (y + 1).min(h - 1);
        for x in 0..w {
            let xm1 = x.saturating_sub(1);
            let xp1 = (x + 1).min(w - 1);

            let p = src[y * w + x];
            let a = src[ym1 * w + x];
            let b = src[y * w + xp1];
            let c = src[y * w + xm1];
            let d = src[yp1 * w + x];

            let ca = blueorb_color_similar(c, a);
            let ab = blueorb_color_similar(a, b);
            let bd = blueorb_color_similar(b, d);
            let dc = blueorb_color_similar(d, c);
            let cd = blueorb_color_similar(c, d);

            let e0 = if ca && !cd && !ab { blueorb_mix_rgba(blueorb_avg_rgba(c, a), p) } else { p };
            let e1 = if ab && !ca && !bd { blueorb_mix_rgba(blueorb_avg_rgba(a, b), p) } else { p };
            let e2 = if dc && !bd && !ca { blueorb_mix_rgba(blueorb_avg_rgba(d, c), p) } else { p };
            let e3 = if bd && !ab && !dc { blueorb_mix_rgba(blueorb_avg_rgba(b, d), p) } else { p };

            let out_row0 = (y * 2) * dw + (x * 2);
            let out_row1 = (y * 2 + 1) * dw + (x * 2);
            dst[out_row0] = e0;
            dst[out_row0 + 1] = e1;
            dst[out_row1] = e2;
            dst[out_row1 + 1] = e3;
        }
    }
    dst
}

fn blueorb_upscale_4x_mipmapped(width: u32, height: u32, base_texels: &[[u8; 4]]) -> crate::pack::Picture {
    let w1 = width as usize;
    let h1 = height as usize;
    let mip1 = blueorb_epx_smooth_2x(w1, h1, base_texels);
    let mip0 = blueorb_epx_smooth_2x(w1 * 2, h1 * 2, &mip1);

    let len0 = mip0.len() * 4;
    let len1 = mip1.len() * 4;
    let len2 = base_texels.len() * 4;

    let mut raw = Vec::with_capacity(len0 + len1 + len2);
    for px in &mip0 {
        raw.extend_from_slice(px);
    }
    for px in &mip1 {
        raw.extend_from_slice(px);
    }
    for px in base_texels {
        raw.extend_from_slice(px);
    }

    crate::pack::Picture {
        width: width * 4,
        height: height * 4,
        texels: raw,
        levels: vec![
            crate::pack::Level { offset: 0, width: width * 4, height: height * 4 },
            crate::pack::Level { offset: len0, width: width * 2, height: height * 2 },
            crate::pack::Level { offset: len0 + len1, width, height },
        ],
    }
}
"#;
