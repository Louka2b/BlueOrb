//! Two players in the same battle (ORAS, `DllBattle.cro`).
//!
//! The game's battle engine is a server and up to four clients, and everything random in it comes from one seed.
//! Each PC runs the whole battle with the same seed, parties and decisions, so both get the same one. Clients:
//! 0 is the host's player, 1 the foe (both foe spots), 2 the guest's player. Each player's own client asks them,
//! the others wait for the decision the other PC sends.
//! Some places in the module are watched (offsets in the .cro):
//! * `POSITIONS` shares out the four spots between clients
//! * `TRAINERS` runs right after the parties were copied into the engine
//! * `CLIENT` makes a client, who asks the player is decided here
//! * `REPLY` is where every client hands its decision to the server, and it's asked again next frame when it says "not yet"

use std::collections::{HashMap, VecDeque};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::System;

pub const MODULE: &str = "DllBattle";
const POSITIONS: u32 = 0x1777C;
const TRAINERS: u32 = 0x1780C;
const REPLY: u32 = 0x7A81C;
const CLIENT: u32 = 0x72F40;
/// how many spots a client has, told from the sheet, where the ally isn't written
const SPOTS: u32 = 0x757FC;
pub const WATCHED: [u32; 5] = [POSITIONS, TRAINERS, CLIENT, SPOTS, REPLY];

/// the same for the game's own code: the event loop of the map (runs each frame), a wild battle and a trainer's being set up
const EVENTS: u32 = 0x117ECC;
const WILD: u32 = 0x3DA1E4;
const TRAINER: u32 = 0x3D9E58;
/// both go by here with the place the battle is at (ground, weather, hour), 0x28 bytes
const PLACE: u32 = 0x3673BC;
/// after a battle, the event reads how it ended
const ENDED: u32 = 0x3DA918;
pub const WATCHED_IN_GAME: [u32; 5] = [EVENTS, WILD, TRAINER, PLACE, ENDED];
/// what starts those two
const START_WILD: u32 = 0x3DADE4;
const START_TRAINER: u32 = 0x3D9DDC;
/// how long a player asked to a battle has to be free on the map
const ASKED_FOR: u64 = 2;
/// the same for a trainer's, who may be talking to both
const ASKED_BY_TRAINER_FOR: u64 = 14;
/// how long the one who started it waits
const WAITED_FOR: u64 = 16;

const CORE: u32 = 232;
const STATS: u32 = 28;
/// requests whose reply is a decision (3 the action, 4 to 7 the next Pokemon and rarer questions), 8 and up only show things
const DECISIONS: std::ops::RangeInclusive<u8> = 2..=7;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mon {
    pub core: Vec<u8>,
    pub stats: Vec<u8>,
}

/// all the guest needs to run the host's battle
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    pub id: u32,
    pub seed: [u32; 4],
    pub trainer: bool,
    pub host: Vec<Mon>,
    pub foes: Vec<Mon>,
    /// the second trainer's, empty when one has both spots
    pub more_foes: Vec<Mon>,
}

/// what a battle was started with, to start the same one on the other PC
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Call {
    pub id: u32,
    pub trainer: bool,
    pub what: Vec<u8>,
    pub flags: u32,
    pub place: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FightMessage {
    Call(Call),
    Offer(Sheet),
    Team { id: u32, mons: Vec<Mon> },
    Decision { id: u32, client: u8, number: u32, request: u8, data: Vec<u8>, random: [u32; 4] },
    Over { id: u32 },
    /// the host's map wrote these trainers down as beaten after the battle both were in
    Beaten(Vec<u16>),
    /// does this player want battles together now, said again every moment
    Together(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Role {
    /// battles run as the game made them
    #[default]
    Off,
    /// the ally is a copy of the own party and the game's AI plays it, for tests
    Practice,
    Host,
    Guest,
}

#[derive(Default)]
pub struct SharedBattle {
    pub role: Role,
    pub id: u32,
    /// is the other player near enough to join, set by the room each frame
    pub partner_near: bool,
    /// does this player's battle win when both start one at once
    pub leads: bool,
    /// battles are shared only when the player wants doubles
    pub enabled: bool,
    pub practice: bool,
    /// the two games stopped agreeing on the battle, for the player to be told once
    pub differs: bool,
    started: Option<Call>,
    asked: Option<(Call, Instant)>,
    /// the registers to put back when the function called returns
    pub(crate) calling: Option<[u32; 16]>,
    /// the event of the battle this player was brought to
    brought: u32,
    /// where the battle this player was asked to is
    place: Vec<u8>,
    refused: bool,
    /// the party of the other player, what the host waits for
    pub team: Option<Vec<Mon>>,
    /// what the guest waits for
    pub sheet: Option<Sheet>,
    pub outbox: VecDeque<FightMessage>,
    decisions: HashMap<(u8, u32), (u8, Vec<u8>, [u32; 4])>,
    numbers: [u32; 4],
    base: u32,
    /// the engine's main object while a shared battle runs
    main: u32,
    /// did both get into it, still said after the engine is gone
    shared: bool,
    asked_at: Option<Instant>,
    waiting: Option<(u8, u32)>,
}

impl SharedBattle {
    pub fn running(&self) -> bool {
        self.main != 0
    }

    /// is the battle about to start, as soon as the other player comes
    pub fn calling_partner(&self) -> bool {
        self.role == Role::Host && self.main == 0 && self.asked_at.is_some() && !self.refused
    }

    /// is the battle stopped till the other player decides
    /// was the battle going on shared, against a trainer, and started by this player
    pub fn shared_trainer(&self) -> Option<Role> {
        let trainer = self.started.as_ref().map_or(self.sheet.as_ref().is_some_and(|sheet| sheet.trainer), |call| call.trainer);
        (trainer && self.shared && matches!(self.role, Role::Host | Role::Guest)).then_some(self.role)
    }

    pub fn waiting(&self) -> bool {
        // not while this player hasn't said theirs either
        let own = if self.role == Role::Guest { 2 } else { 0 };
        self.waiting.is_some_and(|(client, number)| client != 1 && client != 3 && self.numbers[own] > number)
    }

    /// forgets the battle, not what the room said
    fn reset(&mut self) {
        *self = SharedBattle {
            base: self.base,
            partner_near: self.partner_near,
            leads: self.leads,
            enabled: self.enabled,
            practice: self.practice,
            outbox: std::mem::take(&mut self.outbox),
            calling: self.calling.take(),
            brought: self.brought,
            ..Default::default()
        };
    }

    /// the battle is over, or it's not one to share
    pub fn end(&mut self) {
        if matches!(self.role, Role::Host | Role::Guest) {
            self.outbox.push_back(FightMessage::Over { id: self.id });
        }
        self.reset();
    }

    /// was this player asked to a battle that hasn't started
    pub fn asked(&self) -> bool {
        self.asked.is_some()
    }

    /// the other player left, the AI goes on with their Pokemon
    pub fn alone(&mut self) {
        if self.role != Role::Off {
            self.role = Role::Practice;
            self.waiting = None;
        }
    }

    pub fn receive(&mut self, message: FightMessage) {
        match message {
            FightMessage::Call(call) => match (self.role, &self.started) {
                _ if !self.enabled || self.running() => self.outbox.push_back(FightMessage::Over { id: call.id }),
                (Role::Off, _) => self.asked = Some((call, Instant::now())),
                // both started one at once
                (Role::Host, Some(mine)) if mine.trainer == call.trainer && (!call.trainer || mine.what == call.what) => {
                    if !self.leads {
                        self.reset();
                        (self.role, self.id) = (Role::Guest, call.id);
                    }
                }
                _ => self.outbox.push_back(FightMessage::Over { id: call.id }),
            },
            FightMessage::Over { id } if id == self.id && self.role != Role::Off => {
                if self.running() {
                    self.alone();
                } else {
                    self.refused = true;
                }
            }
            FightMessage::Over { id } if self.asked.as_ref().is_some_and(|(call, _)| call.id == id) => self.asked = None,
            FightMessage::Offer(sheet) if self.role == Role::Guest && self.id == sheet.id => {
                self.sheet = Some(sheet);
            }
            FightMessage::Team { id, mons } if id == self.id => self.team = Some(mons),
            FightMessage::Decision { id, client, number, request, data, random } if id == self.id => {
                self.decisions.insert((client, number), (request, data, random));
            }
            _ => {}
        }
    }

    fn decides(&self, client: u8) -> bool {
        match self.role {
            Role::Host => client != 2,
            Role::Guest => client == 2,
            _ => true,
        }
    }
}

pub fn placed(system: &mut System, name: &str, base: u32) {
    if name == "DllSangoIntro" && base != 0 {
        system.people.creating = true;
    }
    if name == MODULE {
        system.shared_battle.base = base;
        system.shared_battle.main = 0;
    }
}

/// called where the interpreter is about to run an instruction, true when it was done here
pub fn watch(system: &mut System) -> bool {
    if system.cpu.cpsr.thumb {
        return false;
    }
    match system.cpu.regs[15] {
        EVENTS => {
            let mine = crate::personajes::busy(system) || system.shared_battle.calling.is_none();
            return mine && crate::personajes::events(system) || events(system);
        }
        at if crate::personajes::WATCHED.contains(&at) => {
            crate::personajes::sheet(system);
            return false;
        }
        WILD | TRAINER => {
            started(system);
            return false;
        }
        PLACE => {
            place(system);
            return false;
        }
        ENDED => {
            ended(system);
            return false;
        }
        _ => {}
    }
    let base = system.shared_battle.base;
    if base == 0 || system.shared_battle.role == Role::Off {
        return false;
    }
    let done = match system.cpu.regs[15].wrapping_sub(base) {
        POSITIONS => positions(system),
        TRAINERS => {
            parties(system);
            None
        }
        CLIENT => {
            client(system);
            None
        }
        SPOTS => spots(system),
        REPLY => reply(system),
        _ => return false,
    };
    let Some(result) = done else { return false };
    let back = system.cpu.regs[14];
    system.cpu.regs[0] = result;
    system.cpu.cpsr.thumb = back & 1 != 0;
    system.cpu.regs[15] = back & !1;
    system.cpu.cycles += 20;
    true
}

/// the player runs into a battle, the other one gets asked to it
fn started(system: &mut System) {
    let trainer = system.cpu.regs[15] == TRAINER;
    let (what, flags) = (system.cpu.regs[2], if trainer { 0 } else { system.cpu.regs[3] });
    let fight = &system.shared_battle;
    if fight.calling.is_some() || !fight.enabled {
        return;
    }
    if fight.practice {
        system.shared_battle.reset();
        system.shared_battle.role = Role::Practice;
        return;
    }
    if !fight.partner_near {
        system.shared_battle.reset();
        return;
    }
    let mut bytes = vec![0; if trainer { 0x10 } else { 0xB0 }];
    system.memory.read_bytes(what, &mut bytes);
    if !trainer {
        // a pointer that means nothing on the other PC, only followed with this flag
        bytes[0x7C..0x80].fill(0);
    }
    let id = (crate::combate::clock() as u32) << 1 | fight.leads as u32;
    let call = Call { id, trainer, what: bytes, flags: flags & !0x100, place: Vec::new() };
    let fight = &mut system.shared_battle;
    let asked = fight.asked.take();
    fight.reset();
    if let Some((asked, _)) = asked.filter(|(asked, _)| asked.trainer == trainer && (!trainer || asked.what == call.what)) {
        (fight.role, fight.id) = (Role::Guest, asked.id);
        return;
    }
    log::info!("battle: asking the other player to #{id}, trainer {trainer} {:02X?}", if trainer { &call.what[..] } else { &[] });
    (fight.role, fight.id) = (Role::Host, id);
    fight.started = Some(call);
}

fn place(system: &mut System) {
    let at = system.cpu.regs[2];
    if system.shared_battle.calling.is_some() {
        let place = std::mem::take(&mut system.shared_battle.place);
        if place.len() == 0x28 {
            system.memory.write_bytes(at, &place);
        }
        return;
    }
    let mut bytes = vec![0; 0x28];
    system.memory.read_bytes(at, &mut bytes);
    let fight = &mut system.shared_battle;
    if let (Role::Host, Some(call)) = (fight.role, &mut fight.started) {
        if call.place.is_empty() {
            call.place = bytes;
            fight.outbox.push_back(FightMessage::Call(call.clone()));
        }
    }
}

fn clock() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_millis())
}

/// starts the battle this player was asked to once they're free: the map's event loop gets to call the function
/// a script or the grass would, and goes on as if nothing when it's back here
/// A lost trainer's battle is finished by the trainer's script, and the player brought to it has none: the event
/// has to take them to heal itself, or the game is left with nothing to do and closes.
fn ended(system: &mut System) {
    let event = system.cpu.regs[0];
    let brought = std::mem::take(&mut system.shared_battle.brought);
    if event == 0 || event != brought {
        return;
    }
    let setup = word(system, event + 0x20);
    let lost = setup != 0 && matches!(byte(system, setup + 0x11C), 0 | 2);
    log::info!("battle: the one this player was brought to ended, lost {lost}");
    if lost && byte(system, event + 0x2B) == 0 {
        system.memory.write_bytes(event + 0x29, &[1]);
    }
}

fn events(system: &mut System) -> bool {
    if let Some(regs) = system.shared_battle.calling.take() {
        system.shared_battle.brought = system.cpu.regs[0];
        system.cpu.regs = regs;
        return false;
    }
    let Some((call, since)) = &system.shared_battle.asked else { return false };
    let late = since.elapsed().as_secs() >= if call.trainer { ASKED_BY_TRAINER_FOR } else { ASKED_FOR };
    let manager = system.cpu.regs[0];
    let busy = word(system, manager) != 0 || word(system, manager + 8) != 0;
    if busy && !late {
        return false;
    }
    let Some((call, _)) = system.shared_battle.asked.take() else { return false };
    if busy {
        log::info!("battle: busy, not going to #{}", call.id);
        system.shared_battle.outbox.push_back(FightMessage::Over { id: call.id });
        return false;
    }
    log::info!("battle: going to #{}", call.id);
    system.shared_battle.reset();
    (system.shared_battle.role, system.shared_battle.id) = (Role::Guest, call.id);
    let game = word(system, manager + 4);
    let regs = system.cpu.regs;
    system.shared_battle.calling = Some(regs);
    system.shared_battle.place = call.place;
    let stack = (regs[13] - 0x200) & !7;
    let what = stack + 0x10;
    system.memory.write_bytes(stack, &[0; 0x10]);
    system.memory.write_bytes(what, &call.what);
    let cpu = &mut system.cpu.regs;
    if call.trainer {
        (cpu[0], cpu[1]) = (game, what);
    } else {
        (cpu[0], cpu[1], cpu[2], cpu[3]) = (manager, game, what, call.flags);
    }
    cpu[13] = stack;
    cpu[14] = EVENTS;
    cpu[15] = if call.trainer { START_TRAINER } else { START_WILD };
    true
}

/// the state of the engine's random numbers, both PCs must have the same at each decision
fn random(system: &mut System) -> [u32; 4] {
    let engine = word(system, system.shared_battle.base + 0x734E0);
    let state = word(system, engine + 0x54);
    std::array::from_fn(|i| word(system, state + i as u32 * 4))
}

fn word(system: &mut System, address: u32) -> u32 {
    let mut bytes = [0; 4];
    system.memory.read_bytes(address, &mut bytes);
    u32::from_le_bytes(bytes)
}

fn byte(system: &mut System, address: u32) -> u8 {
    let mut bytes = [0];
    system.memory.read_bytes(address, &mut bytes);
    bytes[0]
}

fn put(system: &mut System, address: u32, value: u32) {
    system.memory.write_bytes(address, &value.to_le_bytes());
}

fn party(system: &mut System, party: u32) -> Vec<Mon> {
    let count = byte(system, party + 0x18).min(6) as u32;
    (0..count)
        .map(|slot| {
            let mon = word(system, party + slot * 4);
            let (core, stats) = (word(system, mon + 4), word(system, mon + 8));
            let mut made = Mon { core: vec![0; CORE as usize], stats: vec![0; STATS as usize] };
            system.memory.read_bytes(core, &mut made.core);
            system.memory.read_bytes(stats, &mut made.stats);
            made
        })
        .collect()
}

fn fill(system: &mut System, party: u32, mons: &[Mon]) {
    if party == 0 {
        return;
    }
    for (slot, made) in mons.iter().take(6).enumerate() {
        if made.core.len() != CORE as usize || made.stats.len() != STATS as usize {
            return;
        }
        let mon = word(system, party + slot as u32 * 4);
        let (core, stats) = (word(system, mon + 4), word(system, mon + 8));
        system.memory.write_bytes(core, &made.core);
        system.memory.write_bytes(stats, &made.stats);
    }
    system.memory.write_bytes(party + 0x18, &[mons.len().min(6) as u8]);
}

fn positions(system: &mut System) -> Option<u32> {
    let main = system.cpu.regs[0];
    let sheet = word(system, main + 0x10);
    let fits = byte(system, sheet + 1) == 1
        && byte(system, sheet + 0x48) == 0
        && byte(system, sheet + 0x4B) == 0
        && word(system, sheet + 0x54) == 0;
    let second = word(system, sheet + 0x58);
    let role = system.shared_battle.role;
    if !fits {
        log::info!("battle: not one to share");
        system.shared_battle.end();
        return own_double(system, main, sheet);
    }
    let asked = system.shared_battle.asked_at.is_none();
    if asked {
        system.shared_battle.asked_at = Some(Instant::now());
        let id = system.shared_battle.id;
        match role {
            Role::Host => {
                let seed = std::array::from_fn(|i| word(system, main + 0x28 + i as u32 * 4));
                let (mine, foes) = (word(system, sheet + 0x4C), word(system, sheet + 0x50));
                let (host, foes) = (party(system, mine), party(system, foes));
                let trainer = byte(system, sheet) != 0;
                let more_foes = if second == 0 { Vec::new() } else { party(system, second) };
                system.shared_battle.outbox.push_back(FightMessage::Offer(Sheet { id, seed, trainer, host, foes, more_foes }));
            }
            _ => {}
        }
    }
    let ready = match role {
        Role::Host => system.shared_battle.team.as_ref().is_some_and(|team| !team.is_empty()),
        Role::Guest => system.shared_battle.sheet.is_some(),
        _ => true,
    };
    if !ready {
        if !system.shared_battle.refused && system.shared_battle.asked_at.is_some_and(|at| at.elapsed().as_secs() < WAITED_FOR) {
            return Some(0);
        }
        log::warn!("battle: the other player didn't come, going on alone");
        system.shared_battle.end();
        return own_double(system, main, sheet);
    }

    if role == Role::Guest {
        let mine = word(system, sheet + 0x4C);
        let mons = party(system, mine);
        let id = system.shared_battle.id;
        system.shared_battle.outbox.push_back(FightMessage::Team { id, mons });
    }
    let me = if role == Role::Guest { 2 } else { 0 };
    // spots: the even ones are ours, the foe has both odd ones, then who the AI plays (clients 1 to 3)
    let other = if second == 0 { 1 } else { 3 };
    system.memory.write_bytes(main + 0x7EC, &[0, 1, 2, other]);
    system.memory.write_bytes(main + 0x7F7, &[1, 1, 1]);
    system.memory.write_bytes(main + 0x814, &[if second == 0 { 3 } else { 4 }, me]);
    system.memory.write_bytes(sheet + 0x49, &[3, me]);
    // both of ours get copied from a party of the sheet, `parties` puts the right ones after
    let mine = word(system, sheet + 0x4C);
    put(system, sheet + 0x54, mine);
    if let (Role::Guest, Some(offer)) = (role, system.shared_battle.sheet.clone()) {
        for (i, part) in offer.seed.iter().enumerate() {
            put(system, main + 0x18 + i as u32 * 4, *part);
            put(system, main + 0x28 + i as u32 * 4, *part);
        }
    } else {
        // what was drawn since the seed was kept would differ on the other PC
        for i in 0..4 {
            let part = word(system, main + 0x28 + i * 4);
            put(system, main + 0x18 + i * 4, part);
        }
    }
    system.shared_battle.main = main;
    system.shared_battle.shared = true;
    log::info!("battle: shared, {role:?}, main 0x{main:08X}");
    Some(1)
}

/// the spots of a double battle the player fights alone
fn own_double(system: &mut System, main: u32, sheet: u32) -> Option<u32> {
    if word(system, sheet + 0x58) != 0 {
        // against two trainers, the engine knows that one
        system.memory.write_bytes(sheet + 0x49, &[4]);
        return None;
    }
    system.memory.write_bytes(main + 0x7EC, &[0, 1, 0, 1]);
    system.memory.write_bytes(main + 0x7F7, &[1, 0, 1]);
    system.memory.write_bytes(main + 0x814, &[2, 0]);
    system.memory.write_bytes(sheet + 0x49, &[0]);
    Some(1)
}

fn parties(system: &mut System) {
    let (main, step) = (system.cpu.regs[0], system.cpu.regs[1]);
    if system.shared_battle.main != main || word(system, step) != 0 {
        return;
    }
    let sheet = word(system, main + 0x10);
    put(system, sheet + 0x54, 0);
    let mut parties: Vec<(u32, Vec<Mon>)> = Vec::new();
    match system.shared_battle.role {
        Role::Host => parties.extend(system.shared_battle.team.clone().map(|team| (2, team))),
        Role::Guest => {
            if let Some(offer) = system.shared_battle.sheet.clone() {
                parties.push((0, offer.host));
                parties.push((1, offer.foes));
                if !offer.more_foes.is_empty() {
                    parties.push((3, offer.more_foes));
                }
            }
        }
        _ => {}
    }
    for (client, mons) in parties {
        for list in [0x58, 0x68] {
            let list = word(system, main + list + client * 4);
            fill(system, list, &mons);
        }
    }
}

/// the game makes client 0 the player and the rest AI, on the guest's PC the player is client 2
fn client(system: &mut System) {
    if system.shared_battle.main == 0 || system.shared_battle.role != Role::Guest {
        return;
    }
    let stack = system.cpu.regs[13];
    let client = word(system, stack + 4);
    put(system, stack + 12, (client != 2) as u32);
}

fn spots(system: &mut System) -> Option<u32> {
    let main = system.shared_battle.main;
    if main == 0 || system.cpu.regs[0] != main {
        return None;
    }
    let mut map = [0; 4];
    system.memory.read_bytes(main + 0x7EC, &mut map);
    let client = system.cpu.regs[1] as u8;
    Some(map.iter().filter(|&&owner| owner == client).count() as u32)
}

fn reply(system: &mut System) -> Option<u32> {
    let main = system.shared_battle.main;
    if main == 0 {
        return None;
    }
    let [adapter, data, size, ..] = system.cpu.regs;
    let client = (0..4u32).find(|&client| {
        let object = word(system, main + 0x828 + client * 4);
        object != 0 && word(system, object + 0x54) == adapter
    })? as u8;
    let request = byte(system, adapter + 8);
    if !DECISIONS.contains(&request) {
        return None;
    }
    let number = system.shared_battle.numbers[client as usize];
    let mut bytes = vec![0; size.min(0x400) as usize];
    system.memory.read_bytes(data, &mut bytes);
    let random = random(system);
    if system.shared_battle.decides(client) {
        system.shared_battle.numbers[client as usize] += 1;
        log::info!("battle: client {client} #{number} request {request} says {bytes:02X?} random {random:08X?}");
        if system.shared_battle.role != Role::Practice {
            let id = system.shared_battle.id;
            system.shared_battle.outbox.push_back(FightMessage::Decision { id, client, number, request, data: bytes, random });
        }
        return None;
    }
    let Some((asked, said, theirs)) = system.shared_battle.decisions.remove(&(client, number)) else {
        system.shared_battle.waiting = Some((client, number));
        return Some(0);
    };
    system.shared_battle.waiting = None;
    system.shared_battle.numbers[client as usize] += 1;
    if theirs != random {
        system.shared_battle.differs = true;
        log::error!("battle: client {client} #{number} the random numbers differ, {random:08X?} here, {theirs:08X?} there");
    }
    if asked != request || said.len() != bytes.len() {
        system.shared_battle.differs = true;
        log::error!("battle: out of step, client {client} #{number} request {request} got {asked}, {} bytes for {}", said.len(), bytes.len());
        return None;
    }
    log::info!("battle: client {client} #{number} request {request} told {said:02X?} (the AI said {bytes:02X?})");
    system.memory.write_bytes(data, &said);
    None
}
