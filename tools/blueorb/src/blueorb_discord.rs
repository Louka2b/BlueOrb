//! BlueOrb Discord Rich Presence (Local IPC — zero external dependencies).
//!
//! Connects directly to the local Discord desktop client's IPC pipe/socket,
//! displays the official Pokémon Alpha Sapphire boxart/logo + Blue Orb badge,
//! live Hoenn Co-op / Battle / Cutscene activity, and a clickable button
//! linking to BlueOrb on GitHub.

use std::io::{Read, Write};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use egui::{Color32, RichText};

pub const BLUE_ORB_BADGE_URL: &str =
    "https://cdn.jsdelivr.net/gh/Louka2b/BlueOrb@main/docs/assets/blueorb-icon.png";
pub const GITHUB_BADGE_URL: &str =
    "https://github.githubassets.com/favicons/favicon-dark.png";
pub const GITHUB_REPO_URL: &str = "https://github.com/Louka2b/BlueOrb";
/// Built-in official BlueOrb Discord Application ID (zero setup required).
/// Can also be overridden at build time via `BLUEORB_DISCORD_CLIENT_ID`.
pub const DEFAULT_DISCORD_CLIENT_ID: &str = "1585668129240125582";

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RpcSnapshot {
    pub in_game: bool,
    pub title_id: Option<u64>,
    pub zone_id: Option<u16>,
    pub in_battle: bool,
    pub in_cutscene: bool,
    pub party_count: u8,
    pub coop_members: usize,
    pub is_leader: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RpcConnectionState {
    #[default]
    Disabled,
    NeedsClientId,
    Connecting,
    Connected,
    Unavailable,
}

enum RpcMsg {
    Config {
        enabled: bool,
        client_id: String,
    },
    Snapshot(RpcSnapshot),
    Stop,
}

pub struct DiscordRpcRuntime {
    tx: Sender<RpcMsg>,
    state: Arc<Mutex<RpcConnectionState>>,
    last_enabled: Option<bool>,
    last_client_id: String,
    last_snapshot: Option<RpcSnapshot>,
    last_sent: Instant,
}

impl DiscordRpcRuntime {
    pub fn new() -> Self {
        let state = Arc::new(Mutex::new(RpcConnectionState::Disabled));
        let worker_state = state.clone();
        let (tx, rx) = channel::<RpcMsg>();

        std::thread::Builder::new()
            .name("blueorb-discord-rpc".into())
            .spawn(move || rpc_worker_loop(rx, worker_state))
            .ok();

        let now = Instant::now();
        Self {
            tx,
            state,
            last_enabled: None,
            last_client_id: String::new(),
            last_snapshot: None,
            last_sent: now.checked_sub(Duration::from_secs(10)).unwrap_or(now),
        }
    }

    pub fn state(&self) -> RpcConnectionState {
        self.state.lock().map(|s| *s).unwrap_or(RpcConnectionState::Unavailable)
    }

    pub fn update(&mut self, enabled: bool, client_id: &str, snap: RpcSnapshot) {
        let effective_id = resolved_client_id(client_id);
        let cfg_changed =
            self.last_enabled != Some(enabled) || self.last_client_id != effective_id;
        if cfg_changed {
            self.last_enabled = Some(enabled);
            self.last_client_id = effective_id.clone();
            let _ = self.tx.send(RpcMsg::Config {
                enabled,
                client_id: effective_id,
            });
        }

        let major_change = self.last_snapshot.as_ref().is_none_or(|prev| {
            prev.in_game != snap.in_game || prev.title_id != snap.title_id
        });
        if self.last_snapshot.as_ref() != Some(&snap)
            && (major_change || self.last_sent.elapsed() >= Duration::from_secs(4))
        {
            self.last_snapshot = Some(snap.clone());
            self.last_sent = Instant::now();
            let _ = self.tx.send(RpcMsg::Snapshot(snap));
        }
    }
}

impl Drop for DiscordRpcRuntime {
    fn drop(&mut self) {
        let _ = self.tx.send(RpcMsg::Stop);
    }
}

fn builtin_client_id() -> &'static str {
    let compile_time = option_env!("BLUEORB_DISCORD_CLIENT_ID").unwrap_or("").trim();
    if !compile_time.is_empty() {
        return compile_time;
    }
    DEFAULT_DISCORD_CLIENT_ID.trim()
}

fn resolved_client_id(configured: &str) -> String {
    let trimmed = configured.trim();
    if !trimmed.is_empty() {
        return trimmed.to_owned();
    }
    if let Ok(runtime_env) = std::env::var("BLUEORB_DISCORD_CLIENT_ID") {
        let rt = runtime_env.trim();
        if !rt.is_empty() {
            return rt.to_owned();
        }
    }
    builtin_client_id().to_owned()
}

pub fn encode_ipc_frame(opcode: u32, payload: &str) -> Vec<u8> {
    let body = payload.as_bytes();
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(&opcode.to_le_bytes());
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(body);
    out
}

fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn game_rpc_meta(title_id: Option<u64>) -> (&'static str, &'static str, String, bool) {
    let tid = title_id.unwrap_or(crate::launcher_ui::TITLE_AS);
    let spec = crate::launcher_ui::spec_for_title(tid);
    let is_gb = crate::launcher_ui::is_gb_gen1_title(tid)
        || crate::launcher_ui::is_gba_gen3_title(tid)
        || crate::launcher_ui::is_nds_gen45_title(tid);
    let region = match tid {
        0xFFFF_0001_0000_0001..=0xFFFF_0001_0000_0004 => "Kanto",
        0xFFFF_0002_0000_0001..=0xFFFF_0002_0000_0003 => "Johto",
        0xFFFF_0003_0000_0001 | 0xFFFF_0003_0000_0002 | 0xFFFF_0003_0000_0005 => "Hoenn",
        0xFFFF_0003_0000_0003 | 0xFFFF_0003_0000_0004 => "Kanto",
        0xFFFF_0004_0000_0001..=0xFFFF_0004_0000_0003 => "Sinnoh",
        0xFFFF_0004_0000_0004..=0xFFFF_0004_0000_0005 => "Johto",
        0xFFFF_0005_0000_0001..=0xFFFF_0005_0000_0004 => "Unova",
        crate::launcher_ui::TITLE_X | crate::launcher_ui::TITLE_Y => "Kalos",
        crate::launcher_ui::TITLE_AS | crate::launcher_ui::TITLE_OR => "Hoenn",
        _ => "Alola",
    };
    let cover_url = crate::launcher_ui::cover_url_for_spec(spec)
        .unwrap_or_else(|| BLUE_ORB_BADGE_URL.to_owned());
    (spec.full_name, region, cover_url, is_gb)
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn build_activity_payload(pid: u32, start_epoch: u64, snap: &RpcSnapshot) -> String {
    build_activity_payload_with_nonce(pid, start_epoch, snap, &format!("{pid}-{start_epoch}"))
}

fn build_activity_payload_with_nonce(
    pid: u32,
    start_epoch: u64,
    snap: &RpcSnapshot,
    nonce: &str,
) -> String {
    let (game_name, region, cover_url, is_gb) = game_rpc_meta(snap.title_id);

    let details = if !snap.in_game {
        "In BlueOrb Launcher".to_owned()
    } else if snap.in_battle {
        format!("{game_name} — In Battle")
    } else {
        format!("Playing {game_name}")
    };

    let state = if !snap.in_game {
        "Pokémon Library (GB · GBC · GBA · 3DS)".to_owned()
    } else if snap.party_count > 0 {
        format!("{region} · {} Party Pokémon", snap.party_count)
    } else if is_gb {
        format!("{region} · Native AOT")
    } else {
        format!("{region} · Native HD & Ultrawide")
    };

    let (large_img, large_txt) = if snap.in_game {
        (cover_url, format!("{game_name} — BlueOrb"))
    } else {
        (BLUE_ORB_BADGE_URL.to_owned(), "BlueOrb — Pokémon Native AOT".to_owned())
    };

    let assets_json = format!(
        "\"large_image\":\"{logo}\",\"large_text\":\"{ltxt}\",\"small_image\":\"{badge}\",\"small_text\":\"BlueOrb on GitHub\"",
        logo = json_escape(&large_img),
        ltxt = json_escape(&large_txt),
        badge = json_escape(GITHUB_BADGE_URL),
    );

    let party_json = if snap.coop_members >= 2 {
        format!(
            ",\"party\":{{\"id\":\"blueorb-coop\",\"size\":[{},16]}}",
            snap.coop_members.clamp(2, 16)
        )
    } else {
        String::new()
    };

    format!(
        "{{\"cmd\":\"SET_ACTIVITY\",\"args\":{{\"pid\":{pid},\"activity\":{{\"details\":\"{det}\",\"state\":\"{st}\",\"timestamps\":{{\"start\":{start_epoch}}},\"assets\":{{{assets}}},\"buttons\":[{{\"label\":\"BlueOrb on GitHub\",\"url\":\"{repo}\"}}]{party}}}}},\"nonce\":\"{nonce}\"}}",
        det = json_escape(&details),
        st = json_escape(&state),
        assets = assets_json,
        repo = json_escape(GITHUB_REPO_URL),
        party = party_json,
        nonce = json_escape(nonce),
    )
}

#[cfg(unix)]
type IpcStream = std::os::unix::net::UnixStream;
#[cfg(windows)]
type IpcStream = std::fs::File;

#[cfg(unix)]
fn connect_discord_ipc() -> Option<IpcStream> {
    let mut dirs: Vec<String> = Vec::new();
    for var in ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"] {
        if let Ok(v) = std::env::var(var) {
            if !v.trim().is_empty() {
                dirs.push(v);
            }
        }
    }
    dirs.push("/tmp".to_owned());

    for dir in dirs {
        let base = dir.trim_end_matches('/');
        for sub in ["", "/app/com.discordapp.Discord", "/snap.discord"] {
            for idx in 0..10 {
                let candidate = format!("{base}{sub}/discord-ipc-{idx}");
                if let Ok(stream) = std::os::unix::net::UnixStream::connect(&candidate) {
                    // Discord's IPC server waits for its external image proxy (mp:external) to
                    // fetch game boxart URLs before replying to SET_ACTIVITY — 800ms was too short
                    // and caused in-game SET_ACTIVITY calls to time out and drop the connection.
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(8)));
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                    return Some(stream);
                }
            }
        }
    }
    None
}

#[cfg(windows)]
fn connect_discord_ipc() -> Option<IpcStream> {
    for idx in 0..10 {
        let pipe = format!(r"\\.\pipe\discord-ipc-{idx}");
        if let Ok(file) = std::fs::OpenOptions::new().read(true).write(true).open(&pipe) {
            return Some(file);
        }
    }
    None
}

fn ipc_send_and_drain(stream: &mut IpcStream, opcode: u32, payload: &str) -> bool {
    let frame = encode_ipc_frame(opcode, payload);
    if stream.write_all(&frame).is_err() || stream.flush().is_err() {
        return false;
    }
    let mut hdr = [0u8; 8];
    if stream.read_exact(&mut hdr).is_err() {
        return false;
    }
    let resp_opcode = u32::from_le_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]);
    let len = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as usize;
    if resp_opcode == 2 || len > 256 * 1024 {
        return false;
    }
    if len > 0 {
        let mut discard = vec![0u8; len];
        if stream.read_exact(&mut discard).is_err() {
            return false;
        }
    }
    true
}

fn rpc_worker_loop(rx: std::sync::mpsc::Receiver<RpcMsg>, state: Arc<Mutex<RpcConnectionState>>) {
    let pid = std::process::id();
    let start_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let mut enabled = false;
    let mut client_id = String::new();
    let mut latest_snap = RpcSnapshot::default();
    let mut conn: Option<IpcStream> = None;
    let mut dirty = false;
    let mut seq: u64 = 0;

    loop {
        match rx.recv_timeout(Duration::from_secs(3)) {
            Ok(RpcMsg::Config {
                enabled: en,
                client_id: id,
            }) => {
                if enabled != en || client_id != id {
                    conn = None;
                }
                enabled = en;
                client_id = id;
                dirty = true;
            }
            Ok(RpcMsg::Snapshot(snap)) => {
                latest_snap = snap;
                dirty = true;
            }
            Ok(RpcMsg::Stop) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
        }

        while let Ok(msg) = rx.try_recv() {
            match msg {
                RpcMsg::Config {
                    enabled: en,
                    client_id: id,
                } => {
                    if enabled != en || client_id != id {
                        conn = None;
                    }
                    enabled = en;
                    client_id = id;
                    dirty = true;
                }
                RpcMsg::Snapshot(snap) => {
                    latest_snap = snap;
                    dirty = true;
                }
                RpcMsg::Stop => return,
            }
        }

        if !enabled {
            conn = None;
            if let Ok(mut s) = state.lock() {
                *s = RpcConnectionState::Disabled;
            }
            continue;
        }

        if client_id.is_empty() {
            conn = None;
            if let Ok(mut s) = state.lock() {
                *s = RpcConnectionState::NeedsClientId;
            }
            continue;
        }

        if conn.is_none() {
            if let Ok(mut s) = state.lock() {
                *s = RpcConnectionState::Connecting;
            }
            if let Some(mut stream) = connect_discord_ipc() {
                let handshake = format!("{{\"v\":1,\"client_id\":\"{}\"}}", json_escape(&client_id));
                if ipc_send_and_drain(&mut stream, 0, &handshake) {
                    conn = Some(stream);
                    dirty = true;
                }
            }
        }

        if let Some(stream) = &mut conn {
            if dirty {
                seq = seq.wrapping_add(1);
                let nonce = format!("{pid}-{start_epoch}-{seq}");
                let activity = build_activity_payload_with_nonce(pid, start_epoch, &latest_snap, &nonce);
                if ipc_send_and_drain(stream, 1, &activity) {
                    dirty = false;
                    if let Ok(mut s) = state.lock() {
                        *s = RpcConnectionState::Connected;
                    }
                } else {
                    conn = None;
                    if let Ok(mut s) = state.lock() {
                        *s = RpcConnectionState::Unavailable;
                    }
                }
            } else if let Ok(mut s) = state.lock() {
                *s = RpcConnectionState::Connected;
            }
        } else if let Ok(mut s) = state.lock() {
            *s = RpcConnectionState::Unavailable;
        }
    }
}

#[cfg(unix)]
fn is_process_alive(pid: u32) -> bool {
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    let res = unsafe { kill(pid as i32, 0) };
    if res == 0 {
        return true;
    }
    std::io::Error::last_os_error().raw_os_error() == Some(1) // EPERM
}

#[cfg(windows)]
fn is_process_alive(pid: u32) -> bool {
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const STILL_ACTIVE: u32 = 259;
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut std::ffi::c_void;
        fn GetExitCodeProcess(handle: *mut std::ffi::c_void, code: *mut u32) -> i32;
        fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return false;
        }
        let mut code: u32 = 0;
        let ok = GetExitCodeProcess(handle, &mut code) != 0;
        CloseHandle(handle);
        ok && code == STILL_ACTIVE
    }
}

/// Headless CLI mode `--gb-rpc <child_pid> <title_id_hex>`: keeps Discord Rich Presence alive
/// while a standalone GB/GBC executable is running (after the BlueOrb launcher closes), with
/// zero GUI window and zero Dock icon, exiting automatically when the game closes.
pub fn maybe_run_gb_rpc_watcher_from_args() -> bool {
    if crate::gb_recomp::maybe_run_border_cli_from_args() {
        return true;
    }
    let args: Vec<String> = std::env::args().collect();
    let Some(pos) = args.iter().position(|a| a == "--gb-rpc") else {
        return false;
    };
    let Some(child_pid) = args.get(pos + 1).and_then(|s| s.parse::<u32>().ok()) else {
        return true;
    };
    let Some(title_id) = args
        .get(pos + 2)
        .and_then(|s| u64::from_str_radix(s.trim_start_matches("0x"), 16).ok())
    else {
        return true;
    };

    let settings = crate::settings::Settings::load();
    if !settings.discord_rpc {
        return true;
    }
    let client_id = resolved_client_id(&settings.discord_client_id);
    if client_id.is_empty() {
        return true;
    }

    let start_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let snap = RpcSnapshot {
        in_game: true,
        title_id: Some(title_id),
        ..Default::default()
    };

    let mut conn: Option<IpcStream> = None;
    let mut seq: u64 = 0;
    while is_process_alive(child_pid) {
        if conn.is_none() {
            if let Some(mut stream) = connect_discord_ipc() {
                let handshake = format!("{{\"v\":1,\"client_id\":\"{}\"}}", json_escape(&client_id));
                if ipc_send_and_drain(&mut stream, 0, &handshake) {
                    seq = seq.wrapping_add(1);
                    let nonce = format!("{child_pid}-{start_epoch}-{seq}");
                    let activity =
                        build_activity_payload_with_nonce(child_pid, start_epoch, &snap, &nonce);
                    if ipc_send_and_drain(&mut stream, 1, &activity) {
                        conn = Some(stream);
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    drop(conn);
    true
}

/// Renders the Discord Rich Presence configuration card inside `Esc -> System & Cheats`.
pub fn draw_discord_rpc_section(
    ui: &mut egui::Ui,
    enabled: &mut bool,
    client_id: &mut String,
    state: RpcConnectionState,
) {
    let has_builtin = !builtin_client_id().is_empty();
    let cw = ui.available_width();
    let (status_txt, status_col) = match state {
        RpcConnectionState::Connected => ("Connected", Color32::from_rgb(122, 238, 174)),
        RpcConnectionState::Connecting => ("Connecting...", crate::controller_ui::ACCENT_CYAN),
        RpcConnectionState::NeedsClientId => ("App ID required", Color32::from_rgb(255, 214, 102)),
        RpcConnectionState::Unavailable => ("Discord not running", crate::controller_ui::TEXT_SECONDARY),
        RpcConnectionState::Disabled => ("Disabled", crate::controller_ui::TEXT_MUTED),
    };

    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Discord Rich Presence")
                .size(14.5)
                .strong()
                .color(crate::controller_ui::TEXT_PRIMARY),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(status_txt).size(11.5).color(status_col));
        });
    });
    ui.add_space(6.0);
    crate::controller_ui::toggle_row(
        ui,
        cw,
        "Show Activity on Discord",
        "Displays the active Pokémon game (GB, GBC, GBA & 3DS), its cover art, live zone, and GitHub link.",
        enabled,
    );
    if has_builtin {
        ui.add_space(4.0);
        ui.collapsing("Advanced: Custom Discord App ID", |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Custom App ID").size(11.5).color(crate::controller_ui::TEXT_SECONDARY));
                ui.add(
                    egui::TextEdit::singleline(client_id)
                        .desired_width(190.0)
                        .hint_text("Leave empty for BlueOrb default"),
                );
            });
        });
    } else {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Discord App ID").size(12.0).color(crate::controller_ui::TEXT_SECONDARY));
            ui.add(
                egui::TextEdit::singleline(client_id)
                    .desired_width(180.0)
                    .hint_text("Paste Application ID"),
            );
            if crate::controller_ui::secondary_button(ui, 96.0, 26.0, "Open Portal", true) {
                ui.ctx().open_url(egui::OpenUrl::new_tab("https://discord.com/developers/applications"));
            }
        });
        ui.label(
            RichText::new("Discord requires a registered App ID (no assets needed — create a free app named \"Pokémon Alpha Sapphire\" once and paste its ID).")
                .size(10.5)
                .color(Color32::from_rgb(142, 152, 170)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_frame_encodes_opcode_length_and_payload() {
        let frame = encode_ipc_frame(1, r#"{"ok":true}"#);
        assert_eq!(&frame[0..4], &1u32.to_le_bytes());
        assert_eq!(&frame[4..8], &(11u32).to_le_bytes());
        assert_eq!(&frame[8..], br#"{"ok":true}"#);
    }

    #[test]
    fn activity_payload_includes_game_cover_zone_and_github_button() {
        let snap = RpcSnapshot {
            in_game: true,
            title_id: Some(crate::launcher_ui::TITLE_OR),
            zone_id: Some(102),
            in_battle: false,
            in_cutscene: false,
            party_count: 3,
            coop_members: 0,
            is_leader: false,
        };
        let payload = build_activity_payload(4242, 1_700_000_000, &snap);
        assert!(payload.contains("https://art.gametdb.com/3ds/coverM/US/ECRA.jpg"));
        assert!(payload.contains("Playing Pokémon Omega Ruby"));
        assert!(payload.contains("Hoenn · 3 Party Pokémon"));
        assert!(payload.contains(GITHUB_BADGE_URL));
        assert!(payload.contains(GITHUB_REPO_URL));
        assert!(payload.contains("BlueOrb on GitHub"));
    }
}
