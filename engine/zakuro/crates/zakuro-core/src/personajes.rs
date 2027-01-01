//! Who each player looks like on the map (ORAS), and the other player as one of the map's own people.
//!
//! The extra looks are models in unused places of a/0/2/1, with their sheets in a/0/2/2 (see `personajes.py`).
//! * `SHEETS` are where the game has just looked up which sheet a person uses, the player's gets changed there
//! * the partner is added with the same function a script adds people with, and walks with the game's own orders

use crate::System;

/// right after the four calls that turn a person's number into its sheet's
const SHEETS: [u32; 4] = [0x3F7348, 0x3F7360, 0x3F6430, 0x3F7290];
/// (people, sheet, zone, 0) -> the person, asking for the model if it isn't loaded
const ADD: u32 = 0x3F5828;
/// (people, person) keeps its sheet at hand
const KEEP: u32 = 0x3F60F4;
/// (person)
const REMOVE: u32 = 0x3FB034;
/// (people, number) lets go of a model nobody uses
const LET_GO: u32 = 0x3F6CAC;
/// (orders, order, 9 the usual times)
const ORDER: u32 = 0x19C7C0;
pub const WATCHED: [u32; 4] = SHEETS;

/// the partner's number among the people of the map, the player is 0xFF
const ID: u16 = 0xE7;
const STRIDE: u32 = 0xAB0;
/// the mark of who isn't in anyone's way
const THROUGH: u32 = 0x500;
const TILE: f32 = 18.0;

pub const MAXIMO: u8 = 1;
pub const N: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Partner {
    pub at: [f32; 3],
    pub yaw: f32,
    /// what the game has them doing: order, direction and tile
    pub step: u16,
    pub way: u16,
    pub tile: [i16; 2],
    /// what they look like, 0 as the game made them
    pub who: u8,
    pub girl: bool,
    pub bike: bool,
}

impl Partner {
    /// their sheet, the last six are `personajes.py`'s, a player's body for someone of the map
    fn code(&self) -> u16 {
        match (self.who, self.girl, self.bike) {
            (MAXIMO, false, false) => 140,
            (N, false, false) => 141,
            (MAXIMO, true, false) => 142,
            (N, true, false) => 143,
            (_, false, false) => 144,
            (_, true, false) => 145,
            (MAXIMO, false, true) => 146,
            (N, false, true) => 147,
            (MAXIMO, true, true) => 148,
            (N, true, true) => 149,
            (_, false, true) => 150,
            (_, true, true) => 151,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Errand {
    Add,
    Keep,
    Remove,
    LetGo,
    Order,
}

#[derive(Default)]
pub struct People {
    /// told every frame by the co-op
    pub player: Option<u32>,
    pub partner: Option<Partner>,
    /// what this player looks like
    pub who: u8,
    /// a new game's introduction has just started, time to ask
    pub creating: bool,
    /// the partner is standing on the map, model and all
    pub shown: bool,
    /// goes up each frame of the map, it stands still in a menu or a battle
    pub beat: u32,
    /// where the map has them
    pub at: [f32; 3],
    errand: Option<(Errand, [u32; 16])>,
    then: Option<(Errand, [u32; 4])>,
    waited: u32,
    ready: Option<bool>,
    frames: u32,
    facing: u16,
    seen: [u32; 6],
    tries: u32,
    test: Option<(u32, u16)>,
}

fn word(system: &mut System, at: u32) -> u32 {
    let mut bytes = [0; 4];
    if system.memory.is_readable(at, 4) {
        system.memory.read_bytes(at, &mut bytes);
    }
    u32::from_le_bytes(bytes)
}

fn half(system: &mut System, at: u32) -> u16 {
    let mut bytes = [0; 2];
    if system.memory.is_readable(at, 2) {
        system.memory.read_bytes(at, &mut bytes);
    }
    u16::from_le_bytes(bytes)
}

fn real(system: &mut System, at: u32) -> f32 {
    f32::from_bits(word(system, at))
}

fn put(system: &mut System, at: u32, value: f32) {
    if system.memory.is_writable(at, 4) {
        system.memory.write_bytes(at, &value.to_le_bytes());
    }
}

/// the sheet to use instead, the two players' and the two on a bike
fn dressed(sheet: u32, who: u8) -> u32 {
    let n = (who == N) as u32;
    match (sheet, who) {
        (_, 0) | (_, 3..) => sheet,
        (172, _) => 130 + n,
        (171, _) => 132 + n,
        (317, _) => 134 + n,
        (316, _) => 136 + n,
        _ => sheet,
    }
}

/// the files with the extra looks are there, without them their places hold nothing to show
fn ready(system: &mut System) -> bool {
    if let Some(ready) = system.people.ready {
        return ready;
    }
    let dir = system.config.data_dir.as_deref().map(|dir| crate::mods::dir(dir, 0x0004_0000_0011_C500).join("romfs/a/0/2"));
    let ready = dir.is_some_and(|dir| ["1", "2"].iter().all(|name| dir.join(name).is_file()));
    if !ready {
        log::warn!("people: the files of the characters are missing");
    }
    system.people.ready = Some(ready);
    ready
}

/// at one of `SHEETS`
pub fn sheet(system: &mut System) {
    let asked = system.cpu.regs[0];
    let given = dressed(asked, system.people.who);
    if asked != given && ready(system) {
        log::info!("people: {asked} is dressed as {given}");
        system.cpu.regs[0] = given;
    }
}

pub fn busy(system: &System) -> bool {
    system.people.errand.is_some()
}

/// The map's event loop, each frame. True when it was sent to do something else first, it comes back here after.
pub fn events(system: &mut System) -> bool {
    if let Some((errand, regs)) = system.people.errand.take() {
        let result = system.cpu.regs[0];
        system.cpu.regs = regs;
        done(system, errand, result);
        // one thing leads to the next in the same frame
        if let Some((errand, args)) = system.people.then.take() {
            send(system, errand, args);
            return true;
        }
        return false;
    }
    let Some((errand, args)) = wanted(system) else { return false };
    if errand == Errand::Add {
        let sheet = (system.cpu.regs[13] - 0x1F0) & !7;
        let Some(partner) = system.people.partner else { return false };
        let mut bytes = [0u8; 0x30];
        bytes[0..2].copy_from_slice(&ID.to_le_bytes());
        bytes[2..4].copy_from_slice(&partner.code().to_le_bytes());
        bytes[0x28..0x2A].copy_from_slice(&(partner.tile[0] as u16).to_le_bytes());
        bytes[0x2A..0x2C].copy_from_slice(&(partner.tile[1] as u16).to_le_bytes());
        bytes[0x2C..0x30].copy_from_slice(&partner.at[1].to_le_bytes());
        system.memory.write_bytes(sheet, &bytes);
        send(system, errand, [args[0], sheet, args[2], 0]);
    } else {
        send(system, errand, args);
    }
    true
}

fn send(system: &mut System, errand: Errand, args: [u32; 4]) {
    let back = system.cpu.regs[15];
    system.people.errand = Some((errand, system.cpu.regs));
    let cpu = &mut system.cpu.regs;
    cpu[..4].copy_from_slice(&args);
    cpu[13] = (cpu[13] - 0x200) & !7;
    cpu[14] = back;
    cpu[15] = match errand {
        Errand::Add => ADD,
        Errand::Keep => KEEP,
        Errand::Remove => REMOVE,
        Errand::LetGo => LET_GO,
        Errand::Order => ORDER,
    };
}

fn done(system: &mut System, errand: Errand, result: u32) {
    let Some(people) = people(system) else { return };
    match errand {
        Errand::Add if result != 0 => {
            log::info!("people: the partner is at {result:08X}");
            system.people.waited = 0;
            system.people.facing = 8;
            system.people.then = Some((Errand::Keep, [people, result, 0, 0]));
        }
        Errand::Remove => {
            let code = system.people.tries;
            system.people.then = Some((Errand::LetGo, [people, code, 0, 0]));
            system.people.tries = 0;
        }
        _ => {}
    }
}

/// what keeps everyone on the map, told by the player's own
fn people(system: &mut System) -> Option<u32> {
    let player = system.people.player?;
    let people = word(system, player + 0x8B4);
    (people != 0 && word(system, people + 0x369C) != 0 && half(system, player + 0xC) == 0xFF).then_some(people)
}

fn find(system: &mut System, people: u32) -> Option<u32> {
    let (first, count) = (word(system, people + 0x369C), half(system, people + 0x36A0).min(64) as u32);
    (0..count).map(|i| first + i * STRIDE).find(|&person| word(system, person + 4) & 1 != 0 && half(system, person + 0xC) == ID)
}

fn wanted(system: &mut System) -> Option<(Errand, [u32; 4])> {
    system.people.shown = false;
    let manager = system.cpu.regs[0];
    system.people.frames += 1;
    system.people.beat += 1;
    let people = people(system)?;
    let player = system.people.player?;
    let zone = half(system, player + 0xE);
    let in_event = word(system, manager) != 0 || word(system, manager + 8) != 0;
    let person = find(system, people);
    system.people.waited = system.people.waited.saturating_add(1);
    let waited = system.people.waited;
    let partner = system.people.partner;
    let Some(person) = person else {
        let partner = partner?;
        if !ready(system) {
            return None;
        }
        if in_event || waited < 8 {
            return None;
        }
        system.people.waited = 0;
        log::info!("people: adding the partner as {} in zone {zone}", partner.code());
        return Some((Errand::Add, [people, 0, zone as u32, 0]));
    };
    let code = half(system, person + 0x10);
    let Some(partner) = partner.filter(|partner| partner.code() == code) else {
        // a moment without hearing from them isn't a reason
        if in_event || waited < 20 {
            return None;
        }
        system.people.waited = 0;
        system.people.tries = code as u32;
        log::info!("people: the partner leaves");
        return Some((Errand::Remove, [person, 0, 0, 0]));
    };
    if system.people.test.is_some() {
        let mine = [word(system, player + 0x904), word(system, player + 0x908), (real(system, player + 0x94) * 100.0) as u32, (real(system, player + 0x9C) * 100.0) as u32, word(system, player + 4), word(system, player + 8)];
        if system.people.seen != mine {
            system.people.seen = mine;
            log::info!("people: yo {:08X} {:X} casilla {} {} marcas {:X} {:X} cuadro {}", mine[0], mine[1], mine[2], mine[3], mine[4], mine[5], system.people.frames);
        }
    }
    if system.people.test.is_some() && system.people.frames % 6 == 0 {
        let line = [0x94, 0x9C, 0xC0, 0xC8, 0xEC, 0xF4, 0x1C, 0x24].map(|part| real(system, person + part));
        let busy = half(system, person + 0x904);
        log::info!("people: estado {line:.2?} orden {busy:X}");
    }
    if let Some((order, way)) = told(system) {
        log::info!("people: order {order:#X}");
        if order & 0x8000 != 0 {
            let marks = word(system, person + 4);
            let new = marks ^ 1 << (order & 31);
            log::info!("people: marks {marks:X} to {new:X}, {:X}", word(system, person + 8));
            system.memory.write_bytes(person + 4, &new.to_le_bytes());
            return None;
        }
        return Some((Errand::Order, [person + 0x8FC, order as u32, way, 0]));
    }
    // walked through like the player is, and so never talked to: they have nothing to say and the game would wait forever
    let marks = word(system, person + 4);
    if marks & THROUGH != THROUGH && system.memory.is_writable(person + 4, 4) {
        system.memory.write_bytes(person + 4, &(marks | THROUGH).to_le_bytes());
    }
    if half(system, person + 0xA1C) & 0xFF != 2 {
        // still coming from the cartridge
        system.people.waited = 0;
        return None;
    }
    system.people.shown = true;
    system.people.at = [0x114, 0x118, 0x11C].map(|part| real(system, person + part));
    if system.people.frames % 60 == 0 {
        let tile = [0x94, 0x9C].map(|part| real(system, person + part) as i16);
        log::debug!("people: theirs {:?} order {:X}, here {tile:?}", partner.tile, partner.step);
    }
    let (step, way) = follow(system, person, &partner)?;
    Some((Errand::Order, [person + 0x8FC, step as u32, way as u32, 0]))
}

/// for tests, a file with "number order"
fn told(system: &mut System) -> Option<(u16, u32)> {
    let path = std::env::var_os("BLUEORB_ORDEN")?;
    let text = std::fs::read_to_string(path).ok()?;
    let mut parts = text.split_whitespace();
    let (number, order) = (parts.next()?.parse().ok()?, u16::from_str_radix(parts.next()?, 16).ok()?);
    let way = parts.next().and_then(|way| way.parse().ok()).unwrap_or(9);
    let new = system.people.test.is_none_or(|(last, _)| last != number);
    system.people.test = Some((number, order));
    new.then_some((order, way))
}

/// the game's orders: standing, turning round and a tile's step (frames it takes)
const STAND: u16 = 0x01;
const TURN: u16 = 0x65;
const WALK: u16 = 0x0E;
const RUN: u16 = 0x13;
const RUSH: u16 = 0x0F;

/// the game's number for a direction, north to the south-east
pub fn way(x: i32, z: i32) -> Option<u16> {
    [(0, -1), (0, 1), (-1, 0), (1, 0), (-1, -1), (1, -1), (-1, 1), (1, 1)].iter().position(|&way| way == (x, z)).map(|way| way as u16)
}

/// one more step after the partner, when the last one is over
fn follow(system: &mut System, person: u32, partner: &Partner) -> Option<(u16, u16)> {
    if system.people.test.is_some() {
        return None;
    }
    let last = half(system, person + 0x904);
    if last != 0 && word(system, person + 8) & 0x400 == 0 {
        return None;
    }
    let tile = [0x94, 0x9C].map(|part| real(system, person + part) as i32);
    let away = [partner.tile[0] as i32 - tile[0], partner.tile[1] as i32 - tile[1]];
    let far = away[0].abs().max(away[1].abs());
    if far > 7 {
        place(system, person, partner.tile.map(f32::from), partner.at[1]);
        return Some((STAND, partner.way.min(7)));
    }
    if far > 0 {
        let way = way(away[0].signum(), away[1].signum())?;
        let step = match partner.step {
            _ if far > 1 => RUSH,
            0x0B..=0x15 => partner.step,
            0xEF | STAND | 0 => WALK,
            _ => RUN,
        };
        system.people.facing = way;
        return Some((step, way));
    }
    let way = partner.way.min(7);
    if way != system.people.facing {
        system.people.facing = way;
        return Some((TURN, way));
    }
    (last != STAND).then_some((STAND, way))
}

fn place(system: &mut System, person: u32, tile: [f32; 2], height: f32) {
    let at = [tile[0] * TILE + TILE / 2.0, height, tile[1] * TILE + TILE / 2.0];
    for part in [0xEC, 0x114] {
        for (i, value) in at.into_iter().enumerate() {
            put(system, person + part + i as u32 * 4, value);
        }
    }
    for part in [0x94, 0xC0] {
        put(system, person + part, tile[0]);
        put(system, person + part + 8, tile[1]);
    }
}
