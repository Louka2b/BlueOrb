//! BlueOrb Pokémon Bank — Local Cross-Game PC Box Storage & Backward-Transfer Conflict Resolver.
//!
//! - Strictly accesses **PC Boxes ONLY** (never touches the player's Party/Team).
//! - Supports Gen 6 & Gen 7 saves: Pokémon Alpha Sapphire (`000400000011C500`), Pokémon Omega Ruby
//!   (`000400000011C400`), Pokémon X (`0004000000055D00`), Pokémon Y (`0004000000055E00`),
//!   Pokémon Sun (`0004000000164800`), and Pokémon Moon (`0004000000175E00`).
//! - Validates existing Block CRC-16 (CCITT for Gen 6, CRC16Invert for Gen 7) before any write,
//!   creates `.bank.bak` backups, and writes atomically.
//! - Supports forward transfers (Gen 6 -> Gen 7 PK6->PK7 sanitization) and backward transfers
//!   (Gen 7 -> Gen 6, ORAS -> X/Y) with automatic conflict detection (Gen 7-only species blocker,
//!   Alolan forms, exclusive held items, moves, abilities, Beast Ball) and an interactive resolver
//!   offering **Auto-Fix & Move**, **Auto-Fix & Copy (Keep Original)**, or **Cancel**.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};

use sha2::{Digest, Sha256};

use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Layout, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, TextureHandle, Ui, Vec2,
};

use crate::controller_ui::{
    self, ACCENT_CYAN, BG_CARD, BG_WELL, BORDER_STRONG, BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY,
};
use crate::launcher_ui::{
    spec_for_title, TITLE_AS, TITLE_MOON, TITLE_OR, TITLE_SUN, TITLE_UMOON, TITLE_USUN, TITLE_X,
    TITLE_Y,
};

pub const TITLE_GB_RED: u64 = 0xFFFF_0001_0000_0001;
pub const TITLE_GB_GREEN: u64 = 0xFFFF_0001_0000_0002;
pub const TITLE_GB_BLUE: u64 = 0xFFFF_0001_0000_0003;
pub const TITLE_GB_YELLOW: u64 = 0xFFFF_0001_0000_0004;
pub const TITLE_GBC_GOLD: u64 = 0xFFFF_0002_0000_0001;
pub const TITLE_GBC_SILVER: u64 = 0xFFFF_0002_0000_0002;
pub const TITLE_GBC_CRYSTAL: u64 = 0xFFFF_0002_0000_0003;
pub const TITLE_GBA_RUBY: u64 = 0xFFFF_0003_0000_0001;
pub const TITLE_GBA_SAPPHIRE: u64 = 0xFFFF_0003_0000_0002;
pub const TITLE_GBA_FIRERED: u64 = 0xFFFF_0003_0000_0003;
pub const TITLE_GBA_LEAFGREEN: u64 = 0xFFFF_0003_0000_0004;
pub const TITLE_GBA_EMERALD: u64 = 0xFFFF_0003_0000_0005;
pub const TITLE_NDS_DIAMOND: u64 = 0xFFFF_0004_0000_0001;
pub const TITLE_NDS_PEARL: u64 = 0xFFFF_0004_0000_0002;
pub const TITLE_NDS_PLATINUM: u64 = 0xFFFF_0004_0000_0003;
pub const TITLE_NDS_HEARTGOLD: u64 = 0xFFFF_0004_0000_0004;
pub const TITLE_NDS_SOULSILVER: u64 = 0xFFFF_0004_0000_0005;
pub const TITLE_NDS_BLACK: u64 = 0xFFFF_0005_0000_0001;
pub const TITLE_NDS_WHITE: u64 = 0xFFFF_0005_0000_0002;
pub const TITLE_NDS_BLACK2: u64 = 0xFFFF_0005_0000_0003;
pub const TITLE_NDS_WHITE2: u64 = 0xFFFF_0005_0000_0004;
pub const GEN3_BOX_COUNT: usize = 14;
pub const GEN4_BOX_COUNT: usize = 18;
pub const GEN5_BOX_COUNT: usize = 24;
const GEN45_SAV_SIZE: usize = 0x80000;
const GEN45_PK_BOX_SIZE: usize = 136;
const GEN3_SAV_SIZE: usize = 0x20000;
const GEN3_SECTION_SIZE: usize = 0x1000;
const GEN3_SLOT_SECTIONS: usize = 14;
const GEN3_SIGNATURE: u32 = 0x0801_2025;
const GEN3_PK3_BOX_SIZE: usize = 80;
pub const GEN1_BOX_COUNT: usize = 12;
pub const GEN1_SLOTS_PER_BOX: usize = 20;
const GEN1_BOX_STRUCT_SIZE: usize = 0x462;
const GEN1_POKE_ENTRY_SIZE: usize = 33;
const GEN1_SAV_SIZE: usize = 0x8000;
const GEN1_CUR_BOX_ADDR: usize = 0x284C;
const GEN1_ACTIVE_BOX_ADDR: usize = 0x30C0;
const GEN1_CHECKSUM_START: usize = 0x2598;
const GEN1_CHECKSUM_END: usize = 0x3522;
const GEN1_CHECKSUM_ADDR: usize = 0x3523;
pub const GEN2_BOX_COUNT: usize = 14;
pub const GEN2_SLOTS_PER_BOX: usize = 20;
const GEN2_BOX_STRUCT_SIZE: usize = 0x450;
const GEN2_POKE_ENTRY_SIZE: usize = 32;
const GEN2_GS_CUR_BOX_ADDR: usize = 0x2724;
const GEN2_GS_ACTIVE_BOX_ADDR: usize = 0x2D6C;
const GEN2_CRYSTAL_CUR_BOX_ADDR: usize = 0x2700;
const GEN2_CRYSTAL_ACTIVE_BOX_ADDR: usize = 0x2D10;

pub const PK6_STORED_SIZE: usize = 232;
pub const SLOTS_PER_BOX: usize = 30;
pub const GEN6_BOX_COUNT: usize = 31;
pub const GEN7_BOX_COUNT: usize = 32;
pub const BANK_BOX_COUNT: usize = 100;
pub const GEN6_PC_BOX_DATA_LEN: usize = GEN6_BOX_COUNT * SLOTS_PER_BOX * PK6_STORED_SIZE; // 0x34AD0
pub const GEN7_PC_BOX_DATA_LEN: usize = GEN7_BOX_COUNT * SLOTS_PER_BOX * PK6_STORED_SIZE; // 0x36600

const SAV6AO_SIZE: usize = 0x76000;
const SAV6AO_PC_OFFSET: usize = 0x33000;
const SAV6XY_SIZE: usize = 0x65600;
const SAV6XY_PC_OFFSET: usize = 0x22600;
const SAV7SM_SIZE: usize = 0x6BE00;
const SAV7SM_PC_OFFSET: usize = 0x04E00;
const SAV7USUM_SIZE: usize = 0x6CC00;
const SAV7USUM_PC_OFFSET: usize = 0x05200;
const MAX_SPECIES_GEN7_USUM: u16 = 807;

/// Standard Gen 6/7 PK6/PK7 4-block shuffle permutation table (24 entries).
const BLOCK_POS: [[usize; 4]; 24] = [
    [0, 1, 2, 3], [0, 1, 3, 2], [0, 2, 1, 3], [0, 3, 1, 2], [0, 2, 3, 1], [0, 3, 2, 1],
    [1, 0, 2, 3], [1, 0, 3, 2], [2, 0, 1, 3], [3, 0, 1, 2], [2, 0, 3, 1], [3, 0, 2, 1],
    [1, 2, 0, 3], [1, 3, 0, 2], [2, 1, 0, 3], [3, 1, 0, 2], [2, 3, 0, 1], [3, 2, 0, 1],
    [1, 2, 3, 0], [1, 3, 2, 0], [2, 1, 3, 0], [3, 1, 2, 0], [2, 3, 1, 0], [3, 2, 1, 0],
];

const SUPPORTED_BANK_TITLES: [u64; 29] = [
    TITLE_AS,
    TITLE_OR,
    TITLE_X,
    TITLE_Y,
    TITLE_SUN,
    TITLE_MOON,
    TITLE_USUN,
    TITLE_UMOON,
    TITLE_NDS_DIAMOND,
    TITLE_NDS_PEARL,
    TITLE_NDS_PLATINUM,
    TITLE_NDS_HEARTGOLD,
    TITLE_NDS_SOULSILVER,
    TITLE_NDS_BLACK,
    TITLE_NDS_WHITE,
    TITLE_NDS_BLACK2,
    TITLE_NDS_WHITE2,
    TITLE_GBA_RUBY,
    TITLE_GBA_SAPPHIRE,
    TITLE_GBA_FIRERED,
    TITLE_GBA_LEAFGREEN,
    TITLE_GBA_EMERALD,
    TITLE_GB_RED,
    TITLE_GB_GREEN,
    TITLE_GB_BLUE,
    TITLE_GB_YELLOW,
    TITLE_GBC_GOLD,
    TITLE_GBC_SILVER,
    TITLE_GBC_CRYSTAL,
];

#[inline]
fn is_gen1_title(title_id: u64) -> bool {
    matches!(title_id, TITLE_GB_RED | TITLE_GB_GREEN | TITLE_GB_BLUE | TITLE_GB_YELLOW)
}

#[inline]
fn is_gen2_title(title_id: u64) -> bool {
    matches!(title_id, TITLE_GBC_GOLD | TITLE_GBC_SILVER | TITLE_GBC_CRYSTAL)
}

#[inline]
fn is_gen3_title(title_id: u64) -> bool {
    matches!(
        title_id,
        TITLE_GBA_RUBY
            | TITLE_GBA_SAPPHIRE
            | TITLE_GBA_FIRERED
            | TITLE_GBA_LEAFGREEN
            | TITLE_GBA_EMERALD
    )
}

#[inline]
fn is_gen4_title(title_id: u64) -> bool {
    matches!(
        title_id,
        TITLE_NDS_DIAMOND
            | TITLE_NDS_PEARL
            | TITLE_NDS_PLATINUM
            | TITLE_NDS_HEARTGOLD
            | TITLE_NDS_SOULSILVER
    )
}

#[inline]
fn is_gen5_title(title_id: u64) -> bool {
    matches!(
        title_id,
        TITLE_NDS_BLACK | TITLE_NDS_WHITE | TITLE_NDS_BLACK2 | TITLE_NDS_WHITE2
    )
}

#[inline]
fn is_nds_title(title_id: u64) -> bool {
    is_gen4_title(title_id) || is_gen5_title(title_id)
}

#[inline]
fn is_gb_title(title_id: u64) -> bool {
    is_gen1_title(title_id) || is_gen2_title(title_id)
}

#[inline]
fn is_gen7_title(title_id: u64) -> bool {
    title_id == TITLE_SUN
        || title_id == TITLE_MOON
        || title_id == TITLE_USUN
        || title_id == TITLE_UMOON
}

#[inline]
fn is_usum_title(title_id: u64) -> bool {
    title_id == TITLE_USUN || title_id == TITLE_UMOON
}

#[inline]
fn slots_per_box_for_title(title_id: u64) -> usize {
    if is_gb_title(title_id) {
        GEN1_SLOTS_PER_BOX // 20 slots/box for Gen 1 & Gen 2
    } else {
        SLOTS_PER_BOX // 30 slots/box for Gen 6 & Gen 7 (3DS)
    }
}

#[inline]
fn box_count_for_title(title_id: u64) -> usize {
    if is_gen1_title(title_id) {
        GEN1_BOX_COUNT
    } else if is_gen2_title(title_id) {
        GEN2_BOX_COUNT
    } else if is_gen3_title(title_id) {
        GEN3_BOX_COUNT
    } else if is_gen4_title(title_id) {
        GEN4_BOX_COUNT
    } else if is_gen5_title(title_id) {
        GEN5_BOX_COUNT
    } else if is_gen7_title(title_id) {
        GEN7_BOX_COUNT
    } else {
        GEN6_BOX_COUNT
    }
}

// ---------------------------------------------------------------------------
// PK6 Crypto, Checksum, Parsing & Backward-Transfer Conflict Engine
// ---------------------------------------------------------------------------

#[inline]
fn read_u16(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([buf[off], buf[off + 1]])
}

#[inline]
fn read_u32(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

#[inline]
fn write_u16(buf: &mut [u8], off: usize, v: u16) {
    buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
}

fn crc16_ccitt(data: &[u8]) -> u16 {
    let mut top: u8 = 0xFF;
    let mut bot: u8 = 0xFF;
    for &b in data {
        let mut x = b ^ top;
        x ^= x >> 4;
        top = bot ^ (x >> 3) ^ (x << 4);
        bot = x ^ (x << 5);
    }
    ((top as u16) << 8) | (bot as u16)
}

/// Reflected CRC-16/IBM inverted, matching PKHeX `Checksums.CRC16Invert` for Gen 7 3DS saves.
fn crc16_invert(data: &[u8]) -> u16 {
    let mut chk: u16 = 0xFFFF;
    for &b in data {
        chk ^= b as u16;
        for _ in 0..8 {
            if (chk & 1) != 0 {
                chk = (chk >> 1) ^ 0xA001;
            } else {
                chk >>= 1;
            }
        }
    }
    !chk
}

fn pk6_checksum(dec: &[u8; PK6_STORED_SIZE]) -> u16 {
    let mut sum: u16 = 0;
    let mut off = 8;
    while off < PK6_STORED_SIZE {
        sum = sum.wrapping_add(read_u16(dec, off));
        off += 2;
    }
    sum
}

pub fn is_empty_pk6_slot(raw: &[u8]) -> bool {
    if raw.len() < PK6_STORED_SIZE {
        return true;
    }
    let ec = read_u32(raw, 0);
    let chk = read_u16(raw, 6);
    ec == 0 && chk == 0 && raw[8..24].iter().all(|&b| b == 0)
}

/// Decrypts and unshuffles a 232-byte stored Gen 6 `PK6` slot.
/// Properly handles both raw-zero slots and Gen 6 LCRNG-encrypted empty slots (`encrypt_pk6(&[0; 232])`).
pub fn decrypt_pk6(raw: &[u8; PK6_STORED_SIZE]) -> Option<[u8; PK6_STORED_SIZE]> {
    if is_empty_pk6_slot(raw) {
        return None;
    }
    let ec = read_u32(raw, 0);
    let mut buf = *raw;
    let mut seed = ec;
    let mut off = 8;
    while off < PK6_STORED_SIZE {
        seed = seed.wrapping_mul(0x41C6_4E6D).wrapping_add(0x0000_6073);
        let v = read_u16(&buf, off) ^ ((seed >> 16) as u16);
        write_u16(&mut buf, off, v);
        off += 2;
    }

    let sv = (((ec >> 13) & 31) % 24) as usize;
    let order = BLOCK_POS[sv];
    let mut out = [0u8; PK6_STORED_SIZE];
    out[0..8].copy_from_slice(&buf[0..8]);
    for i in 0..4 {
        let src = 8 + order[i] * 56;
        let dst = 8 + i * 56;
        out[dst..dst + 56].copy_from_slice(&buf[src..src + 56]);
    }

    let species = read_u16(&out, 8);
    if species == 0 || species > MAX_SPECIES_GEN7_USUM {
        return None;
    }
    // Verify checksum so corrupted/garbage slots are never treated as valid Pokémon
    if pk6_checksum(&out) != read_u16(&out, 6) {
        return None;
    }
    Some(out)
}

/// Updates checksum, shuffles blocks, and encrypts a 232-byte decrypted `PK6` back for storage.
pub fn encrypt_pk6(dec: &[u8; PK6_STORED_SIZE]) -> [u8; PK6_STORED_SIZE] {
    let mut clean = *dec;
    let chk = pk6_checksum(&clean);
    write_u16(&mut clean, 6, chk);

    let ec = read_u32(&clean, 0);
    let sv = (((ec >> 13) & 31) % 24) as usize;
    let order = BLOCK_POS[sv];

    let mut shuffled = [0u8; PK6_STORED_SIZE];
    shuffled[0..8].copy_from_slice(&clean[0..8]);
    for i in 0..4 {
        let src = 8 + i * 56;
        let dst = 8 + order[i] * 56;
        shuffled[dst..dst + 56].copy_from_slice(&clean[src..src + 56]);
    }

    let mut seed = ec;
    let mut off = 8;
    while off < PK6_STORED_SIZE {
        seed = seed.wrapping_mul(0x41C6_4E6D).wrapping_add(0x0000_6073);
        let v = read_u16(&shuffled, off) ^ ((seed >> 16) as u16);
        write_u16(&mut shuffled, off, v);
        off += 2;
    }
    shuffled
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct Pk6Summary {
    pub species: u16,
    pub held_item: u16,
    pub form: u8,
    pub is_shiny: bool,
    pub is_egg: bool,
    pub nickname: String,
    pub ot_name: String,
    pub level: u8,
    pub nature: u8,
    pub ivs: [u8; 6], // [HP, Atk, Def, SpA, SpD, Spe]
    pub evs: [u8; 6], // [HP, Atk, Def, SpA, SpD, Spe]
    pub moves: [u16; 4],
    pub origin_game: u8,
}

/// Compact base stats `[HP, Atk, Def, SpA, SpD, Spe]` for authentic 3DS radar shapes.
fn species_base_stats(species: u16) -> [u8; 6] {
    match species {
        // Gen 1 starters & icons
        1 => [45, 49, 49, 65, 65, 45],     // Bulbasaur
        2 => [60, 62, 63, 80, 80, 60],     // Ivysaur
        3 => [80, 82, 83, 100, 100, 80],   // Venusaur
        4 => [39, 52, 43, 60, 50, 65],     // Charmander
        5 => [58, 64, 58, 80, 65, 80],     // Charmeleon
        6 => [78, 84, 78, 109, 85, 100],   // Charizard
        7 => [44, 48, 65, 50, 64, 43],     // Squirtle
        8 => [59, 63, 80, 65, 80, 58],     // Wartortle
        9 => [79, 83, 100, 85, 105, 78],   // Blastoise
        12 => [60, 45, 50, 90, 80, 70],    // Butterfree
        18 => [83, 80, 75, 70, 70, 101],   // Pidgeot
        25 => [35, 55, 40, 50, 50, 90],    // Pikachu
        26 => [60, 90, 55, 90, 80, 110],   // Raichu
        31 => [90, 92, 87, 75, 85, 76],    // Nidoqueen
        34 => [81, 102, 77, 85, 75, 85],   // Nidoking
        38 => [73, 76, 75, 81, 100, 100],  // Ninetales
        59 => [90, 110, 80, 100, 80, 95],  // Arcanine
        65 => [55, 50, 45, 135, 95, 120],  // Alakazam
        68 => [90, 130, 80, 65, 85, 55],   // Machamp
        76 => [80, 120, 130, 55, 65, 45],  // Golem
        91 => [50, 95, 180, 85, 45, 70],   // Cloyster
        94 => [60, 65, 60, 130, 75, 110],  // Gengar
        95 => [35, 45, 160, 30, 45, 70],   // Onix
        103 => [95, 95, 85, 125, 75, 55],  // Exeggutor
        112 => [105, 130, 120, 45, 45, 40],// Rhydon
        113 => [250, 5, 5, 35, 105, 50],   // Chansey
        121 => [60, 75, 85, 100, 85, 115], // Starmie
        123 => [70, 110, 80, 55, 80, 105], // Scyther
        125 => [65, 83, 57, 95, 85, 105],  // Electabuzz
        126 => [65, 95, 57, 100, 85, 93],  // Magmar
        130 => [95, 125, 79, 60, 100, 81], // Gyarados
        131 => [130, 85, 80, 85, 95, 60],  // Lapras
        132 => [48, 48, 48, 48, 48, 48],   // Ditto
        133 => [55, 55, 50, 45, 65, 55],   // Eevee
        134 => [130, 65, 60, 110, 95, 65], // Vaporeon
        135 => [65, 65, 60, 110, 95, 130], // Jolteon
        136 => [65, 130, 60, 95, 110, 65], // Flareon
        142 => [80, 105, 65, 60, 75, 130], // Aerodactyl
        143 => [160, 110, 65, 65, 110, 30],// Snorlax
        144 => [90, 85, 100, 95, 125, 85], // Articuno
        145 => [90, 90, 85, 125, 90, 100], // Zapdos
        146 => [90, 100, 90, 125, 85, 90], // Moltres
        149 => [91, 134, 95, 100, 100, 80],// Dragonite
        150 => [106, 110, 90, 154, 90, 130],// Mewtwo
        151 => [100, 100, 100, 100, 100, 100],// Mew
        // Gen 2 starters & icons
        152 => [45, 49, 65, 49, 65, 45],   // Chikorita
        154 => [80, 82, 100, 83, 100, 80], // Meganium
        155 => [39, 52, 43, 60, 50, 65],   // Cyndaquil
        157 => [78, 84, 78, 109, 85, 100], // Typhlosion
        158 => [50, 65, 64, 44, 48, 43],   // Totodile
        160 => [85, 105, 100, 79, 83, 78], // Feraligatr
        169 => [85, 90, 80, 70, 80, 130],  // Crobat
        181 => [90, 75, 85, 115, 90, 55],  // Ampharos
        196 => [65, 65, 60, 130, 95, 110], // Espeon
        197 => [95, 65, 110, 60, 130, 65], // Umbreon
        208 => [75, 85, 200, 55, 65, 30],  // Steelix
        212 => [70, 130, 100, 55, 80, 65], // Scizor
        213 => [20, 10, 230, 10, 230, 5],  // Shuckle
        214 => [80, 125, 75, 40, 95, 85],  // Heracross
        230 => [75, 95, 95, 95, 95, 85],   // Kingdra
        242 => [255, 10, 10, 75, 135, 55], // Blissey
        243 => [90, 85, 75, 115, 100, 115],// Raikou
        244 => [115, 115, 85, 90, 75, 100],// Entei
        245 => [100, 75, 115, 90, 115, 85],// Suicune
        248 => [100, 134, 110, 95, 100, 61],// Tyranitar
        249 => [106, 90, 130, 90, 154, 110],// Lugia
        250 => [106, 130, 90, 110, 154, 90],// Ho-Oh
        251 => [100, 100, 100, 100, 100, 100],// Celebi
        // Gen 3–7 starters, pseudos & legendaries
        254 => [70, 85, 65, 105, 85, 120], // Sceptile
        257 => [80, 120, 70, 110, 70, 80], // Blaziken
        260 => [100, 110, 90, 85, 90, 60], // Swampert
        282 => [68, 65, 65, 125, 115, 80], // Gardevoir
        306 => [70, 110, 180, 60, 60, 50], // Aggron
        330 => [80, 100, 80, 80, 80, 100], // Flygon
        350 => [95, 60, 79, 100, 125, 81], // Milotic
        373 => [95, 135, 80, 110, 80, 100],// Salamence
        376 => [80, 135, 130, 95, 90, 70], // Metagross
        380 => [80, 80, 90, 110, 130, 110],// Latias
        381 => [80, 90, 80, 130, 110, 110],// Latios
        382 => [100, 100, 90, 150, 140, 90],// Kyogre
        383 => [100, 150, 140, 100, 90, 90],// Groudon
        384 => [105, 150, 90, 150, 90, 95],// Rayquaza
        386 => [50, 150, 50, 150, 50, 150],// Deoxys
        445 => [108, 130, 95, 80, 85, 102],// Garchomp
        448 => [70, 110, 70, 115, 70, 90], // Lucario
        658 => [72, 95, 67, 103, 71, 122], // Greninja
        700 => [95, 65, 65, 110, 130, 60], // Sylveon
        716 => [126, 131, 95, 131, 98, 99],// Xerneas
        717 => [126, 131, 95, 131, 98, 99],// Yveltal
        791 => [137, 137, 107, 113, 89, 97],// Solgaleo
        792 => [137, 113, 89, 137, 107, 97],// Lunala
        800 => [97, 107, 101, 127, 89, 79],// Necrozma
        _ => {
            // Deterministic varied archetype based on species ID so every Pokémon has a distinct profile
            let h = species.wrapping_mul(26544);
            let s = |shift: u32| -> u8 { 50 + (((h.rotate_left(shift) ^ species) % 65) as u8) };
            [s(1), s(3), s(5), s(7), s(11), s(13)]
        }
    }
}

/// Computes actual `[HP, Atk, Def, SpA, SpD, Spe]` stats using the standard Pokémon formula.
fn compute_pokemon_stats(sum: &Pk6Summary) -> [u16; 6] {
    let base = species_base_stats(sum.species);
    let lv = sum.level.clamp(1, 100) as u32;
    let nat_up = sum.nature / 5;
    let nat_dn = sum.nature % 5;
    // Nature index order: 0=Atk, 1=Def, 2=Spe, 3=SpA, 4=SpD
    let nat_for_stat: [Option<u8>; 6] = [None, Some(0), Some(1), Some(3), Some(4), Some(2)];

    let mut out = [1u16; 6];
    // HP
    out[0] = (((2 * base[0] as u32 + sum.ivs[0] as u32 + sum.evs[0] as u32 / 4) * lv) / 100 + lv + 10) as u16;
    for i in 1..6 {
        let raw = ((2 * base[i] as u32 + sum.ivs[i] as u32 + sum.evs[i] as u32 / 4) * lv) / 100 + 5;
        let scaled = if nat_up != nat_dn {
            match nat_for_stat[i] {
                Some(ns) if ns == nat_up => (raw * 11) / 10,
                Some(ns) if ns == nat_dn => (raw * 9) / 10,
                _ => raw,
            }
        } else {
            raw
        };
        out[i] = scaled.max(1) as u16;
    }
    out
}

fn nature_name(nature: u8, fr: bool) -> &'static str {
    const EN: [&str; 25] = [
        "Hardy", "Lonely", "Brave", "Adamant", "Naughty",
        "Bold", "Docile", "Relaxed", "Impish", "Lax",
        "Timid", "Hasty", "Serious", "Jolly", "Naive",
        "Modest", "Mild", "Quiet", "Bashful", "Rash",
        "Calm", "Gentle", "Sassy", "Careful", "Quirky",
    ];
    const FR: [&str; 25] = [
        "Hardi", "Solo", "Brave", "Rigide", "Mauvais",
        "Assuré", "Docile", "Relax", "Malin", "Lâche",
        "Timide", "Pressé", "Sérieux", "Jovial", "Naïf",
        "Modeste", "Doux", "Discret", "Pudique", "Foufou",
        "Calme", "Gentil", "Malpoli", "Prudent", "Bizarre",
    ];
    let idx = (nature as usize) % 25;
    if fr { FR[idx] } else { EN[idx] }
}

fn move_name(id: u16, fr: bool) -> String {
    let pair: Option<(&str, &str)> = match id {
        1 => Some(("Pound", "Écras'Face")),
        5 => Some(("Mega Punch", "Ultimapoing")),
        7 => Some(("Fire Punch", "Poing Feu")),
        8 => Some(("Ice Punch", "Poing Glace")),
        9 => Some(("Thunder Punch", "Poing Éclair")),
        10 => Some(("Scratch", "Griffe")),
        13 => Some(("Razor Wind", "Coupe-Vent")),
        14 => Some(("Swords Dance", "Danse-Lames")),
        15 => Some(("Cut", "Coupe")),
        17 => Some(("Wing Attack", "Cru-Aile")),
        19 => Some(("Fly", "Vol")),
        22 => Some(("Vine Whip", "Fouet Lianes")),
        25 => Some(("Mega Kick", "Ultimawashi")),
        28 => Some(("Sand Attack", "Jet de Sable")),
        29 => Some(("Headbutt", "Coup d'Boule")),
        33 => Some(("Tackle", "Charge")),
        34 => Some(("Body Slam", "Plaquage")),
        36 => Some(("Take Down", "Bélier")),
        38 => Some(("Double-Edge", "Damoclès")),
        44 => Some(("Bite", "Morsure")),
        45 => Some(("Growl", "Rugissement")),
        52 => Some(("Ember", "Flammèche")),
        53 => Some(("Flamethrower", "Lance-Flammes")),
        55 => Some(("Water Gun", "Pistolet à O")),
        56 => Some(("Hydro Pump", "Hydrocanon")),
        57 => Some(("Surf", "Surf")),
        58 => Some(("Ice Beam", "Laser Glace")),
        59 => Some(("Blizzard", "Blizzard")),
        60 => Some(("Psybeam", "Rafale Psy")),
        61 => Some(("Bubble Beam", "Bulles d'O")),
        63 => Some(("Hyper Beam", "Ultralaser")),
        65 => Some(("Drill Peck", "Bec Vrille")),
        66 => Some(("Submission", "Sacrifice")),
        69 => Some(("Seismic Toss", "Frappe Atlas")),
        70 => Some(("Strength", "Force")),
        73 => Some(("Leech Seed", "Vampigraine")),
        75 => Some(("Razor Leaf", "Tranch'Herbe")),
        76 => Some(("Solar Beam", "Lance-Soleil")),
        79 => Some(("Sleep Powder", "Poudre Dodo")),
        84 => Some(("Thunder Shock", "Éclair")),
        85 => Some(("Thunderbolt", "Tonnerre")),
        86 => Some(("Thunder Wave", "Cage-Éclair")),
        87 => Some(("Thunder", "Fatal-Foudre")),
        88 => Some(("Rock Throw", "Jet-Pierres")),
        89 => Some(("Earthquake", "Séisme")),
        91 => Some(("Dig", "Tunnel")),
        92 => Some(("Toxic", "Toxik")),
        93 => Some(("Confusion", "Choc Mental")),
        94 => Some(("Psychic", "Psyko")),
        95 => Some(("Hypnosis", "Hypnose")),
        97 => Some(("Agility", "Hâte")),
        98 => Some(("Quick Attack", "Vive-Attaque")),
        100 => Some(("Teleport", "Téléport")),
        101 => Some(("Night Shade", "Ombre Nocturne")),
        104 => Some(("Double Team", "Reflet")),
        105 => Some(("Recover", "Soin")),
        109 => Some(("Confuse Ray", "Onde Folie")),
        113 => Some(("Light Screen", "Mur Lumière")),
        115 => Some(("Reflect", "Protection")),
        118 => Some(("Metronome", "Métronome")),
        120 => Some(("Self-Destruct", "Destruction")),
        126 => Some(("Fire Blast", "Déflagration")),
        127 => Some(("Waterfall", "Cascade")),
        129 => Some(("Swift", "Météores")),
        133 => Some(("Amnesia", "Amnésie")),
        135 => Some(("Soft-Boiled", "E-Coque")),
        136 => Some(("High Jump Kick", "Pied Voltige")),
        137 => Some(("Glare", "Regard Médusant")),
        138 => Some(("Dream Eater", "Dévorêve")),
        141 => Some(("Leech Life", "Vampirisme")),
        143 => Some(("Sky Attack", "Piqué")),
        144 => Some(("Transform", "Morphing")),
        147 => Some(("Spore", "Spore")),
        148 => Some(("Flash", "Flash")),
        150 => Some(("Splash", "Trempette")),
        152 => Some(("Crabhammer", "Pince-Masse")),
        153 => Some(("Explosion", "Explosion")),
        156 => Some(("Rest", "Repos")),
        157 => Some(("Rock Slide", "Éboulement")),
        158 => Some(("Hyper Fang", "Croc de Mort")),
        161 => Some(("Tri Attack", "Triplattaque")),
        162 => Some(("Super Fang", "Croc Fatal")),
        163 => Some(("Slash", "Tranche")),
        164 => Some(("Substitute", "Clonage")),
        188 => Some(("Sludge Bomb", "Bomb-Beurk")),
        200 => Some(("Outrage", "Colère")),
        202 => Some(("Giga Drain", "Giga-Sangsue")),
        216 => Some(("Return", "Retour")),
        224 => Some(("Megahorn", "Mégacorne")),
        231 => Some(("Iron Tail", "Queue de Fer")),
        242 => Some(("Crunch", "Mâchouille")),
        245 => Some(("Extreme Speed", "Vitesse Extrême")),
        247 => Some(("Shadow Ball", "Ball'Ombre")),
        280 => Some(("Brick Break", "Casse-Brique")),
        309 => Some(("Meteor Mash", "Poing Météore")),
        326 => Some(("Extrasensory", "Extrasenseur")),
        337 => Some(("Dragon Claw", "Dracogriffe")),
        347 => Some(("Calm Mind", "Plénitude")),
        348 => Some(("Leaf Blade", "Lame-Feuille")),
        349 => Some(("Dragon Dance", "Danse Draco")),
        352 => Some(("Water Pulse", "Vibraqua")),
        370 => Some(("Close Combat", "Close Combat")),
        396 => Some(("Aura Sphere", "Aurasphère")),
        399 => Some(("Dark Pulse", "Vibrobscur")),
        400 => Some(("Night Slash", "Tranche-Nuit")),
        403 => Some(("Air Slash", "Lame d'Air")),
        405 => Some(("Bug Buzz", "Bourdon")),
        406 => Some(("Dragon Pulse", "Dracochoc")),
        409 => Some(("Drain Punch", "Vampipoing")),
        411 => Some(("Focus Blast", "Exploforce")),
        412 => Some(("Energy Ball", "Éco-Sphère")),
        413 => Some(("Brave Bird", "Rapace")),
        414 => Some(("Earth Power", "Telluriforce")),
        416 => Some(("Giga Impact", "Giga Impact")),
        428 => Some(("Zen Headbutt", "Psykoud'Boul")),
        430 => Some(("Flash Cannon", "Luminocanon")),
        434 => Some(("Draco Meteor", "Draco-Météore")),
        442 => Some(("Iron Head", "Tête de Fer")),
        444 => Some(("Stone Edge", "Lame de Roc")),
        503 => Some(("Scald", "Ébullition")),
        585 => Some(("Moonblast", "Pouvoir Lunaire")),
        618 => Some(("Origin Pulse", "Onde Originelle")),
        619 => Some(("Precipice Blades", "Lame Pangéenne")),
        620 => Some(("Dragon Ascent", "Draco-Ascension")),
        _ => None,
    };
    match pair {
        Some((en, fr_s)) => (if fr { fr_s } else { en }).to_owned(),
        None => if fr { format!("Attaque #{id}") } else { format!("Move #{id}") },
    }
}

pub fn summarize_pk6(dec: &[u8; PK6_STORED_SIZE]) -> Pk6Summary {
    let species = read_u16(dec, 8);
    let held_item = read_u16(dec, 10);
    let tid = read_u16(dec, 12);
    let sid = read_u16(dec, 14);
    let exp = read_u32(dec, 0x10);
    let pid = read_u32(dec, 0x18);
    let nature = dec[0x1C] % 25;
    let form = (dec[0x1D] >> 3) & 0x1F;
    let iv32 = read_u32(dec, 0x74);
    let is_egg = ((iv32 >> 30) & 1) != 0;
    let iv_hp  = (iv32 & 0x1F) as u8;
    let iv_atk = ((iv32 >> 5) & 0x1F) as u8;
    let iv_def = ((iv32 >> 10) & 0x1F) as u8;
    let iv_spe = ((iv32 >> 15) & 0x1F) as u8;
    let iv_spa = ((iv32 >> 20) & 0x1F) as u8;
    let iv_spd = ((iv32 >> 25) & 0x1F) as u8;
    let ivs = [iv_hp, iv_atk, iv_def, iv_spa, iv_spd, iv_spe];
    // PK6 EVs at 0x1E..0x24: HP, Atk, Def, Spe, SpA, SpD
    let evs = [dec[0x1E], dec[0x1F], dec[0x20], dec[0x22], dec[0x23], dec[0x21]];

    let psv = ((pid >> 16) as u16) ^ (pid as u16);
    let tsv = tid ^ sid;
    let is_shiny = (psv ^ tsv) < 16;

    let mut u16s = Vec::with_capacity(12);
    for i in 0..12 {
        let ch = read_u16(dec, 0x40 + i * 2);
        if ch == 0 {
            break;
        }
        u16s.push(ch);
    }
    let nickname = String::from_utf16_lossy(&u16s).trim().to_owned();

    let mut ot_u16s = Vec::with_capacity(12);
    for i in 0..12 {
        let ch = read_u16(dec, 0xB0 + i * 2);
        if ch == 0 {
            break;
        }
        ot_u16s.push(ch);
    }
    let ot_name = String::from_utf16_lossy(&ot_u16s).trim().to_owned();

    let moves = [
        read_u16(dec, 0x5A),
        read_u16(dec, 0x5C),
        read_u16(dec, 0x5E),
        read_u16(dec, 0x60),
    ];
    let origin_game = dec[0xDF];
    let met_level = dec[0xDD] & 0x7F;
    let level = if (origin_game == 35 || origin_game == 36) && met_level > 0 {
        met_level.clamp(1, 100)
    } else if exp > 0 {
        ((exp as f64).cbrt().round() as u32).clamp(1, 100) as u8
    } else {
        met_level.clamp(1, 100)
    };

    Pk6Summary {
        species,
        held_item,
        form,
        is_shiny,
        is_egg,
        nickname: if nickname.is_empty() { format!("#{species:03}") } else { nickname },
        ot_name,
        level,
        nature,
        ivs,
        evs,
        moves,
        origin_game,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransferConflict {
    /// Gen 7-exclusive Pokémon (#722-#802) cannot exist in Gen 6 at all (not auto-fixable).
    IncompatibleSpecies { species: u16 },
    ExclusiveHeldItem { item_id: u16 },
    ExclusiveMove { slot: usize, move_id: u16 },
    ExclusiveRelearnMove { slot: usize, move_id: u16 },
    ExclusiveForm { species: u16, form: u8 },
    ExclusiveAbility { ability_id: u8 },
    ExclusiveBall { ball_id: u8 },
}

impl TransferConflict {
    pub fn is_blocking(&self) -> bool {
        matches!(self, TransferConflict::IncompatibleSpecies { .. })
    }

    pub fn describe(&self, fr: bool) -> String {
        match *self {
            TransferConflict::IncompatibleSpecies { species } => {
                if fr {
                    format!("Espèce #{species:03} inexistante dans ce jeu — transfert impossible.")
                } else {
                    format!("Species #{species:03} does not exist in this game — cannot be transferred.")
                }
            }
            TransferConflict::ExclusiveHeldItem { item_id } => {
                if fr {
                    format!("Objet tenu #{item_id} inexistant dans ce jeu — sera retiré.")
                } else {
                    format!("Held Item #{item_id} does not exist in this game — will be removed.")
                }
            }
            TransferConflict::ExclusiveMove { slot, move_id } => {
                let name = newer_move_name(move_id);
                if fr {
                    format!("Attaque {} ({name}, #{move_id}) inexistante dans ce jeu — sera remplacée.", slot + 1)
                } else {
                    format!("Move {} ({name}, #{move_id}) does not exist in this game — will be replaced.", slot + 1)
                }
            }
            TransferConflict::ExclusiveRelearnMove { slot, move_id } => {
                if fr {
                    format!("Attaque œuf/relearn {} (#{move_id}) inexistante dans ce jeu — sera effacée.", slot + 1)
                } else {
                    format!("Relearn Move {} (#{move_id}) does not exist in this game — will be cleared.", slot + 1)
                }
            }
            TransferConflict::ExclusiveForm { species, form } => {
                if fr {
                    format!("Forme alternative #{form} (Pokémon #{species:03}) absente de ce jeu — repassera en forme de base.")
                } else {
                    format!("Alternate Form #{form} (Pokémon #{species:03}) does not exist in this game — will reset to base form.")
                }
            }
            TransferConflict::ExclusiveAbility { ability_id } => {
                if fr {
                    format!("Talent #{ability_id} (Gen 7) inexistant en Gen 6 — sera réinitialisé.")
                } else {
                    format!("Ability #{ability_id} (Gen 7) does not exist in Gen 6 — will be reset.")
                }
            }
            TransferConflict::ExclusiveBall { ball_id } => {
                if fr {
                    format!("Poké Ball #{ball_id} (Ultra Ball / Gen 7) inexistante en Gen 6 — convertie en Poké Ball.")
                } else {
                    format!("Poké Ball #{ball_id} (Beast Ball / Gen 7) does not exist in Gen 6 — will become Poké Ball.")
                }
            }
        }
    }
}

fn newer_move_name(move_id: u16) -> &'static str {
    match move_id {
        618 => "Origin Pulse",
        619 => "Precipice Blades",
        620 => "Dragon Ascent",
        621 => "Hyperspace Fury",
        _ => "Newer-Gen Move",
    }
}

fn is_alolan_form_species(species: u16) -> bool {
    matches!(
        species,
        19 | 20 | 26 | 27 | 28 | 37 | 38 | 50 | 51 | 52 | 53 | 74 | 75 | 76 | 88 | 89 | 103 | 105
    )
}

/// Checks if a decrypted PK6/PK7 has any backward-transfer conflicts for `target_title_id`.
pub fn check_transfer_conflicts(dec: &[u8; PK6_STORED_SIZE], target_title_id: u64) -> Vec<TransferConflict> {
    let mut conflicts = Vec::new();
    // Moving into Ultra Sun / Ultra Moon (newest 3DS titles) has zero backward conflicts
    if is_usum_title(target_title_id) {
        return conflicts;
    }

    let species = read_u16(dec, 8);
    let item = read_u16(dec, 10);
    let ability = dec[0x14];
    let form = (dec[0x1D] >> 3) & 0x1F;
    let ball = dec[0xDC];

    // USUM -> Sun/Moon backward transfer checks
    if is_gen7_title(target_title_id) {
        // USUM-exclusive species (#803 Poipole .. #807 Zeraora) cannot exist in Sun/Moon
        if species > 802 {
            conflicts.push(TransferConflict::IncompatibleSpecies { species });
        }
        // USUM-exclusive items (> 920: Solganium Z, Lunalium Z, Ultranecrozium Z, etc.)
        if item > 920 {
            conflicts.push(TransferConflict::ExclusiveHeldItem { item_id: item });
        }
        // USUM-exclusive moves (> 719: Mind Blown, Plasma Fists, Photon Geyser, etc.)
        for slot in 0..4 {
            let mv = read_u16(dec, 0x5A + slot * 2);
            if mv > 719 {
                conflicts.push(TransferConflict::ExclusiveMove { slot, move_id: mv });
            }
        }
        for slot in 0..4 {
            let rmv = read_u16(dec, 0x6A + slot * 2);
            if rmv > 719 {
                conflicts.push(TransferConflict::ExclusiveRelearnMove { slot, move_id: rmv });
            }
        }
        // USUM-exclusive forms: Own Tempo Rockruff (744 form 1), Dusk Lycanroc (745 form 2),
        // Necrozma forms (800 form >= 1), Partner Cap Pikachu (25 form 7), and USUM Totem forms.
        let is_usum_totem = match (species, form) {
            (20, 2) | (105, 2) | (735, 1) | (738, 1) | (743, 1) | (752, 1) | (754, 1) | (758, 1)
            | (777, 1) | (778, 2..=3) | (784, 1) => true,
            _ => false,
        };
        let bad_usum_form = (species == 744 && form >= 1)
            || (species == 745 && form >= 2)
            || (species == 800 && form >= 1)
            || (species == 25 && form >= 7)
            || is_usum_totem;
        if bad_usum_form {
            conflicts.push(TransferConflict::ExclusiveForm { species, form });
        }
        return conflicts;
    }

    let is_xy = target_title_id == TITLE_X || target_title_id == TITLE_Y;

    // Gen 1 only supports original 151 Kanto Pokémon
    if is_gen1_title(target_title_id) {
        if species > 151 {
            conflicts.push(TransferConflict::IncompatibleSpecies { species });
        }
        return conflicts;
    }

    // Gen 2 (Gold/Silver/Crystal) only supports #001..#251
    if is_gen2_title(target_title_id) {
        if species > 251 {
            conflicts.push(TransferConflict::IncompatibleSpecies { species });
        }
        return conflicts;
    }

    // Gen 3 (Ruby/Sapphire/FireRed/LeafGreen/Emerald) only supports #001..#386
    if is_gen3_title(target_title_id) {
        if species > 386 {
            conflicts.push(TransferConflict::IncompatibleSpecies { species });
        }
        return conflicts;
    }

    // Gen 4 (Diamond/Pearl/Platinum/HeartGold/SoulSilver) only supports #001..#493
    if is_gen4_title(target_title_id) {
        if species > 493 {
            conflicts.push(TransferConflict::IncompatibleSpecies { species });
        }
        return conflicts;
    }

    // Gen 5 (Black/White/Black 2/White 2) only supports #001..#649
    if is_gen5_title(target_title_id) {
        if species > 649 {
            conflicts.push(TransferConflict::IncompatibleSpecies { species });
        }
        return conflicts;
    }

    // Gen 7-exclusive species (#722 Rowlet .. #807 Zeraora) cannot exist in Gen 6
    if species > 721 {
        conflicts.push(TransferConflict::IncompatibleSpecies { species });
    }

    let max_item = if is_xy { 717 } else { 775 };
    if item > max_item {
        conflicts.push(TransferConflict::ExclusiveHeldItem { item_id: item });
    }

    let max_move = if is_xy { 617 } else { 621 };
    for slot in 0..4 {
        let mv = read_u16(dec, 0x5A + slot * 2);
        if mv > max_move {
            conflicts.push(TransferConflict::ExclusiveMove { slot, move_id: mv });
        }
    }
    for slot in 0..4 {
        let rmv = read_u16(dec, 0x6A + slot * 2);
        if rmv > max_move {
            conflicts.push(TransferConflict::ExclusiveRelearnMove { slot, move_id: rmv });
        }
    }

    // Gen 7-exclusive abilities (> 191)
    if ability > 191 {
        conflicts.push(TransferConflict::ExclusiveAbility { ability_id: ability });
    }

    // Gen 7-exclusive balls (Beast Ball = 26)
    if ball > 25 {
        conflicts.push(TransferConflict::ExclusiveBall { ball_id: ball });
    }

    // Gen 7-exclusive forms (Alolan regional forms, Ash-Greninja 658, Zygarde 10%/Complete 718, Cap Pikachu 25)
    // plus ORAS-only forms for X/Y (Cosplay Pikachu 25, Primal Kyogre/Groudon, Hoopa Unbound 720)
    let bad_gen7_form = form >= 1
        && (is_alolan_form_species(species) || species == 658 || species == 718);
    let bad_oras_form = is_xy
        && form >= 1
        && (species == 25 || species == 720 || species == 382 || species == 383);
    let cap_pika_in_oras = !is_xy && species == 25 && form >= 1 && dec[0xDF] >= 30;
    if bad_gen7_form || bad_oras_form || cap_pika_in_oras {
        conflicts.push(TransferConflict::ExclusiveForm { species, form });
    }

    conflicts
}

/// Prepares a PK6/PK7 for insertion into `target_title_id`:
/// - Forward (Gen 6 -> Gen 7 SM): performs PKHeX-compatible PK6->PK7 sanitization.
/// - Backward (Gen 7 -> Gen 6 or ORAS -> X/Y): resolves all fixable conflicts and strips Gen 7-only bytes.
pub fn resolve_transfer_conflicts(dec: &[u8; PK6_STORED_SIZE], target_title_id: u64) -> [u8; PK6_STORED_SIZE] {
    let mut out = *dec;

    // Forward conversion: Gen 6 origin -> Gen 7 (Sun/Moon or Ultra Sun/Moon)
    if is_gen7_title(target_title_id) {
        let origin = out[0xDF];
        if origin < 30 {
            // Only migrate Gen 6 1-bit markings -> Gen 7 2-bit markings if Gen 6 markings are set
            // and Gen 7 markings are empty (avoids wiping Hyper Training / markings on Gen 7->Gen 7 moves).
            let old_marks = out[0x2A];
            if old_marks != 0 && read_u16(&out, 0x16) == 0 {
                out[0x2A] = 0; // ResortEventStatus
                let mut new_marks: u16 = 0;
                for i in 0..6 {
                    if ((old_marks >> i) & 1) != 0 {
                        new_marks |= 1u16 << (i * 2);
                    }
                }
                write_u16(&mut out, 0x16, new_marks);
                out[0x72] &= 0xFC; // Clear Super Training flags
                for b in &mut out[0x94..0x9E] {
                    *b = 0; // Geolocations
                }
                for b in &mut out[0xAA..0xB0] {
                    *b = 0; // Unused/Amie
                }
            }
        }
        // If target is USUM, no backward conflicts exist; recompute checksum and return
        if is_usum_title(target_title_id) {
            let chk = pk6_checksum(&out);
            write_u16(&mut out, 6, chk);
            return out;
        }
        // Otherwise target is Sun/Moon: ALWAYS fall through to resolve any USUM -> SM backward conflicts!
    }

    let conflicts = check_transfer_conflicts(&out, target_title_id);
    for c in conflicts {
        match c {
            TransferConflict::IncompatibleSpecies { .. } => {}
            TransferConflict::ExclusiveHeldItem { .. } => {
                write_u16(&mut out, 10, 0);
            }
            TransferConflict::ExclusiveMove { slot, .. } => {
                write_u16(&mut out, 0x5A + slot * 2, 0);
                out[0x62 + slot] = 0; // PP
                out[0x66 + slot] = 0; // PP Ups
            }
            TransferConflict::ExclusiveRelearnMove { slot, .. } => {
                write_u16(&mut out, 0x6A + slot * 2, 0);
            }
            TransferConflict::ExclusiveForm { .. } => {
                out[0x1D] &= 0b0000_0111; // Reset form bits (3..7) to base form 0
            }
            TransferConflict::ExclusiveAbility { .. } => {
                out[0x14] = 1; // Safe Gen 6 fallback ability
                out[0x15] = 1;
            }
            TransferConflict::ExclusiveBall { .. } => {
                out[0xDC] = 4; // Standard Poké Ball
            }
        }
    }

    // If coming backward from Gen 7 (origin >= 30) into Gen 6, sanitize Gen 7-only fields
    if !is_gen7_title(target_title_id) && out[0xDF] >= 30 {
        out[0x2A] = 0; // Clear ResortEventStatus
        out[0xDE] = 0; // Clear HyperTrainFlags
        out[0xDF] = if target_title_id == TITLE_X {
            24
        } else if target_title_id == TITLE_Y {
            25
        } else if target_title_id == TITLE_AS {
            26
        } else {
            27
        };
    }

    // Compact remaining moves & ensure at least 1 valid move exists (Tackle = 33)
    let mut kept_moves = [0u16; 4];
    let mut kept_pp = [0u8; 4];
    let mut kept_up = [0u8; 4];
    let mut count = 0usize;
    for i in 0..4 {
        let mv = read_u16(&out, 0x5A + i * 2);
        if mv != 0 {
            kept_moves[count] = mv;
            kept_pp[count] = out[0x62 + i];
            kept_up[count] = out[0x66 + i];
            count += 1;
        }
    }
    if count == 0 {
        kept_moves[0] = 33; // Tackle
        kept_pp[0] = 35;
    }
    for i in 0..4 {
        write_u16(&mut out, 0x5A + i * 2, kept_moves[i]);
        out[0x62 + i] = kept_pp[i];
        out[0x66 + i] = kept_up[i];
    }

    let chk = pk6_checksum(&out);
    write_u16(&mut out, 6, chk);
    out
}

// ---------------------------------------------------------------------------
// Gen 6 & Gen 7 Save PC Box I/O (PC Boxes ONLY — Party/Team is NEVER touched!)
// ---------------------------------------------------------------------------

struct SavePcLayout {
    pc_offset: usize,
    pc_data_len: usize,
    box_count: usize,
    block_entry_offset: usize,
    is_gen7: bool,
}

fn locate_pc_box_layout(save: &[u8]) -> Result<SavePcLayout, String> {
    let (pc_offset, pc_data_len, box_count, is_gen7) = match save.len() {
        SAV6AO_SIZE => (SAV6AO_PC_OFFSET, GEN6_PC_BOX_DATA_LEN, GEN6_BOX_COUNT, false),
        SAV6XY_SIZE => (SAV6XY_PC_OFFSET, GEN6_PC_BOX_DATA_LEN, GEN6_BOX_COUNT, false),
        SAV7SM_SIZE => (SAV7SM_PC_OFFSET, GEN7_PC_BOX_DATA_LEN, GEN7_BOX_COUNT, true),
        SAV7USUM_SIZE => (SAV7USUM_PC_OFFSET, GEN7_PC_BOX_DATA_LEN, GEN7_BOX_COUNT, true),
        other => {
            return Err(format!(
                "Unsupported save size: {other} bytes (expected ORAS, X/Y, Sun/Moon, or USUM)."
            ))
        }
    };
    let block_info = save.len() - 0x200;
    let calc_crc = if is_gen7 {
        crc16_invert(&save[pc_offset..pc_offset + pc_data_len])
    } else {
        crc16_ccitt(&save[pc_offset..pc_offset + pc_data_len])
    };

    // Locate the exact PC Box block descriptor by length and verify its CRC-16
    for idx in 0..64 {
        let entry = block_info + 0x14 + idx * 8;
        if entry + 8 > save.len() {
            break;
        }
        let blen = read_u32(save, entry) as usize;
        let stored_crc = read_u16(save, entry + 6);
        if blen == pc_data_len {
            if stored_crc != calc_crc {
                return Err("PC Box CRC-16 mismatch — refusing to modify save file.".to_owned());
            }
            return Ok(SavePcLayout {
                pc_offset,
                pc_data_len,
                box_count,
                block_entry_offset: entry,
                is_gen7,
            });
        }
    }
    Err("Could not locate PC Box block descriptor in save file.".to_owned())
}

/// Canonical Gen 1 internal species ID (0x00..=0xBE) to National Dex number (1..=151).
const GEN1_INTERNAL_TO_DEX: [u8; 191] = [
    // 0x00..=0x0F
    0, 112, 115, 32, 35, 21, 100, 34, 80, 2, 103, 108, 102, 88, 94, 29,
    // 0x10..=0x1F
    31, 104, 111, 131, 59, 151, 130, 90, 72, 92, 123, 120, 9, 127, 114, 0,
    // 0x20..=0x2F
    0, 58, 95, 22, 16, 79, 64, 75, 113, 67, 122, 106, 107, 24, 47, 54,
    // 0x30..=0x3F
    96, 42, 0, 128, 0, 0, 0, 83, 0, 48, 149, 0, 0, 0, 84, 60,
    // 0x40..=0x4F
    124, 146, 144, 145, 132, 52, 98, 0, 0, 0, 37, 38, 25, 26, 0, 0,
    // 0x50..=0x5F
    147, 148, 140, 141, 116, 117, 0, 0, 27, 28, 138, 139, 39, 40, 133, 136,
    // 0x60..=0x6F
    135, 134, 66, 41, 23, 46, 61, 62, 13, 14, 15, 0, 85, 57, 51, 49,
    // 0x70..=0x7F
    87, 0, 0, 10, 11, 12, 68, 0, 55, 97, 42, 150, 143, 129, 0, 0,
    // 0x80..=0x8F
    89, 0, 99, 91, 0, 101, 36, 110, 53, 105, 0, 93, 63, 65, 17, 18,
    // 0x90..=0x9F
    121, 1, 3, 73, 0, 118, 119, 0, 0, 0, 0, 77, 78, 19, 20, 33,
    // 0xA0..=0xAF
    30, 74, 137, 142, 0, 81, 0, 0, 4, 7, 5, 8, 6, 0, 0, 0,
    // 0xB0..=0xBE
    0, 43, 44, 45, 69, 70, 71, 0, 0, 0, 0, 0, 0, 0, 0,
];

fn gen1_internal_to_dex(internal: u8) -> u16 {
    GEN1_INTERNAL_TO_DEX
        .get(internal as usize)
        .copied()
        .unwrap_or(0) as u16
}

fn gen1_dex_to_internal(dex: u16) -> u8 {
    if dex == 0 || dex > 151 {
        return 0;
    }
    GEN1_INTERNAL_TO_DEX
        .iter()
        .position(|&d| d as u16 == dex)
        .unwrap_or(0) as u8
}

fn gen1_box_offset(box_idx: usize) -> usize {
    if box_idx < 6 {
        0x4000 + box_idx * GEN1_BOX_STRUCT_SIZE
    } else {
        0x6000 + (box_idx - 6) * GEN1_BOX_STRUCT_SIZE
    }
}

fn gen1_checksum(bytes: &[u8]) -> u8 {
    let mut sum = 0u8;
    for &b in &bytes[GEN1_CHECKSUM_START..=GEN1_CHECKSUM_END] {
        sum = sum.wrapping_add(b);
    }
    !sum
}

fn gen1_range_checksum(bytes: &[u8], start: usize, end_inclusive: usize) -> u8 {
    let mut sum: u8 = 0;
    for &b in &bytes[start..=end_inclusive] {
        sum = sum.wrapping_add(b);
    }
    !sum
}

fn gen1_encode_string(s: &str, out: &mut [u8]) {
    out.fill(0x50);
    let mut idx = 0usize;
    for ch in s.chars() {
        if idx + 1 >= out.len() {
            break;
        }
        let code = match ch {
            'A'..='Z' => 0x80 + (ch as u8 - b'A'),
            'a'..='z' => 0xA0 + (ch as u8 - b'a'),
            '0'..='9' => 0xF6 + (ch as u8 - b'0'),
            ' ' => 0x7F,
            '-' => 0xE3,
            '?' => 0xE6,
            '!' => 0xE7,
            '.' => 0xE8,
            'é' | 'è' | 'ê' | 'ë' => 0xBA,
            'É' | 'È' | 'Ê' | 'Ë' => 0x84,
            _ => 0x7F,
        };
        out[idx] = code;
        idx += 1;
    }
    if idx < out.len() {
        out[idx] = 0x50;
    }
}

fn gen1_decode_string(raw: &[u8]) -> String {
    let mut out = String::new();
    for &b in raw {
        if b == 0x50 || b == 0x00 {
            break;
        }
        let ch = match b {
            0x80..=0x99 => (b'A' + (b - 0x80)) as char,
            0xA0..=0xB9 => (b'a' + (b - 0xA0)) as char,
            0xF6..=0xFF => (b'0' + (b - 0xF6)) as char,
            0x7F => ' ',
            0xE3 => '-',
            0xE6 => '?',
            0xE7 => '!',
            0xE8 => '.',
            0xBA => 'é',
            _ => continue,
        };
        out.push(ch);
    }
    out.trim().to_owned()
}

fn gen1_write_box_at(
    bytes: &mut [u8],
    base: usize,
    box_slots: &[Option<[u8; PK6_STORED_SIZE]>],
) {
    let mut count = 0usize;
    bytes[base..base + GEN1_BOX_STRUCT_SIZE].fill(0);
    for i in 0..SLOTS_PER_BOX {
        if count >= GEN1_SLOTS_PER_BOX {
            break;
        }
        let Some(dec) = box_slots.get(i).and_then(|s| s.as_ref()) else {
            continue;
        };
        let dex = read_u16(dec, 0x08);
        let species_int = gen1_dex_to_internal(dex);
        if species_int == 0 {
            continue;
        }
        bytes[base + 1 + count] = species_int;
        let entry = base + 0x16 + count * GEN1_POKE_ENTRY_SIZE;
        bytes[entry] = species_int;
        // Non-zero HP so the Pokémon is healthy when withdrawn in-game
        let hp = ((dec[0xDD].max(1) as u16) * 2 + 20).to_be_bytes();
        bytes[entry + 1] = hp[0];
        bytes[entry + 2] = hp[1];
        let level = dec[0xDD].max(1);
        bytes[entry + 3] = level;
        bytes[entry + 4] = 0; // Status: healthy
        let mv1 = (read_u16(dec, 0x5A) & 0xFF) as u8;
        let mv2 = (read_u16(dec, 0x5C) & 0xFF) as u8;
        let mv3 = (read_u16(dec, 0x5E) & 0xFF) as u8;
        let mv4 = (read_u16(dec, 0x60) & 0xFF) as u8;
        bytes[entry + 8] = mv1;
        bytes[entry + 9] = mv2;
        bytes[entry + 10] = mv3;
        bytes[entry + 11] = mv4;
        let ot_id = read_u16(dec, 0x0C).to_be_bytes();
        bytes[entry + 0x0C] = ot_id[0];
        bytes[entry + 0x0D] = ot_id[1];
        let exp = u32::from_le_bytes([dec[0x10], dec[0x11], dec[0x12], dec[0x13]]);
        bytes[entry + 0x0E] = ((exp >> 16) & 0xFF) as u8;
        bytes[entry + 0x0F] = ((exp >> 8) & 0xFF) as u8;
        bytes[entry + 0x10] = (exp & 0xFF) as u8;
        // DVs (high stats)
        bytes[entry + 0x1B] = 0xEE;
        bytes[entry + 0x1C] = 0xEE;
        // Move PP
        bytes[entry + 0x1D] = if mv1 != 0 { 15 } else { 0 };
        bytes[entry + 0x1E] = if mv2 != 0 { 15 } else { 0 };
        bytes[entry + 0x1F] = if mv3 != 0 { 15 } else { 0 };
        bytes[entry + 0x20] = if mv4 != 0 { 15 } else { 0 };

        // OT Name (11 bytes at base + 0x2AA + count * 11)
        let ot_off = base + 0x2AA + count * 11;
        gen1_encode_string("LOUKA", &mut bytes[ot_off..ot_off + 11]);

        // Nickname (11 bytes at base + 0x386 + count * 11)
        let summary = summarize_pk6(dec);
        let nick_off = base + 0x386 + count * 11;
        let nick_upper = summary.nickname.to_uppercase();
        gen1_encode_string(&nick_upper, &mut bytes[nick_off..nick_off + 11]);

        count += 1;
    }
    bytes[base] = count as u8;
    bytes[base + 1 + count] = 0xFF;
}

pub fn read_gen1_pc_boxes(save_path: &Path) -> Result<Vec<Option<[u8; PK6_STORED_SIZE]>>, String> {
    let bytes = fs::read(save_path).map_err(|e| format!("Failed reading GB save: {e}"))?;
    if bytes.len() < GEN1_SAV_SIZE {
        return Err("Invalid Game Boy .sav file (expected 32 KiB).".to_owned());
    }
    let cur_box = (bytes[GEN1_CUR_BOX_ADDR] & 0x7F) as usize;
    let mut slots = vec![None; GEN1_BOX_COUNT * SLOTS_PER_BOX];
    for b in 0..GEN1_BOX_COUNT {
        // In Gen 1, the currently active PC box lives in SRAM Bank 1 at 0x30C0,
        // NOT in SRAM Bank 2/3 until the player switches boxes in-game.
        let base = if b == cur_box {
            GEN1_ACTIVE_BOX_ADDR
        } else {
            gen1_box_offset(b)
        };
        let count = (bytes[base] as usize).min(GEN1_SLOTS_PER_BOX);
        for i in 0..count {
            let species_int = bytes[base + 1 + i];
            let dex = gen1_internal_to_dex(species_int);
            if dex == 0 {
                continue;
            }
            let entry = base + 0x16 + i * GEN1_POKE_ENTRY_SIZE;
            let level = bytes[entry + 3].max(1);
            let ot_id = u16::from_be_bytes([bytes[entry + 0x0C], bytes[entry + 0x0D]]);
            let exp = ((bytes[entry + 0x0E] as u32) << 16)
                | ((bytes[entry + 0x0F] as u32) << 8)
                | bytes[entry + 0x10] as u32;
            let mv1 = bytes[entry + 8] as u16;
            let mv2 = bytes[entry + 9] as u16;
            let mv3 = bytes[entry + 10] as u16;
            let mv4 = bytes[entry + 11] as u16;

            let mut dec = [0u8; PK6_STORED_SIZE];
            write_u16(&mut dec, 0x08, dex);
            write_u16(&mut dec, 0x0C, ot_id);
            dec[0x10..0x14].copy_from_slice(&exp.to_le_bytes());
            write_u16(&mut dec, 0x5A, mv1);
            write_u16(&mut dec, 0x5C, mv2);
            write_u16(&mut dec, 0x5E, mv3);
            write_u16(&mut dec, 0x60, mv4);
            let nick_off = base + 0x386 + i * 11;
            let nick = gen1_decode_string(&bytes[nick_off..nick_off + 11]);
            for (ci, u) in nick.encode_utf16().take(11).enumerate() {
                write_u16(&mut dec, 0x40 + ci * 2, u);
            }
            let ot_off = base + 0x2AA + i * 11;
            let ot = gen1_decode_string(&bytes[ot_off..ot_off + 11]);
            for (ci, u) in ot.encode_utf16().take(11).enumerate() {
                write_u16(&mut dec, 0xB0 + ci * 2, u);
            }
            // Convert Gen 1 DVs (0..15) into PK6 IVs (0..31)
            let dv_hi = bytes[entry + 0x1B];
            let dv_lo = bytes[entry + 0x1C];
            let dv_atk = ((dv_hi >> 4) & 0x0F) as u32;
            let dv_def = (dv_hi & 0x0F) as u32;
            let dv_spe = ((dv_lo >> 4) & 0x0F) as u32;
            let dv_spc = (dv_lo & 0x0F) as u32;
            let dv_hp = ((dv_atk & 1) << 3) | ((dv_def & 1) << 2) | ((dv_spe & 1) << 1) | (dv_spc & 1);
            let iv32 = ((dv_hp * 2 + 1) & 0x1F)
                | (((dv_atk * 2 + 1) & 0x1F) << 5)
                | (((dv_def * 2 + 1) & 0x1F) << 10)
                | (((dv_spe * 2 + 1) & 0x1F) << 15)
                | (((dv_spc * 2 + 1) & 0x1F) << 20)
                | (((dv_spc * 2 + 1) & 0x1F) << 25);
            dec[0x74..0x78].copy_from_slice(&iv32.to_le_bytes());
            dec[0xDD] = level; // Met level (stored PK6 is 232 bytes)
            dec[0xDF] = 35;    // Virtual Console / GB origin marker
            dec[0xDC] = 4;     // Poké Ball
            let csum = pk6_checksum(&dec);
            write_u16(&mut dec, 0x06, csum);
            slots[b * SLOTS_PER_BOX + i] = Some(dec);
        }
    }
    Ok(slots)
}

pub fn write_gen1_pc_boxes(
    save_path: &Path,
    slots: &[Option<[u8; PK6_STORED_SIZE]>],
) -> Result<(), String> {
    let mut bytes = fs::read(save_path).map_err(|e| format!("Failed reading GB save: {e}"))?;
    if bytes.len() < GEN1_SAV_SIZE {
        return Err("Invalid Game Boy .sav file (expected 32 KiB).".to_owned());
    }
    let cur_box = (bytes[GEN1_CUR_BOX_ADDR] & 0x7F) as usize;
    for b in 0..GEN1_BOX_COUNT {
        let start = b * SLOTS_PER_BOX;
        let end = (start + SLOTS_PER_BOX).min(slots.len());
        let slice = if start < slots.len() { &slots[start..end] } else { &[] };
        let bank_base = gen1_box_offset(b);
        gen1_write_box_at(&mut bytes, bank_base, slice);
        if b == cur_box {
            gen1_write_box_at(&mut bytes, GEN1_ACTIVE_BOX_ADDR, slice);
        }
    }
    // Recompute Bank 1 main checksum (covers 0x2598..=0x3522 including active box 0x30C0)
    bytes[GEN1_CHECKSUM_ADDR] = gen1_checksum(&bytes);
    // Recompute Bank 2 (Boxes 1..6) individual & all-bank checksums
    for b in 0..6 {
        let base = 0x4000 + b * GEN1_BOX_STRUCT_SIZE;
        bytes[0x5A4D + b] = gen1_range_checksum(&bytes, base, base + GEN1_BOX_STRUCT_SIZE - 1);
    }
    bytes[0x5A4C] = gen1_range_checksum(&bytes, 0x4000, 0x5A4B);
    // Recompute Bank 3 (Boxes 7..12) individual & all-bank checksums
    for b in 0..6 {
        let base = 0x6000 + b * GEN1_BOX_STRUCT_SIZE;
        bytes[0x7A4D + b] = gen1_range_checksum(&bytes, base, base + GEN1_BOX_STRUCT_SIZE - 1);
    }
    bytes[0x7A4C] = gen1_range_checksum(&bytes, 0x6000, 0x7A4B);

    let backup = save_path.with_extension("bank.bak");
    if !backup.exists() {
        let _ = fs::copy(save_path, &backup);
    }
    let tmp = save_path.with_extension("sav.tmp");
    fs::write(&tmp, &bytes).map_err(|e| format!("Failed writing GB temp save: {e}"))?;
    fs::rename(&tmp, save_path).map_err(|e| format!("Failed replacing GB save: {e}"))?;
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GbSaveKind {
    Gen1,
    Gen2GoldSilver,
    Gen2Crystal,
}

fn detect_gb_save_kind(save_path: &Path, bytes: &[u8]) -> GbSaveKind {
    let s = save_path.to_string_lossy().to_ascii_uppercase();
    if s.contains("FFFF000200000003") {
        return GbSaveKind::Gen2Crystal;
    }
    if s.contains("FFFF000200000001") || s.contains("FFFF000200000002") {
        return GbSaveKind::Gen2GoldSilver;
    }
    if s.contains("FFFF00010000000") {
        return GbSaveKind::Gen1;
    }
    if bytes.len() >= GEN1_SAV_SIZE {
        // Check Gold/Silver checksum (0x2009..=0x2D68 -> u16 LE at 0x2D69)
        let gs_calc: u16 = bytes[0x2009..=0x2D68]
            .iter()
            .fold(0u16, |acc, &b| acc.wrapping_add(b as u16));
        let gs_stored = u16::from_le_bytes([bytes[0x2D69], bytes[0x2D6A]]);
        if gs_calc == gs_stored {
            return GbSaveKind::Gen2GoldSilver;
        }
        // Check Crystal checksum (0x2009..=0x2B82 -> u16 LE at 0x2D0D)
        let cr_calc: u16 = bytes[0x2009..=0x2B82]
            .iter()
            .fold(0u16, |acc, &b| acc.wrapping_add(b as u16));
        let cr_stored = u16::from_le_bytes([bytes[0x2D0D], bytes[0x2D0E]]);
        if cr_calc == cr_stored {
            return GbSaveKind::Gen2Crystal;
        }
    }
    GbSaveKind::Gen1
}

fn gen2_box_offset(box_idx: usize) -> usize {
    if box_idx < 7 {
        0x4000 + box_idx * GEN2_BOX_STRUCT_SIZE
    } else {
        0x6000 + (box_idx - 7) * GEN2_BOX_STRUCT_SIZE
    }
}

fn gen2_write_box_at(
    bytes: &mut [u8],
    base: usize,
    box_slots: &[Option<[u8; PK6_STORED_SIZE]>],
) {
    let mut count = 0usize;
    bytes[base..base + GEN2_BOX_STRUCT_SIZE].fill(0);
    for i in 0..SLOTS_PER_BOX {
        if count >= GEN2_SLOTS_PER_BOX {
            break;
        }
        let Some(dec) = box_slots.get(i).and_then(|s| s.as_ref()) else {
            continue;
        };
        let dex = read_u16(dec, 0x08);
        if dex == 0 || dex > 251 {
            continue;
        }
        let sp = dex as u8;
        bytes[base + 1 + count] = sp;
        let entry = base + 0x16 + count * GEN2_POKE_ENTRY_SIZE;
        bytes[entry] = sp;
        bytes[entry + 1] = 0; // Held item (safe default)
        let mv1 = (read_u16(dec, 0x5A).min(251)) as u8;
        let mv2 = (read_u16(dec, 0x5C).min(251)) as u8;
        let mv3 = (read_u16(dec, 0x5E).min(251)) as u8;
        let mv4 = (read_u16(dec, 0x60).min(251)) as u8;
        bytes[entry + 2] = mv1;
        bytes[entry + 3] = mv2;
        bytes[entry + 4] = mv3;
        bytes[entry + 5] = mv4;
        let ot_id = read_u16(dec, 0x0C).to_be_bytes();
        bytes[entry + 6] = ot_id[0];
        bytes[entry + 7] = ot_id[1];
        let exp = u32::from_le_bytes([dec[0x10], dec[0x11], dec[0x12], dec[0x13]]);
        bytes[entry + 8] = ((exp >> 16) & 0xFF) as u8;
        bytes[entry + 9] = ((exp >> 8) & 0xFF) as u8;
        bytes[entry + 10] = (exp & 0xFF) as u8;

        // DVs: preserve shiny flag in Gen 2 if PK6 is shiny!
        let sum = summarize_pk6(dec);
        if sum.is_shiny {
            bytes[entry + 0x15] = 0xAA; // Atk=10 (bit1=1), Def=10
            bytes[entry + 0x16] = 0xAA; // Spe=10, Spc=10
        } else {
            bytes[entry + 0x15] = 0xEE;
            bytes[entry + 0x16] = 0xEE;
        }
        bytes[entry + 0x17] = if mv1 != 0 { 15 } else { 0 };
        bytes[entry + 0x18] = if mv2 != 0 { 15 } else { 0 };
        bytes[entry + 0x19] = if mv3 != 0 { 15 } else { 0 };
        bytes[entry + 0x1A] = if mv4 != 0 { 15 } else { 0 };
        bytes[entry + 0x1B] = 70; // Friendship
        bytes[entry + 0x1F] = sum.level.clamp(1, 100);

        let ot_off = base + 0x296 + count * 11;
        let ot_src = if sum.ot_name.is_empty() { "LOUKA" } else { sum.ot_name.as_str() };
        gen1_encode_string(&ot_src.to_uppercase(), &mut bytes[ot_off..ot_off + 11]);

        let nick_off = base + 0x372 + count * 11;
        gen1_encode_string(&sum.nickname.to_uppercase(), &mut bytes[nick_off..nick_off + 11]);

        count += 1;
    }
    bytes[base] = count as u8;
    bytes[base + 1 + count] = 0xFF;
}

pub fn read_gen2_pc_boxes(
    save_path: &Path,
    is_crystal: bool,
) -> Result<Vec<Option<[u8; PK6_STORED_SIZE]>>, String> {
    let bytes = fs::read(save_path).map_err(|e| format!("Failed reading GBC save: {e}"))?;
    if bytes.len() < GEN1_SAV_SIZE {
        return Err("Invalid Game Boy Color .sav file (expected 32 KiB).".to_owned());
    }
    let (cur_addr, active_addr) = if is_crystal {
        (GEN2_CRYSTAL_CUR_BOX_ADDR, GEN2_CRYSTAL_ACTIVE_BOX_ADDR)
    } else {
        (GEN2_GS_CUR_BOX_ADDR, GEN2_GS_ACTIVE_BOX_ADDR)
    };
    let cur_box = (bytes[cur_addr] as usize).min(GEN2_BOX_COUNT - 1);
    let mut slots = vec![None; GEN2_BOX_COUNT * SLOTS_PER_BOX];
    for b in 0..GEN2_BOX_COUNT {
        let base = if b == cur_box { active_addr } else { gen2_box_offset(b) };
        let count = (bytes[base] as usize).min(GEN2_SLOTS_PER_BOX);
        for i in 0..count {
            let dex = bytes[base + 1 + i] as u16;
            if dex == 0 || dex > 251 {
                continue;
            }
            let entry = base + 0x16 + i * GEN2_POKE_ENTRY_SIZE;
            let mv1 = bytes[entry + 2] as u16;
            let mv2 = bytes[entry + 3] as u16;
            let mv3 = bytes[entry + 4] as u16;
            let mv4 = bytes[entry + 5] as u16;
            let ot_id = u16::from_be_bytes([bytes[entry + 6], bytes[entry + 7]]);
            let exp = ((bytes[entry + 8] as u32) << 16)
                | ((bytes[entry + 9] as u32) << 8)
                | bytes[entry + 10] as u32;
            let dv_hi = bytes[entry + 0x15];
            let dv_lo = bytes[entry + 0x16];
            let dv_atk = ((dv_hi >> 4) & 0x0F) as u32;
            let dv_def = (dv_hi & 0x0F) as u32;
            let dv_spe = ((dv_lo >> 4) & 0x0F) as u32;
            let dv_spc = (dv_lo & 0x0F) as u32;
            let dv_hp = ((dv_atk & 1) << 3) | ((dv_def & 1) << 2) | ((dv_spe & 1) << 1) | (dv_spc & 1);
            let is_shiny = dv_def == 10 && dv_spe == 10 && dv_spc == 10 && (dv_atk & 2) != 0;
            let level = bytes[entry + 0x1F].clamp(1, 100);

            let mut dec = [0u8; PK6_STORED_SIZE];
            let sid: u16 = 0;
            let pid: u32 = if is_shiny {
                let hi = 0xA200u32;
                let lo = hi ^ (ot_id as u32);
                (hi << 16) | lo
            } else {
                let hi = 0x2200u32;
                let lo = (hi ^ (ot_id as u32) ^ 0x1234) & 0xFFFF;
                (hi << 16) | lo
            };
            dec[0x00..0x04].copy_from_slice(&pid.to_le_bytes());
            write_u16(&mut dec, 0x08, dex);
            write_u16(&mut dec, 0x0C, ot_id);
            write_u16(&mut dec, 0x0E, sid);
            dec[0x10..0x14].copy_from_slice(&exp.to_le_bytes());
            dec[0x18..0x1C].copy_from_slice(&pid.to_le_bytes());
            dec[0x1C] = (exp % 25) as u8;
            write_u16(&mut dec, 0x5A, mv1);
            write_u16(&mut dec, 0x5C, mv2);
            write_u16(&mut dec, 0x5E, mv3);
            write_u16(&mut dec, 0x60, mv4);
            let iv32 = ((dv_hp * 2 + 1) & 0x1F)
                | (((dv_atk * 2 + 1) & 0x1F) << 5)
                | (((dv_def * 2 + 1) & 0x1F) << 10)
                | (((dv_spe * 2 + 1) & 0x1F) << 15)
                | (((dv_spc * 2 + 1) & 0x1F) << 20)
                | (((dv_spc * 2 + 1) & 0x1F) << 25);
            dec[0x74..0x78].copy_from_slice(&iv32.to_le_bytes());

            let nick_off = base + 0x372 + i * 11;
            let nick = gen1_decode_string(&bytes[nick_off..nick_off + 11]);
            for (ci, u) in nick.encode_utf16().take(11).enumerate() {
                write_u16(&mut dec, 0x40 + ci * 2, u);
            }
            let ot_off = base + 0x296 + i * 11;
            let ot = gen1_decode_string(&bytes[ot_off..ot_off + 11]);
            for (ci, u) in ot.encode_utf16().take(11).enumerate() {
                write_u16(&mut dec, 0xB0 + ci * 2, u);
            }
            dec[0xDD] = level;
            dec[0xDF] = 36; // Game Boy Color (Gen 2) origin marker
            dec[0xDC] = 4;  // Poké Ball
            let csum = pk6_checksum(&dec);
            write_u16(&mut dec, 0x06, csum);
            slots[b * SLOTS_PER_BOX + i] = Some(dec);
        }
    }
    Ok(slots)
}

pub fn write_gen2_pc_boxes(
    save_path: &Path,
    is_crystal: bool,
    slots: &[Option<[u8; PK6_STORED_SIZE]>],
) -> Result<(), String> {
    let mut bytes = fs::read(save_path).map_err(|e| format!("Failed reading GBC save: {e}"))?;
    if bytes.len() < GEN1_SAV_SIZE {
        return Err("Invalid Game Boy Color .sav file (expected 32 KiB).".to_owned());
    }
    let (cur_addr, active_addr) = if is_crystal {
        (GEN2_CRYSTAL_CUR_BOX_ADDR, GEN2_CRYSTAL_ACTIVE_BOX_ADDR)
    } else {
        (GEN2_GS_CUR_BOX_ADDR, GEN2_GS_ACTIVE_BOX_ADDR)
    };
    let cur_box = (bytes[cur_addr] as usize).min(GEN2_BOX_COUNT - 1);
    for b in 0..GEN2_BOX_COUNT {
        let start = b * SLOTS_PER_BOX;
        let end = (start + SLOTS_PER_BOX).min(slots.len());
        let slice = if start < slots.len() { &slots[start..end] } else { &[] };
        gen2_write_box_at(&mut bytes, gen2_box_offset(b), slice);
        if b == cur_box {
            gen2_write_box_at(&mut bytes, active_addr, slice);
        }
    }

    let backup = save_path.with_extension("bank.bak");
    if !backup.exists() {
        let _ = fs::copy(save_path, &backup);
    }
    let tmp = save_path.with_extension("sav.tmp");
    fs::write(&tmp, &bytes).map_err(|e| format!("Failed writing GBC temp save: {e}"))?;
    fs::rename(&tmp, save_path).map_err(|e| format!("Failed replacing GBC save: {e}"))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Gen 3 (GBA: Ruby, Sapphire, FireRed, LeafGreen, Emerald) 128 KB .sav & PK3 Engine
// ---------------------------------------------------------------------------

/// Gen 3 (`PK3`) 48-byte substructure permutation table indexed by `PID % 24` (`GAEM..MEAG`).
/// Each entry maps physical slot `0..4` -> logical substructure (`0=Growth, 1=Attacks, 2=EVs, 3=Misc`).
/// NOTE: Gen 3's permutation order differs from Gen 4–7's `BLOCK_POS` table!
const GEN3_BLOCK_ORDER: [[usize; 4]; 24] = [
    [0, 1, 2, 3], [0, 1, 3, 2], [0, 2, 1, 3], [0, 2, 3, 1], [0, 3, 1, 2], [0, 3, 2, 1],
    [1, 0, 2, 3], [1, 0, 3, 2], [1, 2, 0, 3], [1, 2, 3, 0], [1, 3, 0, 2], [1, 3, 2, 0],
    [2, 0, 1, 3], [2, 0, 3, 1], [2, 1, 0, 3], [2, 1, 3, 0], [2, 3, 0, 1], [2, 3, 1, 0],
    [3, 0, 1, 2], [3, 0, 2, 1], [3, 1, 0, 2], [3, 1, 2, 0], [3, 2, 0, 1], [3, 2, 1, 0],
];

/// Maps Gen 3 internal Hoenn species indices (277..=411) to National Dex IDs (252..=386).
const GEN3_HOENN_TO_NAT: [u16; 135] = [
    252, 253, 254, 255, 256, 257, 258, 259, 260, 261, 262, 263, 264, 265, 266, 267, 268, 269,
    270, 271, 272, 273, 274, 275, 290, 291, 292, 276, 277, 285, 286, 327, 278, 279, 283, 284,
    320, 321, 300, 301, 352, 343, 344, 299, 324, 302, 339, 340, 370, 341, 342, 349, 350, 318,
    319, 328, 329, 330, 296, 297, 309, 310, 322, 323, 363, 364, 365, 331, 332, 361, 362, 337,
    338, 298, 325, 326, 311, 312, 303, 307, 308, 333, 334, 360, 355, 356, 315, 287, 288, 289,
    316, 317, 357, 293, 294, 295, 366, 367, 368, 359, 353, 354, 336, 335, 369, 304, 305, 306,
    351, 313, 314, 345, 346, 347, 348, 280, 281, 282, 371, 372, 373, 374, 375, 376, 377, 378,
    379, 382, 383, 384, 380, 381, 385, 386, 358,
];

fn gen3_internal_to_national(internal: u16) -> u16 {
    if (1..=251).contains(&internal) {
        internal
    } else if (277..=411).contains(&internal) {
        GEN3_HOENN_TO_NAT[(internal - 277) as usize]
    } else {
        0
    }
}

fn national_to_gen3_internal(nat: u16) -> u16 {
    if (1..=251).contains(&nat) {
        nat
    } else if (252..=386).contains(&nat) {
        GEN3_HOENN_TO_NAT
            .iter()
            .position(|&n| n == nat)
            .map(|idx| (277 + idx) as u16)
            .unwrap_or(0)
    } else {
        0
    }
}

fn gen3_decode_str(bytes: &[u8]) -> String {
    let mut s = String::new();
    for &b in bytes {
        if b == 0xFF {
            break;
        }
        let ch = match b {
            0x00 => ' ',
            0xA1..=0xAA => (b'0' + (b - 0xA1)) as char,
            0xBB..=0xD4 => (b'A' + (b - 0xBB)) as char,
            0xD5..=0xEE => (b'a' + (b - 0xD5)) as char,
            0xAB => '!',
            0xAC => '?',
            0xAD => '.',
            0xAE => '-',
            0xB8 => ',',
            0xB4 => '\'',
            _ => ' ',
        };
        s.push(ch);
    }
    s.trim().to_owned()
}

fn gen3_encode_str(s: &str, out: &mut [u8]) {
    out.fill(0xFF);
    for (i, ch) in s.chars().take(out.len()).enumerate() {
        out[i] = match ch {
            ' ' => 0x00,
            '0'..='9' => 0xA1 + (ch as u8 - b'0'),
            'A'..='Z' => 0xBB + (ch as u8 - b'A'),
            'a'..='z' => 0xD5 + (ch as u8 - b'a'),
            '!' => 0xAB,
            '?' => 0xAC,
            '.' => 0xAD,
            '-' => 0xAE,
            ',' => 0xB8,
            '\'' => 0xB4,
            _ => 0x00,
        };
    }
}

fn gen3_section_data_len(section_id: u16) -> usize {
    match section_id {
        0 => 3884,
        1..=12 => 3968,
        13 => 2000,
        _ => 3968,
    }
}

fn gen3_section_checksum(sec: &[u8], data_len: usize) -> u16 {
    let mut sum: u32 = 0;
    let mut off = 0;
    while off + 4 <= data_len {
        let w = u32::from_le_bytes([sec[off], sec[off + 1], sec[off + 2], sec[off + 3]]);
        sum = sum.wrapping_add(w);
        off += 4;
    }
    ((sum & 0xFFFF).wrapping_add(sum >> 16)) as u16
}

/// Finds the active Gen 3 save slot (`0` for `0x00000`, `1` for `0x0E000`) and maps
/// section IDs `0..=13` to their physical byte offsets inside `bytes`.
fn locate_gen3_active_sections(bytes: &[u8]) -> Result<[usize; GEN3_SLOT_SECTIONS], String> {
    const GEN3_MIN_SAV_SIZE: usize = GEN3_SAV_SIZE - 0x4000;
    if bytes.len() < GEN3_MIN_SAV_SIZE {
        return Err("GBA save file is smaller than 112 KB (expected 128 KB Flash .sav).".to_owned());
    }
    let mut best_slot: Option<(u32, [usize; GEN3_SLOT_SECTIONS])> = None;
    for slot in 0..2 {
        let base = slot * GEN3_SLOT_SECTIONS * GEN3_SECTION_SIZE;
        let mut map = [usize::MAX; GEN3_SLOT_SECTIONS];
        let mut valid_pc_secs = 0usize;
        let mut max_idx = 0u32;
        for s in 0..GEN3_SLOT_SECTIONS {
            let off = base + s * GEN3_SECTION_SIZE;
            let sig = read_u32(bytes, off + 0xFF8);
            if sig != GEN3_SIGNATURE {
                continue;
            }
            let sec_id = read_u16(bytes, off + 0xFF4) as usize;
            let save_idx = read_u32(bytes, off + 0xFFC);
            if sec_id < GEN3_SLOT_SECTIONS {
                map[sec_id] = off;
                if (5..=13).contains(&sec_id) {
                    valid_pc_secs += 1;
                }
                if save_idx >= max_idx {
                    max_idx = save_idx;
                }
            }
        }
        if valid_pc_secs == 9 {
            let take = match best_slot {
                None => true,
                Some((prev_idx, _)) => max_idx >= prev_idx,
            };
            if take {
                best_slot = Some((max_idx, map));
            }
        }
    }
    best_slot
        .map(|(_, m)| m)
        .ok_or_else(|| "No valid Gen 3 PC Box sections found in GBA .sav file.".to_owned())
}

fn gen3_estimate_level(exp: u32) -> u8 {
    let mut lvl = 1u8;
    for l in 2..=100u32 {
        if l * l * l <= exp {
            lvl = l as u8;
        } else {
            break;
        }
    }
    lvl
}

fn gen3_read_utf16(buf: &[u8], off: usize, max_chars: usize) -> String {
    let mut u16s = Vec::with_capacity(max_chars);
    for i in 0..max_chars {
        let ch = read_u16(buf, off + i * 2);
        if ch == 0 {
            break;
        }
        u16s.push(ch);
    }
    String::from_utf16_lossy(&u16s).trim().to_owned()
}

fn gen3_write_utf16(buf: &mut [u8], off: usize, max_chars: usize, s: &str) {
    for i in 0..max_chars {
        write_u16(buf, off + i * 2, 0);
    }
    for (i, ch) in s.encode_utf16().take(max_chars.saturating_sub(1)).enumerate() {
        write_u16(buf, off + i * 2, ch);
    }
}

fn pk3_to_pk6(raw: &[u8; GEN3_PK3_BOX_SIZE]) -> Option<[u8; PK6_STORED_SIZE]> {
    let pid = read_u32(raw, 0x00);
    let otid = read_u32(raw, 0x04);
    let flags = raw[0x13];
    if (pid == 0 && otid == 0) || (flags & 0x02) == 0 {
        return None;
    }

    let key = pid ^ otid;
    let mut dec48 = [0u8; 48];
    for i in 0..12 {
        let w = read_u32(raw, 0x20 + i * 4) ^ key;
        dec48[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
    }

    // Verify 16-bit PK3 checksum
    let stored_csum = read_u16(raw, 0x1C);
    let mut calc_csum = 0u16;
    for i in 0..24 {
        calc_csum = calc_csum.wrapping_add(u16::from_le_bytes([dec48[i * 2], dec48[i * 2 + 1]]));
    }
    if calc_csum != stored_csum {
        return None;
    }

    let order = GEN3_BLOCK_ORDER[(pid % 24) as usize];
    let mut sub = [[0u8; 12]; 4];
    for (phys_pos, &sub_kind) in order.iter().enumerate() {
        sub[sub_kind].copy_from_slice(&dec48[phys_pos * 12..(phys_pos + 1) * 12]);
    }

    let g = &sub[0];
    let a = &sub[1];
    let e = &sub[2];
    let m = &sub[3];

    let internal_species = read_u16(g, 0);
    let species = gen3_internal_to_national(internal_species);
    if species == 0 || species > 386 {
        return None;
    }
    let exp = read_u32(g, 4);
    let friendship = g[9];

    let mut pk6 = [0u8; PK6_STORED_SIZE];
    pk6[0x00..0x04].copy_from_slice(&pid.to_le_bytes());
    write_u16(&mut pk6, 0x08, species);
    write_u16(&mut pk6, 0x0C, (otid & 0xFFFF) as u16);
    write_u16(&mut pk6, 0x0E, ((otid >> 16) & 0xFFFF) as u16);
    pk6[0x10..0x14].copy_from_slice(&exp.to_le_bytes());
    pk6[0x18..0x1C].copy_from_slice(&pid.to_le_bytes());
    pk6[0x1C] = (pid % 25) as u8;
    pk6[0x1E] = e[0]; // EV HP
    pk6[0x1F] = e[1]; // EV Atk
    pk6[0x20] = e[2]; // EV Def
    pk6[0x21] = e[3]; // EV Spe
    pk6[0x22] = e[4]; // EV SpA
    pk6[0x23] = e[5]; // EV SpD
    pk6[0xCA] = friendship;
    pk6[0xDC] = 4; // Poké Ball
    pk6[0xDD] = gen3_estimate_level(exp);
    pk6[0xDF] = 3; // Origin game (Ruby/Hoenn)
    pk6[0xE3] = raw[0x12].clamp(1, 7);

    // Moves & PP
    for i in 0..4 {
        let mv = read_u16(a, i * 2);
        write_u16(&mut pk6, 0x5A + i * 2, mv);
        pk6[0x62 + i] = a[8 + i];
    }

    // IVs (same 30-bit packing: HP/Atk/Def/Spe/SpA/SpD + egg bit 30!)
    let iv32 = read_u32(m, 4);
    pk6[0x74..0x78].copy_from_slice(&(iv32 & 0x7FFF_FFFF).to_le_bytes());

    // Nickname & OT
    let nick = gen3_decode_str(&raw[0x08..0x12]);
    let nick_final = if nick.is_empty() {
        format!("POKEMON #{species:03}")
    } else {
        nick
    };
    gen3_write_utf16(&mut pk6, 0x40, 12, &nick_final);
    let ot = gen3_decode_str(&raw[0x14..0x1B]);
    gen3_write_utf16(&mut pk6, 0xB0, 12, if ot.is_empty() { "TRAINER" } else { &ot });

    let csum = pk6_checksum(&pk6);
    write_u16(&mut pk6, 0x06, csum);
    Some(pk6)
}

fn pk6_to_pk3(pk6: &[u8; PK6_STORED_SIZE]) -> Result<[u8; GEN3_PK3_BOX_SIZE], String> {
    let nat_species = read_u16(pk6, 0x08);
    let internal_species = national_to_gen3_internal(nat_species);
    if internal_species == 0 {
        return Err(format!(
            "Species #{nat_species} is not supported in Gen 3 GBA games (only #001–#386)."
        ));
    }

    let mut pid = read_u32(pk6, 0x18);
    if pid == 0 {
        pid = read_u32(pk6, 0x00);
    }
    if pid == 0 {
        pid = 0x1234_5678 ^ ((nat_species as u32) << 8);
    }
    let tid = read_u16(pk6, 0x0C) as u32;
    let sid = read_u16(pk6, 0x0E) as u32;
    let otid = tid | (sid << 16);

    let mut raw = [0u8; GEN3_PK3_BOX_SIZE];
    raw[0x00..0x04].copy_from_slice(&pid.to_le_bytes());
    raw[0x04..0x08].copy_from_slice(&otid.to_le_bytes());

    let nick = gen3_read_utf16(pk6, 0x40, 12);
    let nick_clean = if nick.is_empty() {
        format!("PKMN{nat_species:03}")
    } else {
        nick
    };
    gen3_encode_str(&nick_clean, &mut raw[0x08..0x12]);

    let lang = pk6[0xE3];
    raw[0x12] = if (1..=7).contains(&lang) { lang } else { 2 }; // EN default
    raw[0x13] = 0x02; // has_species flag

    let ot = gen3_read_utf16(pk6, 0xB0, 12);
    gen3_encode_str(if ot.is_empty() { "BLUEORB" } else { &ot }, &mut raw[0x14..0x1B]);

    let mut sub = [[0u8; 12]; 4];
    // Growth (0)
    sub[0][0..2].copy_from_slice(&internal_species.to_le_bytes());
    sub[0][2..4].copy_from_slice(&0u16.to_le_bytes()); // Clear held item to avoid cross-gen item ID mismatch
    let exp = read_u32(pk6, 0x10).max((pk6[0xDD].max(1) as u32).pow(3));
    sub[0][4..8].copy_from_slice(&exp.to_le_bytes());
    sub[0][9] = pk6[0xCA]; // Friendship

    // Attacks (1) — filter to Gen 3 moves (<= 354)
    let mut move_count = 0usize;
    for i in 0..4 {
        let mv = read_u16(pk6, 0x5A + i * 2);
        if mv > 0 && mv <= 354 {
            sub[1][move_count * 2..move_count * 2 + 2].copy_from_slice(&mv.to_le_bytes());
            sub[1][8 + move_count] = pk6[0x62 + i].max(5);
            move_count += 1;
        }
    }
    if move_count == 0 {
        // Fallback to Tackle (33) so the Pokémon is always legal in battle
        sub[1][0..2].copy_from_slice(&33u16.to_le_bytes());
        sub[1][8] = 35;
    }

    // EVs (2)
    sub[2][0] = pk6[0x1E];
    sub[2][1] = pk6[0x1F];
    sub[2][2] = pk6[0x20];
    sub[2][3] = pk6[0x21];
    sub[2][4] = pk6[0x22];
    sub[2][5] = pk6[0x23];

    // Misc (3)
    let met_lvl = (pk6[0xDD].clamp(1, 100) as u16) & 0x7F;
    let origins: u16 = met_lvl | (3 << 7) | (4 << 11); // Ruby origin + Poké Ball
    sub[3][2..4].copy_from_slice(&origins.to_le_bytes());
    let iv32 = read_u32(pk6, 0x74) & 0x3FFF_FFFF;
    sub[3][4..8].copy_from_slice(&iv32.to_le_bytes());

    // Shuffle into 48 bytes according to Gen 3 PID % 24 (GAEM..MEAG)
    let order = GEN3_BLOCK_ORDER[(pid % 24) as usize];
    let mut dec48 = [0u8; 48];
    for (phys_pos, &sub_kind) in order.iter().enumerate() {
        dec48[phys_pos * 12..(phys_pos + 1) * 12].copy_from_slice(&sub[sub_kind]);
    }

    // Compute 16-bit PK3 checksum over decrypted 48 bytes
    let mut csum = 0u16;
    for i in 0..24 {
        csum = csum.wrapping_add(u16::from_le_bytes([dec48[i * 2], dec48[i * 2 + 1]]));
    }
    write_u16(&mut raw, 0x1C, csum);

    // Encrypt with PID ^ OTID
    let key = pid ^ otid;
    for i in 0..12 {
        let w = u32::from_le_bytes([
            dec48[i * 4],
            dec48[i * 4 + 1],
            dec48[i * 4 + 2],
            dec48[i * 4 + 3],
        ]) ^ key;
        raw[0x20 + i * 4..0x20 + i * 4 + 4].copy_from_slice(&w.to_le_bytes());
    }
    Ok(raw)
}

pub fn read_gen3_pc_boxes(save_path: &Path) -> Result<Vec<Option<[u8; PK6_STORED_SIZE]>>, String> {
    let bytes = fs::read(save_path).map_err(|e| format!("Failed reading GBA save: {e}"))?;
    let secs = locate_gen3_active_sections(&bytes)?;

    // Assemble PC buffer from sections 5..=13 (8 * 3968 + 2000 = 33,744 bytes)
    let mut pc_buf = Vec::with_capacity(8 * 3968 + 2000);
    for sec_id in 5..=13 {
        let off = secs[sec_id];
        let len = gen3_section_data_len(sec_id as u16);
        pc_buf.extend_from_slice(&bytes[off..off + len]);
    }

    let total_slots = GEN3_BOX_COUNT * SLOTS_PER_BOX;
    let mut slots = vec![None; total_slots];
    for idx in 0..total_slots {
        let start = 4 + idx * GEN3_PK3_BOX_SIZE;
        if start + GEN3_PK3_BOX_SIZE > pc_buf.len() {
            break;
        }
        let mut raw = [0u8; GEN3_PK3_BOX_SIZE];
        raw.copy_from_slice(&pc_buf[start..start + GEN3_PK3_BOX_SIZE]);
        slots[idx] = pk3_to_pk6(&raw);
    }
    Ok(slots)
}

pub fn read_gen3_box_names(save_path: &Path) -> Vec<String> {
    let Ok(bytes) = fs::read(save_path) else {
        return Vec::new();
    };
    let Ok(secs) = locate_gen3_active_sections(&bytes) else {
        return Vec::new();
    };
    let mut pc_buf = Vec::with_capacity(8 * 3968 + 2000);
    for sec_id in 5..=13 {
        let off = secs[sec_id];
        let len = gen3_section_data_len(sec_id as u16);
        pc_buf.extend_from_slice(&bytes[off..off + len]);
    }
    let names_off = 4 + GEN3_BOX_COUNT * SLOTS_PER_BOX * GEN3_PK3_BOX_SIZE;
    let mut names = Vec::with_capacity(GEN3_BOX_COUNT);
    for b in 0..GEN3_BOX_COUNT {
        let start = names_off + b * 9;
        if start + 9 <= pc_buf.len() {
            names.push(gen3_decode_str(&pc_buf[start..start + 9]));
        } else {
            names.push(String::new());
        }
    }
    names
}

pub fn write_gen3_pc_boxes(
    save_path: &Path,
    slots: &[Option<[u8; PK6_STORED_SIZE]>],
) -> Result<(), String> {
    let mut bytes = fs::read(save_path).map_err(|e| format!("Failed reading GBA save: {e}"))?;
    let secs = locate_gen3_active_sections(&bytes)?;
    let total_slots = GEN3_BOX_COUNT * SLOTS_PER_BOX;
    if slots.len() != total_slots {
        return Err("Invalid Gen 3 PC slot count.".to_owned());
    }

    // Read existing PC buffer to preserve current_box, box names, box wallpapers,
    // and untouched 80-byte Pokémon slots bit-for-bit.
    let mut pc_buf = Vec::with_capacity(8 * 3968 + 2000);
    for sec_id in 5..=13 {
        let off = secs[sec_id];
        let len = gen3_section_data_len(sec_id as u16);
        pc_buf.extend_from_slice(&bytes[off..off + len]);
    }

    for (idx, slot) in slots.iter().enumerate() {
        let start = 4 + idx * GEN3_PK3_BOX_SIZE;
        let mut existing_raw = [0u8; GEN3_PK3_BOX_SIZE];
        existing_raw.copy_from_slice(&pc_buf[start..start + GEN3_PK3_BOX_SIZE]);
        if pk3_to_pk6(&existing_raw) == *slot {
            continue;
        }
        match slot {
            Some(pk6) => {
                let raw = pk6_to_pk3(pk6)?;
                pc_buf[start..start + GEN3_PK3_BOX_SIZE].copy_from_slice(&raw);
            }
            None => {
                pc_buf[start..start + GEN3_PK3_BOX_SIZE].fill(0);
            }
        }
    }

    // Write back into sections 5..=13 and update each section's checksum
    let mut cursor = 0usize;
    for sec_id in 5..=13 {
        let off = secs[sec_id];
        let len = gen3_section_data_len(sec_id as u16);
        bytes[off..off + len].copy_from_slice(&pc_buf[cursor..cursor + len]);
        let csum = gen3_section_checksum(&bytes[off..off + GEN3_SECTION_SIZE], len);
        write_u16(&mut bytes, off + 0xFF6, csum);
        cursor += len;
    }

    let backup = save_path.with_extension("bank.bak");
    if !backup.exists() {
        let _ = fs::copy(save_path, &backup);
    }
    let tmp = save_path.with_extension("sav.tmp");
    fs::write(&tmp, &bytes).map_err(|e| format!("Failed writing GBA temp save: {e}"))?;
    if fs::rename(&tmp, save_path).is_err() {
        let _ = fs::remove_file(&tmp);
        fs::write(save_path, &bytes).map_err(|e| format!("Failed replacing GBA save: {e}"))?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Gen 4 (DP / Pt / HGSS) & Gen 5 (BW / B2W2) Nintendo DS 512 KiB .sav Support
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
struct Gen4Layout {
    storage_off: usize,
    storage_size: usize,
    footer_size: usize,
    box_start: usize,
    box_stride: usize,
    box_names_off: usize,
}

const GEN4_DP_LAYOUT: Gen4Layout = Gen4Layout {
    storage_off: 0x0C100,
    storage_size: 0x121E0,
    footer_size: 0x14,
    box_start: 4,
    box_stride: SLOTS_PER_BOX * GEN45_PK_BOX_SIZE, // 0x0FF0
    box_names_off: 0x11F44,
};

const GEN4_PT_LAYOUT: Gen4Layout = Gen4Layout {
    storage_off: 0x0CF2C,
    storage_size: 0x121E4,
    footer_size: 0x14,
    box_start: 4,
    box_stride: SLOTS_PER_BOX * GEN45_PK_BOX_SIZE, // 0x0FF0
    box_names_off: 0x11F44,
};

const GEN4_HGSS_LAYOUT: Gen4Layout = Gen4Layout {
    storage_off: 0x0F700,
    storage_size: 0x12310,
    footer_size: 0x10,
    box_start: 0,
    box_stride: 0x1000, // 0x0FF0 + 0x10 padding per box
    box_names_off: 0x12008,
};

#[derive(Clone, Copy, Debug)]
enum NdsSaveKind {
    Gen4(Gen4Layout),
    Gen5 { chk_off: usize, chk_len: usize, chk_crc_off: usize },
}

fn detect_nds_save_kind(save_path: &Path) -> Option<NdsSaveKind> {
    let s = save_path.to_string_lossy().to_ascii_uppercase();
    if s.contains("FFFF000400000001") || s.contains("FFFF000400000002") {
        Some(NdsSaveKind::Gen4(GEN4_DP_LAYOUT))
    } else if s.contains("FFFF000400000003") {
        Some(NdsSaveKind::Gen4(GEN4_PT_LAYOUT))
    } else if s.contains("FFFF000400000004") || s.contains("FFFF000400000005") {
        Some(NdsSaveKind::Gen4(GEN4_HGSS_LAYOUT))
    } else if s.contains("FFFF000500000001") || s.contains("FFFF000500000002") {
        Some(NdsSaveKind::Gen5 {
            chk_off: 0x23F00,
            chk_len: 0x008C,
            chk_crc_off: 0x23F9A,
        })
    } else if s.contains("FFFF000500000003") || s.contains("FFFF000500000004") {
        Some(NdsSaveKind::Gen5 {
            chk_off: 0x25F00,
            chk_len: 0x0094,
            chk_crc_off: 0x25FA2,
        })
    } else {
        None
    }
}

fn gen4_decode_str(bytes: &[u8]) -> String {
    let mut out = String::new();
    let mut off = 0;
    while off + 2 <= bytes.len() {
        let code = read_u16(bytes, off);
        off += 2;
        if code == 0xFFFF || code == 0x0000 {
            break;
        }
        let ch = match code {
            0x01DE => ' ',
            0x0121..=0x012A => (b'0' + (code - 0x0121) as u8) as char,
            0x012B..=0x0144 => (b'A' + (code - 0x012B) as u8) as char,
            0x0145..=0x015E => (b'a' + (code - 0x0145) as u8) as char,
            0x01AB => '!',
            0x01AC => '?',
            0x01AD => '.',
            0x01AE => ',',
            0x01B0 => '/',
            0x01B4 => '\'',
            0x01B8 => '-',
            _ => ' ',
        };
        out.push(ch);
    }
    out.trim().to_owned()
}

fn gen4_encode_str(s: &str, out: &mut [u8]) {
    let words = out.len() / 2;
    for i in 0..words {
        write_u16(out, i * 2, 0xFFFF);
    }
    let mut written = 0usize;
    for ch in s.chars().take(words.saturating_sub(1)) {
        let code: u16 = match ch {
            ' ' => 0x01DE,
            '0'..='9' => 0x0121 + (ch as u16 - '0' as u16),
            'A'..='Z' => 0x012B + (ch as u16 - 'A' as u16),
            'a'..='z' => 0x0145 + (ch as u16 - 'a' as u16),
            '!' => 0x01AB,
            '?' => 0x01AC,
            '.' => 0x01AD,
            ',' => 0x01AE,
            '/' => 0x01B0,
            '\'' => 0x01B4,
            '-' => 0x01B8,
            _ => 0x01DE,
        };
        write_u16(out, written * 2, code);
        written += 1;
    }
    if written < words {
        write_u16(out, written * 2, 0xFFFF);
    }
}

fn gen5_decode_str(bytes: &[u8]) -> String {
    let mut u16s = Vec::with_capacity(bytes.len() / 2);
    let mut off = 0;
    while off + 2 <= bytes.len() {
        let ch = read_u16(bytes, off);
        off += 2;
        if ch == 0xFFFF || ch == 0x0000 {
            break;
        }
        u16s.push(ch);
    }
    String::from_utf16_lossy(&u16s).trim().to_owned()
}

fn gen5_encode_str(s: &str, out: &mut [u8]) {
    let words = out.len() / 2;
    for i in 0..words {
        write_u16(out, i * 2, 0xFFFF);
    }
    let mut written = 0usize;
    for ch in s.encode_utf16().take(words.saturating_sub(1)) {
        write_u16(out, written * 2, ch);
        written += 1;
    }
    if written < words {
        write_u16(out, written * 2, 0xFFFF);
    }
}

fn pk45_checksum(dec: &[u8; GEN45_PK_BOX_SIZE]) -> u16 {
    let mut sum = 0u16;
    let mut off = 8;
    while off < GEN45_PK_BOX_SIZE {
        sum = sum.wrapping_add(read_u16(dec, off));
        off += 2;
    }
    sum
}

/// Decrypts a 136-byte stored Gen 4 (`PK4`) or Gen 5 (`PK5`) Pokémon and converts it to `PK6`.
fn pk45_to_pk6(raw: &[u8; GEN45_PK_BOX_SIZE], is_gen5: bool) -> Option<[u8; PK6_STORED_SIZE]> {
    let pid = read_u32(raw, 0x00);
    let stored_csum = read_u16(raw, 0x06);
    if pid == 0 && stored_csum == 0 {
        return None;
    }

    // Decrypt 0x08..0x88 with LCRNG seeded by checksum
    let mut buf = *raw;
    let mut seed = stored_csum as u32;
    let mut off = 8;
    while off < GEN45_PK_BOX_SIZE {
        seed = seed.wrapping_mul(0x41C6_4E6D).wrapping_add(0x0000_6073);
        let v = read_u16(&buf, off) ^ ((seed >> 16) as u16);
        write_u16(&mut buf, off, v);
        off += 2;
    }

    // Unshuffle four 32-byte blocks using BLOCK_POS[((pid >> 13) & 31) % 24]
    let sv = (((pid >> 13) & 31) % 24) as usize;
    let order = BLOCK_POS[sv];
    let mut dec = [0u8; GEN45_PK_BOX_SIZE];
    dec[0..8].copy_from_slice(&buf[0..8]);
    for i in 0..4 {
        let src = 8 + order[i] * 32;
        let dst = 8 + i * 32;
        dec[dst..dst + 32].copy_from_slice(&buf[src..src + 32]);
    }

    if pk45_checksum(&dec) != stored_csum {
        return None;
    }

    let max_species = if is_gen5 { 649u16 } else { 493u16 };
    let species = read_u16(&dec, 0x08);
    if species == 0 || species > max_species {
        return None;
    }

    let exp = read_u32(&dec, 0x10);
    let mut pk6 = [0u8; PK6_STORED_SIZE];
    pk6[0x00..0x04].copy_from_slice(&pid.to_le_bytes()); // EC = PID
    write_u16(&mut pk6, 0x08, species);
    write_u16(&mut pk6, 0x0A, read_u16(&dec, 0x0A)); // Held item
    write_u16(&mut pk6, 0x0C, read_u16(&dec, 0x0C)); // TID
    write_u16(&mut pk6, 0x0E, read_u16(&dec, 0x0E)); // SID
    pk6[0x10..0x14].copy_from_slice(&exp.to_le_bytes());
    pk6[0x14] = dec[0x15]; // Ability
    pk6[0x18..0x1C].copy_from_slice(&pid.to_le_bytes());
    pk6[0x1C] = if is_gen5 { dec[0x41] % 25 } else { (pid % 25) as u8 };
    pk6[0x1D] = dec[0x40]; // Fateful / gender / form
    pk6[0x1E..0x24].copy_from_slice(&dec[0x18..0x1E]); // EVs (HP/Atk/Def/Spe/SpA/SpD)
    pk6[0xCA] = dec[0x14]; // Friendship
    pk6[0xDC] = if dec[0x83] > 0 { dec[0x83] } else { 4 }; // Poké Ball
    pk6[0xDD] = gen3_estimate_level(exp);
    pk6[0xDF] = if dec[0x5F] > 0 { dec[0x5F] } else if is_gen5 { 21 } else { 10 };
    pk6[0xE3] = dec[0x17].clamp(1, 8);

    // Moves & PP
    for i in 0..4 {
        write_u16(&mut pk6, 0x5A + i * 2, read_u16(&dec, 0x28 + i * 2));
        pk6[0x62 + i] = dec[0x30 + i];
    }

    // IVs (same 30-bit packing + egg/nick flags)
    pk6[0x74..0x78].copy_from_slice(&dec[0x38..0x3C]);

    let nick = if is_gen5 {
        gen5_decode_str(&dec[0x48..0x5E])
    } else {
        gen4_decode_str(&dec[0x48..0x5E])
    };
    let nick_final = if nick.is_empty() {
        format!("POKEMON #{species:03}")
    } else {
        nick
    };
    gen3_write_utf16(&mut pk6, 0x40, 12, &nick_final);

    let ot = if is_gen5 {
        gen5_decode_str(&dec[0x68..0x78])
    } else {
        gen4_decode_str(&dec[0x68..0x78])
    };
    gen3_write_utf16(&mut pk6, 0xB0, 12, if ot.is_empty() { "TRAINER" } else { &ot });

    let csum = pk6_checksum(&pk6);
    write_u16(&mut pk6, 0x06, csum);
    Some(pk6)
}

/// Converts a `PK6` into an encrypted 136-byte stored Gen 4 (`PK4`) or Gen 5 (`PK5`).
fn pk6_to_pk45(pk6: &[u8; PK6_STORED_SIZE], is_gen5: bool) -> Result<[u8; GEN45_PK_BOX_SIZE], String> {
    let species = read_u16(pk6, 0x08);
    let max_species = if is_gen5 { 649u16 } else { 493u16 };
    if species == 0 || species > max_species {
        return Err(format!(
            "Species #{species} is not supported in Gen {} DS games (only #001–#{max_species}).",
            if is_gen5 { 5 } else { 4 }
        ));
    }

    let mut pid = read_u32(pk6, 0x18);
    if pid == 0 {
        pid = read_u32(pk6, 0x00);
    }
    if pid == 0 {
        pid = 0x2468_ACE1 ^ ((species as u32) << 8);
    }

    let mut dec = [0u8; GEN45_PK_BOX_SIZE];
    dec[0x00..0x04].copy_from_slice(&pid.to_le_bytes());
    write_u16(&mut dec, 0x08, species);
    write_u16(&mut dec, 0x0A, 0); // Clear held item across gens
    write_u16(&mut dec, 0x0C, read_u16(pk6, 0x0C));
    write_u16(&mut dec, 0x0E, read_u16(pk6, 0x0E));
    let exp = read_u32(pk6, 0x10).max((pk6[0xDD].max(1) as u32).pow(3));
    dec[0x10..0x14].copy_from_slice(&exp.to_le_bytes());
    dec[0x14] = pk6[0xCA]; // Friendship
    let max_ability = if is_gen5 { 164u8 } else { 123u8 };
    dec[0x15] = if pk6[0x14] <= max_ability { pk6[0x14] } else { 0 };
    dec[0x17] = pk6[0xE3].clamp(1, 8);
    dec[0x18..0x1E].copy_from_slice(&pk6[0x1E..0x24]); // EVs

    let max_move = if is_gen5 { 559u16 } else { 467u16 };
    let mut mv_cnt = 0usize;
    for i in 0..4 {
        let mv = read_u16(pk6, 0x5A + i * 2);
        if mv > 0 && mv <= max_move {
            write_u16(&mut dec, 0x28 + mv_cnt * 2, mv);
            dec[0x30 + mv_cnt] = pk6[0x62 + i].max(5);
            mv_cnt += 1;
        }
    }
    if mv_cnt == 0 {
        write_u16(&mut dec, 0x28, 33); // Tackle fallback
        dec[0x30] = 35;
    }

    dec[0x38..0x3C].copy_from_slice(&pk6[0x74..0x78]);
    dec[0x40] = pk6[0x1D];
    if is_gen5 {
        dec[0x41] = pk6[0x1C] % 25;
    }

    let nick = gen3_read_utf16(pk6, 0x40, 12);
    let nick_clean = if nick.is_empty() {
        format!("PKMN{species:03}")
    } else {
        nick
    };
    if is_gen5 {
        gen5_encode_str(&nick_clean, &mut dec[0x48..0x5E]);
    } else {
        gen4_encode_str(&nick_clean, &mut dec[0x48..0x5E]);
    }

    dec[0x5F] = if is_gen5 { 21 } else { 10 }; // Black / Diamond origin
    let ot = gen3_read_utf16(pk6, 0xB0, 12);
    let ot_clean = if ot.is_empty() { "BLUEORB" } else { &ot };
    if is_gen5 {
        gen5_encode_str(ot_clean, &mut dec[0x68..0x78]);
    } else {
        gen4_encode_str(ot_clean, &mut dec[0x68..0x78]);
    }

    dec[0x83] = pk6[0xDC].clamp(1, 16);
    dec[0x84] = pk6[0xDD].clamp(1, 100);

    let csum = pk45_checksum(&dec);
    write_u16(&mut dec, 0x06, csum);

    // Shuffle blocks (inverse of decrypt) and encrypt with LCRNG(csum)
    let sv = (((pid >> 13) & 31) % 24) as usize;
    let order = BLOCK_POS[sv];
    let mut shuf = [0u8; GEN45_PK_BOX_SIZE];
    shuf[0..8].copy_from_slice(&dec[0..8]);
    for i in 0..4 {
        let src = 8 + i * 32;
        let dst = 8 + order[i] * 32;
        shuf[dst..dst + 32].copy_from_slice(&dec[src..src + 32]);
    }

    let mut seed = csum as u32;
    let mut off = 8;
    while off < GEN45_PK_BOX_SIZE {
        seed = seed.wrapping_mul(0x41C6_4E6D).wrapping_add(0x0000_6073);
        let v = read_u16(&shuf, off) ^ ((seed >> 16) as u16);
        write_u16(&mut shuf, off, v);
        off += 2;
    }
    Ok(shuf)
}

fn locate_gen4_active_storage(bytes: &[u8], layout: Gen4Layout) -> Result<usize, String> {
    if bytes.len() < GEN45_SAV_SIZE {
        return Err("Nintendo DS save file is smaller than 512 KB.".to_owned());
    }
    let mut best: Option<(u32, usize)> = None;
    for half in 0..2 {
        let base = half * 0x40000 + layout.storage_off;
        let end = base + layout.storage_size;
        if end > bytes.len() {
            continue;
        }
        let data_end = end - layout.footer_size;
        let stored_crc = read_u16(bytes, end - 2);
        let calc_crc = crc16_ccitt(&bytes[base..data_end]);
        if stored_crc == calc_crc {
            let save_count = read_u32(bytes, data_end);
            let take = match best {
                None => true,
                Some((prev, _)) => save_count >= prev,
            };
            if take {
                best = Some((save_count, base));
            }
        }
    }
    best.map(|(_, off)| off)
        .ok_or_else(|| "No valid Gen 4 PC Storage block found in this DS .sav file.".to_owned())
}

fn read_gen4_pc_boxes(
    save_path: &Path,
    layout: Gen4Layout,
) -> Result<Vec<Option<[u8; PK6_STORED_SIZE]>>, String> {
    let bytes = fs::read(save_path).map_err(|e| format!("Failed reading DS save: {e}"))?;
    let base = locate_gen4_active_storage(&bytes, layout)?;
    let mut slots = vec![None; GEN4_BOX_COUNT * SLOTS_PER_BOX];
    for b in 0..GEN4_BOX_COUNT {
        let box_off = base + layout.box_start + b * layout.box_stride;
        for s in 0..SLOTS_PER_BOX {
            let off = box_off + s * GEN45_PK_BOX_SIZE;
            let mut raw = [0u8; GEN45_PK_BOX_SIZE];
            raw.copy_from_slice(&bytes[off..off + GEN45_PK_BOX_SIZE]);
            slots[b * SLOTS_PER_BOX + s] = pk45_to_pk6(&raw, false);
        }
    }
    Ok(slots)
}

fn read_gen4_box_names(save_path: &Path, layout: Gen4Layout) -> Vec<String> {
    let Ok(bytes) = fs::read(save_path) else {
        return Vec::new();
    };
    let Ok(base) = locate_gen4_active_storage(&bytes, layout) else {
        return Vec::new();
    };
    let mut names = Vec::with_capacity(GEN4_BOX_COUNT);
    for b in 0..GEN4_BOX_COUNT {
        let off = base + layout.box_names_off + b * 40;
        if off + 40 <= bytes.len() {
            names.push(gen4_decode_str(&bytes[off..off + 40]));
        } else {
            names.push(String::new());
        }
    }
    names
}

fn write_gen4_pc_boxes(
    save_path: &Path,
    layout: Gen4Layout,
    slots: &[Option<[u8; PK6_STORED_SIZE]>],
) -> Result<(), String> {
    if slots.len() != GEN4_BOX_COUNT * SLOTS_PER_BOX {
        return Err("Invalid Gen 4 PC slot count.".to_owned());
    }
    let mut bytes = fs::read(save_path).map_err(|e| format!("Failed reading DS save: {e}"))?;
    let base = locate_gen4_active_storage(&bytes, layout)?;
    let end = base + layout.storage_size;
    let data_end = end - layout.footer_size;

    for b in 0..GEN4_BOX_COUNT {
        let box_off = base + layout.box_start + b * layout.box_stride;
        for s in 0..SLOTS_PER_BOX {
            let off = box_off + s * GEN45_PK_BOX_SIZE;
            let mut existing = [0u8; GEN45_PK_BOX_SIZE];
            existing.copy_from_slice(&bytes[off..off + GEN45_PK_BOX_SIZE]);
            let want = &slots[b * SLOTS_PER_BOX + s];
            if pk45_to_pk6(&existing, false) == *want {
                continue;
            }
            match want {
                Some(pk6) => {
                    let raw = pk6_to_pk45(pk6, false)?;
                    bytes[off..off + GEN45_PK_BOX_SIZE].copy_from_slice(&raw);
                }
                None => {
                    bytes[off..off + GEN45_PK_BOX_SIZE].fill(0);
                }
            }
        }
    }

    let crc = crc16_ccitt(&bytes[base..data_end]);
    write_u16(&mut bytes, end - 2, crc);

    let backup = save_path.with_extension("bank.bak");
    if !backup.exists() {
        let _ = fs::copy(save_path, &backup);
    }
    let tmp = save_path.with_extension("sav.tmp");
    fs::write(&tmp, &bytes).map_err(|e| format!("Failed writing DS temp save: {e}"))?;
    if fs::rename(&tmp, save_path).is_err() {
        let _ = fs::remove_file(&tmp);
        fs::write(save_path, &bytes).map_err(|e| format!("Failed replacing DS save: {e}"))?;
    }
    Ok(())
}

pub fn read_gen5_pc_boxes(save_path: &Path) -> Result<Vec<Option<[u8; PK6_STORED_SIZE]>>, String> {
    let bytes = fs::read(save_path).map_err(|e| format!("Failed reading DS save: {e}"))?;
    if bytes.len() < GEN45_SAV_SIZE {
        return Err("Nintendo DS save file is smaller than 512 KB.".to_owned());
    }
    let mut slots = vec![None; GEN5_BOX_COUNT * SLOTS_PER_BOX];
    for b in 0..GEN5_BOX_COUNT {
        let box_off = 0x00400 + b * 0x1000;
        for s in 0..SLOTS_PER_BOX {
            let off = box_off + s * GEN45_PK_BOX_SIZE;
            let mut raw = [0u8; GEN45_PK_BOX_SIZE];
            raw.copy_from_slice(&bytes[off..off + GEN45_PK_BOX_SIZE]);
            slots[b * SLOTS_PER_BOX + s] = pk45_to_pk6(&raw, true);
        }
    }
    Ok(slots)
}

pub fn read_gen5_box_names(save_path: &Path) -> Vec<String> {
    let Ok(bytes) = fs::read(save_path) else {
        return Vec::new();
    };
    if bytes.len() < 0x00400 {
        return Vec::new();
    }
    let mut names = Vec::with_capacity(GEN5_BOX_COUNT);
    for b in 0..GEN5_BOX_COUNT {
        let off = 0x00004 + b * 40;
        if off + 40 <= 0x003E0 {
            names.push(gen5_decode_str(&bytes[off..off + 40]));
        } else {
            names.push(String::new());
        }
    }
    names
}

pub fn write_gen5_pc_boxes(
    save_path: &Path,
    chk_off: usize,
    chk_len: usize,
    chk_crc_off: usize,
    slots: &[Option<[u8; PK6_STORED_SIZE]>],
) -> Result<(), String> {
    if slots.len() != GEN5_BOX_COUNT * SLOTS_PER_BOX {
        return Err("Invalid Gen 5 PC slot count.".to_owned());
    }
    let mut bytes = fs::read(save_path).map_err(|e| format!("Failed reading DS save: {e}"))?;
    if bytes.len() < GEN45_SAV_SIZE {
        return Err("Nintendo DS save file is smaller than 512 KB.".to_owned());
    }

    for b in 0..GEN5_BOX_COUNT {
        let box_off = 0x00400 + b * 0x1000;
        let mut modified = false;
        for s in 0..SLOTS_PER_BOX {
            let off = box_off + s * GEN45_PK_BOX_SIZE;
            let mut existing = [0u8; GEN45_PK_BOX_SIZE];
            existing.copy_from_slice(&bytes[off..off + GEN45_PK_BOX_SIZE]);
            let want = &slots[b * SLOTS_PER_BOX + s];
            if pk45_to_pk6(&existing, true) == *want {
                continue;
            }
            modified = true;
            match want {
                Some(pk6) => {
                    let raw = pk6_to_pk45(pk6, true)?;
                    bytes[off..off + GEN45_PK_BOX_SIZE].copy_from_slice(&raw);
                }
                None => {
                    bytes[off..off + GEN45_PK_BOX_SIZE].fill(0);
                }
            }
        }
        if modified {
            let box_crc = crc16_ccitt(&bytes[box_off..box_off + 0x0FF0]);
            write_u16(&mut bytes, box_off + 0x0FF2, box_crc);
            write_u16(&mut bytes, chk_off + 2 + b * 2, box_crc);
        }
    }

    // Recompute master Checksum Block CRC-16-CCITT
    let master_crc = crc16_ccitt(&bytes[chk_off..chk_off + chk_len]);
    write_u16(&mut bytes, chk_crc_off, master_crc);

    let backup = save_path.with_extension("bank.bak");
    if !backup.exists() {
        let _ = fs::copy(save_path, &backup);
    }
    let tmp = save_path.with_extension("sav.tmp");
    fs::write(&tmp, &bytes).map_err(|e| format!("Failed writing DS temp save: {e}"))?;
    if fs::rename(&tmp, save_path).is_err() {
        let _ = fs::remove_file(&tmp);
        fs::write(save_path, &bytes).map_err(|e| format!("Failed replacing DS save: {e}"))?;
    }
    Ok(())
}

pub fn save_path_for_title(data_dir: &Path, title_id: u64) -> PathBuf {
    if is_nds_title(title_id) {
        let dir = data_dir
            .join("user")
            .join("nds_saves")
            .join(format!("{title_id:016X}"));
        let preferred = dir.join(format!("nds_{title_id:016X}.sav"));
        if preferred.is_file() {
            return preferred;
        }
        if let Ok(rd) = fs::read_dir(&dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("sav")) {
                    return p;
                }
            }
        }
        return preferred;
    }
    if is_gen3_title(title_id) {
        let dir = data_dir
            .join("user")
            .join("gba_saves")
            .join(format!("{title_id:016X}"));
        let preferred = dir.join(format!("gba_{title_id:016X}.sav"));
        if preferred.is_file() {
            return preferred;
        }
        if let Ok(rd) = fs::read_dir(&dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("sav")) {
                    return p;
                }
            }
        }
        return preferred;
    }
    if is_gb_title(title_id) {
        let dir = data_dir
            .join("user")
            .join("gb_saves")
            .join(format!("{title_id:016X}"));
        if let Ok(rd) = fs::read_dir(&dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("sav")) {
                    return p;
                }
            }
        }
        return data_dir
            .join("user")
            .join("gb_saves")
            .join(format!("{title_id:016X}.sav"));
    }
    data_dir
        .join("user")
        .join("savedata")
        .join(format!("{title_id:016X}"))
        .join("main")
}

pub fn read_game_pc_boxes(save_path: &Path) -> Result<Vec<Option<[u8; PK6_STORED_SIZE]>>, String> {
    if save_path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("sav")) {
        if let Some(nds) = detect_nds_save_kind(save_path) {
            return match nds {
                NdsSaveKind::Gen4(layout) => read_gen4_pc_boxes(save_path, layout),
                NdsSaveKind::Gen5 { .. } => read_gen5_pc_boxes(save_path),
            };
        }
        let bytes = fs::read(save_path).map_err(|e| format!("Failed reading save: {e}"))?;
        let s = save_path.to_string_lossy().to_ascii_uppercase();
        if s.contains("FFFF00030000000") || bytes.len() >= 0x1C000 {
            return read_gen3_pc_boxes(save_path);
        }
        return match detect_gb_save_kind(save_path, &bytes) {
            GbSaveKind::Gen1 => read_gen1_pc_boxes(save_path),
            GbSaveKind::Gen2GoldSilver => read_gen2_pc_boxes(save_path, false),
            GbSaveKind::Gen2Crystal => read_gen2_pc_boxes(save_path, true),
        };
    }
    let bytes = fs::read(save_path).map_err(|e| format!("Failed reading save: {e}"))?;
    let layout = locate_pc_box_layout(&bytes)?;
    let total_slots = layout.box_count * SLOTS_PER_BOX;
    let mut slots = Vec::with_capacity(total_slots);
    for s in 0..total_slots {
        let off = layout.pc_offset + s * PK6_STORED_SIZE;
        let mut raw = [0u8; PK6_STORED_SIZE];
        raw.copy_from_slice(&bytes[off..off + PK6_STORED_SIZE]);
        slots.push(decrypt_pk6(&raw));
    }
    Ok(slots)
}

pub fn write_game_pc_boxes(
    save_path: &Path,
    slots: &[Option<[u8; PK6_STORED_SIZE]>],
) -> Result<(), String> {
    if save_path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("sav")) {
        if let Some(nds) = detect_nds_save_kind(save_path) {
            return match nds {
                NdsSaveKind::Gen4(layout) => write_gen4_pc_boxes(save_path, layout, slots),
                NdsSaveKind::Gen5 { chk_off, chk_len, chk_crc_off } => {
                    write_gen5_pc_boxes(save_path, chk_off, chk_len, chk_crc_off, slots)
                }
            };
        }
        let bytes = fs::read(save_path).map_err(|e| format!("Failed reading save: {e}"))?;
        let s = save_path.to_string_lossy().to_ascii_uppercase();
        if s.contains("FFFF00030000000") || bytes.len() >= 0x1C000 {
            return write_gen3_pc_boxes(save_path, slots);
        }
        return match detect_gb_save_kind(save_path, &bytes) {
            GbSaveKind::Gen1 => write_gen1_pc_boxes(save_path, slots),
            GbSaveKind::Gen2GoldSilver => write_gen2_pc_boxes(save_path, false, slots),
            GbSaveKind::Gen2Crystal => write_gen2_pc_boxes(save_path, true, slots),
        };
    }
    let mut bytes = fs::read(save_path).map_err(|e| format!("Failed reading save: {e}"))?;
    let layout = locate_pc_box_layout(&bytes)?;
    let total_slots = layout.box_count * SLOTS_PER_BOX;
    if slots.len() != total_slots {
        return Err("Invalid PC slot count.".to_owned());
    }

    let empty_enc = encrypt_pk6(&[0u8; PK6_STORED_SIZE]);
    for (s, slot) in slots.iter().enumerate() {
        let off = layout.pc_offset + s * PK6_STORED_SIZE;
        match slot {
            Some(dec) => {
                let enc = encrypt_pk6(dec);
                bytes[off..off + PK6_STORED_SIZE].copy_from_slice(&enc);
            }
            None => {
                // Gen 6/7 PC empty slots MUST be LCRNG-encrypted zeros (raw zeros become a Bad Egg!)
                bytes[off..off + PK6_STORED_SIZE].copy_from_slice(&empty_enc);
            }
        }
    }

    // Recalculate PC Box Block CRC-16 (CRC16_CCITT for Gen 6, CRC16Invert for Gen 7)
    let new_crc = if layout.is_gen7 {
        crc16_invert(&bytes[layout.pc_offset..layout.pc_offset + layout.pc_data_len])
    } else {
        crc16_ccitt(&bytes[layout.pc_offset..layout.pc_offset + layout.pc_data_len])
    };
    write_u16(&mut bytes, layout.block_entry_offset + 6, new_crc);

    // Gen 7 (Sun/Moon & Ultra Sun/Ultra Moon) verifies Block 36's MemeCrypto signature on boot!
    if layout.is_gen7 {
        sign_sav7_memecrypto(&mut bytes);
    }

    // Safety backup before first write
    let backup = save_path.with_extension("bank.bak");
    if !backup.exists() {
        let _ = fs::copy(save_path, &backup);
    }
    let tmp = save_path.with_extension("bank.tmp");
    fs::write(&tmp, &bytes).map_err(|e| format!("Failed writing temp save: {e}"))?;
    if fs::rename(&tmp, save_path).is_err() {
        let _ = fs::remove_file(&tmp);
        fs::write(save_path, &bytes).map_err(|e| format!("Failed replacing save: {e}"))?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Gen 7 (Sun/Moon & Ultra Sun/Ultra Moon) MemeCrypto Save Re-Signing (Zero-Dep Pure Rust)
// ---------------------------------------------------------------------------

const MEME_DER_3: [u8; 126] = [
    0x30, 0x7C, 0x30, 0x0D, 0x06, 0x09, 0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x01, 0x01, 0x05,
    0x00, 0x03, 0x6B, 0x00, 0x30, 0x68, 0x02, 0x61, 0x00, 0xB6, 0x1E, 0x19, 0x20, 0x91, 0xF9, 0x0A,
    0x8F, 0x76, 0xA6, 0xEA, 0xAA, 0x9A, 0x3C, 0xE5, 0x8C, 0x86, 0x3F, 0x39, 0xAE, 0x25, 0x3F, 0x03,
    0x78, 0x16, 0xF5, 0x97, 0x58, 0x54, 0xE0, 0x7A, 0x9A, 0x45, 0x66, 0x01, 0xE7, 0xC9, 0x4C, 0x29,
    0x75, 0x9F, 0xE1, 0x55, 0xC0, 0x64, 0xED, 0xDF, 0xA1, 0x11, 0x44, 0x3F, 0x81, 0xEF, 0x1A, 0x42,
    0x8C, 0xF6, 0xCD, 0x32, 0xF9, 0xDA, 0xC9, 0xD4, 0x8E, 0x94, 0xCF, 0xB3, 0xF6, 0x90, 0x12, 0x0E,
    0x8E, 0x6B, 0x91, 0x11, 0xAD, 0xDA, 0xF1, 0x1E, 0x7C, 0x96, 0x20, 0x8C, 0x37, 0xC0, 0x14, 0x3F,
    0xF2, 0xBF, 0x3D, 0x7E, 0x83, 0x11, 0x41, 0xA9, 0x73, 0x02, 0x03, 0x01, 0x00, 0x01,
];

const MEME_D_3: [u8; 96] = [
    0x77, 0x54, 0x55, 0x66, 0x8F, 0xFF, 0x3C, 0xBA, 0x30, 0x26, 0xC2, 0xD0, 0xB2, 0x6B, 0x80, 0x85,
    0x89, 0x59, 0x58, 0x34, 0x11, 0x57, 0xAE, 0xB0, 0x3B, 0x6B, 0x04, 0x95, 0xEE, 0x57, 0x80, 0x3E,
    0x21, 0x86, 0xEB, 0x6C, 0xB2, 0xEB, 0x62, 0xA7, 0x1D, 0xF1, 0x8A, 0x3C, 0x9C, 0x65, 0x79, 0x07,
    0x76, 0x70, 0x96, 0x1B, 0x3A, 0x61, 0x02, 0xDA, 0xBE, 0x5A, 0x19, 0x4A, 0xB5, 0x8C, 0x32, 0x50,
    0xAE, 0xD5, 0x97, 0xFC, 0x78, 0x97, 0x8A, 0x32, 0x6D, 0xB1, 0xD7, 0xB2, 0x8D, 0xCC, 0xCB, 0x2A,
    0x3E, 0x01, 0x4E, 0xDB, 0xD3, 0x97, 0xAD, 0x33, 0xB8, 0xF2, 0x8C, 0xD5, 0x25, 0x05, 0x42, 0x51,
];

fn sha1_digest(chunks: &[&[u8]]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x6745_2301, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0xC3D2_E1F0];
    let mut data = Vec::new();
    for c in chunks {
        data.extend_from_slice(c);
    }
    let bit_len = (data.len() as u64) * 8;
    data.push(0x80);
    while data.len() % 64 != 56 {
        data.push(0);
    }
    data.extend_from_slice(&bit_len.to_be_bytes());
    for block in data.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([block[i * 4], block[i * 4 + 1], block[i * 4 + 2], block[i * 4 + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let temp = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    let mut out = [0u8; 20];
    for i in 0..5 {
        out[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

const AES_SBOX: [u8; 256] = [
    0x63,0x7c,0x77,0x7b,0xf2,0x6b,0x6f,0xc5,0x30,0x01,0x67,0x2b,0xfe,0xd7,0xab,0x76,
    0xca,0x82,0xc9,0x7d,0xfa,0x59,0x47,0xf0,0xad,0xd4,0xa2,0xaf,0x9c,0xa4,0x72,0xc0,
    0xb7,0xfd,0x93,0x26,0x36,0x3f,0xf7,0xcc,0x34,0xa5,0xe5,0xf1,0x71,0xd8,0x31,0x15,
    0x04,0xc7,0x23,0xc3,0x18,0x96,0x05,0x9a,0x07,0x12,0x80,0xe2,0xeb,0x27,0xb2,0x75,
    0x09,0x83,0x2c,0x1a,0x1b,0x6e,0x5a,0xa0,0x52,0x3b,0xd6,0xb3,0x29,0xe3,0x2f,0x84,
    0x53,0xd1,0x00,0xed,0x20,0xfc,0xb1,0x5b,0x6a,0xcb,0xbe,0x39,0x4a,0x4c,0x58,0xcf,
    0xd0,0xef,0xaa,0xfb,0x43,0x4d,0x33,0x85,0x45,0xf9,0x02,0x7f,0x50,0x3c,0x9f,0xa8,
    0x51,0xa3,0x40,0x8f,0x92,0x9d,0x38,0xf5,0xbc,0xb6,0xda,0x21,0x10,0xff,0xf3,0xd2,
    0xcd,0x0c,0x13,0xec,0x5f,0x97,0x44,0x17,0xc4,0xa7,0x7e,0x3d,0x64,0x5d,0x19,0x73,
    0x60,0x81,0x4f,0xdc,0x22,0x2a,0x90,0x88,0x46,0xee,0xb8,0x14,0xde,0x5e,0x0b,0xdb,
    0xe0,0x32,0x3a,0x0a,0x49,0x06,0x24,0x5c,0xc2,0xd3,0xac,0x62,0x91,0x95,0xe4,0x79,
    0xe7,0xc8,0x37,0x6d,0x8d,0xd5,0x4e,0xa9,0x6c,0x56,0xf4,0xea,0x65,0x7a,0xae,0x08,
    0xba,0x78,0x25,0x2e,0x1c,0xa6,0xb4,0xc6,0xe8,0xdd,0x74,0x1f,0x4b,0xbd,0x8b,0x8a,
    0x70,0x3e,0xb5,0x66,0x48,0x03,0xf6,0x0e,0x61,0x35,0x57,0xb9,0x86,0xc1,0x1d,0x9e,
    0xe1,0xf8,0x98,0x11,0x69,0xd9,0x8e,0x94,0x9b,0x1e,0x87,0xe9,0xce,0x55,0x28,0xdf,
    0x8c,0xa1,0x89,0x0d,0xbf,0xe6,0x42,0x68,0x41,0x99,0x2d,0x0f,0xb0,0x54,0xbb,0x16,
];

fn aes128_expand_key(key: &[u8; 16]) -> [[u8; 16]; 11] {
    const RCON: [u8; 10] = [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80, 0x1B, 0x36];
    let mut rk = [[0u8; 16]; 11];
    rk[0] = *key;
    for r in 1..=10 {
        let prev = rk[r - 1];
        let mut t = [AES_SBOX[prev[13] as usize] ^ RCON[r - 1], AES_SBOX[prev[14] as usize], AES_SBOX[prev[15] as usize], AES_SBOX[prev[12] as usize]];
        for c in 0..4 {
            for j in 0..4 {
                rk[r][c * 4 + j] = prev[c * 4 + j] ^ t[j];
            }
            t = [rk[r][c * 4], rk[r][c * 4 + 1], rk[r][c * 4 + 2], rk[r][c * 4 + 3]];
        }
    }
    rk
}

#[inline]
fn xtime(x: u8) -> u8 {
    (x << 1) ^ if (x & 0x80) != 0 { 0x1B } else { 0 }
}

fn aes128_encrypt_block(rk: &[[u8; 16]; 11], block: &mut [u8; 16]) {
    for i in 0..16 {
        block[i] ^= rk[0][i];
    }
    for r in 1..=10 {
        for b in block.iter_mut() {
            *b = AES_SBOX[*b as usize];
        }
        // ShiftRows (column-major)
        let t = *block;
        block[1] = t[5]; block[5] = t[9]; block[9] = t[13]; block[13] = t[1];
        block[2] = t[10]; block[6] = t[14]; block[10] = t[2]; block[14] = t[6];
        block[3] = t[15]; block[7] = t[3]; block[11] = t[7]; block[15] = t[11];
        if r < 10 {
            for c in 0..4 {
                let i = c * 4;
                let (a0, a1, a2, a3) = (block[i], block[i + 1], block[i + 2], block[i + 3]);
                let u = a0 ^ a1 ^ a2 ^ a3;
                block[i] ^= u ^ xtime(a0 ^ a1);
                block[i + 1] ^= u ^ xtime(a1 ^ a2);
                block[i + 2] ^= u ^ xtime(a2 ^ a3);
                block[i + 3] ^= u ^ xtime(a3 ^ a0);
            }
        }
        for i in 0..16 {
            block[i] ^= rk[r][i];
        }
    }
}

/// 768-bit unsigned big-integer modular exponentiation (`base^exp mod modulus`), big-endian 96 bytes.
fn rsa768_mod_pow(base_be: &[u8; 96], exp_be: &[u8; 96], mod_be: &[u8; 96]) -> [u8; 96] {
    fn from_be(b: &[u8; 96]) -> [u32; 24] {
        let mut out = [0u32; 24];
        for i in 0..24 {
            let off = 92 - i * 4;
            out[i] = u32::from_be_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]]);
        }
        out
    }
    fn to_be(a: &[u32; 24]) -> [u8; 96] {
        let mut out = [0u8; 96];
        for i in 0..24 {
            let off = 92 - i * 4;
            out[off..off + 4].copy_from_slice(&a[i].to_be_bytes());
        }
        out
    }
    fn gte(a: &[u32; 25], m: &[u32; 24]) -> bool {
        if a[24] != 0 {
            return true;
        }
        for i in (0..24).rev() {
            if a[i] != m[i] {
                return a[i] > m[i];
            }
        }
        true
    }
    fn sub_m(a: &mut [u32; 25], m: &[u32; 24]) {
        let mut borrow: i64 = 0;
        for i in 0..24 {
            let diff = a[i] as i64 - m[i] as i64 - borrow;
            if diff < 0 {
                a[i] = (diff + (1i64 << 32)) as u32;
                borrow = 1;
            } else {
                a[i] = diff as u32;
                borrow = 0;
            }
        }
        a[24] = (a[24] as i64 - borrow) as u32;
    }
    fn mul_mod(a: &[u32; 24], b: &[u32; 24], m: &[u32; 24]) -> [u32; 24] {
        let mut prod = [0u32; 48];
        for i in 0..24 {
            let mut carry: u64 = 0;
            let ai = a[i] as u64;
            for j in 0..24 {
                let v = prod[i + j] as u64 + ai * (b[j] as u64) + carry;
                prod[i + j] = v as u32;
                carry = v >> 32;
            }
            prod[i + 24] = carry as u32;
        }
        // Binary long division mod m
        let mut rem = [0u32; 25];
        for limb in (0..48).rev() {
            let w = prod[limb];
            for bit in (0..32).rev() {
                let mut c = (w >> bit) & 1;
                for r in rem.iter_mut() {
                    let next_c = *r >> 31;
                    *r = (*r << 1) | c;
                    c = next_c;
                }
                if gte(&rem, m) {
                    sub_m(&mut rem, m);
                }
            }
        }
        let mut out = [0u32; 24];
        out.copy_from_slice(&rem[..24]);
        out
    }

    let m = from_be(mod_be);
    let mut base = from_be(base_be);
    let mut res = [0u32; 24];
    res[0] = 1;

    for byte in exp_be.iter().rev() {
        for bit in 0..8 {
            if (byte & (1 << bit)) != 0 {
                res = mul_mod(&res, &base, &m);
            }
            base = mul_mod(&base, &base, &m);
        }
    }
    to_be(&res)
}

/// Re-signs a Gen 7 (`SAV7SM` or `SAV7USUM`) save file's Block 36 `MemeCrypto` signature in-place
/// so Pokémon Sun/Moon & Ultra Sun/Ultra Moon accept the modified save cleanly on boot.
pub fn sign_sav7_memecrypto(save: &mut [u8]) {
    let is_usum = save.len() == SAV7USUM_SIZE;
    if !is_usum && save.len() != SAV7SM_SIZE {
        return;
    }
    let chk_off = save.len() - 0x200;
    let chk_len = if is_usum { 0x150 } else { 0x140 };
    let block36_off = if is_usum { 0x6C000 } else { 0x6BA00 };
    let meme_off = block36_off + 0x100;

    // 1. Clear Block 36 signature region and ensure Block 36's CRC-16-Invert matches the cleared block
    for b in &mut save[meme_off..meme_off + 0x80] {
        *b = 0;
    }
    let b36_crc = crc16_invert(&save[block36_off..block36_off + 0x200]);
    write_u16(save, chk_off + 0x14 + 36 * 8 + 6, b36_crc);

    // 2. SHA-256 over the checksum table -> buf[0..0x20]
    let mut buf = [0u8; 0x80];
    let mut h256 = Sha256::new();
    h256.update(&save[chk_off..chk_off + chk_len]);
    buf[0..0x20].copy_from_slice(&h256.finalize());

    // 3. SHA-1 over buf[0..0x78] -> first 8 bytes into buf[0x78..0x80]
    let h1 = sha1_digest(&[&buf[0..0x78]]);
    buf[0x78..0x80].copy_from_slice(&h1[0..8]);

    // 4. AES-128 key = SHA-1(DER_3 || buf[0..0x20])[0..16]
    let aes_key_full = sha1_digest(&[&MEME_DER_3, &buf[0..0x20]]);
    let mut aes_key = [0u8; 16];
    aes_key.copy_from_slice(&aes_key_full[0..16]);
    let rk = aes128_expand_key(&aes_key);

    // 5. MemeKey::AesEncrypt on sig = buf[0x20..0x80] (96 bytes = 6 x 16-byte blocks)
    let sig = &mut buf[0x20..0x80];
    let mut temp = [0u8; 16];
    let mut next_xor = [0u8; 16];

    for i in (0..96).step_by(16) {
        let mut blk = [0u8; 16];
        blk.copy_from_slice(&sig[i..i + 16]);
        for j in 0..16 {
            blk[j] ^= temp[j];
        }
        aes128_encrypt_block(&rk, &mut blk);
        sig[i..i + 16].copy_from_slice(&blk);
        temp = blk;
    }
    for j in 0..16 {
        temp[j] ^= sig[j];
    }
    // GetSubKey (PKHeX's exact imperfect ROL + 0x87)
    for i in (0..16).step_by(2) {
        let (b1, b2) = (temp[i], temp[i + 1]);
        next_xor[i] = b1.wrapping_mul(2).wrapping_add(b2 >> 7);
        next_xor[i + 1] = b2.wrapping_mul(2);
        if i + 2 < 16 {
            next_xor[i + 1] = next_xor[i + 1].wrapping_add(temp[i + 2] >> 7);
        }
    }
    if (temp[0] & 0x80) != 0 {
        next_xor[15] ^= 0x87;
    }
    for i in (0..96).step_by(16) {
        for j in 0..16 {
            sig[i + j] ^= next_xor[j];
        }
    }
    temp = [0u8; 16];
    for i in (0..96).step_by(16).rev() {
        let mut blk = [0u8; 16];
        blk.copy_from_slice(&sig[i..i + 16]);
        next_xor = blk;
        aes128_encrypt_block(&rk, &mut blk);
        for j in 0..16 {
            blk[j] ^= temp[j];
        }
        sig[i..i + 16].copy_from_slice(&blk);
        temp = next_xor;
    }

    // 6. Chop sign bit & RSA-768 private sign with (D_3, N_3)
    sig[0] &= 0x7F;
    let mut sig_arr = [0u8; 96];
    sig_arr.copy_from_slice(sig);
    let mut mod_arr = [0u8; 96];
    mod_arr.copy_from_slice(&MEME_DER_3[0x19..0x19 + 96]);
    let signed = rsa768_mod_pow(&sig_arr, &MEME_D_3, &mod_arr);
    sig.copy_from_slice(&signed);

    // 7. Write 128-byte MemeCrypto signature into Block 36 + 0x100
    save[meme_off..meme_off + 0x80].copy_from_slice(&buf);
}

// ---------------------------------------------------------------------------
// Local Pokémon Bank Storage (`<data_dir>/pokebank/bank.bin`)
// ---------------------------------------------------------------------------

fn bank_file_path(data_dir: &Path) -> PathBuf {
    data_dir.join("pokebank").join("bank.bin")
}

pub fn load_bank_slots(data_dir: &Path) -> Vec<Option<[u8; PK6_STORED_SIZE]>> {
    let total = BANK_BOX_COUNT * SLOTS_PER_BOX;
    let mut slots = vec![None; total];
    let path = bank_file_path(data_dir);
    let Ok(bytes) = fs::read(&path) else {
        return slots;
    };
    let count = (bytes.len() / PK6_STORED_SIZE).min(total);
    for i in 0..count {
        let off = i * PK6_STORED_SIZE;
        let mut raw = [0u8; PK6_STORED_SIZE];
        raw.copy_from_slice(&bytes[off..off + PK6_STORED_SIZE]);
        if !is_empty_pk6_slot(&raw) {
            // Bank stores decrypted PK6 directly (or legacy encrypted if needed)
            let sp = read_u16(&raw, 8);
            if sp > 0 && sp <= MAX_SPECIES_GEN7_USUM && pk6_checksum(&raw) == read_u16(&raw, 6) {
                slots[i] = Some(raw);
            } else if let Some(dec) = decrypt_pk6(&raw) {
                slots[i] = Some(dec);
            }
        }
    }
    slots
}

pub fn save_bank_slots(
    data_dir: &Path,
    slots: &[Option<[u8; PK6_STORED_SIZE]>],
) -> Result<(), String> {
    let path = bank_file_path(data_dir);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Cannot create pokebank folder: {e}"))?;
    }
    let mut out = vec![0u8; slots.len() * PK6_STORED_SIZE];
    for (i, slot) in slots.iter().enumerate() {
        if let Some(dec) = slot {
            let off = i * PK6_STORED_SIZE;
            out[off..off + PK6_STORED_SIZE].copy_from_slice(dec);
        }
    }
    let tmp = path.with_extension("bin.tmp");
    fs::write(&tmp, &out).map_err(|e| format!("Failed writing pokebank: {e}"))?;
    if fs::rename(&tmp, &path).is_err() {
        let _ = fs::remove_file(&tmp);
        fs::write(&path, &out).map_err(|e| format!("Failed saving pokebank: {e}"))?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Async Pokémon Sprite Loader (cached locally in `<data_dir>/covers/sprites/`)
// ---------------------------------------------------------------------------

#[derive(Default)]
struct SpriteState {
    requested: HashSet<(u16, bool)>,
    pending: HashMap<(u16, bool), Vec<u8>>,
}

static SPRITE_STATE: OnceLock<Mutex<SpriteState>> = OnceLock::new();

fn sprite_state() -> &'static Mutex<SpriteState> {
    SPRITE_STATE.get_or_init(|| Mutex::new(SpriteState::default()))
}

fn get_or_request_sprite(
    ctx: &egui::Context,
    icons: &mut HashMap<PathBuf, TextureHandle>,
    data_dir: &Path,
    species: u16,
    shiny: bool,
) -> Option<egui::TextureId> {
    if let Ok(mut st) = sprite_state().try_lock() {
        if !st.pending.is_empty() {
            let drained: Vec<((u16, bool), Vec<u8>)> = st.pending.drain().collect();
            drop(st);
            for ((sp, sh), bytes) in drained {
                if let Ok(img) = image::load_from_memory(&bytes) {
                    let rgba = img.to_rgba8();
                    let (w, h) = rgba.dimensions();
                    let ci = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
                    let tag = if sh { "s" } else { "n" };
                    let tex = ctx.load_texture(format!("pk_spr_{sp}_{tag}"), ci, egui::TextureOptions::LINEAR);
                    icons.insert(PathBuf::from(format!("__pk_spr_{sp}_{tag}__")), tex);
                }
            }
        }
    }

    let tag = if shiny { "s" } else { "n" };
    let key = PathBuf::from(format!("__pk_spr_{species}_{tag}__"));
    if let Some(tex) = icons.get(&key) {
        return Some(tex.id());
    }

    {
        let Ok(mut st) = sprite_state().lock() else { return None };
        if !st.requested.insert((species, shiny)) {
            return None;
        }
    }

    let dir = data_dir.join("covers").join("sprites");
    let ctx_clone = ctx.clone();
    std::thread::Builder::new()
        .name(format!("blueorb-spr-{species}"))
        .spawn(move || {
            let fname = if shiny { format!("s_{species}.png") } else { format!("{species}.png") };
            let cache_path = dir.join(&fname);
            if let Ok(bytes) = fs::read(&cache_path) {
                if bytes.len() > 100 {
                    if let Ok(mut st) = sprite_state().lock() {
                        st.pending.insert((species, shiny), bytes);
                    }
                    ctx_clone.request_repaint();
                    return;
                }
            }
            let url = if shiny {
                format!("https://raw.githubusercontent.com/PokeAPI/sprites/master/sprites/pokemon/shiny/{species}.png")
            } else {
                format!("https://raw.githubusercontent.com/PokeAPI/sprites/master/sprites/pokemon/{species}.png")
            };
            let prog = if cfg!(windows) { "curl.exe" } else { "curl" };
            let mut cmd = Command::new(prog);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            if let Ok(out) = cmd
                .args(["-fsSL", "--connect-timeout", "6", "--max-time", "12", "-H", "User-Agent: BlueOrb/1.0", &url])
                .output()
            {
                if out.status.success() && out.stdout.len() > 100 {
                    let _ = fs::create_dir_all(&dir);
                    let _ = fs::write(&cache_path, &out.stdout);
                    if let Ok(mut st) = sprite_state().lock() {
                        st.pending.insert((species, shiny), out.stdout);
                    }
                    ctx_clone.request_repaint();
                }
            }
        })
        .ok();
    None
}

// ---------------------------------------------------------------------------
// Interactive Apple Dark Glass Pokémon Bank Modal UI
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct PendingConflict {
    bank_slot_idx: usize,
    target_title_id: u64,
    pk6: [u8; PK6_STORED_SIZE],
    summary: Pk6Summary,
    conflicts: Vec<TransferConflict>,
}

struct BankUiState {
    open: bool,
    loaded_dir: Option<PathBuf>,
    selected_game: u64,
    game_filter_gen: u8, // 0 = All, 1 = Gen 1, 2 = Gen 2, 3 = Gen 3 GBA, 6 = Gen 6 3DS, 7 = Gen 7 3DS
    only_with_save: bool,
    game_box: usize,
    bank_box: usize,
    game_slots: Option<Vec<Option<[u8; PK6_STORED_SIZE]>>>,
    game_box_names: Vec<String>,
    game_err: Option<String>,
    bank_slots: Vec<Option<[u8; PK6_STORED_SIZE]>>,
    selected_game_slot: Option<usize>,
    selected_bank_slot: Option<usize>,
    status_msg: Option<(String, bool)>,
    pending_conflict: Option<PendingConflict>,
    stats_modal: Option<[u8; PK6_STORED_SIZE]>,
}

impl Default for BankUiState {
    fn default() -> Self {
        Self {
            open: false,
            loaded_dir: None,
            selected_game: TITLE_OR,
            game_filter_gen: 0,
            only_with_save: false,
            game_box: 0,
            bank_box: 0,
            game_slots: None,
            game_box_names: Vec::new(),
            game_err: None,
            bank_slots: Vec::new(),
            selected_game_slot: None,
            selected_bank_slot: None,
            status_msg: None,
            pending_conflict: None,
            stats_modal: None,
        }
    }
}

static BANK_UI: OnceLock<Mutex<BankUiState>> = OnceLock::new();

fn bank_ui() -> &'static Mutex<BankUiState> {
    BANK_UI.get_or_init(|| Mutex::new(BankUiState::default()))
}

pub fn is_pokebank_open() -> bool {
    bank_ui().lock().ok().is_some_and(|st| st.open)
}

pub fn close_pokebank() {
    if let Ok(mut st) = bank_ui().lock() {
        if st.stats_modal.is_some() {
            st.stats_modal = None;
        } else if st.pending_conflict.is_some() {
            st.pending_conflict = None;
        } else {
            st.open = false;
        }
    }
}

pub fn step_pokebank_box(delta: i32) {
    if let Ok(mut st) = bank_ui().lock() {
        if !st.open || st.pending_conflict.is_some() {
            return;
        }
        let max_box = box_count_for_title(st.selected_game).saturating_sub(1);
        if delta < 0 && st.game_box > 0 {
            st.game_box -= 1;
            st.selected_game_slot = None;
        } else if delta > 0 && st.game_box < max_box {
            st.game_box += 1;
            st.selected_game_slot = None;
        }
    }
}

pub fn open_pokebank(data_dir: &Path, preferred_title_id: u64) {
    let Ok(mut st) = bank_ui().lock() else { return };
    st.open = true;
    st.status_msg = None;
    st.pending_conflict = None;
    st.stats_modal = None;
    st.selected_game_slot = None;
    st.selected_bank_slot = None;

    // Pick preferred game if it has a save, else first game with a save, else preferred
    let chosen = if SUPPORTED_BANK_TITLES.contains(&preferred_title_id)
        && save_path_for_title(data_dir, preferred_title_id).is_file()
    {
        preferred_title_id
    } else {
        SUPPORTED_BANK_TITLES
            .iter()
            .copied()
            .find(|&tid| save_path_for_title(data_dir, tid).is_file())
            .unwrap_or(if SUPPORTED_BANK_TITLES.contains(&preferred_title_id) {
                preferred_title_id
            } else {
                TITLE_AS
            })
    };
    st.selected_game = chosen;
    st.bank_slots = load_bank_slots(data_dir);
    st.loaded_dir = Some(data_dir.to_path_buf());
    reload_selected_game(&mut st, data_dir);
}

fn reload_selected_game(st: &mut BankUiState, data_dir: &Path) {
    st.selected_game_slot = None;
    let max_box = box_count_for_title(st.selected_game).saturating_sub(1);
    if st.game_box > max_box {
        st.game_box = max_box;
    }
    let sp = save_path_for_title(data_dir, st.selected_game);
    if !sp.is_file() {
        st.game_slots = None;
        st.game_box_names.clear();
        st.game_err = Some("__NO_SAVE__".to_owned());
        return;
    }
    match read_game_pc_boxes(&sp) {
        Ok(slots) => {
            st.game_slots = Some(slots);
            st.game_box_names = if is_gen3_title(st.selected_game) {
                read_gen3_box_names(&sp)
            } else if let Some(nds) = detect_nds_save_kind(&sp) {
                match nds {
                    NdsSaveKind::Gen4(layout) => read_gen4_box_names(&sp, layout),
                    NdsSaveKind::Gen5 { .. } => read_gen5_box_names(&sp),
                }
            } else {
                Vec::new()
            };
            st.game_err = None;
        }
        Err(err) => {
            st.game_slots = None;
            st.game_box_names.clear();
            st.game_err = Some(err);
        }
    }
}

fn first_free_in_box(
    slots: &[Option<[u8; PK6_STORED_SIZE]>],
    box_idx: usize,
    max_per_box: usize,
) -> Option<usize> {
    let start = box_idx * SLOTS_PER_BOX;
    let end = (start + max_per_box.min(SLOTS_PER_BOX)).min(slots.len());
    (start..end).find(|&i| slots[i].is_none())
}

fn first_free_anywhere(
    slots: &[Option<[u8; PK6_STORED_SIZE]>],
    preferred_box: usize,
    max_per_box: usize,
) -> Option<usize> {
    if let Some(idx) = first_free_in_box(slots, preferred_box, max_per_box) {
        return Some(idx);
    }
    let box_count = slots.len() / SLOTS_PER_BOX;
    for b in 0..box_count {
        if b == preferred_box {
            continue;
        }
        if let Some(idx) = first_free_in_box(slots, b, max_per_box) {
            return Some(idx);
        }
    }
    None
}

fn count_in_box(
    slots: &[Option<[u8; PK6_STORED_SIZE]>],
    box_idx: usize,
    max_per_box: usize,
) -> usize {
    let start = box_idx * SLOTS_PER_BOX;
    let end = (start + max_per_box.min(SLOTS_PER_BOX)).min(slots.len());
    if start >= end {
        return 0;
    }
    slots[start..end].iter().filter(|s| s.is_some()).count()
}

pub fn draw_pokebank_modal(
    ctx: &egui::Context,
    icons: &mut HashMap<PathBuf, TextureHandle>,
    data_dir: &Path,
    app_language: u8,
) {
    let Ok(mut st) = bank_ui().lock() else { return };
    if !st.open {
        return;
    }
    let fr = app_language == 1;
    let screen = ctx.content_rect();
    let mut close = false;

    egui::Area::new(egui::Id::new("blueorb_pokebank_scrim"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .interactable(true)
        .show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(r, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(4, 6, 10, 186));
            if resp.clicked() && st.pending_conflict.is_none() && st.stats_modal.is_none() {
                close = true;
            }
        });

    let win_w = (screen.width() - 32.0).clamp(640.0, 980.0);
    let win_h = (screen.height() - 32.0).clamp(480.0, 710.0);

    egui::Area::new(egui::Id::new("blueorb_pokebank_modal"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_min_size(Vec2::new(win_w, win_h));
            ui.set_max_size(Vec2::new(win_w, win_h));
            let rect = Rect::from_min_size(ui.max_rect().min, Vec2::new(win_w, win_h));
            controller_ui::paint_sapphire_backdrop(ui.painter(), rect, 14);

            egui::Frame::NONE
                .inner_margin(egui::Margin { left: 18, right: 18, top: 14, bottom: 14 })
                .show(ui, |ui| {
                    let cw = (win_w - 36.0).max(520.0);
                    ui.set_min_width(cw);
                    ui.set_max_width(cw);

                    // Top bar
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Pokémon Bank")
                                .size(18.0)
                                .strong()
                                .color(Color32::WHITE),
                        );
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(if fr {
                                "Boîtes PC uniquement (Équipe jamais touchée)"
                            } else {
                                "PC Boxes Only (Party/Team is never touched)"
                            })
                            .size(11.5)
                            .color(ACCENT_CYAN),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if controller_ui::secondary_button(ui, 76.0, 28.0, if fr { "Fermer" } else { "Close" }, true) {
                                close = true;
                            }
                        });
                    });
                    ui.add_space(10.0);

                    // Sleek Categorized Visual Game Selector (Generation filter bar + horizontal game cards)
                    let mut switch_game: Option<u64> = None;
                    let save_count = SUPPORTED_BANK_TITLES
                        .iter()
                        .filter(|&&t| save_path_for_title(data_dir, t).is_file())
                        .count();

                    egui::Frame::NONE
                        .fill(Color32::from_rgba_unmultiplied(12, 16, 26, 178))
                        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 24)))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(egui::Margin { left: 10, right: 10, top: 8, bottom: 8 })
                        .show(ui, |ui| {
                            ui.set_min_width((cw - 22.0).max(200.0));
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                let filters: [(u8, &str); 8] = [
                                    (0, if fr { "Tous" } else { "All" }),
                                    (1, "Gen 1 · GB"),
                                    (2, "Gen 2 · GBC"),
                                    (3, "Gen 3 · GBA"),
                                    (4, "Gen 4 · DS"),
                                    (5, "Gen 5 · DS"),
                                    (6, "Gen 6 · 3DS"),
                                    (7, "Gen 7 · 3DS"),
                                ];
                                for (code, label) in filters {
                                    let active = st.game_filter_gen == code;
                                    let is_wip_tab = code == 4 || code == 5;
                                    let fill = if active {
                                        if is_wip_tab {
                                            Color32::from_rgb(218, 128, 22)
                                        } else {
                                            Color32::from_rgb(30, 126, 242)
                                        }
                                    } else {
                                        Color32::from_rgba_unmultiplied(255, 255, 255, 10)
                                    };
                                    let txt_col = if active {
                                        Color32::WHITE
                                    } else if is_wip_tab {
                                        Color32::from_rgb(255, 206, 124)
                                    } else {
                                        TEXT_SECONDARY
                                    };
                                    let btn = egui::Button::new(RichText::new(label).size(10.8).strong().color(txt_col))
                                        .fill(fill)
                                        .stroke(Stroke::new(
                                            1.0,
                                            if active {
                                                Color32::from_rgba_unmultiplied(255, 255, 255, 110)
                                            } else {
                                                Color32::from_rgba_unmultiplied(255, 255, 255, 22)
                                            },
                                        ))
                                        .corner_radius(CornerRadius::same(7));
                                    if ui.add(btn.min_size(Vec2::new(0.0, 22.0))).clicked() {
                                        st.game_filter_gen = code;
                                    }
                                }

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let lbl = if fr {
                                        format!("Avec save ({save_count})")
                                    } else {
                                        format!("With save ({save_count})")
                                    };
                                    let toggle_fill = if st.only_with_save {
                                        Color32::from_rgba_unmultiplied(48, 209, 88, 48)
                                    } else {
                                        Color32::from_rgba_unmultiplied(255, 255, 255, 10)
                                    };
                                    let toggle_stroke = if st.only_with_save {
                                        Color32::from_rgb(72, 224, 130)
                                    } else {
                                        Color32::from_rgba_unmultiplied(255, 255, 255, 26)
                                    };
                                    let tbtn = egui::Button::new(
                                        RichText::new(lbl)
                                            .size(10.5)
                                            .color(if st.only_with_save {
                                                Color32::from_rgb(168, 248, 198)
                                            } else {
                                                TEXT_SECONDARY
                                            }),
                                    )
                                    .fill(toggle_fill)
                                    .stroke(Stroke::new(1.0, toggle_stroke))
                                    .corner_radius(CornerRadius::same(7));
                                    if ui.add(tbtn.min_size(Vec2::new(0.0, 22.0))).clicked() {
                                        st.only_with_save = !st.only_with_save;
                                    }
                                });
                            });

                            ui.add_space(7.0);

                            // Collect visible titles (when viewing "All", sort games with saves first!)
                            let mut visible: Vec<(u64, bool)> = SUPPORTED_BANK_TITLES
                                .iter()
                                .copied()
                                .filter(|&tid| match st.game_filter_gen {
                                    1 => is_gen1_title(tid),
                                    2 => is_gen2_title(tid),
                                    3 => is_gen3_title(tid),
                                    4 => is_gen4_title(tid),
                                    5 => is_gen5_title(tid),
                                    6 => !is_gb_title(tid) && !is_gen3_title(tid) && !is_nds_title(tid) && !is_gen7_title(tid),
                                    7 => is_gen7_title(tid),
                                    _ => true,
                                })
                                .map(|tid| (tid, save_path_for_title(data_dir, tid).is_file()))
                                .filter(|&(_, has_sav)| !st.only_with_save || has_sav)
                                .collect();
                            if st.game_filter_gen == 0 {
                                visible.sort_by_key(|&(tid, has_sav)| (if has_sav { 0u8 } else { 1u8 }, crate::launcher_ui::release_order(tid)));
                            }

                            if visible.is_empty() {
                                ui.label(
                                    RichText::new(if fr {
                                        "Aucune sauvegarde détectée pour ce filtre."
                                    } else {
                                        "No save files detected for this filter."
                                    })
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                                );
                            } else {
                                egui::ScrollArea::horizontal()
                                    .id_salt("pokebank_game_cards_strip")
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 7.0;
                                            for (tid, has_save) in visible {
                                                let spec = spec_for_title(tid);
                                                let selected = st.selected_game == tid;
                                                let is_beta = is_nds_title(tid);
                                                let card_size = Vec2::new(146.0, 44.0);
                                                let (rect, resp) = ui.allocate_exact_size(card_size, Sense::click());
                                                let hovered = resp.hovered();

                                                let bg = if selected {
                                                    Color32::from_rgba_unmultiplied(
                                                        spec.accent.r(),
                                                        spec.accent.g(),
                                                        spec.accent.b(),
                                                        54,
                                                    )
                                                } else if hovered {
                                                    Color32::from_rgba_unmultiplied(36, 44, 62, 224)
                                                } else if has_save {
                                                    Color32::from_rgba_unmultiplied(22, 27, 40, 218)
                                                } else {
                                                    Color32::from_rgba_unmultiplied(16, 19, 28, 170)
                                                };
                                                let border = if selected {
                                                    Stroke::new(1.8, spec.accent)
                                                } else if hovered {
                                                    Stroke::new(1.1, Color32::from_rgba_unmultiplied(255, 255, 255, 92))
                                                } else {
                                                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 22))
                                                };

                                                ui.painter().rect_filled(rect, CornerRadius::same(10), bg);
                                                ui.painter().rect_stroke(rect, CornerRadius::same(10), border, StrokeKind::Inside);

                                                // Mini game emblem badge on the left
                                                let badge_rect = Rect::from_min_size(
                                                    Pos2::new(rect.left() + 7.0, rect.center().y - 14.0),
                                                    Vec2::splat(28.0),
                                                );
                                                ui.painter().rect_filled(badge_rect, CornerRadius::same(7), spec.grad_top);
                                                ui.painter().rect_stroke(
                                                    badge_rect,
                                                    CornerRadius::same(7),
                                                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 70)),
                                                    StrokeKind::Inside,
                                                );
                                                ui.painter().text(
                                                    badge_rect.center(),
                                                    Align2::CENTER_CENTER,
                                                    spec.emblem_letter,
                                                    FontId::monospace(10.5),
                                                    Color32::WHITE,
                                                );

                                                // Title + optional BETA pill
                                                let tx = badge_rect.right() + 7.0;
                                                let title_col = if selected || has_save { Color32::WHITE } else { TEXT_SECONDARY };
                                                ui.painter().text(
                                                    Pos2::new(tx, rect.top() + 14.0),
                                                    Align2::LEFT_CENTER,
                                                    controller_ui::truncate_label(spec.short_name, if is_beta { 11 } else { 15 }),
                                                    FontId::proportional(11.4),
                                                    title_col,
                                                );
                                                if is_beta {
                                                    let bpill = Rect::from_min_size(
                                                        Pos2::new(rect.right() - 34.0, rect.top() + 6.0),
                                                        Vec2::new(28.0, 12.0),
                                                    );
                                                    ui.painter().rect_filled(bpill, CornerRadius::same(4), Color32::from_rgb(235, 138, 18));
                                                    ui.painter().text(
                                                        bpill.center(),
                                                        Align2::CENTER_CENTER,
                                                        "WIP",
                                                        FontId::monospace(7.5),
                                                        Color32::from_rgb(18, 12, 6),
                                                    );
                                                }

                                                // Status dot + platform label
                                                let (dot_col, status_txt) = if has_save {
                                                    (
                                                        Color32::from_rgb(52, 218, 108),
                                                        if fr { "Save prête" } else { "Save ready" },
                                                    )
                                                } else {
                                                    (
                                                        Color32::from_rgb(104, 114, 136),
                                                        if fr { "Aucune save" } else { "No save" },
                                                    )
                                                };
                                                let sy = rect.bottom() - 12.5;
                                                ui.painter().circle_filled(Pos2::new(tx + 3.0, sy), 2.8, dot_col);
                                                ui.painter().text(
                                                    Pos2::new(tx + 9.0, sy),
                                                    Align2::LEFT_CENTER,
                                                    status_txt,
                                                    FontId::proportional(9.5),
                                                    if has_save {
                                                        Color32::from_rgb(168, 242, 194)
                                                    } else {
                                                        TEXT_MUTED
                                                    },
                                                );

                                                if resp.clicked() && !selected {
                                                    switch_game = Some(tid);
                                                }
                                            }
                                        });
                                    });
                            }
                        });
                    if let Some(tid) = switch_game {
                        if st.pending_conflict.is_none() {
                            st.selected_game = tid;
                            st.game_box = 0;
                            reload_selected_game(&mut st, data_dir);
                        }
                    }

                    if is_nds_title(st.selected_game) {
                        ui.add_space(6.0);
                        egui::Frame::NONE
                            .fill(Color32::from_rgb(64, 44, 14))
                            .stroke(Stroke::new(1.0, Color32::from_rgb(235, 162, 42)))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(egui::Margin::symmetric(10, 5))
                            .show(ui, |ui| {
                                ui.set_width((cw - 22.0).max(200.0));
                                ui.label(
                                    RichText::new(if fr {
                                        "⚠ Nintendo DS (WIP) : la Pokémon Bank n'est pas encore entièrement testée sur les jeux DS (Gen 4 & Gen 5). Fais attention et garde une copie de ta sauvegarde .sav avant tout transfert (une sauvegarde auto .bank.bak est créée)."
                                    } else {
                                        "⚠ Nintendo DS (WIP): Pokémon Bank is not yet thoroughly tested for DS games (Gen 4 & Gen 5). Please be careful and keep a backup of your .sav file before transferring (an automatic .bank.bak backup is created)."
                                    })
                                    .size(11.3)
                                    .color(Color32::from_rgb(255, 224, 152)),
                                );
                            });
                    }

                    // Status banner
                    if let Some((ref msg, is_err)) = st.status_msg {
                        ui.add_space(6.0);
                        let (fill, stroke, txt_c) = if is_err {
                            (Color32::from_rgb(66, 20, 28), Color32::from_rgb(206, 78, 90), Color32::from_rgb(255, 198, 204))
                        } else {
                            (Color32::from_rgb(16, 48, 36), Color32::from_rgb(54, 170, 118), Color32::from_rgb(168, 246, 202))
                        };
                        egui::Frame::NONE
                            .fill(fill)
                            .stroke(Stroke::new(1.0, stroke))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(egui::Margin::symmetric(10, 5))
                            .show(ui, |ui| {
                                ui.set_width((cw - 22.0).max(200.0));
                                ui.label(RichText::new(msg).size(11.8).color(txt_c));
                            });
                    }
                    ui.add_space(10.0);

                    // Dual Box Panes (Left = Game PC Box, Right = Pokémon Bank Box)
                    let pane_gap = 12.0;
                    let pane_w = ((cw - pane_gap) * 0.5).floor();
                    let mut do_deposit = false;
                    let mut do_withdraw = false;

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = pane_gap;

                        // LEFT PANE: Game PC Box
                        controller_ui::frosted_card(ui, pane_w, |ui, icw| {
                            let max_per_box = slots_per_box_for_title(st.selected_game);
                            let box_used = st
                                .game_slots
                                .as_ref()
                                .map(|s| count_in_box(s, st.game_box, max_per_box))
                                .unwrap_or(0);
                            ui.horizontal(|ui| {
                                let gspec = crate::launcher_ui::spec_for_title(st.selected_game);
                                let max_boxes = box_count_for_title(st.selected_game);
                                ui.label(RichText::new(format!("{} PC", gspec.short_name)).size(13.5).strong().color(Color32::WHITE));
                                ui.label(
                                    RichText::new(format!("{box_used}/{max_per_box}"))
                                        .size(11.0)
                                        .monospace()
                                        .color(if box_used >= max_per_box {
                                            Color32::from_rgb(255, 190, 75)
                                        } else {
                                            TEXT_SECONDARY
                                        }),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if controller_ui::secondary_button(ui, 28.0, 24.0, ">", st.game_box + 1 < max_boxes) {
                                        st.game_box += 1;
                                        st.selected_game_slot = None;
                                    }
                                    let box_custom_name = st
                                        .game_box_names
                                        .get(st.game_box)
                                        .map(|s| s.trim())
                                        .filter(|s| !s.is_empty());
                                    let box_label = match box_custom_name {
                                        Some(name) if fr => {
                                            format!("Boîte {}/{} · {}", st.game_box + 1, max_boxes, name)
                                        }
                                        Some(name) => {
                                            format!("Box {}/{} · {}", st.game_box + 1, max_boxes, name)
                                        }
                                        None if fr => {
                                            format!("Boîte {}/{}", st.game_box + 1, max_boxes)
                                        }
                                        None => {
                                            format!("Box {}/{}", st.game_box + 1, max_boxes)
                                        }
                                    };
                                    ui.label(
                                        RichText::new(box_label)
                                            .size(11.5)
                                            .monospace()
                                            .color(TEXT_PRIMARY),
                                    );
                                    if controller_ui::secondary_button(ui, 28.0, 24.0, "<", st.game_box > 0) {
                                        st.game_box -= 1;
                                        st.selected_game_slot = None;
                                    }
                                });
                            });
                            ui.add_space(8.0);

                            if let Some(ref err) = st.game_err {
                                let display_err = if err == "__NO_SAVE__" {
                                    if fr {
                                        "Aucune sauvegarde trouvée pour ce jeu (lance le jeu et sauvegarde une première fois, ou fais un clic droit sur le jeu pour importer un .sav)."
                                    } else {
                                        "No save file found for this game yet (launch & save in-game first, or right-click the game card to import a .sav)."
                                    }
                                } else {
                                    err.as_str()
                                };
                                ui.add_space(40.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(RichText::new(display_err).size(12.0).color(TEXT_SECONDARY));
                                });
                                ui.add_space(40.0);
                            } else if let Some(ref slots) = st.game_slots {
                                let clicked = draw_box_grid(
                                    ui,
                                    ctx,
                                    icons,
                                    data_dir,
                                    icw,
                                    slots,
                                    st.game_box,
                                    max_per_box,
                                    st.selected_game_slot,
                                    "game_pc",
                                );
                                if let Some(idx) = clicked {
                                    st.selected_game_slot = Some(idx);
                                    st.selected_bank_slot = None;
                                }
                            }
                        });

                        // RIGHT PANE: Pokémon Bank Box
                        controller_ui::frosted_card(ui, pane_w, |ui, icw| {
                            let bank_used = count_in_box(&st.bank_slots, st.bank_box, SLOTS_PER_BOX);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Pokémon Bank").size(13.5).strong().color(ACCENT_CYAN));
                                ui.label(
                                    RichText::new(format!("{bank_used}/{SLOTS_PER_BOX}"))
                                        .size(11.0)
                                        .monospace()
                                        .color(if bank_used >= SLOTS_PER_BOX {
                                            Color32::from_rgb(255, 190, 75)
                                        } else {
                                            TEXT_SECONDARY
                                        }),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if controller_ui::secondary_button(ui, 28.0, 24.0, ">", st.bank_box + 1 < BANK_BOX_COUNT) {
                                        st.bank_box += 1;
                                        st.selected_bank_slot = None;
                                    }
                                    ui.label(
                                        RichText::new(if fr {
                                            format!("Banque {}/{}", st.bank_box + 1, BANK_BOX_COUNT)
                                        } else {
                                            format!("Bank {}/{}", st.bank_box + 1, BANK_BOX_COUNT)
                                        })
                                        .size(11.5)
                                        .monospace()
                                        .color(TEXT_PRIMARY),
                                    );
                                    if controller_ui::secondary_button(ui, 28.0, 24.0, "<", st.bank_box > 0) {
                                        st.bank_box -= 1;
                                        st.selected_bank_slot = None;
                                    }
                                });
                            });
                            ui.add_space(8.0);

                            let clicked = draw_box_grid(
                                ui,
                                ctx,
                                icons,
                                data_dir,
                                icw,
                                &st.bank_slots,
                                st.bank_box,
                                SLOTS_PER_BOX,
                                st.selected_bank_slot,
                                "bank_pc",
                            );
                            if let Some(idx) = clicked {
                                st.selected_bank_slot = Some(idx);
                                st.selected_game_slot = None;
                            }
                        });
                    });

                    ui.add_space(10.0);
                    // Bottom Pokémon Action Bar + "See Stats" button
                    let selected_pk: Option<([u8; PK6_STORED_SIZE], bool)> = if let Some(gidx) = st.selected_game_slot {
                        st.game_slots.as_ref().and_then(|s| s.get(gidx)).and_then(|o| o.as_ref()).map(|pk| (*pk, true))
                    } else if let Some(bidx) = st.selected_bank_slot {
                        st.bank_slots.get(bidx).and_then(|o| o.as_ref()).map(|pk| (*pk, false))
                    } else {
                        None
                    };
                    let mut open_stats_for: Option<[u8; PK6_STORED_SIZE]> = None;

                    egui::Frame::NONE
                        .fill(BG_CARD)
                        .stroke(Stroke::new(1.0, BORDER_STRONG))
                        .corner_radius(CornerRadius::same(11))
                        .inner_margin(egui::Margin::symmetric(14, 10))
                        .show(ui, |ui| {
                            ui.set_min_width((cw - 30.0).max(200.0));
                            if let Some((pk, from_game)) = selected_pk {
                                let sum = summarize_pk6(&pk);
                                let sprite = get_or_request_sprite(ctx, icons, data_dir, sum.species, sum.is_shiny);
                                ui.horizontal(|ui| {
                                    let (srect, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                                    ui.painter().rect_filled(srect, CornerRadius::same(7), BG_WELL);
                                    if let Some(tex) = sprite {
                                        ui.painter().image(
                                            tex,
                                            srect.shrink(2.0),
                                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                            Color32::WHITE,
                                        );
                                    }
                                    ui.add_space(4.0);
                                    let shiny_tag = if sum.is_shiny { " ★" } else { "" };
                                    ui.label(
                                        RichText::new(format!("#{:03} {}{}", sum.species, sum.nickname, shiny_tag))
                                            .size(13.0)
                                            .strong()
                                            .color(if sum.is_shiny { Color32::from_rgb(255, 214, 80) } else { Color32::WHITE }),
                                    );
                                    egui::Frame::NONE
                                        .fill(controller_ui::SAPPHIRE_BLUE)
                                        .corner_radius(CornerRadius::same(5))
                                        .inner_margin(egui::Margin::symmetric(6, 1))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(if fr {
                                                    format!("Niv. {}", sum.level)
                                                } else {
                                                    format!("Lv. {}", sum.level)
                                                })
                                                .size(11.0)
                                                .strong()
                                                .color(Color32::WHITE),
                                            );
                                        });
                                    ui.label(
                                        RichText::new(nature_name(sum.nature, fr))
                                            .size(11.5)
                                            .color(TEXT_SECONDARY),
                                    );
                                    if is_nds_title(st.selected_game) {
                                        egui::Frame::NONE
                                            .fill(Color32::from_rgb(76, 50, 14))
                                            .stroke(Stroke::new(1.0, Color32::from_rgb(235, 162, 42)))
                                            .corner_radius(CornerRadius::same(5))
                                            .inner_margin(egui::Margin::symmetric(6, 1))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new(if fr {
                                                        "⚠ DS WIP · Fais attention"
                                                    } else {
                                                        "⚠ DS WIP · Use caution"
                                                    })
                                                    .size(10.5)
                                                    .strong()
                                                    .color(Color32::from_rgb(255, 214, 128)),
                                                );
                                            });
                                    }

                                    // Right-aligned buttons: Transfer + See Stats
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if from_game {
                                            if controller_ui::primary_button(
                                                ui,
                                                178.0,
                                                30.0,
                                                if fr { "Déposer en Banque ->" } else { "Deposit to Bank ->" },
                                            ) {
                                                do_deposit = true;
                                            }
                                        } else {
                                            let gspec = crate::launcher_ui::spec_for_title(st.selected_game);
                                            let can_withdraw = st.game_slots.is_some();
                                            let lbl = if fr {
                                                format!("<- Vers {}", gspec.short_name)
                                            } else {
                                                format!("<- To {}", gspec.short_name)
                                            };
                                            if can_withdraw && controller_ui::primary_button(ui, 178.0, 30.0, &lbl) {
                                                do_withdraw = true;
                                            } else if !can_withdraw {
                                                let _ = controller_ui::secondary_button(
                                                    ui,
                                                    150.0,
                                                    30.0,
                                                    if fr { "Aucune save cible" } else { "No Target Save" },
                                                    false,
                                                );
                                            }
                                        }
                                        ui.add_space(8.0);
                                        if controller_ui::secondary_button(
                                            ui,
                                            112.0,
                                            30.0,
                                            if fr { "Voir Stats" } else { "See Stats" },
                                            true,
                                        ) {
                                            open_stats_for = Some(pk);
                                        }
                                    });
                                });
                            } else {
                                ui.label(
                                    RichText::new(if fr {
                                        "Clique sur un Pokémon dans le PC du jeu ou dans la Banque pour voir ses stats ou le transférer."
                                    } else {
                                        "Click any Pokémon in the Game PC or Pokémon Bank to inspect its stats or transfer it."
                                    })
                                    .size(12.0)
                                    .color(TEXT_SECONDARY),
                                );
                            }
                        });
                    if let Some(pk) = open_stats_for {
                        st.stats_modal = Some(pk);
                    }

                    // Confirm before every Nintendo DS transfer (WIP warning)
                    if (do_deposit || do_withdraw) && is_nds_title(st.selected_game) {
                        let gspec = crate::launcher_ui::spec_for_title(st.selected_game);
                        let confirm = rfd::MessageDialog::new()
                            .set_level(rfd::MessageLevel::Warning)
                            .set_title(if fr {
                                format!("Attention — {} (DS WIP)", gspec.full_name)
                            } else {
                                format!("Warning — {} (DS WIP)", gspec.full_name)
                            })
                            .set_description(if fr {
                                "La Pokémon Bank n'est pas encore entièrement testée pour les jeux Nintendo DS (Gen 4 & Gen 5).\n\nFais attention et garde une copie de ta sauvegarde .sav avant de continuer (une copie .bank.bak est aussi créée automatiquement).\n\nVeux-tu quand même transférer ce Pokémon ?"
                            } else {
                                "Pokémon Bank is not yet thoroughly tested for Nintendo DS games (Gen 4 & Gen 5).\n\nPlease be careful and keep a backup of your .sav file before continuing (an automatic .bank.bak backup is also created).\n\nDo you still want to transfer this Pokémon?"
                            })
                            .set_buttons(rfd::MessageButtons::YesNo)
                            .show();
                        if confirm != rfd::MessageDialogResult::Yes {
                            do_deposit = false;
                            do_withdraw = false;
                        }
                    }

                    // Execute Deposit (Game PC -> Bank)
                    if do_deposit {
                        if let Some(gidx) = st.selected_game_slot {
                            if let Some(dest) = first_free_anywhere(&st.bank_slots, st.bank_box, SLOTS_PER_BOX) {
                                let pk_opt = st.game_slots.as_mut().and_then(|s| s[gidx].take());
                                if let Some(pk) = pk_opt {
                                    let sum = summarize_pk6(&pk);
                                    st.bank_slots[dest] = Some(pk);
                                    let sp = save_path_for_title(data_dir, st.selected_game);
                                    let res = save_bank_slots(data_dir, &st.bank_slots)
                                        .and_then(|_| write_game_pc_boxes(&sp, st.game_slots.as_ref().unwrap()));
                                    match res {
                                        Ok(()) => {
                                            st.selected_game_slot = None;
                                            st.status_msg = Some((
                                                format!("Deposited {} into Bank Box {}!", sum.nickname, dest / SLOTS_PER_BOX + 1),
                                                false,
                                            ));
                                        }
                                        Err(e) => {
                                            // Rollback both in memory AND on disk (bank.bin) to prevent duplication
                                            st.bank_slots[dest] = None;
                                            let _ = save_bank_slots(data_dir, &st.bank_slots);
                                            if let Some(gs) = st.game_slots.as_mut() {
                                                gs[gidx] = Some(pk);
                                            }
                                            st.status_msg = Some((e, true));
                                        }
                                    }
                                }
                            } else {
                                st.status_msg = Some(("Pokémon Bank is full!".to_owned(), true));
                            }
                        }
                    }

                    // Execute Withdraw (Bank -> Game PC) with automatic backward-transfer conflict detection!
                    if do_withdraw {
                        if let Some(bidx) = st.selected_bank_slot {
                            if let Some(pk) = st.bank_slots.get(bidx).and_then(|o| *o) {
                                let target_tid = st.selected_game;
                                let conflicts = check_transfer_conflicts(&pk, target_tid);
                                if !conflicts.is_empty() {
                                    st.pending_conflict = Some(PendingConflict {
                                        bank_slot_idx: bidx,
                                        target_title_id: target_tid,
                                        pk6: pk,
                                        summary: summarize_pk6(&pk),
                                        conflicts,
                                    });
                                } else {
                                    let prepared = resolve_transfer_conflicts(&pk, target_tid);
                                    complete_withdraw(&mut st, data_dir, bidx, prepared, false);
                                }
                            }
                        }
                    }
                });
        });

    // Backward-Transfer Conflict Resolver Dialog (if triggered)
    if let Some(conflict) = st.pending_conflict.clone() {
        let mut choice: Option<u8> = None; // 0 = cancel, 1 = auto-fix & move, 2 = auto-fix & copy (keep original)
        let cw = 520.0f32.min((screen.width() - 40.0).max(340.0));
        let ch = (240.0 + conflict.conflicts.len() as f32 * 22.0).min(420.0);

        egui::Area::new(egui::Id::new("blueorb_bank_conflict_modal"))
            .order(egui::Order::Tooltip)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_min_size(Vec2::new(cw, ch));
                ui.set_max_size(Vec2::new(cw, ch));
                let r = Rect::from_min_size(ui.max_rect().min, Vec2::new(cw, ch));
                ui.painter().rect_filled(r, CornerRadius::same(14), Color32::from_rgba_unmultiplied(20, 22, 32, 252));
                ui.painter().rect_stroke(r, CornerRadius::same(14), Stroke::new(1.5, Color32::from_rgb(255, 159, 10)), StrokeKind::Inside);

                egui::Frame::NONE.inner_margin(egui::Margin::same(18)).show(ui, |ui| {
                    let iw = (cw - 36.0).max(260.0);
                    ui.set_min_width(iw);
                    ui.set_max_width(iw);
                    let target_name = crate::launcher_ui::spec_for_title(conflict.target_title_id).full_name;
                    ui.label(
                        RichText::new(if fr {
                            format!("Conflit de retour arrière — {} -> {}", conflict.summary.nickname, target_name)
                        } else {
                            format!("Backward Transfer Conflict — {} -> {}", conflict.summary.nickname, target_name)
                        })
                        .size(15.0)
                        .strong()
                        .color(Color32::from_rgb(255, 198, 106)),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(if fr {
                            "Ce Pokémon possède des éléments d'une version plus récente incompatibles avec ce jeu :"
                        } else {
                            "This Pokémon has data from a newer game that cannot exist in this older version:"
                        })
                        .size(12.0)
                        .color(TEXT_SECONDARY),
                    );
                    ui.add_space(8.0);
                    for c in &conflict.conflicts {
                        ui.label(RichText::new(format!("• {}", c.describe(fr))).size(11.8).color(TEXT_PRIMARY));
                    }
                    let has_blocker = conflict.conflicts.iter().any(TransferConflict::is_blocking);
                    ui.add_space(14.0);
                    if has_blocker {
                        if controller_ui::danger_button(
                            ui,
                            iw,
                            32.0,
                            if fr { "Fermer (garder en Banque)" } else { "Close (Keep in Bank)" },
                        ) {
                            choice = Some(0);
                        }
                    } else {
                        if controller_ui::primary_button(
                            ui,
                            iw,
                            32.0,
                            if fr {
                                "Corriger & Copier (garder l'original intact en Banque)"
                            } else {
                                "Auto-Fix & Copy (Keep Original Safe in Bank)"
                            },
                        ) {
                            choice = Some(2);
                        }
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            let half = ((iw - 8.0) * 0.5).floor();
                            if controller_ui::secondary_button(
                                ui,
                                half,
                                30.0,
                                if fr { "Corriger & Déplacer" } else { "Auto-Fix & Move" },
                                true,
                            ) {
                                choice = Some(1);
                            }
                            if controller_ui::danger_button(ui, half, 30.0, if fr { "Annuler" } else { "Cancel" }) {
                                choice = Some(0);
                            }
                        });
                    }
                });
            });

        if let Some(c) = choice {
            st.pending_conflict = None;
            if st.selected_game == conflict.target_title_id {
                match c {
                    1 => {
                        let fixed = resolve_transfer_conflicts(&conflict.pk6, conflict.target_title_id);
                        complete_withdraw(&mut st, data_dir, conflict.bank_slot_idx, fixed, false);
                    }
                    2 => {
                        let fixed = resolve_transfer_conflicts(&conflict.pk6, conflict.target_title_id);
                        complete_withdraw(&mut st, data_dir, conflict.bank_slot_idx, fixed, true);
                    }
                    _ => {}
                }
            }
        }
    }

    // 3DS-Style Pokémon Stats & Hexagonal Radar Modal
    if let Some(pk) = st.stats_modal {
        let sum = summarize_pk6(&pk);
        let sprite = get_or_request_sprite(ctx, icons, data_dir, sum.species, sum.is_shiny);
        let mut close_stats = ctx.input(|i| i.key_pressed(egui::Key::Escape));

        egui::Area::new(egui::Id::new("blueorb_pokebank_stats_scrim"))
            .order(egui::Order::Tooltip)
            .fixed_pos(screen.min)
            .interactable(true)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(r, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(4, 6, 12, 175));
                if resp.clicked() {
                    close_stats = true;
                }
            });

        let sw = (screen.width() - 64.0).clamp(580.0, 680.0);
        let sh = (screen.height() - 48.0).clamp(430.0, 470.0);
        egui::Area::new(egui::Id::new("blueorb_pokebank_stats_modal"))
            .order(egui::Order::Tooltip)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_min_size(Vec2::new(sw, sh));
                ui.set_max_size(Vec2::new(sw, sh));
                let rect = Rect::from_min_size(ui.max_rect().min, Vec2::new(sw, sh));
                controller_ui::paint_sapphire_backdrop(ui.painter(), rect, 14);

                egui::Frame::NONE
                    .inner_margin(egui::Margin::symmetric(18, 14))
                    .show(ui, |ui| {
                        let inner_w = (sw - 36.0).max(520.0);
                        ui.set_min_width(inner_w);
                        ui.set_max_width(inner_w);
                        // Header bar
                        ui.horizontal(|ui| {
                            let shiny_tag = if sum.is_shiny { " ★ SHINY" } else { "" };
                            ui.label(
                                RichText::new(format!("#{:03} {}{}", sum.species, sum.nickname, shiny_tag))
                                    .size(16.5)
                                    .strong()
                                    .color(if sum.is_shiny { Color32::from_rgb(255, 214, 80) } else { Color32::WHITE }),
                            );
                            ui.add_space(6.0);
                            egui::Frame::NONE
                                .fill(controller_ui::SAPPHIRE_BLUE)
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(8, 2))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!("Lv. {}", sum.level))
                                            .size(12.0)
                                            .strong()
                                            .color(Color32::WHITE),
                                    );
                                });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if controller_ui::secondary_button(ui, 82.0, 28.0, if fr { "Fermer" } else { "Close" }, true) {
                                    close_stats = true;
                                }
                            });
                        });
                        ui.add_space(12.0);

                        // Body: Left (Sprite + Identity + Moves) | Right (3DS Hexagonal Radar Graph)
                        ui.horizontal_top(|ui| {
                            let left_w = 246.0;
                            ui.vertical(|ui| {
                                ui.set_min_width(left_w);
                                ui.set_max_width(left_w);

                                // Sprite pedestal card
                                egui::Frame::NONE
                                    .fill(BG_CARD)
                                    .stroke(Stroke::new(
                                        1.2,
                                        if sum.is_shiny { Color32::from_rgb(255, 214, 80) } else { BORDER_STRONG },
                                    ))
                                    .corner_radius(CornerRadius::same(11))
                                    .inner_margin(egui::Margin::symmetric(12, 10))
                                    .show(ui, |ui| {
                                        ui.set_min_width(left_w - 26.0);
                                        ui.vertical_centered(|ui| {
                                            let (srect, _) = ui.allocate_exact_size(Vec2::splat(104.0), Sense::hover());
                                            ui.painter().circle_filled(
                                                srect.center(),
                                                48.0,
                                                Color32::from_rgba_unmultiplied(10, 132, 255, 28),
                                            );
                                            if let Some(tex) = sprite {
                                                ui.painter().image(
                                                    tex,
                                                    srect,
                                                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                                    Color32::WHITE,
                                                );
                                            } else {
                                                ui.painter().text(
                                                    srect.center(),
                                                    Align2::CENTER_CENTER,
                                                    format!("#{:03}", sum.species),
                                                    FontId::proportional(16.0),
                                                    TEXT_SECONDARY,
                                                );
                                            }
                                            ui.add_space(4.0);
                                            let origin_lbl = match sum.origin_game {
                                                24 => "Pokémon X",
                                                25 => "Pokémon Y",
                                                26 => "Alpha Sapphire",
                                                27 => "Omega Ruby",
                                                30 => "Pokémon Sun",
                                                31 => "Pokémon Moon",
                                                32 => "Ultra Sun",
                                                33 => "Ultra Moon",
                                                35 => "Game Boy (Gen 1)",
                                                36 => "Game Boy Color (Gen 2)",
                                                _ => "Pokémon",
                                            };
                                            let ot_str = if sum.ot_name.is_empty() { "---" } else { sum.ot_name.as_str() };
                                            ui.label(
                                                RichText::new(format!(
                                                    "{}  ·  {}: {}",
                                                    nature_name(sum.nature, fr),
                                                    if fr { "DO" } else { "OT" },
                                                    ot_str
                                                ))
                                                .size(11.5)
                                                .color(ACCENT_CYAN),
                                            );
                                            ui.label(RichText::new(origin_lbl).size(10.5).color(TEXT_SECONDARY));
                                        });
                                    });

                                ui.add_space(10.0);

                                // Moves card
                                egui::Frame::NONE
                                    .fill(BG_CARD)
                                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                                    .corner_radius(CornerRadius::same(11))
                                    .inner_margin(egui::Margin::symmetric(12, 10))
                                    .show(ui, |ui| {
                                        ui.set_min_width(left_w - 26.0);
                                        ui.label(
                                            RichText::new(if fr { "ATTAQUES" } else { "MOVES" })
                                                .size(10.5)
                                                .strong()
                                                .color(TEXT_SECONDARY),
                                        );
                                        ui.add_space(6.0);
                                        let mut count = 0;
                                        for &mv in &sum.moves {
                                            if mv == 0 {
                                                continue;
                                            }
                                            count += 1;
                                            egui::Frame::NONE
                                                .fill(BG_WELL)
                                                .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                                                .corner_radius(CornerRadius::same(7))
                                                .inner_margin(egui::Margin::symmetric(10, 5))
                                                .show(ui, |ui| {
                                                    ui.set_min_width(left_w - 48.0);
                                                    ui.label(
                                                        RichText::new(move_name(mv, fr))
                                                            .size(12.0)
                                                            .strong()
                                                            .color(TEXT_PRIMARY),
                                                    );
                                                });
                                            ui.add_space(4.0);
                                        }
                                        if count == 0 {
                                            ui.label(
                                                RichText::new(if fr { "Aucune attaque" } else { "No moves" })
                                                    .size(11.5)
                                                    .color(TEXT_MUTED),
                                            );
                                        }
                                    });
                            });

                            ui.add_space(14.0);

                            // Right panel: 3DS Hexagonal Radar Graph
                            let right_w = (inner_w - left_w - 14.0).max(280.0);
                            egui::Frame::NONE
                                .fill(BG_CARD)
                                .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                                .corner_radius(CornerRadius::same(11))
                                .inner_margin(egui::Margin::symmetric(14, 12))
                                .show(ui, |ui| {
                                    ui.vertical(|ui| {
                                        let rcw = (right_w - 28.0).max(240.0);
                                        ui.set_min_width(rcw);
                                        ui.set_max_width(rcw);
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(if fr { "GRAPHIQUE DES STATS (3DS)" } else { "STAT RADAR (3DS)" })
                                                    .size(10.5)
                                                    .strong()
                                                    .color(TEXT_SECONDARY),
                                            );
                                            let iv_total: u16 = sum.ivs.iter().map(|&v| v as u16).sum();
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                ui.label(
                                                    RichText::new(format!("IV {iv_total}/186"))
                                                        .size(10.5)
                                                        .monospace()
                                                        .color(ACCENT_CYAN),
                                                );
                                            });
                                        });
                                        ui.add_space(6.0);

                                        let chart_size = Vec2::new(rcw, 268.0);
                                        let (crect, _) = ui.allocate_exact_size(chart_size, Sense::hover());
                                        let painter = ui.painter();
                                        painter.rect_filled(crect, CornerRadius::same(9), BG_WELL);
                                        painter.rect_stroke(crect, CornerRadius::same(9), Stroke::new(1.0, BORDER_SUBTLE), StrokeKind::Inside);

                                        let center = crect.center();
                                        let max_r = (crect.height().min(crect.width()) * 0.5 - 42.0).max(56.0);

                                        // 3DS order clockwise from top: HP, Atk, Def, Spe, SpD, SpA
                                        let order_idx = [0usize, 1, 2, 5, 4, 3];
                                        let labels = if fr {
                                            ["PV", "Atq", "Déf", "Vit", "Déf.Sp", "Atq.Sp"]
                                        } else {
                                            ["HP", "Atk", "Def", "Spe", "SpD", "SpA"]
                                        };
                                        let nat_up = sum.nature / 5;
                                        let nat_dn = sum.nature % 5;
                                        let nat_stat_for_corner: [Option<u8>; 6] = [None, Some(0), Some(1), Some(2), Some(4), Some(3)];

                                        let hex_pt = |corner: usize, frac: f32| -> Pos2 {
                                            let ang = -std::f32::consts::FRAC_PI_2 + (corner as f32) * (std::f32::consts::TAU / 6.0);
                                            Pos2::new(center.x + max_r * frac * ang.cos(), center.y + max_r * frac * ang.sin())
                                        };

                                        for ring in 1..=4 {
                                            let frac = ring as f32 * 0.25;
                                            let pts: Vec<Pos2> = (0..6).map(|c| hex_pt(c, frac)).collect();
                                            painter.add(egui::Shape::closed_line(
                                                pts,
                                                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, if ring == 4 { 42 } else { 18 })),
                                            ));
                                        }
                                        for c in 0..6 {
                                            painter.line_segment(
                                                [center, hex_pt(c, 1.0)],
                                                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 20)),
                                            );
                                        }

                                        let stats = compute_pokemon_stats(&sum);
                                        let max_stat = stats.iter().copied().max().unwrap_or(100).max(50) as f32;
                                        let scale_max = (max_stat * 1.08).max(60.0);

                                        // Actual Stats polygon (3DS Summary screen style — each species has its true shape!)
                                        let stat_pts: Vec<Pos2> = (0..6)
                                            .map(|c| {
                                                let val = stats[order_idx[c]] as f32;
                                                hex_pt(c, (val / scale_max).clamp(0.10, 1.0))
                                            })
                                            .collect();
                                        let stat_fill = Color32::from_rgba_unmultiplied(10, 132, 255, 105);
                                        for c in 0..6 {
                                            painter.add(egui::Shape::convex_polygon(
                                                vec![center, stat_pts[c], stat_pts[(c + 1) % 6]],
                                                stat_fill,
                                                Stroke::NONE,
                                            ));
                                        }
                                        painter.add(egui::Shape::closed_line(
                                            stat_pts.clone(),
                                            Stroke::new(2.0, Color32::from_rgb(100, 181, 255)),
                                        ));
                                        for (c, &pt) in stat_pts.iter().enumerate() {
                                            let iv = sum.ivs[order_idx[c]];
                                            let dot_col = if iv >= 31 {
                                                Color32::from_rgb(72, 224, 130)
                                            } else {
                                                Color32::from_rgb(140, 205, 255)
                                            };
                                            painter.circle_filled(pt, 3.2, dot_col);
                                        }

                                        if sum.evs.iter().any(|&e| e > 0) {
                                            let ev_pts: Vec<Pos2> = (0..6)
                                                .map(|c| {
                                                    let ev = sum.evs[order_idx[c]] as f32;
                                                    hex_pt(c, (ev / 252.0).clamp(0.06, 1.0))
                                                })
                                                .collect();
                                            let ev_fill = Color32::from_rgba_unmultiplied(255, 204, 64, 78);
                                            for c in 0..6 {
                                                painter.add(egui::Shape::convex_polygon(
                                                    vec![center, ev_pts[c], ev_pts[(c + 1) % 6]],
                                                    ev_fill,
                                                    Stroke::NONE,
                                                ));
                                            }
                                            painter.add(egui::Shape::closed_line(
                                                ev_pts,
                                                Stroke::new(1.5, Color32::from_rgb(255, 214, 80)),
                                            ));
                                        }

                                        for c in 0..6 {
                                            let lp = hex_pt(c, 1.25);
                                            let st_val = stats[order_idx[c]];
                                            let iv = sum.ivs[order_idx[c]];
                                            let (suffix, name_col) = if nat_up != nat_dn {
                                                match nat_stat_for_corner[c] {
                                                    Some(ns) if ns == nat_up => ("+", Color32::from_rgb(255, 118, 108)),
                                                    Some(ns) if ns == nat_dn => ("-", Color32::from_rgb(100, 195, 255)),
                                                    _ => ("", TEXT_PRIMARY),
                                                }
                                            } else {
                                                ("", TEXT_PRIMARY)
                                            };
                                            let val_col = if iv >= 31 {
                                                Color32::from_rgb(72, 224, 130)
                                            } else {
                                                TEXT_PRIMARY
                                            };
                                            painter.text(
                                                Pos2::new(lp.x, lp.y - 8.0),
                                                Align2::CENTER_CENTER,
                                                format!("{}{}", labels[c], suffix),
                                                FontId::proportional(10.5),
                                                name_col,
                                            );
                                            painter.text(
                                                Pos2::new(lp.x, lp.y + 4.0),
                                                Align2::CENTER_CENTER,
                                                format!("{st_val}"),
                                                FontId::monospace(11.0),
                                                val_col,
                                            );
                                            painter.text(
                                                Pos2::new(lp.x, lp.y + 15.0),
                                                Align2::CENTER_CENTER,
                                                format!("IV {iv}"),
                                                FontId::monospace(8.5),
                                                TEXT_MUTED,
                                            );
                                        }

                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new("● Stats").size(10.5).color(Color32::from_rgb(100, 181, 255)));
                                            ui.add_space(10.0);
                                            ui.label(RichText::new("● EVs").size(10.5).color(Color32::from_rgb(255, 214, 80)));
                                            ui.add_space(10.0);
                                            ui.label(RichText::new("+ Nature").size(10.5).color(Color32::from_rgb(255, 118, 108)));
                                            ui.label(RichText::new("- Nature").size(10.5).color(Color32::from_rgb(100, 195, 255)));
                                        });
                                    });
                                });
                        });
                    });
            });

        if close_stats {
            st.stats_modal = None;
        }
    }

    if close || (st.pending_conflict.is_none() && st.stats_modal.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
        st.open = false;
        // Release Bank sprite GPU textures on close so VRAM stays light (reloaded instantly from disk cache next time)
        icons.retain(|k, _| !k.to_string_lossy().starts_with("__pk_spr_"));
        if let Ok(mut sst) = sprite_state().lock() {
            sst.requested.clear();
            sst.pending.clear();
        }
    }
}

fn complete_withdraw(
    st: &mut BankUiState,
    data_dir: &Path,
    bank_slot_idx: usize,
    pk_to_insert: [u8; PK6_STORED_SIZE],
    keep_original_in_bank: bool,
) {
    let Some(ref mut gslots) = st.game_slots else {
        st.status_msg = Some(("No target game save loaded.".to_owned(), true));
        return;
    };
    let max_per_box = slots_per_box_for_title(st.selected_game);
    let Some(dest) = first_free_anywhere(gslots, st.game_box, max_per_box) else {
        st.status_msg = Some((format!("Target game PC is full ({max_per_box}/box max)!"), true));
        return;
    };
    let sum = summarize_pk6(&pk_to_insert);
    let prev_bank = st.bank_slots[bank_slot_idx];
    gslots[dest] = Some(pk_to_insert);
    if !keep_original_in_bank {
        st.bank_slots[bank_slot_idx] = None;
    }
    let sp = save_path_for_title(data_dir, st.selected_game);
    let res = write_game_pc_boxes(&sp, gslots).and_then(|_| save_bank_slots(data_dir, &st.bank_slots));
    match res {
        Ok(()) => {
            st.selected_bank_slot = None;
            let verb = if keep_original_in_bank { "Copied (auto-fixed)" } else { "Transferred" };
            st.status_msg = Some((
                format!(
                    "{verb} {} into {} PC Box {}!",
                    sum.nickname,
                    crate::launcher_ui::spec_for_title(st.selected_game).short_name,
                    dest / SLOTS_PER_BOX + 1
                ),
                false,
            ));
        }
        Err(e) => {
            gslots[dest] = None;
            let _ = write_game_pc_boxes(&sp, gslots);
            st.bank_slots[bank_slot_idx] = prev_bank;
            st.status_msg = Some((e, true));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_box_grid(
    ui: &mut Ui,
    ctx: &egui::Context,
    icons: &mut HashMap<PathBuf, TextureHandle>,
    data_dir: &Path,
    width: f32,
    slots: &[Option<[u8; PK6_STORED_SIZE]>],
    box_idx: usize,
    max_per_box: usize,
    selected_slot: Option<usize>,
    id_prefix: &str,
) -> Option<usize> {
    let mut clicked = None;
    let (cols, rows) = if max_per_box <= 20 { (5usize, 4usize) } else { (6usize, 5usize) };
    let gap = 5.0;
    let cell_w = ((width - gap * (cols as f32 - 1.0)) / cols as f32).floor().max(40.0);
    let cell_h = if rows == 4 {
        (cell_w * 0.90).clamp(48.0, 68.0).floor()
    } else {
        (cell_w * 0.92).clamp(40.0, 58.0).floor()
    };
    let base = box_idx * SLOTS_PER_BOX;

    for row in 0..rows {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for col in 0..cols {
                let idx = base + row * cols + col;
                let pk_opt = slots.get(idx).and_then(|o| o.as_ref());
                let is_sel = selected_slot == Some(idx);

                let (rect, resp) = ui
                    .push_id((id_prefix, idx), |ui| {
                        ui.allocate_exact_size(Vec2::new(cell_w, cell_h), Sense::click())
                    })
                    .inner;

                if resp.clicked() && pk_opt.is_some() {
                    clicked = Some(idx);
                }

                if ui.is_rect_visible(rect) {
                    let bg = if is_sel {
                        Color32::from_rgba_unmultiplied(30, 144, 255, 62)
                    } else if resp.hovered() && pk_opt.is_some() {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 22)
                    } else {
                        BG_WELL
                    };
                    let border = if is_sel {
                        Stroke::new(1.6, ACCENT_CYAN)
                    } else {
                        Stroke::new(1.0, BORDER_SUBTLE)
                    };
                    ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
                    ui.painter().rect_stroke(rect, CornerRadius::same(8), border, StrokeKind::Inside);

                    if let Some(pk) = pk_opt {
                        let sum = summarize_pk6(pk);
                        if let Some(tex_id) = get_or_request_sprite(ctx, icons, data_dir, sum.species, sum.is_shiny) {
                            let img_rect = Rect::from_center_size(
                                Pos2::new(rect.center().x, rect.center().y - 4.0),
                                Vec2::splat((cell_h - 10.0).max(28.0)),
                            );
                            ui.painter().image(
                                tex_id,
                                img_rect,
                                Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        } else {
                            ui.painter().text(
                                Pos2::new(rect.center().x, rect.center().y - 4.0),
                                Align2::CENTER_CENTER,
                                format!("#{:03}", sum.species),
                                FontId::monospace(10.5),
                                TEXT_PRIMARY,
                            );
                        }
                        if sum.is_shiny {
                            ui.painter().text(
                                Pos2::new(rect.right() - 7.0, rect.top() + 8.0),
                                Align2::CENTER_CENTER,
                                "*",
                                FontId::proportional(13.0),
                                Color32::from_rgb(255, 214, 10),
                            );
                        }
                        let short_nick = controller_ui::truncate_label(&sum.nickname, 8);
                        ui.painter().text(
                            Pos2::new(rect.center().x, rect.bottom() - 6.0),
                            Align2::CENTER_CENTER,
                            short_nick,
                            FontId::proportional(8.8),
                            TEXT_SECONDARY,
                        );
                    }
                }
            }
        });
        ui.add_space(gap);
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_test_pk6(species: u16, item: u16, move1: u16, form: u8) -> [u8; PK6_STORED_SIZE] {
        let mut pk = [0u8; PK6_STORED_SIZE];
        pk[0..4].copy_from_slice(&0x1234_5678u32.to_le_bytes()); // EC
        write_u16(&mut pk, 8, species);
        write_u16(&mut pk, 10, item);
        pk[0x1D] = (form & 0x1F) << 3;
        write_u16(&mut pk, 0x5A, move1);
        pk[0x62] = 10;
        // Nickname "Pika"
        for (i, ch) in "Pika".encode_utf16().enumerate() {
            write_u16(&mut pk, 0x40 + i * 2, ch);
        }
        let chk = pk6_checksum(&pk);
        write_u16(&mut pk, 6, chk);
        pk
    }

    #[test]
    fn pk6_encrypt_decrypt_roundtrip_is_bit_exact() {
        let orig = make_test_pk6(25, 0, 85, 0);
        let enc = encrypt_pk6(&orig);
        assert_ne!(enc[8..32], orig[8..32]);
        let dec = decrypt_pk6(&enc).expect("decrypted PK6");
        assert_eq!(dec, orig);
        let sum = summarize_pk6(&dec);
        assert_eq!(sum.species, 25);
        assert_eq!(sum.nickname, "Pika");
    }

    #[test]
    fn empty_pc_slot_encrypts_with_lcrng_and_decrypts_to_none() {
        let empty_enc = encrypt_pk6(&[0u8; PK6_STORED_SIZE]);
        // Must NOT be raw zeros (raw zeros decrypt to garbage / Bad Egg in Gen 6!)
        assert_ne!(empty_enc, [0u8; PK6_STORED_SIZE]);
        assert!(decrypt_pk6(&empty_enc).is_none());
    }

    #[test]
    fn detects_and_resolves_oras_to_xy_backward_conflicts() {
        // Cosplay Pikachu (form 2) holding ORAS Mega Stone #756 with Precipice Blades (#619)
        let oras_pk = make_test_pk6(25, 756, 619, 2);
        // Valid in Omega Ruby
        assert!(check_transfer_conflicts(&oras_pk, TITLE_OR).is_empty());
        // 3 conflicts when going backward into Pokémon X
        let conflicts = check_transfer_conflicts(&oras_pk, TITLE_X);
        assert_eq!(conflicts.len(), 3);

        // Auto-fix resolves all 3 conflicts cleanly and keeps valid move + checksum
        let fixed = resolve_transfer_conflicts(&oras_pk, TITLE_X);
        assert!(check_transfer_conflicts(&fixed, TITLE_X).is_empty());
        assert_eq!(read_u16(&fixed, 10), 0); // item removed
        assert_eq!(read_u16(&fixed, 0x5A), 33); // Tackle fallback since all moves were cleared
        assert_eq!((fixed[0x1D] >> 3) & 0x1F, 0); // base form restored
        assert_eq!(read_u16(&fixed, 6), pk6_checksum(&fixed));
    }

    #[test]
    fn gen7_to_gen6_blocks_alola_species_and_autofixes_alolan_forms() {
        // Rowlet (#722) cannot go backward to ORAS
        let rowlet = make_test_pk6(722, 0, 33, 0);
        let rowlet_conflicts = check_transfer_conflicts(&rowlet, TITLE_OR);
        assert!(rowlet_conflicts.iter().any(TransferConflict::is_blocking));
        // But Rowlet is valid in Sun & Moon
        assert!(check_transfer_conflicts(&rowlet, TITLE_SUN).is_empty());

        // Alolan Vulpix (#37, form 1) in a Beast Ball (26) with Gen 7 ability #202, Z-Crystal item #780, Gen 7 move #670
        let mut vulpix = make_test_pk6(37, 780, 670, 1);
        vulpix[0x14] = 202; // Snow Warning / Gen 7 ability
        vulpix[0xDC] = 26; // Beast Ball
        vulpix[0xDF] = 30; // Sun origin
        let v_chk = pk6_checksum(&vulpix);
        write_u16(&mut vulpix, 6, v_chk);

        let c = check_transfer_conflicts(&vulpix, TITLE_OR);
        assert!(!c.iter().any(TransferConflict::is_blocking));
        assert_eq!(c.len(), 5); // item, move, ability, ball, alolan form

        let fixed = resolve_transfer_conflicts(&vulpix, TITLE_OR);
        assert!(check_transfer_conflicts(&fixed, TITLE_OR).is_empty());
        assert_eq!((fixed[0x1D] >> 3) & 0x1F, 0); // Kantonian Vulpix form 0
        assert_eq!(fixed[0xDC], 4); // Poké Ball
        assert_eq!(fixed[0x14], 1); // Safe Gen 6 ability
        assert_eq!(read_u16(&fixed, 10), 0); // Item removed
        assert_eq!(read_u16(&fixed, 0x5A), 33); // Tackle fallback
        assert_eq!(read_u16(&fixed, 6), pk6_checksum(&fixed));
    }

    #[test]
    fn sav7sm_pc_box_layout_validates_crc16_invert() {
        let mut save = vec![0u8; SAV7SM_SIZE];
        let block_info = SAV7SM_SIZE - 0x200;
        let entry = block_info + 0x14 + (14 * 8); // Block 14 = BoxPokemon
        save[entry..entry + 4].copy_from_slice(&(GEN7_PC_BOX_DATA_LEN as u32).to_le_bytes());
        save[entry + 4..entry + 6].copy_from_slice(&14u16.to_le_bytes());
        let crc = crc16_invert(&save[SAV7SM_PC_OFFSET..SAV7SM_PC_OFFSET + GEN7_PC_BOX_DATA_LEN]);
        save[entry + 6..entry + 8].copy_from_slice(&crc.to_le_bytes());

        let layout = locate_pc_box_layout(&save).expect("SAV7SM layout");
        assert!(layout.is_gen7);
        assert_eq!(layout.box_count, 32);
        assert_eq!(layout.pc_offset, SAV7SM_PC_OFFSET);
        assert_eq!(layout.pc_data_len, GEN7_PC_BOX_DATA_LEN);
    }

    #[test]
    fn sav7usum_and_usum_to_sm_backward_conflicts() {
        // SAV7USUM layout check
        let mut save = vec![0u8; SAV7USUM_SIZE];
        let block_info = SAV7USUM_SIZE - 0x200;
        let entry = block_info + 0x14 + (14 * 8);
        save[entry..entry + 4].copy_from_slice(&(GEN7_PC_BOX_DATA_LEN as u32).to_le_bytes());
        save[entry + 4..entry + 6].copy_from_slice(&14u16.to_le_bytes());
        let crc = crc16_invert(&save[SAV7USUM_PC_OFFSET..SAV7USUM_PC_OFFSET + GEN7_PC_BOX_DATA_LEN]);
        save[entry + 6..entry + 8].copy_from_slice(&crc.to_le_bytes());
        let layout = locate_pc_box_layout(&save).expect("SAV7USUM layout");
        assert!(layout.is_gen7);
        assert_eq!(layout.pc_offset, SAV7USUM_PC_OFFSET);

        // Zeraora (#807) blocked in Sun/Moon, allowed in Ultra Moon
        let zeraora = make_test_pk6(807, 0, 721, 0);
        assert!(check_transfer_conflicts(&zeraora, TITLE_UMOON).is_empty());
        assert!(check_transfer_conflicts(&zeraora, TITLE_SUN).iter().any(TransferConflict::is_blocking));

        // Dusk Mane Necrozma (#800, form 1) with Photon Geyser (#722) & Ultranecrozium Z (#923) -> Sun auto-fix
        let mut necro = make_test_pk6(800, 923, 722, 1);
        necro[0xDF] = 32; // Ultra Sun
        let n_chk = pk6_checksum(&necro);
        write_u16(&mut necro, 6, n_chk);
        let c = check_transfer_conflicts(&necro, TITLE_SUN);
        assert!(!c.iter().any(TransferConflict::is_blocking));
        assert_eq!(c.len(), 3);
        let fixed = resolve_transfer_conflicts(&necro, TITLE_SUN);
        assert!(check_transfer_conflicts(&fixed, TITLE_SUN).is_empty());
        assert_eq!((fixed[0x1D] >> 3) & 0x1F, 0);
        assert_eq!(read_u16(&fixed, 10), 0);
        assert_eq!(read_u16(&fixed, 0x5A), 33);
    }

    #[test]
    fn sav7_memecrypto_signs_and_verifies_rsa_roundtrip() {
        let mut save = vec![0u8; SAV7SM_SIZE];
        let chk_off = SAV7SM_SIZE - 0x200;
        // Write BEEF magic & Block 36 descriptor
        save[chk_off + 0x10..chk_off + 0x14].copy_from_slice(b"FEEB");
        let e36 = chk_off + 0x14 + 36 * 8;
        save[e36..e36 + 4].copy_from_slice(&0x200u32.to_le_bytes());
        save[e36 + 4..e36 + 6].copy_from_slice(&36u16.to_le_bytes());

        sign_sav7_memecrypto(&mut save);

        let sig_slice = &save[0x6BA00 + 0x100..0x6BA00 + 0x180];
        // First 32 bytes must match SHA-256 of checksum table [0..0x140]
        let mut h = Sha256::new();
        h.update(&save[chk_off..chk_off + 0x140]);
        assert_eq!(&sig_slice[0..0x20], h.finalize().as_slice());

        // RSA public exponent e = 65537 must invert private exponent D_3 cleanly (top bit cleared)
        let mut e_be = [0u8; 96];
        e_be[93..96].copy_from_slice(&[0x01, 0x00, 0x01]);
        let mut mod_arr = [0u8; 96];
        mod_arr.copy_from_slice(&MEME_DER_3[0x19..0x19 + 96]);
        let mut sig_arr = [0u8; 96];
        sig_arr.copy_from_slice(&sig_slice[0x20..0x80]);
        let recovered = rsa768_mod_pow(&sig_arr, &e_be, &mod_arr);
        assert_eq!(recovered[0] & 0x80, 0);
        // Re-signing the exact same save must be 100% deterministic
        let sig_copy = sig_slice.to_vec();
        sign_sav7_memecrypto(&mut save);
        assert_eq!(&save[0x6BA00 + 0x100..0x6BA00 + 0x180], sig_copy.as_slice());
    }

    #[test]
    fn gen1_sav_pc_box_roundtrip_and_species_blocker() {
        let tmp_path = std::env::temp_dir().join("blueorb_test_gen1_bank.sav");
        let save = vec![0u8; GEN1_SAV_SIZE];
        fs::write(&tmp_path, &save).unwrap();

        let mut pika = [0u8; PK6_STORED_SIZE];
        write_u16(&mut pika, 0x08, 25); // Pikachu
        write_u16(&mut pika, 0x5A, 84); // Thunder Shock
        pika[0xDD] = 12;
        let csum = pk6_checksum(&pika);
        write_u16(&mut pika, 0x06, csum);

        let mut slots = vec![None; GEN1_BOX_COUNT * SLOTS_PER_BOX];
        slots[0] = Some(pika);
        write_gen1_pc_boxes(&tmp_path, &slots).unwrap();

        let reloaded = read_gen1_pc_boxes(&tmp_path).unwrap();
        let got = reloaded[0].expect("Pikachu must reload from Gen 1 box 1 slot 1");
        assert_eq!(read_u16(&got, 0x08), 25);
        assert_eq!(read_u16(&got, 0x5A), 84);
        assert_eq!(got[0xDD], 12);

        let raw = fs::read(&tmp_path).unwrap();
        assert_eq!(raw[GEN1_CHECKSUM_ADDR], gen1_checksum(&raw));

        // Gen 2+ species (#722 Rowlet) must be blocked when transferring into Gen 1
        let mut rowlet = [0u8; PK6_STORED_SIZE];
        write_u16(&mut rowlet, 0x08, 722);
        let rcsum = pk6_checksum(&rowlet);
        write_u16(&mut rowlet, 0x06, rcsum);
        assert!(check_transfer_conflicts(&rowlet, TITLE_GB_RED)
            .iter()
            .any(TransferConflict::is_blocking));

        let _ = fs::remove_file(&tmp_path);
        let _ = fs::remove_file(tmp_path.with_extension("bank.bak"));
    }

    #[test]
    fn gen3_hoenn_species_mapping_is_bijection() {
        let mut seen = HashSet::new();
        for internal in 277..=411u16 {
            let nat = gen3_internal_to_national(internal);
            assert!((252..=386).contains(&nat), "invalid nat {nat} for {internal}");
            assert!(seen.insert(nat), "duplicate national dex {nat}");
            assert_eq!(national_to_gen3_internal(nat), internal);
        }
        assert_eq!(seen.len(), 135);
        assert_eq!(gen3_internal_to_national(277), 252); // Treecko
        assert_eq!(gen3_internal_to_national(406), 384); // Rayquaza
        assert_eq!(gen3_internal_to_national(411), 358); // Chimecho
    }

    #[test]
    fn gen3_sav_pc_box_roundtrip_and_species_blocker() {
        let tmp_path = std::env::temp_dir().join("blueorb_test_gen3_bank.sav");
        let mut save = vec![0u8; GEN3_SAV_SIZE];
        // Initialize Slot 0 sections 0..=13 with valid Gen 3 footer + signature + checksum
        for sec_id in 0..GEN3_SLOT_SECTIONS {
            let off = sec_id * GEN3_SECTION_SIZE;
            write_u16(&mut save, off + 0xFF4, sec_id as u16);
            save[off + 0xFF8..off + 0xFFC].copy_from_slice(&GEN3_SIGNATURE.to_le_bytes());
            save[off + 0xFFC..off + 0x1000].copy_from_slice(&42u32.to_le_bytes());
            let len = gen3_section_data_len(sec_id as u16);
            let csum = gen3_section_checksum(&save[off..off + GEN3_SECTION_SIZE], len);
            write_u16(&mut save, off + 0xFF6, csum);
        }
        fs::write(&tmp_path, &save).unwrap();

        // Build a Rayquaza (#384) PK6 and write into Box 1 Slot 1 of Gen 3 .sav
        let mut ray = [0u8; PK6_STORED_SIZE];
        ray[0x18..0x1C].copy_from_slice(&0xCAFE_BABEu32.to_le_bytes());
        write_u16(&mut ray, 0x08, 384); // Rayquaza
        write_u16(&mut ray, 0x5A, 200); // Outrage
        ray[0xDD] = 70;
        gen3_write_utf16(&mut ray, 0x40, 12, "SKYHIGH");
        let csum = pk6_checksum(&ray);
        write_u16(&mut ray, 0x06, csum);

        let mut slots = vec![None; GEN3_BOX_COUNT * SLOTS_PER_BOX];
        slots[0] = Some(ray);
        write_gen3_pc_boxes(&tmp_path, &slots).unwrap();

        let reloaded = read_gen3_pc_boxes(&tmp_path).unwrap();
        let got = reloaded[0].expect("Rayquaza must reload from Gen 3 box 1 slot 1");
        assert_eq!(read_u16(&got, 0x08), 384);
        assert_eq!(read_u16(&got, 0x5A), 200);
        assert_eq!(gen3_read_utf16(&got, 0x40, 12), "SKYHIGH");

        // Gen 4+ species (#445 Garchomp) must be blocked when transferring into Gen 3
        let mut garchomp = [0u8; PK6_STORED_SIZE];
        write_u16(&mut garchomp, 0x08, 445);
        let gcsum = pk6_checksum(&garchomp);
        write_u16(&mut garchomp, 0x06, gcsum);
        assert!(check_transfer_conflicts(&garchomp, TITLE_GBA_EMERALD)
            .iter()
            .any(TransferConflict::is_blocking));
        assert!(check_transfer_conflicts(&ray, TITLE_GBA_EMERALD).is_empty());

        let _ = fs::remove_file(&tmp_path);
        let _ = fs::remove_file(tmp_path.with_extension("bank.bak"));
    }

    #[test]
    fn gen3_pk3_substructure_order_matches_real_gba_layout() {
        // Verify all 24 PID % 24 permutations against real Gen 3 GAEM..MEAG physical layout:
        // e.g. PID=9 -> AEMG (Growth at physical slot 2, Attacks at 0, EVs at 1, Misc at 3).
        for rem in 0..24u32 {
            let pid = 0x1000_0000 - (0x1000_0000 % 24) + rem;
            let otid = 0x1234_5678u32;
            let mut raw = [0u8; GEN3_PK3_BOX_SIZE];
            raw[0x00..0x04].copy_from_slice(&pid.to_le_bytes());
            raw[0x04..0x08].copy_from_slice(&otid.to_le_bytes());
            raw[0x12] = 2; // EN
            raw[0x13] = 0x02; // has_species
            gen3_encode_str("BULBA", &mut raw[0x08..0x12]);

            let mut sub = [[0u8; 12]; 4];
            sub[0][0..2].copy_from_slice(&1u16.to_le_bytes()); // Bulbasaur (#1)
            sub[1][0..2].copy_from_slice(&33u16.to_le_bytes()); // Tackle

            let order = GEN3_BLOCK_ORDER[rem as usize];
            let mut dec48 = [0u8; 48];
            for (phys, &kind) in order.iter().enumerate() {
                dec48[phys * 12..(phys + 1) * 12].copy_from_slice(&sub[kind]);
            }
            let mut csum = 0u16;
            for i in 0..24 {
                csum = csum.wrapping_add(u16::from_le_bytes([dec48[i * 2], dec48[i * 2 + 1]]));
            }
            write_u16(&mut raw, 0x1C, csum);
            let key = pid ^ otid;
            for i in 0..12 {
                let w = u32::from_le_bytes([
                    dec48[i * 4],
                    dec48[i * 4 + 1],
                    dec48[i * 4 + 2],
                    dec48[i * 4 + 3],
                ]) ^ key;
                raw[0x20 + i * 4..0x20 + i * 4 + 4].copy_from_slice(&w.to_le_bytes());
            }

            let pk6 = pk3_to_pk6(&raw).expect("valid PK3 must decode");
            assert_eq!(read_u16(&pk6, 0x08), 1, "species mismatch for PID % 24 = {rem}");
            assert_eq!(read_u16(&pk6, 0x5A), 33, "move mismatch for PID % 24 = {rem}");
            assert_eq!(pk6_to_pk3(&pk6).unwrap()[0x00..0x04], pid.to_le_bytes());
        }
        // Spot-check key Gen 3 permutations that differ from Gen 6 BLOCK_POS:
        assert_eq!(GEN3_BLOCK_ORDER[3], [0, 2, 3, 1]); // GEMA
        assert_eq!(GEN3_BLOCK_ORDER[9], [1, 2, 3, 0]); // AEMG
        assert_eq!(GEN3_BLOCK_ORDER[18], [3, 0, 1, 2]); // MGAE
    }

    #[test]
    fn gen4_and_gen5_nds_pc_box_roundtrip_and_species_blockers() {
        // 1. Gen 4 HGSS (0x1000 box stride, 0x10 footer) roundtrip + box name
        let hgss_path = std::env::temp_dir().join("nds_FFFF000400000004.sav");
        let mut hgss = vec![0u8; GEN45_SAV_SIZE];
        let base = GEN4_HGSS_LAYOUT.storage_off;
        let end = base + GEN4_HGSS_LAYOUT.storage_size;
        let data_end = end - GEN4_HGSS_LAYOUT.footer_size;
        gen4_encode_str("JOHTO 1", &mut hgss[base + GEN4_HGSS_LAYOUT.box_names_off..base + GEN4_HGSS_LAYOUT.box_names_off + 40]);
        let init_crc = crc16_ccitt(&hgss[base..data_end]);
        write_u16(&mut hgss, end - 2, init_crc);
        fs::write(&hgss_path, &hgss).unwrap();

        let mut lugia = [0u8; PK6_STORED_SIZE];
        lugia[0x18..0x1C].copy_from_slice(&0x1357_9BDFu32.to_le_bytes());
        write_u16(&mut lugia, 0x08, 249); // Lugia
        write_u16(&mut lugia, 0x5A, 177); // Aeroblast
        lugia[0xDD] = 70;
        gen3_write_utf16(&mut lugia, 0x40, 12, "SILVER");
        let csum = pk6_checksum(&lugia);
        write_u16(&mut lugia, 0x06, csum);

        let mut g4_slots = vec![None; GEN4_BOX_COUNT * SLOTS_PER_BOX];
        g4_slots[31] = Some(lugia); // Box 2, slot 2
        write_game_pc_boxes(&hgss_path, &g4_slots).unwrap();

        let g4_reloaded = read_game_pc_boxes(&hgss_path).unwrap();
        let got4 = g4_reloaded[31].expect("Lugia must reload from HGSS box 2 slot 2");
        assert_eq!(read_u16(&got4, 0x08), 249);
        assert_eq!(read_u16(&got4, 0x5A), 177);
        assert_eq!(gen3_read_utf16(&got4, 0x40, 12), "SILVER");
        assert_eq!(read_gen4_box_names(&hgss_path, GEN4_HGSS_LAYOUT)[0], "JOHTO 1");

        // Gen 5 species (#494 Victini) must be blocked in Gen 4
        let mut victini = [0u8; PK6_STORED_SIZE];
        write_u16(&mut victini, 0x08, 494);
        let vcsum = pk6_checksum(&victini);
        write_u16(&mut victini, 0x06, vcsum);
        assert!(check_transfer_conflicts(&victini, TITLE_NDS_HEARTGOLD).iter().any(TransferConflict::is_blocking));
        assert!(check_transfer_conflicts(&victini, TITLE_NDS_BLACK2).is_empty());

        // 2. Gen 5 Black 2 (24 boxes, per-box CRC + master checksum block) roundtrip + box name
        let b2_path = std::env::temp_dir().join("nds_FFFF000500000003.sav");
        let mut b2 = vec![0u8; GEN45_SAV_SIZE];
        gen5_encode_str("UNOVA 1", &mut b2[0x00004..0x00004 + 40]);
        fs::write(&b2_path, &b2).unwrap();

        let mut g5_slots = vec![None; GEN5_BOX_COUNT * SLOTS_PER_BOX];
        g5_slots[0] = Some(victini);
        write_game_pc_boxes(&b2_path, &g5_slots).unwrap();

        let g5_reloaded = read_game_pc_boxes(&b2_path).unwrap();
        let got5 = g5_reloaded[0].expect("Victini must reload from Black 2 box 1 slot 1");
        assert_eq!(read_u16(&got5, 0x08), 494);
        assert_eq!(read_gen5_box_names(&b2_path)[0], "UNOVA 1");

        // Gen 6 species (#650 Chespin) must be blocked in Gen 5
        let mut chespin = [0u8; PK6_STORED_SIZE];
        write_u16(&mut chespin, 0x08, 650);
        let ccsum = pk6_checksum(&chespin);
        write_u16(&mut chespin, 0x06, ccsum);
        assert!(check_transfer_conflicts(&chespin, TITLE_NDS_BLACK2).iter().any(TransferConflict::is_blocking));

        let _ = fs::remove_file(&hgss_path);
        let _ = fs::remove_file(hgss_path.with_extension("bank.bak"));
        let _ = fs::remove_file(&b2_path);
        let _ = fs::remove_file(b2_path.with_extension("bank.bak"));
    }
}
