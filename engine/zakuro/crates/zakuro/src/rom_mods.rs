// BLUEORB_ROM_MODS_V1
use std::collections::HashMap;
use std::fs;
use std::path::Path;

pub const AS_TITLE_ID: u64 = 0x0004_0000_0011_C500;
pub const OR_TITLE_ID: u64 = 0x0004_0000_0011_C400;
pub const X_TITLE_ID: u64 = 0x0004_0000_0005_5D00;
pub const Y_TITLE_ID: u64 = 0x0004_0000_0005_5E00;
pub const SUN_TITLE_ID: u64 = 0x0004_0000_0016_4800;
pub const MOON_TITLE_ID: u64 = 0x0004_0000_0017_5E00;
pub const USUN_TITLE_ID: u64 = 0x0004_0000_001B_5000;
pub const UMOON_TITLE_ID: u64 = 0x0004_0000_001B_5100;

const ENCDATA_ROMFS_PATH: &str = "a/0/1/3";
const XY_ENCDATA_ROMFS_PATH: &str = "a/0/1/2";
const SUN_ENCDATA_ROMFS_PATH: &str = "a/0/8/2";
const MOON_ENCDATA_ROMFS_PATH: &str = "a/0/8/3";
const EVOLUTION_ROMFS_PATH: &str = "a/1/9/2";
const XY_EVOLUTION_ROMFS_PATH: &str = "a/2/1/5";
const SM_EVOLUTION_ROMFS_PATH: &str = "a/0/1/4";
const MARKER_FILE: &str = ".blueorb_rom_mods";

const EVOL_ENTRY_SIZE: usize = 6;
const EVOL_ENTRY_COUNT: usize = 8;
const EVOL_FILE_SIZE: usize = EVOL_ENTRY_SIZE * EVOL_ENTRY_COUNT;

const EVOL7_ENTRY_SIZE: usize = 8;
const EVOL7_FILE_SIZE: usize = EVOL7_ENTRY_SIZE * EVOL_ENTRY_COUNT;

const ENCDATA_TABLE_LEN: usize = 0xF6;
const ENCDATA_SLOT_COUNT: usize = 61;

/// Alpha Sapphire exclusive -> Omega Ruby exclusive counterpart pairs (NatDex IDs).
const AS_TO_OR_EXCLUSIVES: &[(u16, u16)] = &[
    (270, 273), // Lotad -> Seedot
    (271, 274), // Lombre -> Nuzleaf
    (302, 303), // Sableye -> Mawile
    (336, 335), // Seviper -> Zangoose
    (337, 338), // Lunatone -> Solrock
    (539, 538), // Throh -> Sawk
    (692, 690), // Clauncher -> Skrelp
    (693, 691), // Clawitzer -> Dragalge
    (548, 546), // Petilil -> Cottonee
    (549, 547), // Lilligant -> Whimsicott
    (138, 140), // Omanyte -> Kabuto
    (408, 410), // Cranidos -> Shieldon
    (564, 566), // Tirtouga -> Archen
];

/// Pokémon X exclusive -> Pokémon Y exclusive counterpart pairs (NatDex IDs).
const X_TO_Y_EXCLUSIVES: &[(u16, u16)] = &[
    (120, 90),  // Staryu -> Shellder
    (127, 214), // Pinsir -> Heracross
    (228, 309), // Houndour -> Electrike
    (229, 310), // Houndoom -> Manectric
    (261, 509), // Poochyena -> Purrloin
    (304, 246), // Aron -> Larvitar
    (305, 247), // Lairon -> Pupitar
    (538, 539), // Sawk -> Throh
    (684, 682), // Swirlix -> Spritzee
    (692, 690), // Clauncher -> Skrelp
    (693, 691), // Clawitzer -> Dragalge
];

/// Pokémon Sun/Ultra Sun exclusive -> Moon/Ultra Moon exclusive counterpart pairs (NatDex IDs).
const SUN_TO_MOON_EXCLUSIVES: &[(u16, u16)] = &[
    (37, 27),   // Alolan Vulpix -> Alolan Sandshrew
    (38, 28),   // Alolan Ninetales -> Alolan Sandslash
    (546, 548), // Cottonee -> Petilil
    (547, 549), // Whimsicott -> Lilligant
    (627, 629), // Rufflet -> Vullaby
    (628, 630), // Braviary -> Mandibuzz
    (766, 765), // Passimian -> Oranguru
    (776, 780), // Turtonator -> Drampa
    (228, 309), // Houndour -> Electrike (USUM)
    (229, 310), // Houndoom -> Manectric (USUM)
    (622, 343), // Golett -> Baltoy (USUM)
    (692, 690), // Clauncher -> Skrelp (USUM)
    (693, 691), // Clawitzer -> Dragalge (USUM)
];

#[inline]
fn read_u16(buf: &[u8], off: usize) -> Result<u16, String> {
    let slice = buf
        .get(off..off + 2)
        .ok_or_else(|| format!("unexpected EOF reading u16 at {off:#x}"))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

#[inline]
fn read_u32(buf: &[u8], off: usize) -> Result<u32, String> {
    let slice = buf
        .get(off..off + 4)
        .ok_or_else(|| format!("unexpected EOF reading u32 at {off:#x}"))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

#[derive(Debug, Clone)]
struct GarcSubfile {
    bit: u32,
    data: Vec<u8>,
}

#[derive(Debug, Clone)]
struct GarcEntry {
    subfiles: Vec<GarcSubfile>,
}

#[derive(Debug, Clone)]
struct GarcArchive {
    version: u16,
    pad_to_nearest: u32,
    entries: Vec<GarcEntry>,
}

fn parse_garc(bytes: &[u8]) -> Result<GarcArchive, String> {
    if bytes.len() < 0x1C {
        return Err("GARC too small".into());
    }
    if &bytes[0..4] != b"CRAG" {
        return Err("invalid GARC magic".into());
    }
    let header_size = read_u32(bytes, 4)? as usize;
    let version = read_u16(bytes, 10)?;
    let data_offset = read_u32(bytes, 0x10)? as usize;
    let pad_to_nearest = if version >= 0x0600 && header_size >= 0x24 {
        read_u32(bytes, 0x20)?.max(4)
    } else {
        4
    };

    let fato_off = header_size;
    if bytes.get(fato_off..fato_off + 4) != Some(b"OTAF") {
        return Err("missing OTAF chunk".into());
    }
    let fato_size = read_u32(bytes, fato_off + 4)? as usize;
    let entry_count = read_u16(bytes, fato_off + 8)? as usize;

    let fatb_off = fato_off + fato_size;
    if bytes.get(fatb_off..fatb_off + 4) != Some(b"BTAF") {
        return Err("missing BTAF chunk".into());
    }
    let fatb_entries_base = fatb_off + 12;

    let mut entries = Vec::with_capacity(entry_count);
    for idx in 0..entry_count {
        let rel = read_u32(bytes, fato_off + 12 + idx * 4)? as usize;
        let mut cursor = fatb_entries_base + rel;
        let bits = read_u32(bytes, cursor)?;
        cursor += 4;

        let mut subfiles = Vec::new();
        for bit in 0..32u32 {
            if (bits & (1 << bit)) == 0 {
                continue;
            }
            let start = read_u32(bytes, cursor)? as usize;
            let end = read_u32(bytes, cursor + 4)? as usize;
            let len = read_u32(bytes, cursor + 8)? as usize;
            cursor += 12;

            let abs_start = data_offset + start;
            let abs_end = abs_start + len.min(end.saturating_sub(start));
            let slice = bytes
                .get(abs_start..abs_end)
                .ok_or_else(|| format!("GARC subfile {idx}:{bit} out of bounds"))?;
            subfiles.push(GarcSubfile {
                bit,
                data: slice.to_vec(),
            });
        }
        entries.push(GarcEntry { subfiles });
    }

    Ok(GarcArchive {
        version,
        pad_to_nearest,
        entries,
    })
}

fn pack_garc(archive: &GarcArchive) -> Vec<u8> {
    let version: u16 = if archive.version >= 0x0600 { 0x0600 } else { 0x0400 };
    let header_size: usize = if version >= 0x0600 { 0x24 } else { 0x1C };
    let pad = archive.pad_to_nearest.max(4) as usize;
    let entry_count = archive.entries.len();

    let fato_size = 12 + entry_count * 4;
    let mut fatb_body = Vec::new();
    let mut fato_offsets = Vec::with_capacity(entry_count);

    let mut payload = Vec::new();
    let mut largest_unpadded: u32 = 0;
    let mut largest_padded: u32 = 0;

    for entry in &archive.entries {
        fato_offsets.push(fatb_body.len() as u32);
        let mut bits: u32 = 0;
        for sf in &entry.subfiles {
            bits |= 1 << sf.bit;
        }
        fatb_body.extend_from_slice(&bits.to_le_bytes());

        for sf in &entry.subfiles {
            let start = payload.len() as u32;
            let len = sf.data.len() as u32;
            payload.extend_from_slice(&sf.data);
            let rem = payload.len() % pad;
            if rem != 0 {
                payload.resize(payload.len() + (pad - rem), 0xFF);
            }
            let end = payload.len() as u32;
            let padded_len = end - start;

            largest_unpadded = largest_unpadded.max(len);
            largest_padded = largest_padded.max(padded_len);

            fatb_body.extend_from_slice(&start.to_le_bytes());
            fatb_body.extend_from_slice(&end.to_le_bytes());
            fatb_body.extend_from_slice(&len.to_le_bytes());
        }
    }

    let fatb_size = 12 + fatb_body.len();
    let fimb_size = 12usize;
    let data_offset = header_size + fato_size + fatb_size + fimb_size;
    let total_size = data_offset + payload.len();

    let mut out = Vec::with_capacity(total_size);
    // CRAG header
    out.extend_from_slice(b"CRAG");
    out.extend_from_slice(&(header_size as u32).to_le_bytes());
    out.extend_from_slice(&0xFEFFu16.to_le_bytes());
    out.extend_from_slice(&version.to_le_bytes());
    out.extend_from_slice(&4u32.to_le_bytes());
    out.extend_from_slice(&(data_offset as u32).to_le_bytes());
    out.extend_from_slice(&(total_size as u32).to_le_bytes());
    if version >= 0x0600 {
        out.extend_from_slice(&largest_padded.to_le_bytes());
        out.extend_from_slice(&largest_unpadded.to_le_bytes());
        out.extend_from_slice(&(pad as u32).to_le_bytes());
    } else {
        out.extend_from_slice(&largest_unpadded.to_le_bytes());
    }

    // OTAF
    out.extend_from_slice(b"OTAF");
    out.extend_from_slice(&(fato_size as u32).to_le_bytes());
    out.extend_from_slice(&(entry_count as u16).to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    for off in fato_offsets {
        out.extend_from_slice(&off.to_le_bytes());
    }

    // BTAF
    out.extend_from_slice(b"BTAF");
    out.extend_from_slice(&(fatb_size as u32).to_le_bytes());
    out.extend_from_slice(&(entry_count as u32).to_le_bytes());
    out.extend_from_slice(&fatb_body);

    // BMIF
    out.extend_from_slice(b"BMIF");
    out.extend_from_slice(&(fimb_size as u32).to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&payload);

    out
}

fn maybe_decompress_lz11(data: &[u8]) -> Vec<u8> {
    if data.first() == Some(&0x11) {
        if let Ok(dec) = zakuro_fs::lz77::decompress(data) {
            return dec;
        }
    }
    data.to_vec()
}

/// Replace Gen 6 trade evolutions (method 5, 6, 7) with level-up evolutions (method 4).
pub fn patch_evolutions_garc(garc_bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut archive = parse_garc(garc_bytes)?;
    for entry in &mut archive.entries {
        for sf in &mut entry.subfiles {
            let mut raw = if sf.data.len() == EVOL_FILE_SIZE {
                sf.data.clone()
            } else {
                maybe_decompress_lz11(&sf.data)
            };
            if raw.len() < EVOL_FILE_SIZE {
                continue;
            }
            let mut modified = false;
            for i in 0..EVOL_ENTRY_COUNT {
                let off = i * EVOL_ENTRY_SIZE;
                let method = u16::from_le_bytes([raw[off], raw[off + 1]]);
                let species = u16::from_le_bytes([raw[off + 4], raw[off + 5]]);
                if species == 0 {
                    continue;
                }
                match method {
                    5 | 6 => {
                        // Trade / Trade with Held Item -> Level Up at Lv. 36
                        raw[off..off + 2].copy_from_slice(&4u16.to_le_bytes());
                        raw[off + 2..off + 4].copy_from_slice(&36u16.to_le_bytes());
                        modified = true;
                    }
                    7 => {
                        // Trade for opposite (Karrablast/Shelmet) -> Level Up at Lv. 30
                        raw[off..off + 2].copy_from_slice(&4u16.to_le_bytes());
                        raw[off + 2..off + 4].copy_from_slice(&30u16.to_le_bytes());
                        modified = true;
                    }
                    _ => {}
                }
            }
            if modified {
                sf.data = raw;
            }
        }
    }
    Ok(pack_garc(&archive))
}

/// Replace Gen 7 (Sun/Moon) trade evolutions (method 5, 6, 7) with level-up evolutions (method 4).
/// Gen 7 evolution entries are 8 bytes: u16 method, u16 arg, u16 species, u8 form, u8 level.
pub fn patch_evolutions_garc_gen7(garc_bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut archive = parse_garc(garc_bytes)?;
    for entry in &mut archive.entries {
        for sf in &mut entry.subfiles {
            let mut raw = if sf.data.len() == EVOL7_FILE_SIZE {
                sf.data.clone()
            } else {
                maybe_decompress_lz11(&sf.data)
            };
            if raw.len() < EVOL7_FILE_SIZE {
                continue;
            }
            let mut modified = false;
            for i in 0..EVOL_ENTRY_COUNT {
                let off = i * EVOL7_ENTRY_SIZE;
                let method = u16::from_le_bytes([raw[off], raw[off + 1]]);
                let species = u16::from_le_bytes([raw[off + 4], raw[off + 5]]);
                if species == 0 {
                    continue;
                }
                match method {
                    5 | 6 => {
                        // Trade / Trade with Held Item -> Level Up at Lv. 36 (preserving target form byte)
                        raw[off..off + 2].copy_from_slice(&4u16.to_le_bytes());
                        raw[off + 2..off + 4].copy_from_slice(&0u16.to_le_bytes());
                        raw[off + 7] = 36;
                        modified = true;
                    }
                    7 => {
                        // Trade for opposite species -> Level Up at Lv. 30
                        raw[off..off + 2].copy_from_slice(&4u16.to_le_bytes());
                        raw[off + 2..off + 4].copy_from_slice(&0u16.to_le_bytes());
                        raw[off + 7] = 30;
                        modified = true;
                    }
                    _ => {}
                }
            }
            if modified {
                sf.data = raw;
            }
        }
    }
    Ok(pack_garc(&archive))
}

/// Mix counterpart version-exclusive wild encounters into Gen 6 encdata (`a/0/1/3` ORAS or `a/0/1/2` X/Y).
pub fn patch_encounters_garc_pairs(
    garc_bytes: &[u8],
    pairs: &[(u16, u16)],
    swap_reverse: bool,
) -> Result<Vec<u8>, String> {
    let mut archive = parse_garc(garc_bytes)?;
    let mut swap_map: HashMap<u16, u16> = HashMap::new();
    for &(a_sp, b_sp) in pairs {
        if swap_reverse {
            swap_map.insert(b_sp, a_sp);
        } else {
            swap_map.insert(a_sp, b_sp);
        }
    }

    let mut seen_counts: HashMap<u16, usize> = HashMap::new();
    let mut modified_subfiles = 0usize;
    // Entries 0 and 1 in Gen 6 encdata are metadata; map encounter tables start at index 2.
    for entry in archive.entries.iter_mut().skip(2) {
        for sf in &mut entry.subfiles {
            // Never replace an LZ11-compressed subfile with uncompressed bytes
            if sf.data.first() == Some(&0x11) {
                continue;
            }
            let mut raw = sf.data.clone();
            if raw.len() < 0x14 {
                continue;
            }
            // If this is a real Gen 6 "ZO" zone container, ensure it actually has >= 4 subfiles
            // so city/event zones without an encounter table (e.g. Petalburg City) are untouched.
            if &raw[0..2] == b"ZO" {
                let zo_count = read_u16(&raw, 2).unwrap_or(0);
                if zo_count < 4 {
                    continue;
                }
            }
            let Some(table_off) = (read_u32(&raw, 0x10)? as usize).checked_add(0xE) else {
                continue;
            };
            let Some(table_end) = table_off.checked_add(ENCDATA_TABLE_LEN) else {
                continue;
            };
            if raw.len() < table_end {
                continue;
            }
            let mut modified = false;
            for slot in 0..ENCDATA_SLOT_COUNT {
                let off = table_off + slot * 4;
                let val = u16::from_le_bytes([raw[off], raw[off + 1]]);
                let species = val & 0x7FF;
                let form = val & !0x7FF;
                if let Some(&counterpart) = swap_map.get(&species) {
                    let count = seen_counts.entry(species).or_insert(0);
                    *count += 1;
                    if *count % 2 == 0 {
                        let new_val = (counterpart & 0x7FF) | form;
                        raw[off..off + 2].copy_from_slice(&new_val.to_le_bytes());
                        modified = true;
                    }
                }
            }
            if modified {
                sf.data = raw;
                modified_subfiles += 1;
            }
        }
    }
    let out = pack_garc(&archive);
    log::info!(
        "rom_mods: patched Gen 6 encounters GARC ({} entries, {} subfiles modified, {} bytes)",
        archive.entries.len(),
        modified_subfiles,
        out.len()
    );
    Ok(out)
}

/// Mix Omega Ruby (or Alpha Sapphire) exclusive wild encounters into `a/0/1/3`.
pub fn patch_encounters_garc(garc_bytes: &[u8], is_omega_ruby_base: bool) -> Result<Vec<u8>, String> {
    patch_encounters_garc_pairs(garc_bytes, AS_TO_OR_EXCLUSIVES, is_omega_ruby_base)
}

/// Mix Sun/Moon or Ultra Sun/Ultra Moon counterpart exclusives into Gen 7 `a/0/8/2` or `a/0/8/3`.
/// Area encounter tables sit at GARC entries `9 + 11*i` as `"EA"` mini-archives containing Day/Night `0x164`-byte tables.
pub fn patch_encounters_garc_gen7(garc_bytes: &[u8], is_moon_base: bool) -> Result<Vec<u8>, String> {
    let mut archive = parse_garc(garc_bytes)?;
    let mut swap_map: HashMap<u16, u16> = HashMap::new();
    for &(sun_sp, moon_sp) in SUN_TO_MOON_EXCLUSIVES {
        if is_moon_base {
            swap_map.insert(moon_sp, sun_sp);
        } else {
            swap_map.insert(sun_sp, moon_sp);
        }
    }

    let mut seen_counts: HashMap<u16, usize> = HashMap::new();
    for (idx, entry) in archive.entries.iter_mut().enumerate() {
        if idx % 11 != 9 {
            continue;
        }
        for sf in &mut entry.subfiles {
            let mut raw = maybe_decompress_lz11(&sf.data);
            if raw.len() < 8 || &raw[0..2] != b"EA" {
                continue;
            }
            let count = read_u16(&raw, 2)? as usize;
            let header_end = 4 + (count + 1) * 4;
            if raw.len() < header_end {
                continue;
            }
            let mut modified = false;
            for t in 0..count {
                let start = read_u32(&raw, 4 + t * 4)? as usize;
                let end = read_u32(&raw, 4 + (t + 1) * 4)? as usize;
                if end <= start || end > raw.len() || (end - start) < 0x2CC {
                    continue;
                }
                // Day table at start+4 (0x164 bytes), Night table at start+0x168 (0x164 bytes)
                for tab_base in [start + 4, start + 0x168] {
                    // 86 encounter slots (0x0C..0x164), 4 bytes each
                    for slot in 0..86 {
                        let off = tab_base + 0x0C + slot * 4;
                        if off + 4 > end {
                            break;
                        }
                        let val = u32::from_le_bytes([raw[off], raw[off + 1], raw[off + 2], raw[off + 3]]);
                        let species = (val & 0x7FF) as u16;
                        if let Some(&counterpart) = swap_map.get(&species) {
                            let c = seen_counts.entry(species).or_insert(0);
                            *c += 1;
                            if *c % 2 == 0 {
                                let new_val = (val & !0x7FF) | (counterpart as u32 & 0x7FF);
                                raw[off..off + 4].copy_from_slice(&new_val.to_le_bytes());
                                modified = true;
                            }
                        }
                    }
                }
            }
            if modified {
                sf.data = raw;
            }
        }
    }
    Ok(pack_garc(&archive))
}

pub(crate) fn read_romfs_file(title: &zakuro_fs::Title, romfs_path: &str) -> Result<Vec<u8>, String> {
    let romfs = title
        .romfs
        .as_ref()
        .ok_or_else(|| "title has no RomFS".to_string())?;
    let entry = romfs
        .lookup(romfs_path)
        .map_err(|e| format!("lookup {romfs_path} failed: {e:?}"))?;
    let len = entry.data_size as usize;
    let data = title
        .read_romfs(&entry, 0, len)
        .ok_or_else(|| format!("read {romfs_path} failed"))?;
    Ok(data.to_vec())
}

/// Synchronize BlueOrb-managed Gen 6 (ORAS + X/Y) and Gen 7 (Sun/Moon) RomFS mods in `<data_dir>/mods/<PID>/romfs/`.
pub fn sync_oras_mods(
    rom_path: &Path,
    program_id: u64,
    data_dir: Option<&Path>,
    include_omega_ruby: bool,
    level_trade_evos: bool,
) -> Result<(), String> {
    let is_oras = program_id == AS_TITLE_ID || program_id == OR_TITLE_ID;
    let is_xy = program_id == X_TITLE_ID || program_id == Y_TITLE_ID;
    let is_sm = program_id == SUN_TITLE_ID
        || program_id == MOON_TITLE_ID
        || program_id == USUN_TITLE_ID
        || program_id == UMOON_TITLE_ID;
    if !is_oras && !is_xy && !is_sm {
        return Ok(());
    }
    let Some(data_dir) = data_dir else {
        return Ok(());
    };

    let mod_root = zakuro_core::mods::dir(data_dir, program_id);
    let romfs_dir = mod_root.join("romfs");
    let enc_rel = if program_id == SUN_TITLE_ID || program_id == USUN_TITLE_ID {
        SUN_ENCDATA_ROMFS_PATH
    } else if program_id == MOON_TITLE_ID || program_id == UMOON_TITLE_ID {
        MOON_ENCDATA_ROMFS_PATH
    } else if is_xy {
        XY_ENCDATA_ROMFS_PATH
    } else {
        ENCDATA_ROMFS_PATH
    };
    let enc_dest = romfs_dir.join(enc_rel);
    let evo_rel = if is_sm {
        SM_EVOLUTION_ROMFS_PATH
    } else if is_xy {
        XY_EVOLUTION_ROMFS_PATH
    } else {
        EVOLUTION_ROMFS_PATH
    };
    let evo_dest = romfs_dir.join(evo_rel);
    let marker_path = mod_root.join(MARKER_FILE);
    let effective_exclusives = include_omega_ruby;

    let desired_marker = format!(
        "garc_patcher_v=2\ninclude_omega_ruby={effective_exclusives}\nlevel_trade_evos={level_trade_evos}\n"
    );

    if !effective_exclusives && !level_trade_evos {
        if marker_path.exists() {
            let _ = fs::remove_file(&enc_dest);
            let _ = fs::remove_file(&evo_dest);
            let _ = fs::remove_file(&marker_path);
        }
        return Ok(());
    }

    let enc_ready = !effective_exclusives || enc_dest.is_file();
    let evo_ready = !level_trade_evos || evo_dest.is_file();
    if enc_ready && evo_ready {
        if let Ok(existing) = fs::read_to_string(&marker_path) {
            if existing == desired_marker {
                return Ok(());
            }
        }
    }

    let title = zakuro_fs::Title::load(rom_path)
        .map_err(|e| format!("failed to load ROM for mods: {e:?}"))?;

    if effective_exclusives {
        let raw_enc = read_romfs_file(&title, enc_rel)?;
        let patched = if is_sm {
            patch_encounters_garc_gen7(&raw_enc, program_id == MOON_TITLE_ID || program_id == UMOON_TITLE_ID)?
        } else if is_xy {
            patch_encounters_garc_pairs(&raw_enc, X_TO_Y_EXCLUSIVES, program_id == Y_TITLE_ID)?
        } else {
            patch_encounters_garc(&raw_enc, program_id == OR_TITLE_ID)?
        };
        if let Some(parent) = enc_dest.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&enc_dest, patched).map_err(|e| e.to_string())?;
    } else if marker_path.exists() {
        let _ = fs::remove_file(&enc_dest);
    }

    if level_trade_evos {
        let raw_evo = read_romfs_file(&title, evo_rel)?;
        let patched = if is_sm {
            patch_evolutions_garc_gen7(&raw_evo)?
        } else {
            patch_evolutions_garc(&raw_evo)?
        };
        if let Some(parent) = evo_dest.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&evo_dest, patched).map_err(|e| e.to_string())?;
    } else if marker_path.exists() {
        let _ = fs::remove_file(&evo_dest);
    }

    fs::create_dir_all(&mod_root).map_err(|e| e.to_string())?;
    fs::write(&marker_path, desired_marker).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_test_garc(files: Vec<Vec<u8>>) -> Vec<u8> {
        let entries = files
            .into_iter()
            .map(|data| GarcEntry {
                subfiles: vec![GarcSubfile { bit: 0, data }],
            })
            .collect();
        pack_garc(&GarcArchive {
            version: 0x0400,
            pad_to_nearest: 4,
            entries,
        })
    }

    #[test]
    fn trade_evolutions_become_level_up() {
        let mut evo_file = vec![0u8; EVOL_FILE_SIZE];
        // Slot 0: Method 5 (Trade), Arg 0, Species 65 (Alakazam)
        evo_file[0..2].copy_from_slice(&5u16.to_le_bytes());
        evo_file[2..4].copy_from_slice(&0u16.to_le_bytes());
        evo_file[4..6].copy_from_slice(&65u16.to_le_bytes());
        // Slot 1: Method 6 (Trade w/ item), Arg 226, Species 212 (Scizor)
        evo_file[6..8].copy_from_slice(&6u16.to_le_bytes());
        evo_file[8..10].copy_from_slice(&226u16.to_le_bytes());
        evo_file[10..12].copy_from_slice(&212u16.to_le_bytes());
        // Slot 2: Method 4 (Level Up), Arg 16, Species 253 (Grovyle) -> unchanged
        evo_file[12..14].copy_from_slice(&4u16.to_le_bytes());
        evo_file[14..16].copy_from_slice(&16u16.to_le_bytes());
        evo_file[16..18].copy_from_slice(&253u16.to_le_bytes());

        let garc = build_test_garc(vec![evo_file]);
        let patched = patch_evolutions_garc(&garc).unwrap();
        let parsed = parse_garc(&patched).unwrap();
        let out = &parsed.entries[0].subfiles[0].data;

        assert_eq!(read_u16(out, 0).unwrap(), 4);
        assert_eq!(read_u16(out, 2).unwrap(), 36);
        assert_eq!(read_u16(out, 4).unwrap(), 65);

        assert_eq!(read_u16(out, 6).unwrap(), 4);
        assert_eq!(read_u16(out, 8).unwrap(), 36);
        assert_eq!(read_u16(out, 10).unwrap(), 212);

        assert_eq!(read_u16(out, 12).unwrap(), 4);
        assert_eq!(read_u16(out, 14).unwrap(), 16);
        assert_eq!(read_u16(out, 16).unwrap(), 253);
    }

    #[test]
    fn encounters_mix_omega_ruby_exclusives() {
        let mut map = vec![0u8; 0x20 + ENCDATA_TABLE_LEN];
        // offset at 0x10 -> 0x12 => table_off = 0x12 + 0xE = 0x20
        map[0x10..0x14].copy_from_slice(&0x12u32.to_le_bytes());
        // Slot 0: Lotad (270) lv 3..5
        map[0x20..0x22].copy_from_slice(&270u16.to_le_bytes());
        map[0x22] = 3;
        map[0x23] = 5;
        // Slot 1: Lotad (270) lv 4..6 -> should become Seedot (273)
        map[0x24..0x26].copy_from_slice(&270u16.to_le_bytes());
        map[0x26] = 4;
        map[0x27] = 6;

        let garc = build_test_garc(vec![vec![0; 8], vec![0; 8], map]);
        let patched = patch_encounters_garc(&garc, false).unwrap();
        let parsed = parse_garc(&patched).unwrap();
        let out = &parsed.entries[2].subfiles[0].data;

        assert_eq!(read_u16(out, 0x20).unwrap(), 270);
        assert_eq!(read_u16(out, 0x24).unwrap(), 273);
    }

    #[test]
    fn oras_save_language_patches_and_updates_crc16() {
        let mut save = vec![0u8; ORAS_SAVE_SIZE];
        // Set French (3) in MyStatus block
        save[ORAS_MYSTATUS_OFFSET + ORAS_MYSTATUS_LANG_REL] = 3;
        // Write valid Block 17 metadata (length = 0x170, id = 17, valid CRC16-CCITT)
        let entry = ORAS_BLOCK_INFO_OFFSET + 0x14 + (ORAS_MYSTATUS_BLOCK_ID as usize * 8);
        save[entry..entry + 4].copy_from_slice(&(ORAS_MYSTATUS_LENGTH as u32).to_le_bytes());
        save[entry + 4..entry + 6].copy_from_slice(&ORAS_MYSTATUS_BLOCK_ID.to_le_bytes());
        let orig_crc = crc16_ccitt(&save[ORAS_MYSTATUS_OFFSET..ORAS_MYSTATUS_OFFSET + ORAS_MYSTATUS_LENGTH]);
        save[entry + 6..entry + 8].copy_from_slice(&orig_crc.to_le_bytes());

        // Patch to German (3DS cfg:u code 3 -> ORAS LanguageID 5)
        let changed = patch_oras_save_language_bytes(&mut save, 3).unwrap();
        assert!(changed);
        assert_eq!(save[ORAS_MYSTATUS_OFFSET + ORAS_MYSTATUS_LANG_REL], 5);
        let stored_crc = read_u16(&save, entry + 6).unwrap();
        let calc_crc = crc16_ccitt(&save[ORAS_MYSTATUS_OFFSET..ORAS_MYSTATUS_OFFSET + ORAS_MYSTATUS_LENGTH]);
        assert_eq!(stored_crc, calc_crc);
        assert_ne!(stored_crc, orig_crc);

        // Second call with same language is a no-op
        assert!(!patch_oras_save_language_bytes(&mut save, 3).unwrap());

        // Corrupted checksum is refused without modifying the file
        save[entry + 6] ^= 0xFF;
        assert!(patch_oras_save_language_bytes(&mut save, 1).is_err());
        assert_eq!(save[ORAS_MYSTATUS_OFFSET + ORAS_MYSTATUS_LANG_REL], 5);
    }
    #[test]
    fn xy_save_language_patches_and_updates_crc16() {
        let mut save = vec![0u8; XY_SAVE_SIZE];
        save[ORAS_MYSTATUS_OFFSET + ORAS_MYSTATUS_LANG_REL] = 2; // English
        let entry = (XY_SAVE_SIZE - 0x200) + 0x14 + (ORAS_MYSTATUS_BLOCK_ID as usize * 8);
        save[entry..entry + 4].copy_from_slice(&(ORAS_MYSTATUS_LENGTH as u32).to_le_bytes());
        save[entry + 4..entry + 6].copy_from_slice(&ORAS_MYSTATUS_BLOCK_ID.to_le_bytes());
        let orig_crc = crc16_ccitt(&save[ORAS_MYSTATUS_OFFSET..ORAS_MYSTATUS_OFFSET + ORAS_MYSTATUS_LENGTH]);
        save[entry + 6..entry + 8].copy_from_slice(&orig_crc.to_le_bytes());

        // Patch to French (3DS cfg:u code 2 -> Gen 6 LanguageID 3)
        assert!(patch_oras_save_language_bytes(&mut save, 2).unwrap());
        assert_eq!(save[ORAS_MYSTATUS_OFFSET + ORAS_MYSTATUS_LANG_REL], 3);
        let stored_crc = read_u16(&save, entry + 6).unwrap();
        let calc_crc = crc16_ccitt(&save[ORAS_MYSTATUS_OFFSET..ORAS_MYSTATUS_OFFSET + ORAS_MYSTATUS_LENGTH]);
        assert_eq!(stored_crc, calc_crc);
    }

    #[test]
    fn gen7_trade_evolutions_become_level_up() {
        let mut evo_file = vec![0u8; EVOL7_FILE_SIZE];
        // Slot 0: Method 5 (Trade), Arg 0, Species 76 (Golem), Form 1 (Alolan), Level 0
        evo_file[0..2].copy_from_slice(&5u16.to_le_bytes());
        evo_file[2..4].copy_from_slice(&0u16.to_le_bytes());
        evo_file[4..6].copy_from_slice(&76u16.to_le_bytes());
        evo_file[6] = 1;
        evo_file[7] = 0;

        let garc = build_test_garc(vec![evo_file]);
        let patched = patch_evolutions_garc_gen7(&garc).unwrap();
        let parsed = parse_garc(&patched).unwrap();
        let out = &parsed.entries[0].subfiles[0].data;

        assert_eq!(read_u16(out, 0).unwrap(), 4);
        assert_eq!(read_u16(out, 2).unwrap(), 0);
        assert_eq!(read_u16(out, 4).unwrap(), 76);
        assert_eq!(out[6], 1); // Alolan form preserved!
        assert_eq!(out[7], 36); // Evolves at Lv. 36
    }

    #[test]
    fn sm_save_language_patches_and_updates_crc16_invert() {
        let mut save = vec![0u8; SM_SAVE_SIZE];
        save[SM_MYSTATUS_OFFSET + SM_MYSTATUS_LANG_REL] = 2; // English
        let entry = (SM_SAVE_SIZE - 0x200) + 0x14 + (SM_MYSTATUS_BLOCK_ID as usize * 8);
        save[entry..entry + 4].copy_from_slice(&(SM_MYSTATUS_LENGTH as u32).to_le_bytes());
        save[entry + 4..entry + 6].copy_from_slice(&SM_MYSTATUS_BLOCK_ID.to_le_bytes());
        let orig_crc = crc16_invert(&save[SM_MYSTATUS_OFFSET..SM_MYSTATUS_OFFSET + SM_MYSTATUS_LENGTH]);
        save[entry + 6..entry + 8].copy_from_slice(&orig_crc.to_le_bytes());

        // Patch to French (3DS cfg:u code 2 -> Gen 7 LanguageID 3)
        assert!(patch_oras_save_language_bytes(&mut save, 2).unwrap());
        assert_eq!(save[SM_MYSTATUS_OFFSET + SM_MYSTATUS_LANG_REL], 3);
        let stored_crc = read_u16(&save, entry + 6).unwrap();
        let calc_crc = crc16_invert(&save[SM_MYSTATUS_OFFSET..SM_MYSTATUS_OFFSET + SM_MYSTATUS_LENGTH]);
        assert_eq!(stored_crc, calc_crc);
        assert_ne!(stored_crc, orig_crc);
    }

    #[test]
    fn usum_save_language_patches_and_updates_crc16_invert() {
        let mut save = vec![0u8; USUM_SAVE_SIZE];
        save[USUM_MYSTATUS_OFFSET + SM_MYSTATUS_LANG_REL] = 2; // English
        let entry = (USUM_SAVE_SIZE - 0x200) + 0x14 + (SM_MYSTATUS_BLOCK_ID as usize * 8);
        save[entry..entry + 4].copy_from_slice(&(SM_MYSTATUS_LENGTH as u32).to_le_bytes());
        save[entry + 4..entry + 6].copy_from_slice(&SM_MYSTATUS_BLOCK_ID.to_le_bytes());
        let orig_crc = crc16_invert(&save[USUM_MYSTATUS_OFFSET..USUM_MYSTATUS_OFFSET + SM_MYSTATUS_LENGTH]);
        save[entry + 6..entry + 8].copy_from_slice(&orig_crc.to_le_bytes());

        // Patch to French (3DS cfg:u code 2 -> Gen 7 LanguageID 3)
        assert!(patch_oras_save_language_bytes(&mut save, 2).unwrap());
        assert_eq!(save[USUM_MYSTATUS_OFFSET + SM_MYSTATUS_LANG_REL], 3);
        let stored_crc = read_u16(&save, entry + 6).unwrap();
        let calc_crc = crc16_invert(&save[USUM_MYSTATUS_OFFSET..USUM_MYSTATUS_OFFSET + SM_MYSTATUS_LENGTH]);
        assert_eq!(stored_crc, calc_crc);
        assert_ne!(stored_crc, orig_crc);
    }
}

// ---------------------------------------------------------------------------
// Pokémon Gen 6 (ORAS + X/Y) & Gen 7 (Sun/Moon + Ultra Sun/Moon) Save File (`main`) Language Sync
// ---------------------------------------------------------------------------

const ORAS_SAVE_SIZE: usize = 0x76000;
const XY_SAVE_SIZE: usize = 0x65600;
const SM_SAVE_SIZE: usize = 0x6BE00;
const USUM_SAVE_SIZE: usize = 0x6CC00;
#[cfg(test)]
const ORAS_BLOCK_INFO_OFFSET: usize = ORAS_SAVE_SIZE - 0x200; // 0x75E00
const ORAS_MYSTATUS_BLOCK_ID: u16 = 17;
const ORAS_MYSTATUS_OFFSET: usize = 0x14000;
const ORAS_MYSTATUS_LENGTH: usize = 0x00170;
const ORAS_MYSTATUS_LANG_REL: usize = 0x2D;

const SM_MYSTATUS_BLOCK_ID: u16 = 3;
const SM_MYSTATUS_OFFSET: usize = 0x01200;
const USUM_MYSTATUS_OFFSET: usize = 0x01400;
const SM_MYSTATUS_LENGTH: usize = 0x000C0;
const SM_MYSTATUS_LANG_REL: usize = 0x35;

/// CRC-16-CCITT matching PKHeX `Checksums.CRC16_CCITT` for Gen 6 3DS save blocks.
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

/// Reflected CRC-16/IBM inverted, matching PKHeX `Checksums.CRC16Invert` for Gen 7 3DS save blocks.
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

/// Maps 3DS `cfg:u` system language code to Pokémon Gen 6/7 `LanguageID`.
fn cfg_lang_to_oras_lang(cfg_lang: u8) -> Option<u8> {
    match cfg_lang {
        0 => Some(1), // Japanese
        1 => Some(2), // English
        2 => Some(3), // French
        3 => Some(5), // German
        4 => Some(4), // Italian
        5 => Some(7), // Spanish
        6 => Some(9), // Simplified Chinese (Gen 7)
        7 => Some(8), // Korean
        11 => Some(10), // Traditional Chinese (Gen 7)
        _ => None,
    }
}

fn patch_oras_save_language_bytes(data: &mut [u8], cfg_lang: u8) -> Result<bool, String> {
    let is_sm = data.len() == SM_SAVE_SIZE;
    let is_usum = data.len() == USUM_SAVE_SIZE;
    let is_gen7 = is_sm || is_usum;
    if data.len() != ORAS_SAVE_SIZE && data.len() != XY_SAVE_SIZE && !is_gen7 {
        return Err(format!("Unexpected Gen 6/7 save size: {} bytes", data.len()));
    }
    let Some(target_lang) = cfg_lang_to_oras_lang(cfg_lang) else {
        return Ok(false);
    };
    if !is_gen7 && target_lang >= 9 {
        return Ok(false);
    }

    let (block_id_exp, block_off, block_len_exp, lang_rel) = if is_usum {
        (SM_MYSTATUS_BLOCK_ID, USUM_MYSTATUS_OFFSET, SM_MYSTATUS_LENGTH, SM_MYSTATUS_LANG_REL)
    } else if is_sm {
        (SM_MYSTATUS_BLOCK_ID, SM_MYSTATUS_OFFSET, SM_MYSTATUS_LENGTH, SM_MYSTATUS_LANG_REL)
    } else {
        (ORAS_MYSTATUS_BLOCK_ID, ORAS_MYSTATUS_OFFSET, ORAS_MYSTATUS_LENGTH, ORAS_MYSTATUS_LANG_REL)
    };

    let block_info_offset = data.len() - 0x200;
    let entry = block_info_offset + 0x14 + (block_id_exp as usize * 8);
    let block_len = read_u32(data, entry)? as usize;
    let block_id = read_u16(data, entry + 4)?;
    let stored_crc = read_u16(data, entry + 6)?;

    if block_len != block_len_exp || block_id != block_id_exp {
        return Err("Save MyStatus block header mismatch.".to_owned());
    }

    let block_end = block_off + block_len_exp;
    let current_crc = if is_gen7 {
        crc16_invert(&data[block_off..block_end])
    } else {
        crc16_ccitt(&data[block_off..block_end])
    };
    if current_crc != stored_crc {
        return Err("Save MyStatus block CRC-16 mismatch; refusing to modify save.".to_owned());
    }

    let lang_off = block_off + lang_rel;
    if data[lang_off] == target_lang {
        return Ok(false);
    }

    data[lang_off] = target_lang;
    let new_crc = if is_gen7 {
        crc16_invert(&data[block_off..block_end])
    } else {
        crc16_ccitt(&data[block_off..block_end])
    };
    data[entry + 6..entry + 8].copy_from_slice(&new_crc.to_le_bytes());
    if is_gen7 {
        crate::pokebank::sign_sav7_memecrypto(data);
    }
    Ok(true)
}

/// Updates the in-game language stored inside Pokémon Gen 6 (ORAS / X&Y) & Gen 7 (Sun/Moon / USUM)
/// `main` save files so changing System Language in BlueOrb Settings takes effect on existing saves.
/// Always validates MyStatus's existing CRC-16 before touching anything and keeps a backup.
pub fn sync_oras_save_language(data_dir: Option<&Path>, program_id: u64, cfg_lang: u8) -> Result<bool, String> {
    if program_id != AS_TITLE_ID
        && program_id != OR_TITLE_ID
        && program_id != X_TITLE_ID
        && program_id != Y_TITLE_ID
        && program_id != SUN_TITLE_ID
        && program_id != MOON_TITLE_ID
        && program_id != USUN_TITLE_ID
        && program_id != UMOON_TITLE_ID
    {
        return Ok(false);
    }
    let Some(dir) = data_dir else {
        return Ok(false);
    };
    let save_path = dir
        .join("user")
        .join("savedata")
        .join(format!("{program_id:016X}"))
        .join("main");
    if !save_path.is_file() {
        return Ok(false);
    }

    let mut bytes = fs::read(&save_path).map_err(|e| format!("Failed reading ORAS save: {e}"))?;
    let changed = patch_oras_save_language_bytes(&mut bytes, cfg_lang)?;
    if !changed {
        return Ok(false);
    }

    // Keep a safety backup before writing
    let backup = save_path.with_extension("lang.bak");
    if !backup.exists() {
        let _ = fs::copy(&save_path, &backup);
    }
    let tmp = save_path.with_extension("lang.tmp");
    if fs::write(&tmp, &bytes).is_ok() && fs::rename(&tmp, &save_path).is_ok() {
        log::info!("Updated Pokémon ORAS save language in {} to cfg language {}", save_path.display(), cfg_lang);
        return Ok(true);
    }
    let _ = fs::remove_file(&tmp);
    fs::write(&save_path, &bytes).map_err(|e| format!("Failed writing ORAS save: {e}"))?;
    log::info!("Updated Pokémon ORAS save language in {} to cfg language {}", save_path.display(), cfg_lang);
    Ok(true)
}
