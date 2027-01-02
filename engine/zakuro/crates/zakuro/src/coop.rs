//! BlueOrb Co-op Campaign, Overworld Multiplayer & LAN Discovery Runtime.
//!
//! Features:
//! - Live 3D overworld multiplayer visibility (animated chibi trainer avatars, nameplates, arrows)
//! - Party Leader ("Chef") role with host auto-assignment & leadership transfer
//! - Automatic Guest teleportation (TP) when the Chef changes map/zone (`MapManager`)
//! - Cutscene synchronization barrier ("Waiting for player to finish cutscene...") so neither
//!   player gets interrupted or desynced by story events
//! - Safe 2v2 Double Battle Co-op that strictly preserves solo, tutorial, 1-Pokemon trainer,
//!   Sky, Multi/Ally, and scripted/boss encounters
//! - Strict real save & Pokémon preservation (`DataManager -> PokemonTeam` read-only)
//! - Post-tutorial automatic Co-op Campaign unlock (`party_count >= 1`)

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use egui::{
    Align, Color32, CornerRadius, FontId, Layout, Margin, Pos2, Rect, RichText, Shape, Stroke,
    StrokeKind, Vec2,
};
use zakuro_core::personajes::Partner;
use zakuro_core::services::hid::{InputState, PadState};
use std::sync::atomic::{AtomicU8, Ordering};
use zakuro_core::combate::{FightMessage, Role, SharedBattle};
use zakuro_core::memory::Memory;
use zakuro_core::room::{
    Connection, CoopEvent, Mac, PartyMonSummary, PlayerPresence, RemotePlayer,
};
use zakuro_gpu::{layout, top_aspect_scale};

use crate::menus::{Action, RoomView};
use crate::settings::{Screens, Settings, TopShape};

const LAN_DISCOVERY_PORT: u16 = 24874;
const LAN_MAGIC: &str = "BLUEORB_LAN_V1";
const PRESENCE_SEND_INTERVAL: Duration = Duration::from_millis(50);
const PARTY_SYNC_INTERVAL: Duration = Duration::from_millis(900);
const CUTSCENE_HEARTBEAT_INTERVAL: Duration = Duration::from_millis(900);
const CUTSCENE_SETTLE_DURATION: Duration = Duration::from_millis(1500);
/// A random encounter starts its battle at once. When an event ran longer than this first, the battle is part
/// of the story.
const STORY_BATTLE_SCENE: Duration = Duration::from_millis(3500);
const WARP_RETRY_COOLDOWN: Duration = Duration::from_secs(3);
const WARP_ACTIVE_TIMEOUT: Duration = Duration::from_secs(20);
/// The battle process sits at a fixed distance from the GameManager. Its absolute address changes with the
/// game's region and revision.
/// the marks of the trainers beaten, one each
const TRAINER_MARKS: std::ops::Range<u16> = 0x6CC..0xA90;
/// the trainers of the story (rivals, teams, leaders, the League), each player has to beat those in their own game
const STORY_TRAINERS: [(u16, u16); 22] = [(0, 6), (20, 21), (178, 188), (206, 207), (231, 271), (277, 278), (283, 300), (328, 329), (334, 337), (353, 353), (518, 518), (527, 532), (552, 557), (561, 561), (563, 563), (567, 567), (569, 572), (583, 583), (668, 701), (713, 713), (855, 913), (942, 949)];
const STORY_MARKS: u32 = 0x13140 + 0x2F4;
const BATTLE_PROCESS_FROM_GM: u32 = 0x170;
const ORAS_MOVEMODEL_VTABLE: u32 = 0x005D_F370;
const ORAS_MOVEMODEL_STRIDE: u32 = 0xAB0;

#[derive(Clone, Copy)]
pub struct AvatarPalette {
    pub name: &'static str,
    pub cap: Color32,
    pub jacket: Color32,
    pub accent: Color32,
}

pub const AVATAR_PALETTES: [AvatarPalette; 8] = [
    AvatarPalette {
        name: "Sapphire",
        cap: Color32::from_rgb(38, 128, 240),
        jacket: Color32::from_rgb(28, 92, 188),
        accent: Color32::from_rgb(132, 212, 255),
    },
    AvatarPalette {
        name: "Ruby",
        cap: Color32::from_rgb(228, 58, 72),
        jacket: Color32::from_rgb(176, 42, 58),
        accent: Color32::from_rgb(255, 168, 168),
    },
    AvatarPalette {
        name: "Emerald",
        cap: Color32::from_rgb(34, 186, 118),
        jacket: Color32::from_rgb(24, 134, 86),
        accent: Color32::from_rgb(142, 244, 194),
    },
    AvatarPalette {
        name: "Gold",
        cap: Color32::from_rgb(236, 178, 36),
        jacket: Color32::from_rgb(184, 126, 22),
        accent: Color32::from_rgb(255, 232, 148),
    },
    AvatarPalette {
        name: "Amethyst",
        cap: Color32::from_rgb(148, 86, 236),
        jacket: Color32::from_rgb(104, 58, 178),
        accent: Color32::from_rgb(214, 180, 255),
    },
    AvatarPalette {
        name: "Coral",
        cap: Color32::from_rgb(244, 112, 68),
        jacket: Color32::from_rgb(188, 78, 48),
        accent: Color32::from_rgb(255, 198, 172),
    },
    AvatarPalette {
        name: "Cyan",
        cap: Color32::from_rgb(34, 192, 216),
        jacket: Color32::from_rgb(24, 138, 162),
        accent: Color32::from_rgb(168, 246, 255),
    },
    AvatarPalette {
        name: "Obsidian",
        cap: Color32::from_rgb(74, 84, 104),
        jacket: Color32::from_rgb(48, 54, 68),
        accent: Color32::from_rgb(178, 196, 224),
    },
];

pub fn avatar_palette(idx: u8) -> AvatarPalette {
    AVATAR_PALETTES[(idx & 15) as usize % AVATAR_PALETTES.len()]
}

/// the style carries the doll's colour, who the player looks like and whether they're the girl
pub const GIRL: u8 = 0x80;
/// along with the direction they look
const BIKE: u16 = 0x100;
/// the player's marks while on a bike
const RIDING: u32 = 0x0320_0000;

pub fn look(style: u8) -> u8 {
    (style >> 4 & 7).min(LOOKS.len() as u8 - 1)
}

/// who a player can look like, in the order of `zakuro_core::personajes`
pub const LOOKS: [&str; 3] = ["Protagonista", "Máximo", "N"];
const PICTURES: [&[u8]; 3] = [include_bytes!("retratos/0.png"), include_bytes!("retratos/1.png"), include_bytes!("retratos/2.png")];
/// what was clicked on the screen, for the next frame: a place of `LOOKS`, or to open or close the list
static CLICKED: AtomicU8 = AtomicU8::new(NOTHING);
const NOTHING: u8 = 0xFF;
const OPEN: u8 = 0xFE;

/// the list of characters, over the top screen
/// shows who to play as, or takes it away
pub fn ask_who() {
    CLICKED.store(OPEN, Ordering::Relaxed);
}

fn paint_choice(ctx: &egui::Context, top: Rect, place: u8) {
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("blueorb_choice_shade")));
    painter.rect_filled(top, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(8, 14, 30, 225));
    let scale = (top.height() / 300.0).clamp(0.5, 3.0);
    painter.text(Pos2::new(top.center().x, top.top() + 22.0 * scale), egui::Align2::CENTER_CENTER, "¿Quién quieres ser?", egui::FontId::proportional(20.0 * scale), Color32::WHITE);
    painter.text(Pos2::new(top.center().x, top.bottom() - 14.0 * scale), egui::Align2::CENTER_CENTER, "◀ ▶ para cambiar   ·   A para elegir   ·   o haz clic", egui::FontId::proportional(10.5 * scale), Color32::from_rgb(190, 206, 232));
    let size = Vec2::new(122.0, 212.0) * scale;
    let gap = 10.0 * scale;
    let mut at = Pos2::new(top.center().x - (size.x * 3.0 + gap * 2.0) / 2.0, top.top() + 42.0 * scale);
    for (i, name) in LOOKS.iter().enumerate() {
        let id = egui::Id::new(("blueorb_choice", i));
        let card = Rect::from_min_size(at, size);
        at.x += size.x + gap;
        let picture = ctx.data(|data| data.get_temp::<egui::TextureHandle>(id)).or_else(|| {
            let image = crate::personajes_crear::portrait(i).and_then(|made| image::load_from_memory(&made).ok()).or_else(|| image::load_from_memory(PICTURES[i]).ok())?.to_rgba8();
            let pixels = egui::ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], image.as_raw());
            let handle = ctx.load_texture(format!("choice-{i}"), pixels, egui::TextureOptions::LINEAR);
            ctx.data_mut(|data| data.insert_temp(id, handle.clone()));
            Some(handle)
        });
        let response = egui::Area::new(id.with("area")).order(egui::Order::Tooltip).fixed_pos(card.min).show(ctx, |ui| {
            let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
            let on = i == place as usize;
            let fill = if on { Color32::from_rgb(38, 92, 168) } else if response.hovered() { Color32::from_rgb(34, 52, 88) } else { Color32::from_rgb(22, 34, 60) };
            ui.painter().rect(rect, CornerRadius::same(10), fill, Stroke::new(if on { 3.0 } else { 1.0 }, if on { Color32::from_rgb(255, 214, 102) } else { Color32::from_rgb(70, 92, 134) }), egui::StrokeKind::Inside);
            if let Some(picture) = &picture {
                let wide = 100.0 * scale;
                let area = Rect::from_center_size(Pos2::new(rect.center().x, rect.top() + 8.0 * scale + wide * 0.868), Vec2::new(wide, wide * 1.736));
                ui.painter().image(picture.id(), area, Rect::from_min_max(Pos2::new(0.14, 0.0), Pos2::new(0.86, 1.0)), Color32::WHITE);
            }
            ui.painter().text(Pos2::new(rect.center().x, rect.bottom() - 15.0 * scale), egui::Align2::CENTER_CENTER, *name, egui::FontId::proportional(14.0 * scale), Color32::WHITE);
            response
        });
        if response.inner.clicked() {
            CLICKED.store(i as u8, Ordering::Relaxed);
        }
    }
    ctx.request_repaint();
}

pub fn is_tutorial_unlocked(local_party_count: u8, force_unlock: bool) -> bool {
    local_party_count >= 1 || force_unlock
}

/// Returns true whenever zone warps / teleports must pause because either the local
/// player is in or settling from a cutscene, or another player is in a cutscene
/// while cutscene sync is enabled.
pub fn cutscene_blocks_sync(
    local_in_cutscene: bool,
    settling: bool,
    any_peer_in_cutscene: bool,
    sync_enabled: bool,
) -> bool {
    local_in_cutscene || settling || (sync_enabled && any_peer_in_cutscene)
}

/// Strictly guards 2v2 Double Battle upgrades so solo/scripted encounters
/// (starter Poochyena, Wally catching tutorial, 1-Pokemon trainers, Sky/Multi
/// battles, and scripted cutscene bosses) remain untouched and bug-free.
#[allow(clippy::too_many_arguments)]
pub fn should_upgrade_battle_to_double(
    healthy_party_count: u8,
    format: u8,
    is_against_trainer: bool,
    opp_count: u8,
    is_sky_battle: bool,
    no_money: bool,
    has_native_ally_or_multi: bool,
    recent_scripted_event: bool,
) -> bool {
    if healthy_party_count < 2 {
        return false;
    }
    if format != 0 {
        return false;
    }
    if is_sky_battle || no_money || has_native_ally_or_multi {
        return false;
    }
    // Trainers and Gym Leaders always talk before fighting, so a recent event is normal for them.
    // Only wild encounters that follow an event (story legendaries, tutorials) stay 1v1.
    if !is_against_trainer && recent_scripted_event {
        return false;
    }
    opp_count >= 1
}

#[derive(Debug, Clone)]
pub struct LanRoom {
    pub address: String,
    pub name: String,
    #[allow(dead_code)]
    pub port: u16,
    pub members: usize,
    pub last_seen: Instant,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct WorldCamera {
    view: [[f32; 4]; 3],
    proj: [[f32; 4]; 4],
    rotated_landscape: bool,
    right_sign: f32,
    up_sign: f32,
}

#[derive(Debug, Clone)]
pub struct SampledWorld {
    pub presence: PlayerPresence,
    pub in_overworld: bool,
    pub in_cutscene: bool,
    pub party_count: u8,
    pub party_mons: Vec<PartyMonSummary>,
    map_mgr: u32,
    player_slot: Option<u32>,
    team_ptr: Option<u32>,
    gm: u32,
    camera: Option<WorldCamera>,
    active_npcs: Vec<u32>,
}

#[derive(Debug, Clone)]
struct PendingWarp {
    zone_id: u16,
    x: f32,
    y: f32,
    z: f32,
    manual: bool,
    issued_at: Instant,
}

#[derive(Debug, Clone, Copy)]
struct HijackedNpc {
    addr: u32,
    obj_code: u16,
    orig_move_code: u16,
    orig_prev: [f32; 3],
    orig_next: [f32; 3],
    orig_now: [f32; 3],
    orig_draw: [f32; 3],
}

#[derive(Debug, Clone)]
struct SmoothedRemote {
    nickname: String,
    presence: PlayerPresence,
    x: f32,
    y: f32,
    z: f32,
    yaw: f32,
    last_packet: Instant,
}

#[derive(Debug, Clone)]
pub struct RenderPeer {
    pub mac: Mac,
    pub nickname: String,
    pub zone_id: u16,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
    pub speed: f32,
    pub avatar_style: u8,
    pub in_battle: bool,
    pub in_cutscene: bool,
    pub is_leader: bool,
    pub party_count: u8,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct CoopFrame {
    /// the map is on the screen, not a menu over it
    pub on_map: bool,
    /// the partner's person is on its way, no need for the doll yet
    pub soon: bool,
    /// the place under the cursor while this player picks who they look like
    pub choosing: Option<u8>,
    pub who: u8,
    pub local_zone: Option<u16>,
    pub local_pos: [f32; 3],
    pub(crate) camera: Option<WorldCamera>,
    pub peers: Vec<RenderPeer>,
    pub aspect_scale: f32,
    pub local_is_leader: bool,
    pub tutorial_unlocked: bool,
    pub local_party_count: u8,
    pub in_overworld: bool,
    pub local_in_battle: bool,
    pub local_in_cutscene: bool,
    pub warp_paused_by_cutscene: bool,
    pub waiting_for_cutscene: Vec<String>,
    pub banner: Option<String>,
    pub local_party: Vec<PartyMonSummary>,
    pub partner_parties: Vec<(String, bool, Vec<PartyMonSummary>)>,
    pub room_connected: bool,
    pub room_name: Option<String>,
    pub room_members: Vec<(String, Mac, bool, bool)>,
    pub native_npc_peer: Option<Mac>,
    pub native_npc_at: [f32; 3],
    /// this player's button, and if the other's is on too
    pub together: (bool, bool),
}

pub struct CoopRuntime {
    pub preview_buddy: bool,
    pub native_3d_npc_sync: bool,
    pub lan_rooms: Vec<LanRoom>,
    pub local_ip: Option<String>,
    pub local_party_count: u8,
    pub local_is_leader: bool,
    pub leader_mac: Option<Mac>,
    pub leader_in_battle: bool,
    /// battles together or each on their own, both players have to want them
    pub together: bool,
    peer_together: HashMap<Mac, bool>,
    together_said: Instant,
    /// who started the trainer's battle both were in, and when it ended
    trainer_shared: Option<(Role, Instant)>,
    beaten_told: Vec<u16>,
    /// were the battles joined when this one started, the button says nothing about the one going on
    battle_together: bool,
    /// since when this player walks around with every Pokemon fainted
    all_fainted: Option<Instant>,
    /// the story's marks as they were last frame
    marks: Vec<u8>,
    /// when the battle going on started
    battle_since: Option<Instant>,
    pub local_in_cutscene: bool,
    gm_slot_hint: u32,
    models_offset_hint: u32,
    models_base_hint: Option<u32>,
    proj_offset_hint: Option<u32>,
    last_gm_scan: Instant,
    last_model_scan: Instant,
    last_vtable_scan: Instant,
    last_known_zone: Option<u16>,
    hijacked_npc: Option<HijackedNpc>,
    native_npc_peer: Option<Mac>,
    native_npc_at: [f32; 3],
    /// picking a character: the place under the cursor, and whether the buttons were let go since
    choosing: Option<(u8, bool)>,
    /// the map's last frame counted, when, and since when it has been running without the partner's person
    beat: (u32, Instant, Instant),
    pub last_diag: String,
    last_sample: Option<SampledWorld>,
    last_presence_sent: Instant,
    last_party_sent: Instant,
    last_cutscene_sent: Instant,
    last_cutscene_ended_at: Instant,
    scene_started_at: Option<Instant>,
    story_battle: bool,
    last_tick: Instant,
    smoothed: HashMap<Mac, SmoothedRemote>,
    peer_parties: HashMap<Mac, (u8, Vec<PartyMonSummary>)>,
    peer_cutscenes: HashMap<Mac, (bool, Instant)>,
    last_leader_zone: Option<u16>,
    was_in_battle: bool,
    pending_warp: Option<PendingWarp>,
    warp_paused_by_cutscene: bool,
    last_warp_applied: Instant,
    battle_double_applied: bool,
    status_banner: Option<(String, Instant)>,
    /// in a battle w/ the partner
    pub fighting: bool,
    lan_socket: Option<UdpSocket>,
    lan_recv_tried: bool,
    last_lan_beacon: Instant,
    started_at: Instant,
    last_test_log: Instant,
}

impl CoopRuntime {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            preview_buddy: false,
            native_3d_npc_sync: false,
            lan_rooms: Vec::new(),
            local_ip: detect_local_lan_ip(),
            local_party_count: 0,
            local_is_leader: false,
            leader_mac: None,
            leader_in_battle: false,
            battle_since: None,
            marks: Vec::new(),
            trainer_shared: None,
            beaten_told: Vec::new(),
            battle_together: false,
            all_fainted: None,
            together: true,
            peer_together: HashMap::new(),
            together_said: Instant::now(),
            local_in_cutscene: false,
            gm_slot_hint: 0x0062_F7C4,
            models_offset_hint: 0x369C,
            models_base_hint: None,
            proj_offset_hint: None,
            last_gm_scan: now - Duration::from_secs(5),
            last_model_scan: now - Duration::from_secs(5),
            last_vtable_scan: now - Duration::from_secs(5),
            last_known_zone: None,
            hijacked_npc: None,
            native_npc_peer: None,
            native_npc_at: [0.0; 3],
            choosing: None,
            beat: (0, Instant::now(), Instant::now()),
            last_diag: "init".to_owned(),
            last_sample: None,
            last_presence_sent: now - Duration::from_secs(1),
            last_party_sent: now - Duration::from_secs(5),
            last_cutscene_sent: now - Duration::from_secs(5),
            last_cutscene_ended_at: now - Duration::from_secs(10),
            scene_started_at: None,
            story_battle: false,
            last_tick: now,
            smoothed: HashMap::new(),
            peer_parties: HashMap::new(),
            peer_cutscenes: HashMap::new(),
            last_leader_zone: None,
            was_in_battle: false,
            pending_warp: None,
            warp_paused_by_cutscene: false,
            last_warp_applied: now - Duration::from_secs(10),
            battle_double_applied: false,
            status_banner: None,
            fighting: false,
            lan_socket: None,
            lan_recv_tried: false,
            last_lan_beacon: now - Duration::from_secs(5),
            started_at: now,
            last_test_log: now,
        }
    }

    pub fn reset_game(&mut self) {
        self.last_sample = None;
        self.smoothed.clear();
        self.peer_parties.clear();
        self.peer_cutscenes.clear();
        self.proj_offset_hint = None;
        self.local_party_count = 0;
        self.local_in_cutscene = false;
        self.last_leader_zone = None;
        self.was_in_battle = false;
        self.models_offset_hint = 0x369C;
        self.models_base_hint = None;
        self.last_known_zone = None;
        self.hijacked_npc = None;
        self.native_npc_peer = None;
        self.last_diag = "reset".to_owned();
        self.pending_warp = None;
        self.warp_paused_by_cutscene = false;
        self.battle_double_applied = false;
        self.leader_in_battle = false;
        self.status_banner = None;
    }

    /// For tests only: with BLUEORB_PAD set, logs what was read from the game every 2 s, and a file
    /// `<BLUEORB_PAD>.zona` holding "zone x y z" teleports there once.
    fn test_orders(&mut self, memory: &mut Memory) {
        use std::sync::OnceLock;
        static FILE: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();
        let Some(pad) = FILE.get_or_init(|| std::env::var_os("BLUEORB_PAD").map(Into::into)) else { return };
        if self.last_test_log.elapsed() < Duration::from_millis(250) {
            return;
        }
        self.last_test_log = Instant::now();
        log::info!("diag: {} party {} peers {}", self.last_diag, self.local_party_count, self.smoothed.len());
        let dump = pad.with_extension("volcado");
        if dump.is_file() {
            // u32 base, u32 size, bytes, for each mapping the game can write
            let regions: Vec<(u32, u32)> = memory.mappings().map(|m| (m.base, m.size)).collect();
            let mut out = Vec::new();
            for (base, size) in regions {
                if !is_heap_ptr(base & !3) && base >= 0x0100_0000 {
                    continue;
                }
                let mut bytes = vec![0u8; size as usize];
                if memory.is_readable(base, size) {
                    memory.read_bytes(base, &mut bytes);
                    out.extend_from_slice(&base.to_le_bytes());
                    out.extend_from_slice(&size.to_le_bytes());
                    out.extend_from_slice(&bytes);
                }
            }
            let _ = std::fs::write(pad.with_extension("ram"), out);
            let _ = std::fs::remove_file(&dump);
        }
        // swaps the first two of the party, to tell two players with the same save apart
        let swap = pad.with_extension("cambia");
        if swap.is_file() {
            let _ = std::fs::remove_file(&swap);
            let team = self.last_sample.as_ref().and_then(|sample| sample.team_ptr);
            if let Some(team) = team {
                for (part, size) in [(4, 232), (8, 28)] {
                    let at = [0, 4].map(|slot| {
                        let mon = read_u32(memory, team + slot).unwrap_or(0);
                        read_u32(memory, mon.wrapping_add(part)).unwrap_or(0)
                    });
                    let mut bytes = at.map(|_| vec![0u8; size]);
                    for (from, into) in at.iter().zip(&mut bytes) {
                        memory.read_bytes(*from, into);
                    }
                    memory.write_bytes(at[0], &bytes[1]);
                    memory.write_bytes(at[1], &bytes[0]);
                }
                log::info!("coop: party swapped");
            }
        }
        let file = pad.with_extension("zona");
        let Ok(text) = std::fs::read_to_string(&file) else { return };
        let _ = std::fs::remove_file(&file);
        let n: Vec<f32> = text.split_whitespace().filter_map(|w| w.parse().ok()).collect();
        if let [zone, x, y, z] = n[..] {
            self.pending_warp = Some(PendingWarp { zone_id: zone as u16, x, y, z, manual: true, issued_at: Instant::now() });
        }
    }

    pub fn tutorial_unlocked(&self, settings: &Settings) -> bool {
        is_tutorial_unlocked(self.local_party_count, settings.coop_force_unlock)
    }

    /// Manually queues a teleport to the Chef/Leader (or to the teammate if you are the Chef).
    /// battles are shared, and the guest follows the host around, while nobody turned it off
    fn both_together(&self) -> bool {
        self.together && self.smoothed.keys().all(|mac| self.peer_together.get(mac).copied().unwrap_or(true))
    }

    pub fn toggle_together(&mut self) {
        self.together = !self.together;
        self.together_said = Instant::now() - Duration::from_secs(2);
        log::info!("coop: battles together {}", self.together);
        self.set_banner(if self.together { "Combates unidos." } else { "Combates separados: cada quien por su cuenta." });
    }

    pub fn request_manual_warp(&mut self) {
        if let Some(l_mac) = self.leader_mac.filter(|_| !self.local_is_leader) {
            self.request_warp_to_peer(l_mac);
            return;
        }
        if let Some((&peer_mac, _)) = self.smoothed.iter().next() {
            self.request_warp_to_peer(peer_mac);
        } else {
            self.set_banner("Todavía no hay ningún compañero en el mapa.");
        }
    }

    /// Manually queues a teleport directly to a specific room teammate (`target_mac`).
    pub fn request_warp_to_peer(&mut self, target_mac: Mac) {
        let Some(remote) = self.smoothed.get(&target_mac).cloned() else {
            self.set_banner("Esperando a tu compañero… Los dos juegos deben estar sin pausa.");
            return;
        };
        if !(1..536).contains(&remote.presence.zone_id) {
            self.set_banner(format!(
                "{} todavía no está en el mapa (zona {}).",
                remote.nickname, remote.presence.zone_id
            ));
            return;
        }
        self.pending_warp = Some(PendingWarp {
            zone_id: remote.presence.zone_id,
            x: remote.presence.x,
            y: remote.presence.y,
            z: remote.presence.z,
            manual: true,
            issued_at: Instant::now(),
        });
        self.set_banner(format!(
            "Viajando hacia {} (zona {})…",
            remote.nickname, remote.presence.zone_id
        ));
    }

    /// The buttons the game gets. While picking a character they move the cursor instead, and the game gets none.
    pub fn choose(&mut self, input: InputState, settings: &mut Settings) -> InputState {
        let clicked = CLICKED.swap(NOTHING, Ordering::Relaxed);
        if clicked == OPEN {
            self.choosing = match self.choosing {
                Some(_) => None,
                None => Some((look(settings.coop_avatar_style), false)),
            };
        }
        let Some((mut place, free)) = self.choosing else { return input };
        let held = input.buttons;
        let (left, right) = (held.contains(PadState::LEFT) || input.circle_x < -0.5, held.contains(PadState::RIGHT) || input.circle_x > 0.5);
        let (a, b) = (held.contains(PadState::A), held.contains(PadState::B));
        let mut picked = None;
        if free {
            let count = LOOKS.len() as u8;
            if left {
                place = (place + count - 1) % count;
            } else if right {
                place = (place + 1) % count;
            } else if a {
                picked = Some(place);
            } else if b {
                picked = Some(look(settings.coop_avatar_style));
            }
        }
        if (clicked as usize) < LOOKS.len() {
            picked = Some(clicked);
        }
        self.choosing = Some((place, !(left || right || a || b)));
        if let Some(who) = picked {
            self.choosing = None;
            let before = look(settings.coop_avatar_style);
            settings.coop_avatar_style = settings.coop_avatar_style & 15 | who << 4;
            settings.save();
            log::info!("coop: playing as {who}");
            if before != who && self.last_sample.is_some() {
                self.set_banner(format!("Serás {}: guarda y vuelve a abrir el juego para verte así.", LOOKS[who as usize]));
            }
        }
        InputState::default()
    }

    fn set_banner(&mut self, msg: impl Into<String>) {
        let msg = msg.into();
        log::info!("coop: {msg}");
        self.status_banner = Some((msg, Instant::now()));
    }

    /// Samples the local player's ORAS state, drives Co-op Campaign rules (Chef TP,
    /// Cutscene sync barrier, safe 2v2 Double Battle, real party sync), and broadcasts updates.
    pub fn sample_game(
        &mut self,
        memory: &mut Memory,
        fight: &mut SharedBattle,
        people: &mut zakuro_core::personajes::People,
        room: Option<&Connection>,
        settings: &Settings,
    ) {
        let sampled = sample_oras_world(
            memory,
            &mut self.gm_slot_hint,
            &mut self.models_offset_hint,
            &mut self.models_base_hint,
            &mut self.proj_offset_hint,
            &mut self.last_gm_scan,
            &mut self.last_model_scan,
            &mut self.last_vtable_scan,
            &mut self.last_known_zone,
            &mut self.last_diag,
            settings.coop_avatar_style,
        );

        if let Some(conn) = room {
            self.leader_mac = conn.leader();
            self.local_is_leader = conn.is_leader();
            for (from, event) in conn.drain_coop() {
                match event {
                    CoopEvent::ZoneWarp { zone_id, x, y, z, .. } => {
                        let from_leader = self.leader_mac == Some(from);
                        if from_leader
                            && !self.local_is_leader
                            && settings.coop_follow_leader
                            && self.both_together()
                            && (1..536).contains(&zone_id)
                        {
                            self.pending_warp = Some(PendingWarp {
                                zone_id,
                                x,
                                y,
                                z,
                                manual: false,
                                issued_at: Instant::now(),
                            });
                            if !self.local_in_cutscene {
                                self.set_banner(format!(
                                    "El anfitrión cambió de zona ({zone_id}). Viajando a su lado…"
                                ));
                            }
                        }
                    }
                    CoopEvent::BattleStart { zone_id, is_trainer } => {
                        if self.leader_mac == Some(from) {
                            self.leader_in_battle = true;
                            let kind = if is_trainer { "con un entrenador" } else { "" };
                            self.set_banner(format!(
                                "¡Tu compañero entró en combate {kind}!"
                            ));
                            if !self.local_is_leader && settings.coop_follow_leader {
                                if let Some(remote) = self.smoothed.get(&from) {
                                    if self
                                        .last_sample
                                        .as_ref()
                                        .is_some_and(|s| s.presence.zone_id != zone_id)
                                        && (1..536).contains(&zone_id)
                                    {
                                        self.pending_warp = Some(PendingWarp {
                                            zone_id,
                                            x: remote.x,
                                            y: remote.y,
                                            z: remote.z,
                                            manual: false,
                                            issued_at: Instant::now(),
                                        });
                                    }
                                }
                            }
                        }
                    }
                    CoopEvent::BattleEnd => {
                        if self.leader_mac == Some(from) {
                            self.leader_in_battle = false;
                        }
                    }
                    CoopEvent::CutsceneState(active) => {
                        self.peer_cutscenes.insert(from, (active, Instant::now()));
                    }
                    CoopEvent::PartySync { party_count, mons } => {
                        self.peer_parties.insert(from, (party_count, mons));
                    }
                    CoopEvent::Fight(FightMessage::Together(wanted)) => {
                        if self.peer_together.insert(from, wanted).unwrap_or(true) != wanted {
                            self.set_banner(if wanted { "Tu compañero volvió a unir los combates." } else { "Tu compañero separó los combates." });
                        }
                    }
                    CoopEvent::Fight(FightMessage::Beaten(beaten)) => self.beaten_told = beaten,
                    CoopEvent::Fight(message) => {
                        fight.receive(message);
                    }
                }
            }
        } else {
            self.leader_mac = None;
            self.local_is_leader = false;
            self.leader_in_battle = false;
            self.pending_warp = None;
            self.peer_cutscenes.clear();
        }

        self.test_orders(memory);
        if std::mem::take(&mut people.creating) {
            self.choosing = Some((look(settings.coop_avatar_style), false));
        }
        self.warp_paused_by_cutscene = false;

        if let Some(world) = &sampled {
            self.local_party_count = world.party_count;
            let unlocked = self.tutorial_unlocked(settings);

            // Track local cutscene edges so warp & solo-battle guards know when an event just ended
            if !self.was_in_battle && world.presence.in_battle {
                let scene = self.scene_started_at.map_or(Duration::ZERO, |at| at.elapsed());
                self.story_battle = scene > STORY_BATTLE_SCENE;
                log::info!("coop: battle started, event before it {} ms", scene.as_millis());
            }
            if !world.in_cutscene {
                self.scene_started_at = None;
            } else if self.scene_started_at.is_none() {
                self.scene_started_at = Some(Instant::now());
            }
            let cutscene_changed = self.local_in_cutscene != world.in_cutscene;
            if self.local_in_cutscene && !world.in_cutscene {
                self.last_cutscene_ended_at = Instant::now();
            }
            self.local_in_cutscene = world.in_cutscene;

            let settling =
                !world.in_cutscene && self.last_cutscene_ended_at.elapsed() < CUTSCENE_SETTLE_DURATION;
            let any_peer_cutscene = self
                .peer_cutscenes
                .values()
                .any(|(active, at)| *active && at.elapsed() < Duration::from_secs(6));
            let sync_blocked = cutscene_blocks_sync(
                world.in_cutscene,
                settling,
                any_peer_cutscene,
                settings.coop_sync_cutscenes,
            );

            if let Some(conn) = room {
                let stepped = self.last_sample.as_ref().is_none_or(|last| last.presence.steps != world.presence.steps);
                if stepped || self.last_presence_sent.elapsed() >= PRESENCE_SEND_INTERVAL {
                    conn.send_presence(world.presence.clone());
                    self.last_presence_sent = Instant::now();
                }

                if self.last_party_sent.elapsed() >= PARTY_SYNC_INTERVAL {
                    conn.send_coop(CoopEvent::PartySync {
                        party_count: world.party_count,
                        mons: world.party_mons.clone(),
                    });
                    self.last_party_sent = Instant::now();
                }

                if cutscene_changed || self.last_cutscene_sent.elapsed() >= CUTSCENE_HEARTBEAT_INTERVAL {
                    conn.send_coop(CoopEvent::CutsceneState(world.in_cutscene));
                    self.last_cutscene_sent = Instant::now();
                }

                if unlocked && self.local_is_leader {
                    if !self.was_in_battle && world.presence.in_battle {
                        conn.send_coop(CoopEvent::BattleStart {
                            zone_id: world.presence.zone_id,
                            is_trainer: false,
                        });
                    } else if self.was_in_battle && !world.presence.in_battle {
                        conn.send_coop(CoopEvent::BattleEnd);
                    }

                    // Only broadcast Chef zone changes when no cutscene is active or settling
                    if !sync_blocked && world.in_overworld && (1..536).contains(&world.presence.zone_id) {
                        if self.last_leader_zone != Some(world.presence.zone_id) {
                            if self.last_leader_zone.is_some() {
                                conn.send_coop(CoopEvent::ZoneWarp {
                                    zone_id: world.presence.zone_id,
                                    x: world.presence.x,
                                    y: world.presence.y,
                                    z: world.presence.z,
                                    yaw: world.presence.yaw,
                                });
                            }
                            self.last_leader_zone = Some(world.presence.zone_id);
                        }
                    }
                } else {
                    self.last_leader_zone = None;
                }
            }

            // Execute Auto-TP when unlocked & cutscenes clear; manual TP executes whenever local player is free in overworld
            if world.in_overworld {
                if let Some(mut warp) = self.pending_warp.clone() {
                    let allowed = unlocked;
                    let blocked = if warp.manual {
                        world.in_cutscene
                    } else {
                        sync_blocked
                    };
                    if !allowed {
                        self.pending_warp = None;
                        self.set_banner("Primero consigue tu Pokémon inicial.");
                    } else if blocked {
                        self.warp_paused_by_cutscene = true;
                        // Keep warp fresh until cutscenes complete
                        warp.issued_at = Instant::now();
                        self.pending_warp = Some(warp);
                    } else if warp.issued_at.elapsed() > WARP_ACTIVE_TIMEOUT {
                        self.pending_warp = None;
                        if warp.manual {
                            self.set_banner("No se pudo viajar hasta allá. Acércate caminando a su zona.");
                        }
                    } else if world.presence.zone_id != warp.zone_id {
                        if self.last_warp_applied.elapsed() >= WARP_RETRY_COOLDOWN
                            && trigger_map_warp(memory, world.map_mgr, warp.zone_id)
                        {
                            self.last_warp_applied = Instant::now();
                        }
                    } else if let Some(player_slot) = world.player_slot {
                        if is_next_map_idle(memory, world.map_mgr) {
                            teleport_player_coords(memory, player_slot, [warp.x + 18.0, warp.y, warp.z]);
                            self.pending_warp = None;
                            self.set_banner(format!("¡Llegaste junto a tu compañero! (zona {})", warp.zone_id));
                        }
                    } else if warp.manual {
                        self.pending_warp = None;
                        self.set_banner("Ya están en la misma zona.");
                    }
                }
            }

            if world.presence.in_battle && !self.was_in_battle {
                self.battle_together = room.is_some() && self.both_together();
            }
            // Battle transition & Solo/Scripted-Battle-Safe 2v2 Double Battle upgrade
            if !world.presence.in_battle {
                self.battle_double_applied = false;
                self.battle_since = None;
                if self.was_in_battle {
                    self.trainer_shared = fight.shared_trainer().map(|role| (role, Instant::now()));
                    fight.end();
                    log::info!("coop: team after the battle {:?}", world.party_mons.iter().map(|m| (m.level, m.hp, m.max_hp)).collect::<Vec<_>>());
                    log::info!("coop: who they are {:08X?}", party_marks(memory, world.team_ptr));
                }
            } else if { self.battle_since.get_or_insert_with(Instant::now); unlocked }
                && settings.coop_double_battle
                && self.battle_together
                && !self.battle_double_applied
            {
                {
                    let healthy_count = world.party_mons.iter().filter(|m| m.hp > 0).count() as u8;
                    let recent_scripted = self.story_battle;
                    // one Pokemon each is enough with two players
                    let healthy_count = if matches!(fight.role, Role::Host | Role::Guest) && healthy_count > 0 { healthy_count.max(2) } else { healthy_count };
                    if try_upgrade_battle_to_double(memory, world.gm, healthy_count, recent_scripted) {
                        self.battle_double_applied = true;
                        self.set_banner("¡Combate doble!");
                        if fight.role != Role::Off {
                            // the engine sets itself up for an ally, `combate` shares out the spots
                            if let Some(setup) = battle_setup(memory, world.gm) {
                                memory.write_bytes(setup + 0x49, &[3]);
                            }
                        }
                    }
                }
            }

            self.was_in_battle = world.presence.in_battle;
            let marks = story_marks(memory, world.gm);
            if marks.len() == self.marks.len() {
                let set: Vec<usize> = (0..marks.len() * 8).filter(|i| marks[i / 8] & !self.marks[i / 8] & 1 << (i % 8) != 0).collect();
                if !set.is_empty() && set.len() < 20 {
                    log::info!("coop: story marks set {set:X?}");
                }
                let beaten: Vec<u16> = set.iter().map(|&i| i as u16).filter(|&i| shared_mark(i)).collect();
                if let (Some((Role::Host, at)), false, Some(conn)) = (self.trainer_shared, beaten.is_empty(), room) {
                    if at.elapsed() < Duration::from_secs(8) {
                        conn.send_coop(CoopEvent::Fight(FightMessage::Beaten(beaten)));
                    }
                }
            }
            self.marks = marks;
            // the partner won it alone: the game never leaves a player with nobody standing
            let fainted = !world.party_mons.is_empty() && world.party_mons.iter().all(|mon| mon.hp == 0);
            if !fainted || world.presence.in_battle || world.in_cutscene {
                self.all_fainted = None;
            } else if self.all_fainted.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(3) {
                self.all_fainted = None;
                stand_up(memory, world.team_ptr);
                self.set_banner("Tu primer Pokémon se levantó con 1 PS: ve a curarte.");
            }
            // the trainer is beaten for both, unless this player lost the battle on their own side
            if let (Some((Role::Guest, at)), false) = (self.trainer_shared, self.beaten_told.is_empty()) {
                let beaten = std::mem::take(&mut self.beaten_told);
                if at.elapsed() < Duration::from_secs(30) {
                    log::info!("coop: beaten for both {beaten:X?}");
                    set_story_marks(memory, world.gm, &beaten);
                }
            }
            if world.presence.in_battle && !self.battle_double_applied && !fight.running() && self.battle_since.is_some_and(|at| at.elapsed() > Duration::from_secs(3)) {
                // one that stays single
                fight.end();
            }
            fight.enabled = settings.coop_double_battle && room.is_some() && self.both_together();
            fight.practice = practice_ally();
            self.fighting = fight.running() && fight.enabled;
            if std::mem::take(&mut fight.differs) {
                self.set_banner("Los dos juegos dejaron de coincidir en este combate. Terminen o huyan, y guarden.");
            }
            if fight.calling_partner() {
                self.status_banner = Some(("Esperando a tu compañero para el combate…".into(), Instant::now()));
            } else if fight.waiting() {
                self.status_banner = Some(("Tu compañero está eligiendo…".into(), Instant::now()));
            }
            fight.leads = self.local_is_leader;
            fight.partner_near = self.smoothed.values().any(|peer| peer.presence.zone_id == world.presence.zone_id && !peer.presence.in_battle);
            if let Some(conn) = room {
                if self.together_said.elapsed() > Duration::from_secs(1) {
                    self.together_said = Instant::now();
                    conn.send_coop(CoopEvent::Fight(FightMessage::Together(self.together)));
                }
                while let Some(message) = fight.outbox.pop_front() {
                    conn.send_coop(CoopEvent::Fight(message));
                }
                if self.smoothed.is_empty() {
                    fight.alone();
                }
            } else {
                fight.alone();
            }

            // Optional real 3D in-game MoveModel NPC sync for Player 2
            let synced_peer = if world.in_overworld {
                self.smoothed
                    .iter()
                    .find(|(_, r)| r.presence.zone_id != 0 && r.presence.steps.3 == world.presence.steps.3)
                    .map(|(mac, r)| (*mac, [r.presence.x, r.presence.y, r.presence.z], r.presence.yaw, r.presence.avatar_style, r.presence.steps))
                    .or_else(|| {
                        self.preview_buddy.then(|| {
                            let angle = self.started_at.elapsed().as_secs_f32() * 1.15;
                            let pos = [
                                world.presence.x + angle.cos() * 26.0,
                                world.presence.y,
                                world.presence.z + angle.sin() * 26.0,
                            ];
                            let yaw = (-angle.sin()).atan2(angle.cos());
                            ([0x02, 0x42, 0x4C, 0x55, 0x45, 0x01], pos, yaw, 0x20, (0x0E, 0, [(pos[0] / 18.0) as i16, (pos[2] / 18.0) as i16], 0))
                        })
                    })
            } else {
                None
            };
            people.who = look(settings.coop_avatar_style);
            people.player = world.player_slot.filter(|_| world.in_overworld);
            people.partner = synced_peer.map(|(_, at, yaw, style, (step, way, tile, _))| Partner { at, yaw, step, tile, who: look(style), girl: style & GIRL != 0, bike: way & BIKE != 0, way: way & 0xFF });
            self.native_npc_peer = synced_peer.filter(|_| people.shown).map(|(mac, ..)| mac);
            self.native_npc_at = people.at;
            let now = Instant::now();
            if people.beat != self.beat.0 {
                self.beat = (people.beat, now, if people.shown || self.beat.1.elapsed() > Duration::from_secs(1) { now } else { self.beat.2 });
            }
        } else {
            people.player = None;
            people.who = look(settings.coop_avatar_style);
            self.native_npc_peer = None;
            if let (Some(conn), true) = (room, self.last_sample.is_none()) {
                if self.last_presence_sent.elapsed() >= Duration::from_millis(500) {
                    conn.send_presence(PlayerPresence {
                        zone_id: 0,
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                        yaw: 0.0,
                        speed: 0.0,
                        avatar_style: settings.coop_avatar_style,
                        in_battle: false,
                        steps: Default::default(),
                    });
                    self.last_presence_sent = Instant::now();
                }
            }
        }

        if let Some((_, at)) = &self.status_banner {
            if at.elapsed() > Duration::from_secs(6) {
                self.status_banner = None;
            }
        }

        if sampled.is_some() {
            self.last_sample = sampled;
        }
    }

    /// Advances smooth peer interpolation and UDP LAN discovery/beacon traffic.
    pub fn tick(
        &mut self,
        room: Option<&Connection>,
        hosting_name: Option<(&str, u16, usize)>,
        discovery_active: bool,
    ) {
        let now = Instant::now();
        let dt = (now - self.last_tick).as_secs_f32().clamp(0.001, 0.05);
        self.last_tick = now;

        if let Some((room_name, tcp_port, members)) = hosting_name {
            if self.last_lan_beacon.elapsed() >= Duration::from_millis(1400) {
                self.last_lan_beacon = now;
                send_lan_beacon(room_name, tcp_port, members);
            }
        }

        if discovery_active {
            self.poll_lan_discovery();
        }

        if let Some(conn) = room {
            self.leader_mac = conn.leader();
            self.local_is_leader = conn.is_leader();

            // Keep presence alive while paused or on title screen so partners stay visible in HUD & room state
            if self.last_presence_sent.elapsed() >= Duration::from_millis(800) {
                let fallback_presence = self
                    .last_sample
                    .as_ref()
                    .map(|s| s.presence.clone())
                    .unwrap_or(PlayerPresence {
                        zone_id: 0,
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                        yaw: 0.0,
                        speed: 0.0,
                        avatar_style: 0,
                        in_battle: false,
                        steps: Default::default(),
                    });
                conn.send_presence(fallback_presence);
                self.last_presence_sent = now;
            }

            let remotes = conn.remote_players();
            let mut active_macs = Vec::with_capacity(remotes.len());
            let alpha = 1.0 - (-dt * 14.0).exp();
            for RemotePlayer { mac, nickname, presence } in remotes {
                active_macs.push(mac);
                match self.smoothed.get_mut(&mac) {
                    Some(entry) => {
                        let dx = presence.x - entry.x;
                        let dy = presence.y - entry.y;
                        let dz = presence.z - entry.z;
                        let dist_sq = dx * dx + dy * dy + dz * dz;
                        let zone_changed = entry.presence.zone_id != presence.zone_id;
                        if zone_changed || dist_sq > 120.0 * 120.0 {
                            entry.x = presence.x;
                            entry.y = presence.y;
                            entry.z = presence.z;
                            entry.yaw = presence.yaw;
                        } else {
                            entry.x += dx * alpha;
                            entry.y += dy * alpha;
                            entry.z += dz * alpha;
                            let diff = wrap_angle(presence.yaw - entry.yaw);
                            entry.yaw = wrap_angle(entry.yaw + diff * alpha);
                        }
                        entry.nickname = nickname;
                        entry.presence = presence;
                        entry.last_packet = now;
                    }
                    None => {
                        self.smoothed.insert(
                            mac,
                            SmoothedRemote {
                                nickname,
                                x: presence.x,
                                y: presence.y,
                                z: presence.z,
                                yaw: presence.yaw,
                                presence,
                                last_packet: now,
                            },
                        );
                    }
                }
            }
            self.smoothed
                .retain(|mac, entry| active_macs.contains(mac) && entry.last_packet.elapsed() < Duration::from_secs(6));
            self.peer_parties.retain(|mac, _| active_macs.contains(mac));
            self.peer_cutscenes.retain(|mac, (_, at)| {
                active_macs.contains(mac) && at.elapsed() < Duration::from_secs(6)
            });
        } else {
            self.smoothed.clear();
            self.peer_parties.clear();
            self.peer_cutscenes.clear();
            self.leader_mac = None;
            self.local_is_leader = false;
        }
    }

    pub fn build_frame(&self, settings: &Settings, room: Option<&Connection>) -> CoopFrame {
        let mut waiting_for_cutscene = Vec::new();
        let mut peers: Vec<RenderPeer> = self
            .smoothed
            .iter()
            .map(|(mac, s)| {
                let p_count = self.peer_parties.get(mac).map(|(c, _)| *c).unwrap_or(0);
                let in_cutscene = self
                    .peer_cutscenes
                    .get(mac)
                    .is_some_and(|(active, at)| *active && at.elapsed() < Duration::from_secs(6));
                if settings.coop_sync_cutscenes && in_cutscene {
                    waiting_for_cutscene.push(s.nickname.clone());
                }
                RenderPeer {
                    mac: *mac,
                    nickname: s.nickname.clone(),
                    zone_id: s.presence.zone_id,
                    x: s.x,
                    y: s.y,
                    z: s.z,
                    yaw: s.yaw,
                    speed: s.presence.speed,
                    avatar_style: s.presence.avatar_style,
                    in_battle: s.presence.in_battle,
                    in_cutscene,
                    is_leader: self.leader_mac == Some(*mac),
                    party_count: p_count,
                }
            })
            .collect();

        let (local_zone, local_pos, camera, in_overworld, local_in_cutscene, local_party) =
            match &self.last_sample {
                Some(s) => (
                    Some(s.presence.zone_id),
                    [s.presence.x, s.presence.y, s.presence.z],
                    if s.in_overworld { s.camera } else { None },
                    s.in_overworld,
                    s.in_cutscene,
                    s.party_mons.clone(),
                ),
                None => (None, [0.0, 0.0, 0.0], None, true, false, Vec::new()),
            };

        if self.preview_buddy {
            let t = self.started_at.elapsed().as_secs_f32();
            let angle = t * 1.15;
            let radius = 26.0;
            let bx = local_pos[0] + angle.cos() * radius;
            let by = local_pos[1];
            let bz = local_pos[2] + angle.sin() * radius;
            let tangent_yaw = (-angle.sin()).atan2(angle.cos());
            peers.push(RenderPeer {
                mac: [0x02, 0x42, 0x4C, 0x55, 0x45, 0x01],
                nickname: "Sapphire Bot".to_owned(),
                zone_id: local_zone.unwrap_or(0),
                x: bx,
                y: by,
                z: bz,
                yaw: tangent_yaw,
                speed: 1.0,
                avatar_style: 2,
                in_battle: false,
                in_cutscene: false,
                is_leader: false,
                party_count: 2,
            });
        }

        let partner_parties = self
            .smoothed
            .iter()
            .filter_map(|(mac, s)| {
                let (_, mons) = self.peer_parties.get(mac)?;
                if mons.is_empty() {
                    return None;
                }
                Some((s.nickname.clone(), self.leader_mac == Some(*mac), mons.clone()))
            })
            .collect();

        let (room_connected, room_name, room_members) = match room {
            Some(conn) => {
                let local_mac = conn.mac();
                let leader = conn.leader();
                let list = conn
                    .members()
                    .into_iter()
                    .map(|m| (m.nickname, m.mac, leader == Some(m.mac), m.mac == local_mac))
                    .collect();
                (true, Some(conn.room().to_owned()), list)
            }
            None => (false, None, Vec::new()),
        };

        let local_in_battle = self
            .last_sample
            .as_ref()
            .is_some_and(|s| s.presence.in_battle);

        CoopFrame {
            local_zone,
            local_pos,
            camera,
            peers,
            aspect_scale: top_aspect_scale(),
            local_is_leader: self.local_is_leader,
            tutorial_unlocked: self.tutorial_unlocked(settings),
            local_party_count: self.local_party_count,
            in_overworld,
            local_in_battle,
            local_in_cutscene,
            warp_paused_by_cutscene: self.warp_paused_by_cutscene,
            waiting_for_cutscene,
            banner: self.status_banner.as_ref().map(|(s, _)| s.clone()),
            local_party,
            partner_parties,
            room_connected,
            room_name,
            room_members,
            native_npc_peer: self.native_npc_peer,
            native_npc_at: self.native_npc_at,
            on_map: self.beat.1.elapsed() < Duration::from_millis(250),
            soon: self.beat.2.elapsed() < Duration::from_secs(6),
            choosing: self.choosing.map(|(place, _)| place),
            who: look(settings.coop_avatar_style),
            together: (self.together, self.smoothed.keys().all(|mac| self.peer_together.get(mac).copied().unwrap_or(true))),
        }
    }

    fn poll_lan_discovery(&mut self) {
        if self.lan_socket.is_none() && !self.lan_recv_tried {
            self.lan_recv_tried = true;
            if let Ok(sock) = UdpSocket::bind(("0.0.0.0", LAN_DISCOVERY_PORT)) {
                let _ = sock.set_nonblocking(true);
                let _ = sock.set_broadcast(true);
                self.lan_socket = Some(sock);
            }
        }
        if let Some(sock) = &self.lan_socket {
            let mut buf = [0u8; 512];
            while let Ok((len, src)) = sock.recv_from(&mut buf) {
                let Ok(text) = std::str::from_utf8(&buf[..len]) else { continue };
                if let Some((port, members, name)) = decode_lan_beacon(text) {
                    let ip = src.ip();
                    if is_self_ip(ip, self.local_ip.as_deref()) {
                        continue;
                    }
                    let address = format!("{ip}:{port}");
                    let now = Instant::now();
                    if let Some(existing) = self.lan_rooms.iter_mut().find(|r| r.address == address) {
                        existing.name = name;
                        existing.members = members;
                        existing.last_seen = now;
                    } else {
                        self.lan_rooms.push(LanRoom {
                            address,
                            name,
                            port,
                            members,
                            last_seen: now,
                        });
                    }
                }
            }
        }
        self.lan_rooms.retain(|r| r.last_seen.elapsed() < Duration::from_secs(5));
    }
}

fn is_self_ip(ip: IpAddr, local_ip: Option<&str>) -> bool {
    if ip.is_loopback() {
        return true;
    }
    local_ip.is_some_and(|local| ip.to_string() == local)
}

pub fn encode_lan_beacon(name: &str, tcp_port: u16, members: usize) -> String {
    let clean: String = name
        .chars()
        .filter(|&c| c != '|' && c != '\n' && c != '\r')
        .take(32)
        .collect();
    let label = if clean.trim().is_empty() { "BlueOrb Room".to_owned() } else { clean };
    format!("{LAN_MAGIC}|{tcp_port}|{members}|{label}")
}

pub fn decode_lan_beacon(raw: &str) -> Option<(u16, usize, String)> {
    let mut parts = raw.trim().splitn(4, '|');
    if parts.next()? != LAN_MAGIC {
        return None;
    }
    let port: u16 = parts.next()?.parse().ok()?;
    let members: usize = parts.next()?.parse().ok()?;
    let name = parts.next()?.trim();
    if name.is_empty() {
        return None;
    }
    Some((port, members, name.to_owned()))
}

fn send_lan_beacon(name: &str, tcp_port: u16, members: usize) {
    let payload = encode_lan_beacon(name, tcp_port, members);
    if let Ok(sock) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)) {
        let _ = sock.set_broadcast(true);
        let target = SocketAddr::from((Ipv4Addr::BROADCAST, LAN_DISCOVERY_PORT));
        let _ = sock.send_to(payload.as_bytes(), target);
    }
}

fn detect_local_lan_ip() -> Option<String> {
    let sock = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    let ip = sock.local_addr().ok()?.ip();
    if ip.is_loopback() || ip.is_unspecified() {
        None
    } else {
        Some(ip.to_string())
    }
}

pub fn top_screen_rect_points(
    window: &winit::window::Window,
    settings: &Settings,
    active_layout: Screens,
    top_shape: TopShape,
) -> Option<Rect> {
    let size = window.inner_size();
    let scale = (window.scale_factor() as f32).max(0.5);
    let (top, _) = layout(
        size.width,
        size.height,
        active_layout.screens(),
        settings.orientation.screen_orientation(),
        top_shape.width(),
        settings.integer_scale,
    );
    top.map(|vp| {
        Rect::from_min_size(
            Pos2::new(vp.x / scale, vp.y / scale),
            Vec2::new(vp.width / scale, vp.height / scale),
        )
    })
}

/// Renders other players in the 3D overworld, Chef crown tags, Co-op Campaign HUD,
/// synchronized Double Battle ally squad status, and cutscene wait notices.
/// true when the button of the battles together was pressed
pub fn render_overworld_coop(ctx: &egui::Context, top_rect: Rect, frame: &CoopFrame, settings: &Settings) -> bool {
    if ctx.input(|input| input.key_pressed(egui::Key::F3)) {
        CLICKED.store(OPEN, Ordering::Relaxed);
    }
    if let Some(place) = frame.choosing {
        paint_choice(ctx, top_rect, place);
        return false;
    }
    let mut pressed = false;
    if !frame.room_connected
        && frame.peers.is_empty()
        && frame.local_zone.is_none()
        && frame.banner.is_none()
        && frame.waiting_for_cutscene.is_empty()
    {
        return false;
    }
    if frame.room_connected
        || !frame.peers.is_empty()
        || frame.banner.is_some()
        || !frame.waiting_for_cutscene.is_empty()
        || frame.warp_paused_by_cutscene
    {
        ctx.request_repaint();
    }

    let time_s = ctx.input(|i| i.time) as f32;
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Middle,
        egui::Id::new("blueorb_coop_overworld_layer"),
    ));
    let clipped = painter.with_clip_rect(top_rect);

    if let (Some(local_zone), Some(cam), true) = (frame.local_zone, frame.camera, frame.on_map) {
        let mut draw_list: Vec<(f32, &RenderPeer, Pos2, Option<Pos2>)> = Vec::new();
        let mut edge_list: Vec<(&RenderPeer, Vec2, f32)> = Vec::new();

        for peer in &frame.peers {
            if peer.zone_id != local_zone && frame.native_npc_peer != Some(peer.mac) {
                continue;
            }
            let dist_tiles = ((peer.x - frame.local_pos[0]).hypot(peer.z - frame.local_pos[2])) / 18.0;
            // the map's own person is where the game has them, and taller than the doll
            let real = frame.native_npc_peer == Some(peer.mac);
            let [x, y, z] = if real { frame.native_npc_at } else { [peer.x, peer.y, peer.z] };
            if let Some((feet_px, cam_depth)) = project_point(&cam, [x, y, z], top_rect, frame.aspect_scale) {
                let inside = top_rect.expand(-12.0).contains(feet_px);
                if inside {
                    let head_px = project_point(&cam, [x, y + if real { 30.0 } else { 18.0 }, z], top_rect, frame.aspect_scale)
                        .map(|(p, _)| p);
                    draw_list.push((cam_depth, peer, feet_px, head_px));
                } else {
                    edge_list.push((peer, feet_px - top_rect.center(), dist_tiles));
                }
            } else {
                let rel_world = world_to_camera(&cam.view, [peer.x, peer.y, peer.z]);
                edge_list.push((peer, Vec2::new(rel_world[0], -rel_world[1] + 24.0), dist_tiles));
            }
        }

        draw_list.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

        for (cam_depth, peer, feet, head) in draw_list {
            let h_px = head
                .map(|hp| (feet.y - hp.y).abs())
                .unwrap_or_else(|| (top_rect.height() * 2.2 / (-cam_depth).max(20.0)).clamp(20.0, 96.0))
                .clamp(22.0, (top_rect.height() * 0.34).max(24.0));
            if frame.native_npc_peer == Some(peer.mac) {
                if settings.coop_show_names {
                    let head_top = head.unwrap_or_else(|| Pos2::new(feet.x, feet.y - h_px));
                    paint_nameplate(&clipped, Pos2::new(head_top.x, head_top.y - 10.0), peer);
                }
                continue;
            }
            if frame.soon {
                continue;
            }
            let cam_yaw = cam.view[2][0].atan2(cam.view[2][2]);
            let rel_yaw = wrap_angle(peer.yaw - cam_yaw);
            paint_world_avatar(
                &clipped,
                feet,
                h_px,
                peer,
                rel_yaw,
                time_s,
                settings.coop_show_names,
            );
        }

        if settings.coop_show_names {
            for (peer, dir_vec, dist_tiles) in edge_list {
                paint_edge_indicator(&clipped, top_rect, peer, dir_vec, dist_tiles);
            }
        }
    }

    // Test bot fallback: when the game camera cannot be resolved yet, only draw the local Sapphire Bot
    // so real teammates never get stuck as a static screen-space placeholder.
    if frame.camera.is_none() || frame.local_zone.is_none() {
        let c = top_rect.center();
        let h_px = (top_rect.height() * 0.2).clamp(24.0, 60.0);
        for peer in frame.peers.iter().filter(|p| p.mac[..5] == [0x02, 0x42, 0x4C, 0x55, 0x45]) {
            let ang = time_s * 1.15;
            let feet = Pos2::new(
                c.x + ang.cos() * top_rect.width() * 0.22,
                c.y + top_rect.height() * 0.18 + ang.sin() * top_rect.height() * 0.06,
            );
            paint_world_avatar(&clipped, feet, h_px, peer, 0.0, time_s, settings.coop_show_names);
        }
    }

    // Cutscene wait card when local player finished first and partners are still in a cutscene
    if !frame.local_in_cutscene && !frame.waiting_for_cutscene.is_empty() {
        let names = frame.waiting_for_cutscene.join(", ");
        let dots = match (time_s * 2.0) as usize % 3 {
            0 => ".",
            1 => "..",
            _ => "...",
        };
        let bw = (top_rect.width() * 0.68).clamp(240.0, 440.0);
        let bpos = Pos2::new(top_rect.center().x - bw * 0.5, top_rect.top() + 14.0);
        egui::Area::new(egui::Id::new("blueorb_coop_cutscene_wait"))
            .order(egui::Order::Foreground)
            .fixed_pos(bpos)
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(14, 22, 42, 232))
                    .stroke(Stroke::new(1.2, Color32::from_rgb(250, 204, 96)))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(14, 9))
                    .show(ui, |ui| {
                        ui.set_width(bw - 28.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(format!("Esperando a que {names} termine la escena{dots}"))
                                    .size(12.5)
                                    .strong()
                                    .color(Color32::from_rgb(255, 228, 138)),
                            );
                            ui.label(
                                RichText::new("Sigue solo en cuanto los dos estén listos.")
                                    .size(10.5)
                                    .color(Color32::from_rgb(212, 226, 246)),
                            );
                        });
                    });
            });
    } else if frame.local_in_cutscene && frame.warp_paused_by_cutscene {
        let bw = (top_rect.width() * 0.62).clamp(210.0, 390.0);
        let bpos = Pos2::new(top_rect.center().x - bw * 0.5, top_rect.top() + 10.0);
        egui::Area::new(egui::Id::new("blueorb_coop_cutscene_local"))
            .order(egui::Order::Foreground)
            .fixed_pos(bpos)
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(12, 22, 40, 214))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(108, 192, 255)))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(10, 5))
                    .show(ui, |ui| {
                        ui.set_width(bw - 20.0);
                        ui.centered_and_justified(|ui| {
                            ui.label(
                                RichText::new("Viaje en espera hasta que termine la escena")
                                    .size(10.8)
                                    .color(Color32::from_rgb(220, 238, 255)),
                            );
                        });
                    });
            });
    } else if let Some(banner_text) = &frame.banner {
        let bw = (top_rect.width() * 0.72).clamp(200.0, 420.0);
        let bpos = Pos2::new(top_rect.center().x - bw * 0.5, top_rect.top() + 10.0);
        egui::Area::new(egui::Id::new("blueorb_coop_banner"))
            .order(egui::Order::Foreground)
            .fixed_pos(bpos)
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(12, 24, 46, 224))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(108, 192, 255)))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        ui.set_width(bw - 24.0);
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new(banner_text).size(11.5).strong().color(Color32::from_rgb(232, 244, 255)));
                        });
                    });
            });
    }

    if settings.coop_show_hud && (frame.room_connected || !frame.peers.is_empty()) {
        let hud_w = 226.0_f32.min((top_rect.width() * 0.44).max(176.0));
        let hud_pos = Pos2::new(top_rect.right() - hud_w - 10.0, top_rect.top() + 10.0);
        let remote_members: Vec<_> = frame.room_members.iter().filter(|m| !m.3).collect();
        let has_teammate = !frame.peers.is_empty() || !remote_members.is_empty();
        let hud = egui::Area::new(egui::Id::new("blueorb_coop_hud"))
            .order(egui::Order::Foreground)
            .fixed_pos(hud_pos)
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(10, 18, 34, 212))
                    .stroke(Stroke::new(
                        1.0,
                        if has_teammate {
                            Color32::from_rgba_unmultiplied(100, 228, 166, 128)
                        } else {
                            Color32::from_rgba_unmultiplied(245, 192, 92, 118)
                        },
                    ))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.set_width(hud_w - 20.0);
                        ui.horizontal(|ui| {
                            let (dot_r, _) = ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
                            ui.painter().circle_filled(
                                dot_r.center(),
                                3.5,
                                if has_teammate {
                                    Color32::from_rgb(64, 224, 148)
                                } else {
                                    Color32::from_rgb(245, 196, 86)
                                },
                            );
                            let total_count = frame.room_members.len().max(frame.peers.len() + usize::from(frame.room_connected));
                            let title = if frame.local_in_battle {
                                "En combate".to_owned()
                            } else if !has_teammate {
                                "Sala abierta, esperando".to_owned()
                            } else if frame.local_is_leader {
                                format!("Anfitrión ({total_count} en línea)")
                            } else {
                                format!("Conectado ({total_count} en línea)")
                            };
                            ui.label(
                                RichText::new(title)
                                    .size(11.5)
                                    .strong()
                                    .color(Color32::from_rgb(232, 242, 255)),
                            );
                        });
                        if let Some(lz) = frame.local_zone {
                            if lz > 0 {
                                ui.label(
                                    RichText::new(format!("Tú: zona {lz}"))
                                        .size(9.8)
                                        .monospace()
                                        .color(Color32::from_rgb(144, 178, 218)),
                                );
                            }
                        }
                        if !has_teammate {
                            ui.label(
                                RichText::new(if cfg!(target_os = "macos") {
                                    "⌘4: menú para jugar juntos"
                                } else {
                                    "F4: menú para jugar juntos"
                                })
                                .size(10.0)
                                .color(Color32::from_rgb(196, 208, 228)),
                            );
                        }
                        if !frame.tutorial_unlocked {
                            ui.label(
                                RichText::new("Consigue tu primer Pokémon")
                                    .size(10.0)
                                    .color(Color32::from_rgb(252, 204, 108)),
                            );
                        }
                        ui.add_space(3.0);
                        if !frame.peers.is_empty() {
                            for peer in frame.peers.iter().take(4) {
                                let pal = avatar_palette(peer.avatar_style);
                                let same_zone = frame.local_zone.is_some_and(|lz| lz > 0 && lz == peer.zone_id);
                                ui.horizontal(|ui| {
                                    let (sw, _) = ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
                                    ui.painter().circle_filled(sw.center(), 3.5, pal.cap);
                                    let display = if peer.is_leader {
                                        format!("★ {}", peer.nickname)
                                    } else {
                                        peer.nickname.clone()
                                    };
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(display)
                                                .size(11.0)
                                                .color(if peer.is_leader {
                                                    Color32::from_rgb(255, 228, 138)
                                                } else {
                                                    Color32::from_rgb(220, 230, 246)
                                                }),
                                        )
                                        .truncate(),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let p_tag = if peer.party_count > 0 {
                                            format!(" · {}P", peer.party_count)
                                        } else {
                                            String::new()
                                        };
                                        let (tag, col) = if peer.in_cutscene {
                                            (format!("En escena{p_tag}"), Color32::from_rgb(255, 214, 102))
                                        } else if peer.in_battle {
                                            (format!("En combate{p_tag}"), Color32::from_rgb(252, 168, 112))
                                        } else if peer.zone_id == 0 {
                                            ("En el menú".to_owned(), Color32::from_rgb(176, 188, 210))
                                        } else if same_zone {
                                            (format!("Misma zona{p_tag}"), Color32::from_rgb(122, 238, 174))
                                        } else {
                                            (format!("Zona {}{p_tag}", peer.zone_id), Color32::from_rgb(142, 184, 234))
                                        };
                                        ui.label(RichText::new(tag).size(10.0).monospace().color(col));
                                    });
                                });
                            }
                        } else {
                            for (nick, _, is_chef, _) in remote_members.into_iter().take(4) {
                                let label = if *is_chef {
                                    format!("★ {nick}")
                                } else {
                                    nick.clone()
                                };
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(label).size(11.0).color(Color32::from_rgb(220, 230, 246)));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(RichText::new("Conectado").size(10.0).monospace().color(Color32::from_rgb(122, 238, 174)));
                                    });
                                });
                            }
                        }
                        if frame.local_in_battle && (!frame.local_party.is_empty() || !frame.partner_parties.is_empty()) {
                            ui.separator();
                            if !frame.local_party.is_empty() {
                                let alive = frame.local_party.iter().filter(|m| m.hp > 0).count();
                                let top_lv = frame.local_party.first().map(|m| m.level).unwrap_or(1);
                                ui.label(
                                    RichText::new(format!("Tú: {alive}/{} en pie (Nv. {top_lv})", frame.local_party_count))
                                        .size(10.0)
                                        .color(Color32::from_rgb(142, 244, 194)),
                                );
                            }
                            for (pname, is_chef, mons) in frame.partner_parties.iter().take(2) {
                                let prefix = if *is_chef { "★ " } else { "" };
                                let alive = mons.iter().filter(|m| m.hp > 0).count();
                                let top_lv = mons.first().map(|m| m.level).unwrap_or(1);
                                ui.label(
                                    RichText::new(format!("{prefix}{pname}: {alive}/{} en pie (Nv. {top_lv})", mons.len()))
                                        .size(10.0)
                                        .color(Color32::from_rgb(174, 222, 255)),
                                );
                            }
                        }
                    });
            });
        pressed = together_button(ctx, Pos2::new(hud_pos.x, hud.response.rect.bottom() + 6.0), hud_w, frame);
    } else if frame.room_connected {
        pressed = together_button(ctx, Pos2::new(top_rect.right() - 236.0, top_rect.top() + 10.0), 226.0, frame);
    }
    pressed
}

fn together_button(ctx: &egui::Context, at: Pos2, width: f32, frame: &CoopFrame) -> bool {
    let (text, fill) = match frame.together {
        (true, true) => ("Combates: UNIDOS  (F2)", Color32::from_rgb(28, 112, 74)),
        (false, _) => ("Combates: SEPARADOS  (F2)", Color32::from_rgb(138, 54, 48)),
        (true, false) => ("Tu compañero los separó  (F2)", Color32::from_rgb(128, 92, 30)),
    };
    let clicked = egui::Area::new(egui::Id::new("blueorb_coop_together"))
        .order(egui::Order::Foreground)
        .fixed_pos(at)
        .show(ctx, |ui| {
            let text = RichText::new(text).size(11.0).strong().color(Color32::WHITE);
            ui.add(egui::Button::new(text).fill(fill).corner_radius(CornerRadius::same(8)).min_size(Vec2::new(width, 24.0))).clicked()
        })
        .inner;
    clicked || ctx.input(|input| input.key_pressed(egui::Key::F2))
}

fn paint_world_avatar(
    painter: &egui::Painter,
    feet: Pos2,
    h: f32,
    peer: &RenderPeer,
    rel_yaw: f32,
    time_s: f32,
    show_name: bool,
) {
    let pal = avatar_palette(peer.avatar_style);
    let moving = peer.speed > 0.08;
    let phase = time_s * 10.5 + (peer.mac[5] as f32);
    let stride = if moving { phase.sin() * h * 0.09 } else { 0.0 };
    let bob = if moving { (phase * 2.0).sin().abs() * h * 0.04 } else { (time_s * 2.5).sin() * h * 0.01 };

    let w = h * 0.56;
    let body_feet = Pos2::new(feet.x, feet.y - bob);

    let shadow_rect = Rect::from_center_size(feet, Vec2::new(w * 0.98, h * 0.22));
    painter.rect_filled(
        shadow_rect,
        CornerRadius::same((h * 0.11) as u8),
        Color32::from_rgba_unmultiplied(4, 10, 22, 128),
    );
    let ring_col = if peer.is_leader {
        Color32::from_rgba_unmultiplied(255, 214, 96, 185)
    } else {
        Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 145)
    };
    painter.rect_stroke(
        shadow_rect.expand(2.0),
        CornerRadius::same((h * 0.13) as u8),
        Stroke::new(if peer.is_leader { 1.6 } else { 1.2 }, ring_col),
        StrokeKind::Outside,
    );

    let leg_w = (w * 0.24).max(2.5);
    let leg_h = (h * 0.26).max(4.0);
    let left_leg = Rect::from_min_size(
        Pos2::new(body_feet.x - w * 0.24 - leg_w * 0.5, body_feet.y - leg_h + stride),
        Vec2::new(leg_w, leg_h),
    );
    let right_leg = Rect::from_min_size(
        Pos2::new(body_feet.x + w * 0.24 - leg_w * 0.5, body_feet.y - leg_h - stride),
        Vec2::new(leg_w, leg_h),
    );
    let leg_col = Color32::from_rgb(38, 46, 62);
    painter.rect_filled(left_leg, CornerRadius::same(2), leg_col);
    painter.rect_filled(right_leg, CornerRadius::same(2), leg_col);
    painter.rect_filled(
        Rect::from_min_size(Pos2::new(left_leg.left() - 0.5, left_leg.bottom() - 3.0), Vec2::new(leg_w + 1.0, 3.0)),
        CornerRadius::same(1),
        pal.cap,
    );
    painter.rect_filled(
        Rect::from_min_size(Pos2::new(right_leg.left() - 0.5, right_leg.bottom() - 3.0), Vec2::new(leg_w + 1.0, 3.0)),
        CornerRadius::same(1),
        pal.cap,
    );

    let torso_h = h * 0.36;
    let torso_w = w * 0.78;
    let torso_rect = Rect::from_center_size(
        Pos2::new(body_feet.x, body_feet.y - leg_h - torso_h * 0.48),
        Vec2::new(torso_w, torso_h),
    );
    let outline = Color32::from_rgb(16, 22, 34);
    painter.rect_filled(torso_rect, CornerRadius::same(4), pal.jacket);
    let stripe = Rect::from_min_size(
        Pos2::new(torso_rect.center().x - torso_w * 0.14, torso_rect.top() + 2.0),
        Vec2::new(torso_w * 0.28, torso_h - 3.0),
    );
    painter.rect_filled(stripe, CornerRadius::same(2), Color32::from_rgb(236, 242, 250));
    painter.rect_stroke(torso_rect, CornerRadius::same(4), Stroke::new(1.0, outline), StrokeKind::Outside);

    let head_r = (h * 0.22).max(5.0);
    let head_c = Pos2::new(body_feet.x, torso_rect.top() - head_r * 0.78);
    painter.circle_filled(head_c, head_r, Color32::from_rgb(248, 214, 184));
    painter.circle_stroke(head_c, head_r, Stroke::new(1.0, outline));

    let cap_clip = Rect::from_min_max(
        Pos2::new(head_c.x - head_r - 2.0, head_c.y - head_r - 2.0),
        Pos2::new(head_c.x + head_r + 2.0, head_c.y + head_r * 0.08),
    );
    painter.with_clip_rect(cap_clip).circle_filled(head_c, head_r * 1.06, pal.cap);
    let look_x = rel_yaw.sin() * head_r * 0.42;
    painter.circle_filled(
        Pos2::new(head_c.x + look_x * 0.65, head_c.y - head_r * 0.42),
        (head_r * 0.28).max(2.0),
        pal.accent,
    );
    let brim_rect = Rect::from_center_size(
        Pos2::new(head_c.x + look_x * 0.9, head_c.y - head_r * 0.04),
        Vec2::new(head_r * 1.35, (head_r * 0.34).max(2.5)),
    );
    painter.rect_filled(brim_rect, CornerRadius::same(2), pal.accent);

    if rel_yaw.cos() > -0.25 {
        let eye_y = head_c.y + head_r * 0.25;
        let eye_sep = head_r * 0.34;
        let er = (head_r * 0.14).max(1.2);
        painter.circle_filled(Pos2::new(head_c.x + look_x * 0.6 - eye_sep, eye_y), er, outline);
        painter.circle_filled(Pos2::new(head_c.x + look_x * 0.6 + eye_sep, eye_y), er, outline);
    }

    if show_name {
        paint_nameplate(painter, Pos2::new(head_c.x, head_c.y - head_r - 16.0), peer);
    }
}

fn paint_nameplate(painter: &egui::Painter, pill_center: Pos2, peer: &RenderPeer) {
    let pal = avatar_palette(peer.avatar_style);
    let mut label = if peer.is_leader {
        format!("★ {}", peer.nickname)
    } else {
        peer.nickname.clone()
    };
    if peer.in_cutscene {
        label.push_str(" (en escena)");
    } else if peer.in_battle {
        label.push_str(" (en combate)");
    }
    let font = FontId::proportional(11.5);
    let galley = painter.layout_no_wrap(label, font, Color32::WHITE);
    let g_sz = galley.size();
    let pill_sz = Vec2::new(g_sz.x + 18.0, 20.0);
    let pill = Rect::from_center_size(pill_center, pill_sz);
    painter.rect_filled(pill, CornerRadius::same(10), Color32::from_rgba_unmultiplied(10, 17, 30, 214));
    let border_col = if peer.is_leader {
        Color32::from_rgb(255, 214, 96)
    } else {
        Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 150)
    };
    painter.rect_stroke(pill, CornerRadius::same(10), Stroke::new(1.0, border_col), StrokeKind::Inside);
    painter.circle_filled(
        Pos2::new(pill.left() + 8.0, pill.center().y),
        3.0,
        if peer.is_leader { Color32::from_rgb(255, 214, 96) } else { pal.cap },
    );
    painter.galley(
        Pos2::new(pill.left() + 14.0, pill.center().y - g_sz.y * 0.5),
        galley,
        Color32::WHITE,
    );
}

fn paint_edge_indicator(
    painter: &egui::Painter,
    bounds: Rect,
    peer: &RenderPeer,
    dir: Vec2,
    dist_tiles: f32,
) {
    let norm = dir.length();
    if norm < 1e-4 {
        return;
    }
    let u = dir / norm;
    let margin = 24.0;
    let half_w = (bounds.width() * 0.5 - margin).max(16.0);
    let half_h = (bounds.height() * 0.5 - margin).max(16.0);
    let tx = if u.x.abs() > 1e-4 { half_w / u.x.abs() } else { f32::MAX };
    let ty = if u.y.abs() > 1e-4 { half_h / u.y.abs() } else { f32::MAX };
    let t = tx.min(ty);
    let anchor = bounds.center() + u * t;
    let pal = avatar_palette(peer.avatar_style);

    let tip = anchor + u * 8.0;
    let perp = Vec2::new(-u.y, u.x);
    let p1 = anchor - u * 4.0 + perp * 6.0;
    let p2 = anchor - u * 4.0 - perp * 6.0;
    painter.add(Shape::convex_polygon(
        vec![tip, p1, p2],
        if peer.is_leader { Color32::from_rgb(255, 214, 96) } else { pal.cap },
        Stroke::new(1.0, Color32::WHITE),
    ));

    let tag = if peer.is_leader {
        format!("★ {} ({:.0}m)", peer.nickname, dist_tiles.max(1.0))
    } else {
        format!("{} ({:.0}m)", peer.nickname, dist_tiles.max(1.0))
    };
    let font = FontId::proportional(10.5);
    let galley = painter.layout_no_wrap(tag, font, Color32::WHITE);
    let g_sz = galley.size();
    let lbl_pos = Pos2::new(
        (anchor.x - g_sz.x * 0.5).clamp(bounds.left() + 6.0, bounds.right() - g_sz.x - 6.0),
        (anchor.y + 10.0).clamp(bounds.top() + 4.0, bounds.bottom() - g_sz.y - 4.0),
    );
    let bg = Rect::from_min_size(lbl_pos - Vec2::new(4.0, 2.0), g_sz + Vec2::new(8.0, 4.0));
    painter.rect_filled(bg, CornerRadius::same(4), Color32::from_rgba_unmultiplied(10, 17, 30, 196));
    painter.galley(lbl_pos, galley, Color32::from_rgb(230, 240, 255));
}

pub fn paint_mini_avatar(painter: &egui::Painter, center: Pos2, style_idx: u8) {
    let dummy = RenderPeer {
        mac: [0; 6],
        nickname: String::new(),
        zone_id: 0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
        yaw: 0.0,
        speed: 0.0,
        avatar_style: style_idx,
        in_battle: false,
        in_cutscene: false,
        is_leader: false,
        party_count: 0,
    };
    paint_world_avatar(
        painter,
        Pos2::new(center.x, center.y + 15.0),
        32.0,
        &dummy,
        0.0,
        0.0,
        false,
    );
}

pub fn draw_multiplayer_window(
    ctx: &egui::Context,
    open: &mut bool,
    password: &mut String,
    settings: &mut Settings,
    room: Option<&RoomView>,
    room_conn: Option<&Connection>,
    coop: &CoopRuntime,
) -> Vec<Action> {
    let mut actions = Vec::new();
    let mut win_open = *open;
    let before = settings.clone();

    egui::Window::new("Jugar juntos")
        .open(&mut win_open)
        .default_width(450.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.label(
                RichText::new(
                    "Recorran Hoenn juntos. Los combates se vuelven dobles y cada quien conserva su propia partida.",
                )
                .size(12.0)
                .color(Color32::from_rgb(166, 178, 198)),
            );
            ui.add_space(6.0);

            // Post-tutorial unlock & real save status badge
            let unlocked = coop.tutorial_unlocked(settings);
            let (badge_fill, badge_stroke, badge_title, badge_sub) = if unlocked {
                (
                    Color32::from_rgb(20, 42, 34),
                    Color32::from_rgb(56, 168, 114),
                    format!(
                        "Listo para jugar juntos ({} Pokémon en tu equipo)",
                        coop.local_party_count
                    ),
                    "Tu partida y tus Pokémon son solo tuyos.".to_owned(),
                )
            } else {
                (
                    Color32::from_rgb(44, 34, 18),
                    Color32::from_rgb(212, 152, 56),
                    "Consigue tu Pokémon inicial para activar todo".to_owned(),
                    "Ya puedes entrar a la sala mientras tanto.".to_owned(),
                )
            };
            egui::Frame::NONE
                .fill(badge_fill)
                .stroke(Stroke::new(1.0, badge_stroke))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.label(RichText::new(badge_title).size(12.5).strong().color(Color32::WHITE));
                    ui.label(RichText::new(badge_sub).size(11.0).color(Color32::from_rgb(204, 214, 228)));
                    let telem = match &coop.last_sample {
                        Some(w) if w.in_overworld => format!(
                            "En el mapa · zona {} · posición ({:.0}, {:.0}, {:.0})",
                            w.presence.zone_id, w.presence.x, w.presence.y, w.presence.z
                        ),
                        Some(w) if w.presence.in_battle => {
                            format!("En combate · zona {}", w.presence.zone_id)
                        }
                        Some(w) => format!(
                            "Menú o escena · zona {}",
                            w.presence.zone_id
                        ),
                        None => "Esperando a que cargue la partida…".to_owned(),
                    };
                    ui.label(RichText::new(telem).size(10.5).monospace().color(Color32::from_rgb(154, 206, 255)));
                    ui.label(
                        RichText::new(format!("Diag: {}", coop.last_diag))
                            .size(9.5)
                            .monospace()
                            .color(Color32::from_rgb(142, 162, 192)),
                    );
                });
            ui.add_space(8.0);

            // Profile + Avatar color picker
            egui::Frame::NONE
                .fill(Color32::from_rgb(26, 29, 36))
                .stroke(Stroke::new(1.0, Color32::from_rgb(48, 52, 62)))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (av_rect, _) = ui.allocate_exact_size(Vec2::new(40.0, 42.0), egui::Sense::hover());
                        ui.painter().rect_filled(av_rect, CornerRadius::same(8), Color32::from_rgb(16, 22, 34));
                        paint_mini_avatar(ui.painter(), av_rect.center(), settings.coop_avatar_style);

                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Tu nombre").size(12.5).strong());
                                ui.add(
                                    egui::TextEdit::singleline(&mut settings.nickname)
                                        .char_limit(10)
                                        .desired_width(140.0)
                                        .hint_text("Jugador"),
                                );
                            });
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Tu personaje").size(12.5).strong());
                                if ui.button(format!("{}  ·  cambiar (F3)", LOOKS[look(settings.coop_avatar_style) as usize])).clicked() {
                                    CLICKED.store(OPEN, Ordering::Relaxed);
                                }
                            });
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Color de tu muñeco").size(12.0).color(Color32::from_rgb(172, 180, 194)));
                                for (idx, pal) in AVATAR_PALETTES.iter().enumerate() {
                                    let selected = ((settings.coop_avatar_style & 15) as usize % AVATAR_PALETTES.len()) == idx;
                                    let (sw_rect, sw_resp) = ui.allocate_exact_size(Vec2::splat(18.0), egui::Sense::click());
                                    ui.painter().circle_filled(sw_rect.center(), if selected { 8.0 } else { 6.5 }, pal.cap);
                                    if selected {
                                        ui.painter().circle_stroke(sw_rect.center(), 9.0, Stroke::new(1.5, Color32::WHITE));
                                    }
                                    if sw_resp.clicked() {
                                        settings.coop_avatar_style = settings.coop_avatar_style & 0xF0 | idx as u8;
                                    }
                                    sw_resp.on_hover_text(pal.name);
                                }
                            });
                        });
                    });
                });

            ui.add_space(8.0);

            match room {
                Some(room) => {
                    egui::Frame::NONE
                        .fill(Color32::from_rgb(22, 32, 46))
                        .stroke(Stroke::new(1.0, Color32::from_rgb(66, 114, 178)))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(format!("Sala: {}", room.name)).size(14.5).strong().color(Color32::WHITE));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let leave = if room.port.is_some() { "Cerrar sala" } else { "Salir de la sala" };
                                    if ui.button(leave).clicked() {
                                        actions.push(Action::LeaveRoom);
                                    }
                                    if room_conn.is_some_and(|c| c.members().len() > 1) {
                                        let lbl = if room_conn.is_some_and(|c| !c.is_leader()) {
                                            "Ir con el anfitrión"
                                        } else {
                                            "Ir con mi compañero"
                                        };
                                        if ui.button(lbl).clicked() {
                                            actions.push(Action::TeleportToLeader);
                                        }
                                    }
                                });
                            });
                            if let Some(port) = room.port {
                                let share_addr = match &coop.local_ip {
                                    Some(ip) => format!("{ip}:{port}"),
                                    None => format!("<tu IP>:{port}"),
                                };
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Dirección para unirse:").size(12.0).color(Color32::from_rgb(176, 198, 224)));
                                    ui.label(RichText::new(&share_addr).size(12.5).strong().monospace().color(Color32::from_rgb(132, 212, 255)));
                                    if ui.small_button("Copiar").clicked() {
                                        ctx.copy_text(share_addr);
                                    }
                                });
                            }
                            ui.add_space(6.0);
                            ui.separator();
                            ui.add_space(4.0);

                            if let Some(conn) = room_conn {
                                let members = conn.members();
                                let leader_mac = conn.leader();
                                let local_mac = conn.mac();
                                let i_am_leader = conn.is_leader();
                                let others_count = members.iter().filter(|m| m.mac != local_mac).count();
                                let conn_txt = if others_count > 0 {
                                    format!("Conectados: tú y {others_count} más")
                                } else {
                                    "Solo en la sala, esperando a tu compañero".to_owned()
                                };
                                let conn_col = if others_count > 0 {
                                    Color32::from_rgb(112, 240, 168)
                                } else {
                                    Color32::from_rgb(252, 206, 108)
                                };
                                ui.label(RichText::new(conn_txt).size(12.0).strong().color(conn_col));
                                ui.add_space(4.0);
                                let local_zone = coop.last_sample.as_ref().map(|s| s.presence.zone_id);
                                ui.label(RichText::new(format!("En la sala ({})", members.len())).size(12.5).strong());
                                for m in members {
                                    let is_chef = leader_mac == Some(m.mac);
                                    let is_self = local_mac == m.mac;
                                    ui.horizontal(|ui| {
                                        let role = if is_chef { "★ " } else { "" };
                                        let self_tag = if is_self { " (tú)" } else { "" };
                                        let col = if is_chef {
                                            Color32::from_rgb(255, 226, 134)
                                        } else {
                                            Color32::from_rgb(220, 230, 244)
                                        };
                                        ui.label(
                                            RichText::new(format!("• {role}{}{self_tag}", m.nickname))
                                                .size(12.0)
                                                .strong()
                                                .color(col),
                                        );
                                        if !is_self {
                                            if let Some(remote) = coop.smoothed.get(&m.mac) {
                                                let z = remote.presence.zone_id;
                                                let (status_s, status_c) = if z == 0 {
                                                    ("En el título".to_owned(), Color32::from_rgb(176, 188, 210))
                                                } else if local_zone == Some(z) {
                                                    (format!("Misma zona ({z})"), Color32::from_rgb(122, 238, 174))
                                                } else {
                                                    (format!("Zona {z}"), Color32::from_rgb(142, 198, 255))
                                                };
                                                ui.label(RichText::new(format!("· {status_s}")).size(11.0).monospace().color(status_c));
                                            } else {
                                                ui.label(RichText::new("· Conectado").size(11.0).monospace().color(Color32::from_rgb(122, 238, 174)));
                                            }
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if ui.small_button("TP").clicked() {
                                                    actions.push(Action::TeleportToPeer(m.mac));
                                                }
                                                if i_am_leader && !is_chef {
                                                    if ui.small_button("Hacer anfitrión").clicked() {
                                                        actions.push(Action::SetCoopLeader(m.mac));
                                                    }
                                                }
                                            });
                                        }
                                    });
                                }
                            } else {
                                ui.label(RichText::new(format!("Jugadores conectados ({})", room.members.len())).size(12.5).strong());
                                for (nick, game) in &room.members {
                                    let label = if game.is_empty() {
                                        format!("• {nick}")
                                    } else {
                                        format!("• {nick}  —  {game}")
                                    };
                                    ui.label(RichText::new(label).size(12.0).color(Color32::from_rgb(220, 230, 244)));
                                }
                            }

                            if let Some(download_play) = &room.download_play {
                                ui.add_space(6.0);
                                ui.separator();
                                ui.label(RichText::new("Modo descarga").size(12.5).strong());
                                match &download_play.doing {
                                    Some((doing, progress)) => {
                                        ui.label(doing);
                                        if let Some(progress) = progress {
                                            ui.add(egui::ProgressBar::new(*progress).show_percentage());
                                        }
                                        if ui.button("Salir").clicked() {
                                            actions.push(Action::DlpLeave);
                                        }
                                    }
                                    None if download_play.offers.is_empty() => {
                                        ui.label(RichText::new("No hay nada que descargar.").size(11.5).weak());
                                    }
                                    None => {
                                        for (index, offer) in download_play.offers.iter().enumerate() {
                                            ui.horizontal(|ui| {
                                                ui.label(RichText::new(&offer.title).strong());
                                                ui.label(RichText::new(format!("de {}", offer.host)).weak());
                                                if ui.add_enabled(offer.blocked.is_none(), egui::Button::new("Unirme")).clicked() {
                                                    actions.push(Action::DlpJoin(index));
                                                }
                                            });
                                        }
                                    }
                                }
                            }
                        });
                }
                None => {
                    egui::Frame::NONE
                        .fill(Color32::from_rgb(24, 28, 36))
                        .stroke(Stroke::new(1.0, Color32::from_rgb(48, 52, 62)))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.label(RichText::new("Salas encontradas en tu casa").size(13.0).strong());
                            ui.add_space(4.0);
                            if coop.lan_rooms.is_empty() {
                                ui.label(
                                    RichText::new("Buscando… Crea la sala en la otra PC y aparecerá aquí.")
                                        .size(11.5)
                                        .weak(),
                                );
                            } else {
                                for r in &coop.lan_rooms {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(&r.name).strong());
                                        ui.label(RichText::new(format!("({})  ·  {} jugadores", r.address, r.members)).size(11.5).weak());
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if ui.button("Unirme").clicked() {
                                                actions.push(Action::JoinLanRoom(r.address.clone()));
                                            }
                                        });
                                    });
                                }
                            }
                        });

                    ui.add_space(8.0);

                    ui.columns(2, |cols| {
                        cols[0].group(|ui| {
                            ui.label(RichText::new("Unirme con la dirección").size(13.0).strong());
                            ui.add_space(4.0);
                            ui.label(RichText::new("Dirección").size(11.5).weak());
                            ui.add(egui::TextEdit::singleline(&mut settings.room_address).hint_text("192.168.1.10:24873"));
                            ui.label(RichText::new("Contraseña").size(11.5).weak());
                            ui.add(egui::TextEdit::singleline(password).password(true).hint_text("opcional"));
                            ui.add_space(6.0);
                            if ui.add_enabled(!settings.room_address.trim().is_empty(), egui::Button::new("Entrar")).clicked() {
                                actions.push(Action::JoinRoom);
                            }
                        });

                        cols[1].group(|ui| {
                            ui.label(RichText::new("Crear una sala").size(13.0).strong());
                            ui.add_space(4.0);
                            ui.label(RichText::new("Nombre de la sala").size(11.5).weak());
                            ui.add(egui::TextEdit::singleline(&mut settings.room_name).hint_text("BlueOrb Hoenn"));
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Puerto").size(11.5).weak());
                                ui.add(egui::DragValue::new(&mut settings.room_port).range(1024..=65535));
                            });
                            if let Some(ip) = &coop.local_ip {
                                ui.label(RichText::new(format!("Tu dirección: {ip}")).size(11.0).monospace().weak());
                            }
                            ui.add_space(4.0);
                            if ui.button("Crear sala").clicked() {
                                actions.push(Action::HostRoom);
                            }
                        });
                    });
                }
            }

            ui.add_space(8.0);

            // Co-op Campaign & Overworld options
            egui::Frame::NONE
                .fill(Color32::from_rgb(24, 27, 34))
                .stroke(Stroke::new(1.0, Color32::from_rgb(48, 52, 62)))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.label(RichText::new("Opciones").size(13.0).strong());
                    ui.add_space(4.0);
                    ui.checkbox(&mut settings.coop_enabled, "Ver a mi compañero en el mapa");
                    ui.checkbox(&mut settings.coop_follow_leader, "Seguir al anfitrión automáticamente al cambiar de zona");
                    ui.checkbox(&mut settings.coop_sync_cutscenes, "Esperar a que terminen las escenas antes de viajar");
                    ui.checkbox(&mut settings.coop_double_battle, "Todos los combates dobles");
                    ui.checkbox(&mut settings.coop_show_names, "Mostrar nombres y flechas");
                    ui.checkbox(&mut settings.coop_show_hud, "Mostrar el cuadro de estado");
                    ui.checkbox(&mut settings.coop_force_unlock, "Permitir todo antes del primer Pokémon");
                    ui.separator();
                    let mut preview = coop.preview_buddy;
                    if ui.checkbox(&mut preview, "Muñeco de prueba a mi lado").changed() {
                        actions.push(Action::ToggleCoopPreview);
                    }
                    let mut native_npc = coop.native_3d_npc_sync;
                    if ui.checkbox(&mut native_npc, "Usar un personaje 3D del mapa como compañero (experimental, puede fallar)").changed() {
                        actions.push(Action::ToggleNativeNpcSync);
                    }
                });
        });

    *open = win_open;
    if *settings != before {
        actions.push(Action::Settings);
    }
    actions
}

fn wrap_angle(a: f32) -> f32 {
    let mut x = a;
    while x > std::f32::consts::PI {
        x -= std::f32::consts::TAU;
    }
    while x < -std::f32::consts::PI {
        x += std::f32::consts::TAU;
    }
    x
}

#[inline]
fn read_u8(mem: &mut Memory, vaddr: u32) -> Option<u8> {
    if !mem.is_readable(vaddr, 1) {
        return None;
    }
    let mut buf = [0u8; 1];
    mem.read_bytes(vaddr, &mut buf);
    Some(buf[0])
}

#[inline]
fn read_u16(mem: &mut Memory, vaddr: u32) -> Option<u16> {
    if !mem.is_readable(vaddr, 2) {
        return None;
    }
    let mut buf = [0u8; 2];
    mem.read_bytes(vaddr, &mut buf);
    Some(u16::from_le_bytes(buf))
}

#[inline]
fn read_u32(mem: &mut Memory, vaddr: u32) -> Option<u32> {
    if vaddr == 0 || !mem.is_readable(vaddr, 4) {
        return None;
    }
    let mut buf = [0u8; 4];
    mem.read_bytes(vaddr, &mut buf);
    Some(u32::from_le_bytes(buf))
}

#[inline]
fn read_f32(mem: &mut Memory, vaddr: u32) -> Option<f32> {
    let bits = read_u32(mem, vaddr)?;
    let v = f32::from_bits(bits);
    v.is_finite().then_some(v)
}

#[inline]
fn is_heap_ptr(addr: u32) -> bool {
    (addr & 3) == 0
        && ((0x0800_0000..0x1000_0000).contains(&addr)
            || (0x1400_0000..0x1C00_0000).contains(&addr)
            || (0x3000_0000..0x4000_0000).contains(&addr))
}

/// Party container of up to six Pokemon with its count at +0x18.
fn battle_party_count(mem: &mut Memory, party: u32) -> Option<u8> {
    if !is_heap_ptr(party) || !is_heap_ptr(read_u32(mem, party)?) {
        return None;
    }
    read_u8(mem, party.wrapping_add(0x18)).filter(|n| (1..=6).contains(n))
}

/// Setup sheet of the battle in progress. It holds a copy of the player's party (+0x4C), the foe's (+0x50)
/// and the DataManager (+0x7C).
fn battle_setup(mem: &mut Memory, gm: u32) -> Option<u32> {
    if !is_heap_ptr(gm) {
        return None;
    }
    let cfg = read_u32(mem, gm.wrapping_add(BATTLE_PROCESS_FROM_GM + 0x38)).filter(|&p| is_heap_ptr(p))?;
    let data_mgr = read_u32(mem, gm.wrapping_add(0x1C)).filter(|&p| is_heap_ptr(p))?;
    if read_u32(mem, cfg.wrapping_add(0x7C)) != Some(data_mgr) {
        return None;
    }
    let mine = read_u32(mem, cfg.wrapping_add(0x4C))?;
    let foe = read_u32(mem, cfg.wrapping_add(0x50))?;
    battle_party_count(mem, mine)?;
    battle_party_count(mem, foe)?;
    Some(cfg)
}

fn is_battle_active(mem: &mut Memory, gm: u32) -> bool {
    battle_setup(mem, gm).is_some()
}

fn check_candidate_player_model(mem: &mut Memory, m: u32) -> Option<u32> {
    let flags0 = read_u32(mem, m.wrapping_add(0x04))?;
    if (flags0 & 1) == 0 {
        return None;
    }
    let id = read_u16(mem, m.wrapping_add(0x0C))?;
    if id != 0xFF {
        return None;
    }
    let px = read_f32(mem, m.wrapping_add(0x114))?;
    let py = read_f32(mem, m.wrapping_add(0x118))?;
    let pz = read_f32(mem, m.wrapping_add(0x11C))?;
    if px.abs() < 100_000.0 && py.abs() < 100_000.0 && pz.abs() < 100_000.0 {
        Some(m)
    } else {
        None
    }
}

fn try_models_offset(mem: &mut Memory, model_mgr: u32, off: u32) -> Option<u32> {
    let models_base = read_u32(mem, model_mgr.wrapping_add(off)).filter(|&p| is_heap_ptr(p))?;
    // Check struct array layout (`models_base + i * 0xAB0`)
    for i in 0..32u32 {
        let m = models_base.wrapping_add(i * 0xAB0);
        if !mem.is_readable(m, 0x120) {
            break;
        }
        if let Some(found) = check_candidate_player_model(mem, m) {
            return Some(found);
        }
    }
    // Check pointer table layout (`*(models_base + i * 4)`)
    for i in 0..32u32 {
        let Some(ptr) = read_u32(mem, models_base.wrapping_add(i * 4)).filter(|&p| is_heap_ptr(p)) else {
            continue;
        };
        if let Some(found) = check_candidate_player_model(mem, ptr) {
            return Some(found);
        }
    }
    None
}

fn find_player_model(
    mem: &mut Memory,
    model_mgr: u32,
    offset_hint: &mut u32,
    last_model_scan: &mut Instant,
) -> Option<u32> {
    if let Some(m) = try_models_offset(mem, model_mgr, *offset_hint) {
        return Some(m);
    }
    for off in (0x3600u32..=0x3780).step_by(4).chain((0x1450u32..=0x1540).step_by(4)) {
        if let Some(m) = try_models_offset(mem, model_mgr, off) {
            *offset_hint = off;
            return Some(m);
        }
    }
    if last_model_scan.elapsed() >= Duration::from_secs(1) {
        *last_model_scan = Instant::now();
        for off in (0x0000u32..=0x4000).step_by(4) {
            if let Some(m) = try_models_offset(mem, model_mgr, off) {
                *offset_hint = off;
                return Some(m);
            }
        }
    }
    None
}

fn find_models_base_by_vtable(
    mem: &mut Memory,
    hint: &mut Option<u32>,
    last_scan: &mut Instant,
) -> Option<u32> {
    if let Some(base) = *hint {
        if read_u32(mem, base) == Some(ORAS_MOVEMODEL_VTABLE)
            && read_u32(mem, base.wrapping_add(ORAS_MOVEMODEL_STRIDE)) == Some(ORAS_MOVEMODEL_VTABLE)
        {
            return Some(base);
        }
    }
    if last_scan.elapsed() < Duration::from_secs(1) {
        return None;
    }
    *last_scan = Instant::now();

    let regions: Vec<(u32, u32)> = mem
        .mappings()
        .filter(|m| is_heap_ptr(m.base) && m.size >= ORAS_MOVEMODEL_STRIDE * 2)
        .map(|m| (m.base, m.size))
        .collect();
    let vtable_bytes = ORAS_MOVEMODEL_VTABLE.to_le_bytes();
    let mut chunk = vec![0u8; 64 * 1024];
    for (r_base, r_size) in regions {
        let mut off = 0u32;
        while off + ORAS_MOVEMODEL_STRIDE < r_size {
            let to_read = (r_size - off).min(chunk.len() as u32) & !3;
            if to_read < 8 {
                break;
            }
            let addr = r_base.wrapping_add(off);
            if mem.is_readable(addr, to_read) {
                mem.read_bytes(addr, &mut chunk[..to_read as usize]);
                for rel in (0..to_read as usize).step_by(4) {
                    if chunk[rel..rel + 4] == vtable_bytes {
                        let cand = addr.wrapping_add(rel as u32);
                        if read_u32(mem, cand.wrapping_add(ORAS_MOVEMODEL_STRIDE))
                            == Some(ORAS_MOVEMODEL_VTABLE)
                        {
                            let mut slot0 = cand;
                            for _ in 0..32 {
                                let prev = slot0.wrapping_sub(ORAS_MOVEMODEL_STRIDE);
                                if read_u32(mem, prev) == Some(ORAS_MOVEMODEL_VTABLE) {
                                    slot0 = prev;
                                } else {
                                    break;
                                }
                            }
                            *hint = Some(slot0);
                            return Some(slot0);
                        }
                    }
                }
            }
            off += to_read;
        }
    }
    None
}

fn scan_models_array(mem: &mut Memory, models_base: u32) -> (Option<u32>, Vec<u32>) {
    let mut player = None;
    let mut npcs: Vec<(bool, u32)> = Vec::new();
    for i in 0..32u32 {
        let m = models_base.wrapping_add(i * ORAS_MOVEMODEL_STRIDE);
        if !mem.is_readable(m, 0x120) {
            break;
        }
        let Some(flags0) = read_u32(mem, m.wrapping_add(0x04)) else { continue };
        if (flags0 & 1) == 0 {
            continue;
        }
        let Some(id) = read_u16(mem, m.wrapping_add(0x0C)) else { continue };
        if id == 0xFF {
            if check_candidate_player_model(mem, m).is_some() {
                player = Some(m);
            }
        } else if read_u32(mem, m) == Some(ORAS_MOVEMODEL_VTABLE) {
            let obj_code = read_u16(mem, m.wrapping_add(0x0E)).unwrap_or(0);
            let move_code = read_u16(mem, m.wrapping_add(0x10)).unwrap_or(0);
            if (1..=260).contains(&obj_code) {
                npcs.push((move_code != 0, m));
            }
        }
    }
    // Prioritize living NPCs with active movement AI over static objects
    npcs.sort_by_key(|&(has_ai, _)| !has_ai);
    (player, npcs.into_iter().map(|(_, m)| m).collect())
}

fn fallback_overworld_camera(player: [f32; 3]) -> WorldCamera {
    let eye = [player[0], player[1] + 150.0, player[2] + 170.0];
    let target = [player[0], player[1] + 8.0, player[2]];
    let f = [target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]];
    let flen = (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt().max(1e-4);
    let fwd = [f[0] / flen, f[1] / flen, f[2] / flen];
    // Right = normalize(fwd x up(0,1,0)) = [-fwd.z, 0, fwd.x] normalized
    let r_raw = [-fwd[2], 0.0, fwd[0]];
    let rlen = (r_raw[0] * r_raw[0] + r_raw[2] * r_raw[2]).sqrt().max(1e-4);
    let right = [r_raw[0] / rlen, 0.0, r_raw[2] / rlen];
    let up = [
        right[1] * fwd[2] - right[2] * fwd[1],
        right[2] * fwd[0] - right[0] * fwd[2],
        right[0] * fwd[1] - right[1] * fwd[0],
    ];
    let tx = -(right[0] * eye[0] + right[1] * eye[1] + right[2] * eye[2]);
    let ty = -(up[0] * eye[0] + up[1] * eye[1] + up[2] * eye[2]);
    let tz = fwd[0] * eye[0] + fwd[1] * eye[1] + fwd[2] * eye[2];
    WorldCamera {
        view: [
            [right[0], right[1], right[2], tx],
            [up[0], up[1], up[2], ty],
            [-fwd[0], -fwd[1], -fwd[2], tz],
        ],
        proj: default_perspective_mtx(),
        rotated_landscape: false,
        right_sign: 1.0,
        up_sign: 1.0,
    }
}

/// Checks `GameManager -> EventManager (+0x18)` to detect active ORAS cutscenes / scripted events.
fn is_event_or_cutscene_active(mem: &mut Memory, gm: u32) -> bool {
    let Some(event_mgr) = read_u32(mem, gm.wrapping_add(0x18)).filter(|&p| is_heap_ptr(p)) else {
        return false;
    };
    if read_u32(mem, event_mgr.wrapping_add(0x04)) != Some(gm) {
        return false;
    }
    let current = read_u32(mem, event_mgr).is_some_and(is_heap_ptr);
    let pending = read_u32(mem, event_mgr.wrapping_add(0x08)).is_some_and(is_heap_ptr);
    current || pending
}

fn read_party_summary(mem: &mut Memory, data_mgr: u32) -> (Option<u32>, u8, Vec<PartyMonSummary>) {
    let Some(team_ptr) = read_u32(mem, data_mgr.wrapping_add(0x14)).filter(|&p| is_heap_ptr(p)) else {
        return (None, 0, Vec::new());
    };
    let count = read_u8(mem, team_ptr.wrapping_add(0x18)).unwrap_or(0).min(6);
    let mut mons = Vec::with_capacity(count as usize);
    for slot in 0..count as u32 {
        let Some(param) = read_u32(mem, team_ptr.wrapping_add(slot * 4)).filter(|&p| is_heap_ptr(p)) else {
            continue;
        };
        let Some(rt) = read_u32(mem, param.wrapping_add(0x08)).filter(|&p| is_heap_ptr(p)) else {
            continue;
        };
        if !mem.is_readable(rt, 28) {
            continue;
        }
        let mut stats = [0u8; 28];
        mem.read_bytes(rt, &mut stats);
        let parse = |b: &[u8; 28]| {
            let (level, hp, max_hp) = (b[4], u16::from_le_bytes([b[8], b[9]]), u16::from_le_bytes([b[10], b[11]]));
            ((1..=100).contains(&level) && (1..=999).contains(&max_hp) && hp <= max_hp)
                .then_some(PartyMonSummary { level, hp, max_hp })
        };
        // The game keeps the stats encrypted with the Pokemon's own key outside of the moments it uses them
        let key = read_u32(mem, param.wrapping_add(0x04))
            .filter(|&p| is_heap_ptr(p))
            .and_then(|core| read_u32(mem, core));
        let decrypted = key.map(|key| decrypt_pokemon_bytes(stats, key));
        if let Some(mon) = decrypted.as_ref().and_then(parse).or_else(|| parse(&stats)) {
            mons.push(mon);
        }
    }
    let effective_count = if mons.is_empty() && count > 0 { 0 } else { count.max(mons.len() as u8) };
    (Some(team_ptr), effective_count, mons)
}

/// Gen 6 Pokemon data is XORed with the high halves of an LCG seeded with its encryption constant.
fn decrypt_pokemon_bytes<const N: usize>(mut data: [u8; N], key: u32) -> [u8; N] {
    let mut seed = key;
    for pair in data.chunks_exact_mut(2) {
        seed = seed.wrapping_mul(0x41C6_4E6D).wrapping_add(0x6073);
        let x = ((seed >> 16) as u16).to_le_bytes();
        pair[0] ^= x[0];
        pair[1] ^= x[1];
    }
    data
}

/// a bit per thing done in the story, trainers beaten among them
fn shared_mark(mark: u16) -> bool {
    TRAINER_MARKS.contains(&mark) && {
        let id = mark - TRAINER_MARKS.start;
        !STORY_TRAINERS.iter().any(|&(first, last)| (first..=last).contains(&id))
    }
}

fn set_story_marks(memory: &mut Memory, gm: u32, set: &[u16]) {
    let save = read_u32(memory, gm.wrapping_add(0x1C)).and_then(|data| read_u32(memory, data)).filter(|&p| is_heap_ptr(p));
    let Some(save) = save else { return };
    for &mark in set.iter().filter(|&&mark| shared_mark(mark)) {
        let at = save + STORY_MARKS + mark as u32 / 8;
        let bits = read_u8(memory, at).unwrap_or(0) | 1 << (mark % 8);
        memory.write_bytes(at, &[bits]);
    }
}

fn story_marks(memory: &mut Memory, gm: u32) -> Vec<u8> {
    let save = read_u32(memory, gm.wrapping_add(0x1C)).and_then(|data| read_u32(memory, data)).filter(|&p| is_heap_ptr(p));
    let Some(save) = save else { return Vec::new() };
    let mut marks = vec![0; 0x1A0];
    memory.read_bytes(save + STORY_MARKS, &mut marks);
    marks
}

/// the key each of the party is encrypted with, never the same for two, and the checksum, which changes with what they learn
/// Leaves the first Pokemon with one point. The stats are XORed, so flipping the bit of a zero works either way.
fn stand_up(memory: &mut Memory, team: Option<u32>) {
    let first = team.and_then(|team| read_u32(memory, team)).filter(|&p| is_heap_ptr(p));
    let stats = first.and_then(|mon| read_u32(memory, mon.wrapping_add(8))).filter(|&p| is_heap_ptr(p));
    if let Some(stats) = stats {
        let points = read_u8(memory, stats + 8).unwrap_or(0);
        memory.write_bytes(stats + 8, &[points ^ 1]);
    }
}

fn party_marks(memory: &mut Memory, team: Option<u32>) -> Vec<(u32, u16)> {
    let Some(team) = team else { return Vec::new() };
    let count = read_u8(memory, team + 0x18).unwrap_or(0).min(6) as u32;
    (0..count)
        .filter_map(|slot| {
            let mon = read_u32(memory, team + slot * 4)?;
            let core = read_u32(memory, mon.wrapping_add(4))?;
            Some((read_u32(memory, core)?, read_u16(memory, core + 6)?))
        })
        .collect()
}

/// for tests, BLUEORB_ALIADO=ia puts a copy of the own party beside the player, played by the game's AI
fn practice_ally() -> bool {
    std::env::var("BLUEORB_ALIADO").is_ok_and(|value| value == "ia")
}

fn is_next_map_idle(mem: &mut Memory, map_mgr: u32) -> bool {
    is_heap_ptr(map_mgr) && read_u32(mem, map_mgr.wrapping_add(0xF8)) == Some(0xFFFF)
}

fn trigger_map_warp(mem: &mut Memory, map_mgr: u32, target_zone: u16) -> bool {
    if !is_heap_ptr(map_mgr) || !(1..536).contains(&target_zone) {
        return false;
    }
    if read_u32(mem, map_mgr.wrapping_add(0xF8)) != Some(0xFFFF) {
        return false;
    }
    let next_id_addr = map_mgr.wrapping_add(0xF8);
    if !mem.is_writable(next_id_addr, 8) {
        return false;
    }
    mem.write_bytes(next_id_addr, &(target_zone as u32).to_le_bytes());
    mem.write_bytes(map_mgr.wrapping_add(0xFC), &0u32.to_le_bytes());
    true
}

fn teleport_player_coords(mem: &mut Memory, player_slot: u32, pos: [f32; 3]) -> bool {
    if !is_heap_ptr(player_slot) {
        return false;
    }
    if !pos.iter().all(|v| v.is_finite() && v.abs() < 100_000.0) {
        return false;
    }
    // The game walks on a grid of 18-unit tiles kept next to the position (+0x94 current, +0xC0 next,
    // as floats). Moving only the position leaves the player unable to walk.
    let tile = [(pos[0] / 18.0).floor().max(0.0), (pos[2] / 18.0).floor().max(0.0)];
    let pos = [tile[0] * 18.0 + 9.0, pos[1], tile[1] * 18.0 + 9.0];
    let mut raw = [0u8; 12];
    raw[0..4].copy_from_slice(&pos[0].to_le_bytes());
    raw[4..8].copy_from_slice(&pos[1].to_le_bytes());
    raw[8..12].copy_from_slice(&pos[2].to_le_bytes());
    let world_addr = player_slot.wrapping_add(0xEC);
    let draw_addr = player_slot.wrapping_add(0x114);
    if !mem.is_writable(world_addr, 12) || !mem.is_writable(draw_addr, 12) {
        return false;
    }
    mem.write_bytes(world_addr, &raw);
    mem.write_bytes(draw_addr, &raw);
    for off in [0x94u32, 0xC0] {
        for (axis, value) in [(0u32, tile[0]), (8, tile[1])] {
            let addr = player_slot.wrapping_add(off + axis);
            if mem.is_writable(addr, 4) {
                mem.write_bytes(addr, &value.to_le_bytes());
            }
        }
    }
    true
}

fn read_vec3(mem: &mut Memory, addr: u32) -> Option<[f32; 3]> {
    let x = read_f32(mem, addr)?;
    let y = read_f32(mem, addr.wrapping_add(4))?;
    let z = read_f32(mem, addr.wrapping_add(8))?;
    if x.abs() < 100_000.0 && y.abs() < 100_000.0 && z.abs() < 100_000.0 {
        Some([x, y, z])
    } else {
        None
    }
}

fn write_model_facing(mem: &mut Memory, model_addr: u32, yaw: f32) {
    let facing_addr = model_addr.wrapping_add(0x1C);
    if !mem.is_writable(facing_addr, 12) {
        return;
    }
    let mut raw = [0u8; 12];
    raw[0..4].copy_from_slice(&yaw.sin().to_le_bytes());
    raw[4..8].copy_from_slice(&0.0f32.to_le_bytes());
    raw[8..12].copy_from_slice(&yaw.cos().to_le_bytes());
    mem.write_bytes(facing_addr, &raw);
}

fn write_vec3_if_writable(mem: &mut Memory, addr: u32, pos: [f32; 3]) -> bool {
    if !pos.iter().all(|v| v.is_finite() && v.abs() < 100_000.0) {
        return false;
    }
    if !mem.is_writable(addr, 12) {
        return false;
    }
    let mut raw = [0u8; 12];
    raw[0..4].copy_from_slice(&pos[0].to_le_bytes());
    raw[4..8].copy_from_slice(&pos[1].to_le_bytes());
    raw[8..12].copy_from_slice(&pos[2].to_le_bytes());
    mem.write_bytes(addr, &raw);
    true
}

fn write_u16_if_writable(mem: &mut Memory, addr: u32, val: u16) {
    if mem.is_writable(addr, 2) {
        mem.write_bytes(addr, &val.to_le_bytes());
    }
}

fn set_model_all_positions(mem: &mut Memory, addr: u32, pos: [f32; 3]) {
    for off in [0x94u32, 0xC0, 0xEC, 0x114] {
        write_vec3_if_writable(mem, addr.wrapping_add(off), pos);
    }
}

fn restore_hijacked_npc(mem: &mut Memory, hijacked: &mut Option<HijackedNpc>) {
    let Some(saved) = hijacked.take() else {
        return;
    };
    if !is_heap_ptr(saved.addr) {
        return;
    }
    if read_u16(mem, saved.addr.wrapping_add(0x0E)) != Some(saved.obj_code) {
        return;
    }
    write_u16_if_writable(mem, saved.addr.wrapping_add(0x10), saved.orig_move_code);
    write_vec3_if_writable(mem, saved.addr.wrapping_add(0x94), saved.orig_prev);
    write_vec3_if_writable(mem, saved.addr.wrapping_add(0xC0), saved.orig_next);
    write_vec3_if_writable(mem, saved.addr.wrapping_add(0xEC), saved.orig_now);
    write_vec3_if_writable(mem, saved.addr.wrapping_add(0x114), saved.orig_draw);
}

/// Safely upgrades eligible standard battles (`Format::kSingle`) to `Format::kDouble` (2v2)
/// via `battle::Process` (`0x08C69214`). Strictly preserves solo, scripted, 1-mon trainer,
/// Sky, Multi, and forced-capture battles as well as player's `SaveData`.
fn try_upgrade_battle_to_double(
    mem: &mut Memory,
    gm: u32,
    healthy_party_count: u8,
    recent_scripted_event: bool,
) -> bool {
    if let Some(cfg) = battle_setup(mem, gm) {
        let Some(opp_team) = read_u32(mem, cfg.wrapping_add(0x50)).filter(|&p| is_heap_ptr(p)) else {
            return false;
        };
        let is_against_trainer = read_u8(mem, cfg.wrapping_add(0x00)).unwrap_or(0) != 0;
        let Some(fmt) = read_u8(mem, cfg.wrapping_add(0x01)) else { return false };
        let opp_count = read_u8(mem, opp_team.wrapping_add(0x18)).unwrap_or(0);
        let has_native_ally_or_multi = read_u32(mem, cfg.wrapping_add(0x54)).is_some_and(is_heap_ptr)
            || read_u32(mem, cfg.wrapping_add(0x58)).is_some_and(is_heap_ptr);
        log::info!("coop: battle setup trainer {is_against_trainer} format {fmt} foes {opp_count} ally {has_native_ally_or_multi} scripted {recent_scripted_event}");
        let is_sky_battle = read_u8(mem, cfg.wrapping_add(0xB0)).unwrap_or(0) != 0;
        let no_money = read_u8(mem, cfg.wrapping_add(0xB3)).unwrap_or(0) != 0;

        if !should_upgrade_battle_to_double(
            healthy_party_count,
            fmt,
            is_against_trainer,
            opp_count,
            is_sky_battle,
            no_money,
            has_native_ally_or_multi,
            recent_scripted_event,
        ) {
            return false;
        }

        if !mem.is_writable(cfg.wrapping_add(0x01), 1) {
            return false;
        }

        // A lone foe (wild or trainer's only Pokemon) is duplicated into slot 1 to fill the 2v2.
        // Without that second foe the battle must stay 1v1.
        let mut foes = opp_count;
        if opp_count == 1 {
            if let (Some(mon0), Some(mon1)) = (
                read_u32(mem, opp_team).filter(|&p| is_heap_ptr(p)),
                read_u32(mem, opp_team.wrapping_add(4)).filter(|&p| is_heap_ptr(p)),
            ) {
                if let (Some(core0), Some(rt0), Some(core1), Some(rt1)) = (
                    read_u32(mem, mon0.wrapping_add(4)).filter(|&p| is_heap_ptr(p)),
                    read_u32(mem, mon0.wrapping_add(8)).filter(|&p| is_heap_ptr(p)),
                    read_u32(mem, mon1.wrapping_add(4)).filter(|&p| is_heap_ptr(p)),
                    read_u32(mem, mon1.wrapping_add(8)).filter(|&p| is_heap_ptr(p)),
                ) {
                    if mem.is_readable(core0, 232)
                        && mem.is_writable(core1, 232)
                        && mem.is_readable(rt0, 28)
                        && mem.is_writable(rt1, 28)
                        && mem.is_writable(opp_team.wrapping_add(0x18), 1)
                    {
                        let mut core_buf = [0u8; 232];
                        let mut rt_buf = [0u8; 28];
                        mem.read_bytes(core0, &mut core_buf);
                        mem.read_bytes(rt0, &mut rt_buf);
                        mem.write_bytes(core1, &core_buf);
                        mem.write_bytes(rt1, &rt_buf);
                        mem.write_bytes(opp_team.wrapping_add(0x18), &[2u8]);
                        foes = 2;
                    }
                }
            }
        }

        if foes < 2 {
            return false;
        }

        mem.write_bytes(cfg.wrapping_add(0x01), &[1u8]);
        return true;
    }

    false
}

fn read_mtx34(mem: &mut Memory, vaddr: u32) -> Option<[[f32; 4]; 3]> {
    if !mem.is_readable(vaddr, 48) {
        return None;
    }
    let mut raw = [0u8; 48];
    mem.read_bytes(vaddr, &mut raw);
    let mut m = [[0.0f32; 4]; 3];
    for r in 0..3 {
        for c in 0..4 {
            let idx = (r * 4 + c) * 4;
            let v = f32::from_le_bytes([raw[idx], raw[idx + 1], raw[idx + 2], raw[idx + 3]]);
            if !v.is_finite() {
                return None;
            }
            m[r][c] = v;
        }
    }
    Some(m)
}

fn read_mtx44(mem: &mut Memory, vaddr: u32) -> Option<[[f32; 4]; 4]> {
    if !mem.is_readable(vaddr, 64) {
        return None;
    }
    let mut raw = [0u8; 64];
    mem.read_bytes(vaddr, &mut raw);
    let mut m = [[0.0f32; 4]; 4];
    for r in 0..4 {
        for c in 0..4 {
            let idx = (r * 4 + c) * 4;
            let v = f32::from_le_bytes([raw[idx], raw[idx + 1], raw[idx + 2], raw[idx + 3]]);
            if !v.is_finite() {
                return None;
            }
            m[r][c] = v;
        }
    }
    Some(m)
}

fn world_to_camera(view: &[[f32; 4]; 3], p: [f32; 3]) -> [f32; 3] {
    [
        view[0][0] * p[0] + view[0][1] * p[1] + view[0][2] * p[2] + view[0][3],
        view[1][0] * p[0] + view[1][1] * p[1] + view[1][2] * p[2] + view[1][3],
        view[2][0] * p[0] + view[2][1] * p[1] + view[2][2] * p[2] + view[2][3],
    ]
}

fn validate_view_matrix(view: &[[f32; 4]; 3], player: [f32; 3]) -> bool {
    for row in view {
        let len = (row[0] * row[0] + row[1] * row[1] + row[2] * row[2]).sqrt();
        if (len - 1.0).abs() > 0.12 {
            return false;
        }
    }
    let cam = world_to_camera(view, player);
    cam[2] < -4.0 && cam[2] > -20_000.0
}

fn default_perspective_mtx() -> [[f32; 4]; 4] {
    let fov_y = 26.0_f32.to_radians();
    let f = 1.0 / (fov_y * 0.5).tan();
    let aspect = 400.0 / 240.0;
    let near = 1.0_f32;
    let far = 10_000.0_f32;
    [
        [f / aspect, 0.0, 0.0, 0.0],
        [0.0, f, 0.0, 0.0],
        [0.0, 0.0, (far + near) / (near - far), (2.0 * far * near) / (near - far)],
        [0.0, 0.0, -1.0, 0.0],
    ]
}

fn validate_proj_matrix(proj: &[[f32; 4]; 4], cam_p: [f32; 3]) -> Option<(bool, f32, f32)> {
    let w = proj[3][0] * cam_p[0] + proj[3][1] * cam_p[1] + proj[3][2] * cam_p[2] + proj[3][3];
    if w.abs() < 1e-4 {
        return None;
    }
    let x = (proj[0][0] * cam_p[0] + proj[0][1] * cam_p[1] + proj[0][2] * cam_p[2] + proj[0][3]) / w;
    let y = (proj[1][0] * cam_p[0] + proj[1][1] * cam_p[1] + proj[1][2] * cam_p[2] + proj[1][3]) / w;
    if !x.is_finite() || !y.is_finite() || x.abs() > 0.45 || y.abs() > 0.45 {
        return None;
    }
    let w_sign = w.signum();
    if proj[0][0].abs() > 0.25 && proj[1][1].abs() > 0.25 && proj[0][1].abs() < 0.05 && proj[1][0].abs() < 0.05 {
        let rs = (proj[0][0] * w_sign).signum();
        let us = (proj[1][1] * w_sign).signum();
        return Some((false, rs, us));
    }
    if proj[0][1].abs() > 0.25 && proj[1][0].abs() > 0.25 && proj[0][0].abs() < 0.05 && proj[1][1].abs() < 0.05 {
        let rs = (proj[1][0] * w_sign).signum();
        let us = (proj[0][1] * w_sign).signum();
        return Some((true, rs, us));
    }
    None
}

fn project_point(
    cam: &WorldCamera,
    world: [f32; 3],
    top_rect: Rect,
    aspect_scale: f32,
) -> Option<(Pos2, f32)> {
    let c = world_to_camera(&cam.view, world);
    if c[2] >= -1.0 {
        return None;
    }
    let w = cam.proj[3][0] * c[0] + cam.proj[3][1] * c[1] + cam.proj[3][2] * c[2] + cam.proj[3][3];
    if w.abs() < 1e-4 {
        return None;
    }
    let px = (cam.proj[0][0] * c[0] + cam.proj[0][1] * c[1] + cam.proj[0][2] * c[2] + cam.proj[0][3]) / w;
    let py = (cam.proj[1][0] * c[0] + cam.proj[1][1] * c[1] + cam.proj[1][2] * c[2] + cam.proj[1][3]) / w;
    let (ndc_x, ndc_y) = if cam.rotated_landscape {
        (py * cam.right_sign * aspect_scale, px * cam.up_sign)
    } else {
        (px * cam.right_sign * aspect_scale, py * cam.up_sign)
    };
    let sx = top_rect.left() + (ndc_x * 0.5 + 0.5) * top_rect.width();
    let sy = top_rect.top() + (0.5 - ndc_y * 0.5) * top_rect.height();
    Some((Pos2::new(sx, sy), c[2]))
}

#[allow(dead_code)]
fn validate_gm_slot(mem: &mut Memory, slot_addr: u32) -> Option<(u32, u32, u32, u16)> {
    validate_gm_slot_mode(mem, slot_addr, true)
}

fn validate_gm_slot_mode(mem: &mut Memory, slot_addr: u32, strict: bool) -> Option<(u32, u32, u32, u16)> {
    let gm = read_u32(mem, slot_addr)?;
    if !is_heap_ptr(gm) {
        return None;
    }
    // The real GameManager's event manager points back at it. Other objects pass the looser checks below
    // while the game boots, and the scan would stay on them for good.
    let event_mgr = read_u32(mem, gm.wrapping_add(0x18)).filter(|&p| is_heap_ptr(p))?;
    if read_u32(mem, event_mgr.wrapping_add(0x04)) != Some(gm) {
        return None;
    }
    let data_mgr = read_u32(mem, gm.wrapping_add(0x1C))?;
    let map_mgr = read_u32(mem, gm.wrapping_add(0x48))?;
    if !is_heap_ptr(data_mgr) {
        return None;
    }
    // The map is torn down during a battle
    if map_mgr == 0 && is_battle_active(mem, gm) {
        return read_u16(mem, data_mgr.wrapping_add(0x124)).filter(|z| *z < 2048).map(|zone| (gm, data_mgr, 0, zone));
    }
    if !is_heap_ptr(map_mgr) {
        return None;
    }
    let zone_a = read_u16(mem, data_mgr.wrapping_add(0x124))?;
    let zone_b = read_u32(mem, map_mgr.wrapping_add(0xF0))? as u16;
    if zone_a >= 2048 {
        return None;
    }
    if zone_a != zone_b {
        if strict {
            return None;
        }
        if zone_a == 0 {
            if (1..2048).contains(&zone_b) {
                return Some((gm, data_mgr, map_mgr, zone_b));
            }
            return None;
        }
    }
    Some((gm, data_mgr, map_mgr, zone_a))
}

fn sample_oras_world(
    mem: &mut Memory,
    gm_slot_hint: &mut u32,
    models_offset_hint: &mut u32,
    models_base_hint: &mut Option<u32>,
    proj_offset_hint: &mut Option<u32>,
    last_gm_scan: &mut Instant,
    last_model_scan: &mut Instant,
    last_vtable_scan: &mut Instant,
    last_known_zone: &mut Option<u16>,
    diag: &mut String,
    avatar_style: u8,
) -> Option<SampledWorld> {
    let gm_info = match validate_gm_slot_mode(mem, *gm_slot_hint, false) {
        Some(v) => Some(v),
        None => {
            if last_gm_scan.elapsed() >= Duration::from_secs(1) {
                *last_gm_scan = Instant::now();
                let mut found = None;
                for strict in [true, false] {
                    for addr in (0x0058_0000..=0x0078_0000).step_by(4) {
                        if let Some(v) = validate_gm_slot_mode(mem, addr, strict) {
                            *gm_slot_hint = addr;
                            found = Some(v);
                            break;
                        }
                    }
                    if found.is_some() {
                        break;
                    }
                }
                found
            } else {
                None
            }
        }
    };

    let gm_ptr = gm_info.map_or(0, |info| info.0);
    let (has_gm, in_cutscene, team_ptr, party_count, party_mons, map_mgr, gm_zone, model_mgr) =
        match gm_info {
            Some((gm, data_mgr, map_mgr, zone)) => {
                let (tp, pc, pm) = read_party_summary(mem, data_mgr);
                let mm = read_u32(mem, data_mgr.wrapping_add(0x20)).filter(|&p| is_heap_ptr(p));
                (true, is_event_or_cutscene_active(mem, gm), tp, pc, pm, map_mgr, zone, mm)
            }
            None => (false, false, None, 0, Vec::new(), 0, 0, None),
        };

    let mut player_slot = model_mgr.and_then(|mm| find_player_model(mem, mm, models_offset_hint, last_model_scan));
    let mut active_npcs = Vec::new();
    let mut vm_ok = false;

    if let Some(base) = find_models_base_by_vtable(mem, models_base_hint, last_vtable_scan) {
        vm_ok = true;
        let (vp, npcs) = scan_models_array(mem, base);
        active_npcs = npcs;
        if player_slot.is_none() {
            player_slot = vp;
        }
    }

    // Without a game in progress (title, loading), leftover models are not the player
    if !has_gm {
        *diag = "GM:none".to_owned();
        return None;
    }

    let Some(player_base) = player_slot else {
        if !has_gm {
            *diag = "GM:none VM:none".to_owned();
            return None;
        }
        let in_battle = is_battle_active(mem, gm_ptr);
    let in_cutscene = in_cutscene && !in_battle;
        *diag = format!(
            "GM:ok Z:{gm_zone} MM:{} VM:{} P:none Cam:none",
            if model_mgr.is_some() { "yes" } else { "no" },
            if vm_ok { "ok" } else { "none" },
        );
        return Some(SampledWorld {
            presence: PlayerPresence {
                zone_id: gm_zone,
                x: 0.0,
                y: 0.0,
                z: 0.0,
                yaw: 0.0,
                speed: 0.0,
                avatar_style,
                in_battle,
                steps: Default::default(),
            },
            in_overworld: false,
            in_cutscene,
            party_count,
            party_mons,
            map_mgr,
            player_slot: None,
            team_ptr,
            gm: gm_ptr,
            camera: None,
            active_npcs,
        });
    };

    let mut px = read_f32(mem, player_base.wrapping_add(0x114))?;
    let mut py = read_f32(mem, player_base.wrapping_add(0x118))?;
    let mut pz = read_f32(mem, player_base.wrapping_add(0x11C))?;
    if px == 0.0 && py == 0.0 && pz == 0.0 {
        if let Some([wx, wy, wz]) = read_vec3(mem, player_base.wrapping_add(0xEC)) {
            px = wx;
            py = wy;
            pz = wz;
        }
    }
    if px.abs() > 100_000.0 || py.abs() > 100_000.0 || pz.abs() > 100_000.0 {
        return None;
    }

    let zone_id = if gm_zone > 0 {
        *last_known_zone = Some(gm_zone);
        gm_zone
    } else {
        last_known_zone.unwrap_or(1)
    };

    let fx = read_f32(mem, player_base.wrapping_add(0x1C)).unwrap_or(0.0);
    let fz = read_f32(mem, player_base.wrapping_add(0x24)).unwrap_or(1.0);
    let mx = read_f32(mem, player_base.wrapping_add(0x28)).unwrap_or(0.0);
    let mz = read_f32(mem, player_base.wrapping_add(0x30)).unwrap_or(0.0);
    let yaw = fx.atan2(fz);
    let speed = mx.hypot(mz);

    let renderer = if is_heap_ptr(map_mgr) {
        read_u32(mem, map_mgr.wrapping_add(0x100)).filter(|&p| is_heap_ptr(p))
    } else {
        None
    };
    let stereo_cam = renderer.and_then(|r| {
        read_u32(mem, r.wrapping_add(0xAA4))
            .filter(|&p| is_heap_ptr(p))
            .or_else(|| read_u32(mem, r.wrapping_add(0xAB8)).filter(|&p| is_heap_ptr(p)))
    });

    let real_cam = stereo_cam.and_then(|sc| {
        // Center camera: world-to-view at +0x800 and its plain projection at +0x860 (seen in the EUR Rev 2 game)
        if let (Some(view), Some(proj)) = (
            read_mtx34(mem, sc.wrapping_add(0x800)).filter(|v| validate_view_matrix(v, [px, py + 9.0, pz])),
            read_mtx44(mem, sc.wrapping_add(0x860)),
        ) {
            if proj[3] == [0.0, 0.0, -1.0, 0.0] && proj[0][0] > 0.25 && proj[1][1] > 0.25 && proj[0][1] == 0.0 {
                return Some(WorldCamera { view, proj, rotated_landscape: false, right_sign: 1.0, up_sign: 1.0 });
            }
        }
        let view = read_mtx34(mem, sc.wrapping_add(0x34)).filter(|v| validate_view_matrix(v, [px, py + 9.0, pz]))?;
        let cam_p = world_to_camera(&view, [px, py + 9.0, pz]);
        let left_cam = read_u32(mem, sc.wrapping_add(0x98)).filter(|&p| is_heap_ptr(p));

        let mut resolved_proj = None;
        if let Some(lc) = left_cam {
            if let Some(off) = *proj_offset_hint {
                if let Some(pm) = read_mtx44(mem, lc.wrapping_add(off)) {
                    if let Some((rot, rs, us)) = validate_proj_matrix(&pm, cam_p) {
                        resolved_proj = Some((pm, rot, rs, us));
                    }
                }
            }
            if resolved_proj.is_none() {
                for off in (0x00u32..=0x180).step_by(4) {
                    if let Some(pm) = read_mtx44(mem, lc.wrapping_add(off)) {
                        if let Some((rot, rs, us)) = validate_proj_matrix(&pm, cam_p) {
                            *proj_offset_hint = Some(off);
                            resolved_proj = Some((pm, rot, rs, us));
                            break;
                        }
                    }
                }
            }
        }

        let (proj, rotated_landscape, right_sign, up_sign) =
            resolved_proj.unwrap_or_else(|| (default_perspective_mtx(), false, 1.0, 1.0));
        Some(WorldCamera {
            view,
            proj,
            rotated_landscape,
            right_sign,
            up_sign,
        })
    });
    let used_real_cam = real_cam.is_some();
    let camera = real_cam.or_else(|| Some(fallback_overworld_camera([px, py, pz])));

    let in_battle = is_battle_active(mem, gm_ptr);
    let in_cutscene = in_cutscene && !in_battle;
    *diag = format!(
        "GM:{} VM:{}({}) Z:{} P:({:.0},{:.0},{:.0}) Cam:{}",
        if has_gm { "ok" } else { "no" },
        if vm_ok { "ok" } else { "mm" },
        active_npcs.len() + 1,
        zone_id,
        px,
        py,
        pz,
        if used_real_cam { "3D" } else { "follow" },
    );
    if std::env::var_os("BLUEORB_PAD").is_some() {
        diag.push_str(&format!(
            " slot {:X} map {map_mgr:X} rend {:X} cam {:X} team {:X} raw {} mons {} cut {in_cutscene}",
            *gm_slot_hint,
            renderer.unwrap_or(0),
            stereo_cam.unwrap_or(0),
            team_ptr.unwrap_or(0),
            team_ptr.and_then(|t| read_u8(mem, t.wrapping_add(0x18))).unwrap_or(99),
            party_mons.len(),
        ));
    }
    let walked = read_u16(mem, player_base.wrapping_add(0x904)).unwrap_or(0) != 0;
    let steps = (
        read_u16(mem, player_base.wrapping_add(0x904)).unwrap_or(0),
        {
            // where they look, the order's own direction is only there once they have moved
            let [x, z] = [0x1C, 0x24].map(|part| read_f32(mem, player_base.wrapping_add(part)).unwrap_or(0.0));
            let side = |v: f32| if v > 0.38 { 1 } else if v < -0.38 { -1 } else { 0 };
            zakuro_core::personajes::way(side(x), side(z)).unwrap_or(1) | if read_u32(mem, player_base.wrapping_add(4)).is_some_and(|marks| marks & RIDING == RIDING) { BIKE } else { 0 }
        },
        [(0x94, px), (0x9C, pz)].map(|(part, at)| {
            // the game only fills it in once they have walked, till then it's where they stand
            let (tile, stand) = (read_f32(mem, player_base.wrapping_add(part)).unwrap_or(-1.0) as i16, (at / 18.0).floor() as i16);
            if walked && (i32::from(tile) - i32::from(stand)).abs() <= 2 { tile } else { stand }
        }),
        // the map it all happens in, a route and the town after it are one
        read_u16(mem, player_base.wrapping_add(0xE)).unwrap_or(0),
    );
    Some(SampledWorld {
        presence: PlayerPresence {
            zone_id,
            x: px,
            y: py,
            z: pz,
            yaw,
            speed,
            avatar_style: avatar_style | if read_u16(mem, player_base.wrapping_add(0x10)) .is_some_and(|code| code == 171 || code == 316) { GIRL } else { 0 },
            in_battle,
            steps,
        },
        in_overworld: !in_battle,
        in_cutscene,
        party_count,
        party_mons,
        map_mgr,
        player_slot: Some(player_base),
        team_ptr,
        gm: gm_ptr,
        camera,
        active_npcs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lan_beacon_roundtrip() {
        let pkt = encode_lan_beacon("Hoenn|Co-op", 24873, 3);
        let (port, members, name) = decode_lan_beacon(&pkt).unwrap();
        assert_eq!(port, 24873);
        assert_eq!(members, 3);
        assert_eq!(name, "HoennCo-op");
        assert!(decode_lan_beacon("OTHER_PROTO|24873|1|Test").is_none());
    }

    #[test]
    fn tutorial_unlock_requires_starter_unless_overridden() {
        assert!(!is_tutorial_unlocked(0, false));
        assert!(is_tutorial_unlocked(1, false));
        assert!(is_tutorial_unlocked(6, false));
        assert!(is_tutorial_unlocked(0, true));
    }

    #[test]
    fn cutscene_barrier_pauses_sync_until_both_players_finish() {
        assert!(!cutscene_blocks_sync(false, false, false, true));
        assert!(cutscene_blocks_sync(true, false, false, true));
        assert!(cutscene_blocks_sync(false, true, false, true));
        assert!(cutscene_blocks_sync(false, false, true, true));
        // When sync_enabled is false, only local cutscene/settle blocks warps
        assert!(!cutscene_blocks_sync(false, false, true, false));
    }

    #[test]
    fn solo_and_scripted_battles_are_never_forced_to_double() {
        // Need at least 2 healthy Pokémon
        assert!(!should_upgrade_battle_to_double(1, 0, false, 1, false, false, false, false));
        // Standard wild encounter with 2+ healthy Pokémon upgrades cleanly
        assert!(should_upgrade_battle_to_double(2, 0, false, 1, false, false, false, false));
        // 1-Pokémon trainers also upgrade: their only Pokémon is duplicated into slot 1
        assert!(should_upgrade_battle_to_double(3, 0, true, 1, false, false, false, false));
        // Gym Leaders talk right before the fight: a recent event must not keep them 1v1
        assert!(should_upgrade_battle_to_double(3, 0, true, 2, false, false, false, true));
        // Trainers with 2+ Pokémon can cleanly upgrade to Double Battle
        assert!(should_upgrade_battle_to_double(3, 0, true, 2, false, false, false, false));
        // Sky, Capture-forced (Wally), No-money (Birch Poochyena), Multi-Ally, and Scripted Bosses stay solo
        assert!(!should_upgrade_battle_to_double(3, 0, false, 1, true, false, false, false));
        assert!(!should_upgrade_battle_to_double(3, 0, false, 1, false, true, false, false));
        assert!(!should_upgrade_battle_to_double(3, 0, true, 2, false, false, true, false));
        assert!(!should_upgrade_battle_to_double(3, 0, false, 1, false, false, false, true));
        // Native non-single formats (Double/Triple/Rotation/Horde) stay untouched
        assert!(!should_upgrade_battle_to_double(3, 1, true, 2, false, false, false, false));
    }

    #[test]
    fn party_stats_decrypt_with_the_encryption_constant() {
        // Level 60, 200/200 HP, taken from a real save block
        let enc = [
            0xa9, 0xdf, 0xef, 0x1d, 0x2a, 0xcb, 0x71, 0xf6, 0x5d, 0x4e, 0x28, 0x69, 0xf3, 0x5b, 0x71, 0x2d, 0x0f, 0x99,
            0xa6, 0xa3, 0x14, 0xc3, 0xd5, 0x67, 0x4e, 0x91, 0xbc, 0x0e,
        ];
        let b = decrypt_pokemon_bytes(enc, 0x887f_2612);
        assert_eq!((b[4], u16::from_le_bytes([b[8], b[9]]), u16::from_le_bytes([b[10], b[11]])), (60, 200, 200));
    }

    #[test]
    fn heap_ptr_accepts_app_and_new3ds_linear_heaps() {
        assert!(is_heap_ptr(0x0800_0000));
        assert!(is_heap_ptr(0x0C12_3450));
        assert!(is_heap_ptr(0x1400_0000));
        assert!(is_heap_ptr(0x1A00_1200));
        assert!(is_heap_ptr(0x3000_0000));
        assert!(is_heap_ptr(0x38AB_CDEF & !3));
        assert!(!is_heap_ptr(0));
        assert!(!is_heap_ptr(0x0800_0002));
        assert!(!is_heap_ptr(0x0010_0000));
    }

    #[test]
    fn fallback_camera_projects_nearby_friend() {
        let local = [100.0, 0.0, 100.0];
        let friend = [120.0, 0.0, 100.0];
        let cam = fallback_overworld_camera(local);
        let top = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 480.0));
        let (pt, depth) = project_point(&cam, friend, top, 1.0).unwrap();
        assert!(top.contains(pt));
        assert!(pt.x > top.center().x);
        assert!(depth < -50.0);
    }

    #[test]
    fn overworld_projection_projects_front_and_rejects_behind() {
        let cam = WorldCamera {
            view: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, -100.0],
            ],
            proj: default_perspective_mtx(),
            rotated_landscape: false,
            right_sign: 1.0,
            up_sign: 1.0,
        };
        let top = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 480.0));
        let (p_center, depth) = project_point(&cam, [0.0, 0.0, 0.0], top, 1.0).unwrap();
        assert!((p_center.x - 400.0).abs() < 1e-2);
        assert!((p_center.y - 240.0).abs() < 1e-2);
        assert!((depth + 100.0).abs() < 1e-2);

        let (p_uw, _) = project_point(&cam, [20.0, 0.0, 0.0], top, 0.75).unwrap();
        let (p_std, _) = project_point(&cam, [20.0, 0.0, 0.0], top, 1.0).unwrap();
        assert!(((p_uw.x - 400.0) / (p_std.x - 400.0) - 0.75).abs() < 1e-3);

        assert!(project_point(&cam, [0.0, 0.0, 150.0], top, 1.0).is_none());
    }

    #[test]
    fn build_frame_preview_buddy_and_not_in_battle() {
        let mut coop = CoopRuntime::new();
        coop.preview_buddy = true;
        let settings = Settings::default();
        let frame = coop.build_frame(&settings, None);
        assert!(!frame.local_in_battle);
        assert_eq!(frame.peers.len(), 1);
        assert_eq!(frame.peers[0].nickname, "Sapphire Bot");
        assert!(frame.native_npc_peer.is_none());
        assert!(!coop.native_3d_npc_sync);
    }
}
