//! makes Steven and N out of the player's own copy of the game: their meshes and textures, which the game
//! has for people of the map, put on the player's skeleton so they move the way the player does.
//! nothing of the game comes with the program, what this writes stays in the mods folder of who made it.
//!
//! it reads the one version of the models it was written for, known by its hash, and leaves any other alone

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use sha2::{Digest, Sha256};

use crate::rom_mods::{read_romfs_file, AS_TITLE_ID};

/// the models of the people of the map, and the sheets saying which each one uses
const MODELS: &str = "a/0/2/1";
const SHEETS: &str = "a/0/2/2";
const MODELS_HASH: &str = "06c21576ecf38180a456180fbe7baa58f529ca5fd57bf89130e90fe67ce230b6";
const SHEETS_HASH: &str = "c07e24a9280a1a0d359cbfc1e6cc302abecc0b40f23e2860ff19b25e6e559966";

/// the folder of the portraits, beside the mod's romfs
const PORTRAITS: &str = "people";
/// where this game's portraits are, for the list of characters
static PORTRAITS_AT: Mutex<Option<PathBuf>> = Mutex::new(None);

/// the player's models: on foot and by bike, him and her
const BOY: usize = 172;
const GIRL: usize = 171;
const BOY_BIKE: usize = 317;
const GIRL_BIKE: usize = 316;
/// Steven as someone of the map, his sheet is what the partner's start from
const STEVEN: usize = 182;
/// whose body, hair and cap N is made of
const N_BODY: usize = 304;
const N_HAIR: usize = 261;
const N_CAP: usize = 250;

#[derive(Clone, Copy, PartialEq)]
enum Who {
    Player,
    Steven,
    N,
}

/// the free places the new models go in, with the model they're put on.
/// From 152 on they're the partner's, without the diving gear the game only hides on the player
const PLACES: [(usize, usize, Who); 15] = [
    (130, BOY, Who::Steven),
    (131, BOY, Who::N),
    (132, GIRL, Who::Steven),
    (133, GIRL, Who::N),
    (134, BOY_BIKE, Who::Steven),
    (135, BOY_BIKE, Who::N),
    (136, GIRL_BIKE, Who::Steven),
    (137, GIRL_BIKE, Who::N),
    (138, STEVEN, Who::N),
    (152, BOY, Who::Steven),
    (153, BOY, Who::N),
    (154, GIRL, Who::Steven),
    (155, GIRL, Who::N),
    (156, BOY, Who::Player),
    (157, GIRL, Who::Player),
];
const DIVING: [usize; 3] = [5, 6, 7];
/// the partner's sheets and the model of each
const PARTNER: [(usize, usize); 12] =
    [(140, 152), (141, 153), (142, 154), (143, 155), (144, 156), (145, 157), (146, 134), (147, 135), (148, 136), (149, 137), (150, 317), (151, 316)];

/// makes the characters the first time the game is played, true when it did.
/// What's there already stays, be it from before or another mod's
pub fn ensure(rom: &Path, program_id: u64, data_dir: &Path) -> Result<bool, String> {
    if program_id != AS_TITLE_ID {
        return Ok(false);
    }
    let root = zakuro_core::mods::dir(data_dir, program_id);
    *PORTRAITS_AT.lock().unwrap() = Some(root.join(PORTRAITS));
    let files = [MODELS, SHEETS].map(|name| root.join("romfs").join(name));
    if files.iter().any(|file| file.exists()) {
        return Ok(false);
    }
    let started = std::time::Instant::now();
    let title = zakuro_fs::Title::load(rom).map_err(|error| format!("{}: {error}", rom.display()))?;
    let models = read_romfs_file(&title, MODELS)?;
    let sheets = read_romfs_file(&title, SHEETS)?;
    for (name, bytes, hash) in [(MODELS, &models, MODELS_HASH), (SHEETS, &sheets, SHEETS_HASH)] {
        let found: String = Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect();
        if found != hash {
            return Err(format!("this copy's {name} is not the one of Alpha Sapphire (Europe, Rev 2)"));
        }
    }
    let (models, sheets, portraits) = make(&models, &sheets);
    write(&files[0].with_extension("new"), &models)?;
    write(&files[1].with_extension("new"), &sheets)?;
    for file in &files {
        std::fs::rename(file.with_extension("new"), file).map_err(|error| format!("{}: {error}", file.display()))?;
    }
    for (i, portrait) in portraits.iter().enumerate() {
        let path = root.join(PORTRAITS).join(format!("{i}.png"));
        // the list has others to show
        if let Err(error) = write(&path, &[]).and_then(|()| portrait.save(&path).map_err(|error| error.to_string())) {
            log::warn!("people: the portrait {i} can't be written: {error}");
        }
    }
    log::info!("people: the characters were made in {} ms", started.elapsed().as_millis());
    Ok(true)
}

/// the picture of a character made here
pub fn portrait(i: usize) -> Option<Vec<u8>> {
    std::fs::read(PORTRAITS_AT.lock().unwrap().as_ref()?.join(format!("{i}.png"))).ok().filter(|bytes| !bytes.is_empty())
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let made = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(path, bytes));
    made.map_err(|error| format!("{}: {error}", path.display()))
}

/// the new models and sheets files, and the portraits in the order of the list of characters
fn make(models: &[u8], sheets: &[u8]) -> (Vec<u8>, Vec<u8>, Vec<image::RgbaImage>) {
    let (people, described) = (files(models), files(sheets));
    let made: Vec<(Vec<u8>, Vec<u8>)> = std::thread::scope(|scope| {
        let (left, right) = PLACES.split_at(PLACES.len() / 2);
        let people = &people;
        [left.split_at(4), right.split_at(4)]
            .into_iter()
            .flat_map(|(a, b)| [a, b])
            .map(|places| scope.spawn(move || places.iter().map(|place| character(people, *place)).collect::<Vec<_>>()))
            .collect::<Vec<_>>()
            .into_iter()
            .flat_map(|thread| thread.join().expect("a character"))
            .collect()
    });
    let mut new_models = HashMap::new();
    let mut new_sheets = HashMap::new();
    for ((place, base, _), (packed, _)) in PLACES.iter().zip(&made) {
        let mut sheet = described[*base].to_vec();
        put16(&mut sheet, 20, *place as u16);
        if *place == 138 {
            put16(&mut sheet, 0, *place as u16);
        }
        new_models.insert(*place, packed.clone());
        new_sheets.insert(*place, sheet);
    }
    for (place, model) in PARTNER {
        let mut sheet = described[STEVEN].to_vec();
        put16(&mut sheet, 0, place as u16);
        put16(&mut sheet, 20, model as u16);
        new_sheets.insert(place, sheet);
    }
    let boy = contents(&decompress(people[BOY]))[0].to_vec();
    let portraits = vec![
        portrait_of(&boy, &DIVING),
        portrait_of(&made[0].1, &[3, 4, 5, 6, 7]),
        portrait_of(&made[1].1, &[3, 4, 5, 6, 7]),
    ];
    (with_files(models, &new_models), with_files(sheets, &new_sheets), portraits)
}

/// one of `PLACES`, packed for the game and its model alone
fn character(people: &[&[u8]], (place, base, who): (usize, usize, Who)) -> (Vec<u8>, Vec<u8>) {
    let open = |i: usize| decompress(people[i]);
    let base = open(base);
    let mut parts: Vec<Vec<u8>> = contents(&base).into_iter().map(<[u8]>::to_vec).collect();
    let skeleton = Model::read(&parts[0]);
    let mut hidden: Vec<usize> = if place >= 152 { DIVING.to_vec() } else { Vec::new() };
    let made = if who == Who::Player {
        graft(&parts[0], &[], &[], &hidden)
    } else {
        let mut zones: [Vec<usize>; 3] = Default::default();
        for (k, mesh) in skeleton.meshes.iter().enumerate() {
            let texture = &skeleton.materials[mesh.material][1];
            for (zone, name) in zones.iter_mut().zip(ZONES) {
                if texture.ends_with(name) {
                    zone.push(k);
                }
            }
        }
        let face = &skeleton.materials[skeleton.meshes[zones[1][0]].material][1];
        let prefix = &face[..face.len() - 4];
        let extra = zones.iter().flat_map(|zone| &zone[1..]).copied();
        hidden = extra.chain(hidden.iter().copied()).collect();
        let (pieces, pictures) = if who == Who::N {
            n([N_BODY, N_HAIR, N_CAP, STEVEN].map(|i| Source::read(contents(&open(i))[0])), &skeleton)
        } else {
            steven(&Source::read(contents(&open(STEVEN))[0]), &skeleton)
        };
        let meshes: Vec<(usize, Piece)> = zones.iter().map(|zone| zone[0]).zip(pieces).collect();
        let textures: Vec<(String, Picture)> = ZONES.iter().map(|name| format!("{prefix}{name}")).zip(pictures).collect();
        graft(&parts[0], &meshes, &textures, &hidden)
    };
    parts[0] = made.clone();
    (compress(&container(&parts)), made)
}

const ZONES: [&str; 3] = ["body", "face", "head"];

// ---- bytes

fn get16(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn get32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn at32(bytes: &[u8], at: usize) -> usize {
    get32(bytes, at) as usize
}

fn getf(bytes: &[u8], at: usize) -> f64 {
    f32::from_bits(get32(bytes, at)) as f64
}

fn put16(bytes: &mut [u8], at: usize, value: u16) {
    bytes[at..at + 2].copy_from_slice(&value.to_le_bytes());
}

fn put32(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn up(value: usize, to: usize) -> usize {
    value.div_ceil(to) * to
}

/// the files of a GARC, one each
fn files(garc: &[u8]) -> Vec<&[u8]> {
    let (table, data) = (at32(garc, 4), at32(garc, 16));
    let ranges = table + at32(garc, table + 4);
    (0..get16(garc, table + 8) as usize)
        .map(|i| {
            let at = ranges + 12 + at32(garc, table + 12 + 4 * i);
            let start = data + at32(garc, at + 4);
            &garc[start..start + at32(garc, at + 12)]
        })
        .collect()
}

/// a GARC with some of its files changed
fn with_files(garc: &[u8], changed: &HashMap<usize, Vec<u8>>) -> Vec<u8> {
    let (table, data) = (at32(garc, 4), at32(garc, 16));
    let ranges = table + at32(garc, table + 4);
    let mut out = garc[..data].to_vec();
    let mut biggest = 0;
    for (i, old) in files(garc).into_iter().enumerate() {
        let file = changed.get(&i).map_or(old, Vec::as_slice);
        let at = ranges + 12 + at32(garc, table + 12 + 4 * i);
        let start = out.len() - data;
        out.extend_from_slice(file);
        out.resize(data + up(out.len() - data, 4), 0xFF);
        let end = out.len() - data;
        for (k, value) in [start, end, file.len()].into_iter().enumerate() {
            put32(&mut out, at + 4 + 4 * k, value as u32);
        }
        biggest = biggest.max(file.len());
    }
    let size = out.len();
    put32(&mut out, 20, size as u32);
    put32(&mut out, data - 12 + 8, (size - data) as u32);
    // the biggest file, the game makes room for it
    for at in [0x18, 0x1C, 0x20] {
        let was = at32(garc, at);
        if was != 0 && was < biggest && at + 4 <= table {
            put32(&mut out, at, up(biggest, 4) as u32);
        }
    }
    out
}

/// what's in a two letter container
fn contents(bytes: &[u8]) -> Vec<&[u8]> {
    (0..get16(bytes, 2) as usize).map(|i| &bytes[at32(bytes, 4 + 4 * i)..at32(bytes, 8 + 4 * i).min(bytes.len())]).collect()
}

fn container(parts: &[Vec<u8>]) -> Vec<u8> {
    let mut at = up(4 + 4 * (parts.len() + 1), 128);
    let mut out = vec![0; at];
    out[..2].copy_from_slice(b"MM");
    put16(&mut out, 2, parts.len() as u16);
    for (i, part) in parts.iter().enumerate() {
        put32(&mut out, 4 + 4 * i, at as u32);
        out.extend_from_slice(part);
        out.resize(up(out.len(), 128), 0);
        at = out.len();
    }
    put32(&mut out, 4 + 4 * parts.len(), at as u32);
    out
}

/// what an LZ11 file holds, or the bytes as they are when it isn't one
fn decompress(bytes: &[u8]) -> Vec<u8> {
    if bytes.first() != Some(&0x11) {
        return bytes.to_vec();
    }
    let size = at32(bytes, 0) >> 8;
    let mut out = Vec::with_capacity(size);
    let mut at = 4;
    while out.len() < size {
        let flags = bytes[at];
        at += 1;
        for bit in 0..8 {
            if out.len() >= size {
                break;
            }
            if flags & 0x80 >> bit == 0 {
                out.push(bytes[at]);
                at += 1;
                continue;
            }
            let b = |i: usize| bytes[at + i] as usize;
            let (length, back, read) = match b(0) >> 4 {
                0 => (((b(0) & 15) << 4 | b(1) >> 4) + 0x11, (b(1) & 15) << 8 | b(2), 3),
                1 => (((b(0) & 15) << 12 | b(1) << 4 | b(2) >> 4) + 0x111, (b(2) & 15) << 8 | b(3), 4),
                length => (length + 1, (b(0) & 15) << 8 | b(1), 2),
            };
            at += read;
            for _ in 0..length {
                out.push(out[out.len() - back - 1]);
            }
        }
    }
    out
}

/// LZ11, each match the last place its first three bytes were at
fn compress(bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![0x11];
    out.extend_from_slice(&(bytes.len() as u32).to_le_bytes()[..3]);
    let key = |at: usize| bytes.get(at..at + 3).map(|key| [key[0], key[1], key[2]]);
    let mut last: HashMap<[u8; 3], usize> = HashMap::new();
    let mut at = 0;
    while at < bytes.len() {
        let flags = out.len();
        out.push(0);
        for bit in 0..8 {
            if at >= bytes.len() {
                break;
            }
            let found = key(at).and_then(|key| last.get(&key)).copied().filter(|from| at - from <= 4096);
            let most = (bytes.len() - at).min(0x110);
            let length = found.map_or(0, |from| (0..most).take_while(|k| bytes[from + k] == bytes[at + k]).count());
            let taken = if length >= 3 {
                out[flags] |= 0x80 >> bit;
                let back = at - found.unwrap() - 1;
                if length <= 16 {
                    out.extend([((length - 1) << 4 | back >> 8) as u8, back as u8]);
                } else {
                    let length = length - 0x11;
                    out.extend([(length >> 4) as u8, ((length & 15) << 4 | back >> 8) as u8, back as u8]);
                }
                length
            } else {
                out.push(bytes[at]);
                1
            };
            for at in at..at + taken {
                if let Some(key) = key(at) {
                    last.insert(key, at);
                }
            }
            at += taken;
        }
    }
    out.resize(up(out.len(), 4), 0);
    out
}

// ---- the model's file (BCH)

/// a BCH's parts: where each starts and how long it is
struct Parts {
    main: usize,
    strings: (usize, usize),
    commands: usize,
    data: (usize, usize),
    relocations: (usize, usize),
}

impl Parts {
    fn read(raw: &[u8]) -> Parts {
        let at = |i: usize| at32(raw, 8 + 4 * i);
        Parts { main: at(0), strings: (at(1), at(7)), commands: at(2), data: (at(3), at(9)), relocations: (at(5), at(11)) }
    }

    /// what has to be made an address, and how
    fn relocations<'a>(&self, raw: &'a [u8]) -> impl Iterator<Item = (usize, u32, usize)> + use<'a> {
        let (at, length) = self.relocations;
        (at..at + length).step_by(4).map(move |at| {
            let value = get32(raw, at);
            (at, value >> 25, (value & 0x1FF_FFFF) as usize)
        })
    }

    fn name(&self, bytes: &[u8], at: usize) -> Option<String> {
        let at = at32(bytes, at);
        (self.strings.0..self.strings.0 + self.strings.1).contains(&at).then(|| text(bytes, at))
    }
}

fn text(bytes: &[u8], at: usize) -> String {
    bytes[at..].iter().take_while(|byte| **byte != 0).map(|byte| *byte as char).collect()
}

/// the values a list of GPU commands leaves in the registers
fn registers(bytes: &[u8], mut at: usize, count: usize) -> HashMap<u32, u32> {
    let mut values = HashMap::new();
    let end = at + count * 4;
    while at < end {
        let (value, command) = (get32(bytes, at), get32(bytes, at + 4));
        at += 8;
        let (register, extra, next) = (command & 0xFFFF, command >> 20 & 0x7FF, command >> 31);
        values.insert(register, value);
        for k in 0..extra {
            if next == 1 {
                values.insert(register + k + 1, get32(bytes, at));
            }
            at += 4;
        }
        if extra & 1 == 1 {
            at += 4;
        }
    }
    values
}

/// where the commands set a register
fn setting(bytes: &[u8], (mut at, count): (usize, usize), register: u32) -> usize {
    let end = at + count * 4;
    while at < end {
        let command = get32(bytes, at + 4);
        let (first, extra, next) = (command & 0xFFFF, command >> 20 & 0x7FF, command >> 31);
        if first == register {
            return at;
        }
        if next == 1 && (first + 1..=first + extra).contains(&register) {
            return at + 8 + 4 * (register - first - 1) as usize;
        }
        at += 8 + 4 * (extra + (extra & 1)) as usize;
    }
    panic!("the register {register:#x} isn't set");
}

type V3 = [f64; 3];
/// three rows of an affine matrix
type Matrix = [[f64; 4]; 3];

fn times(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum::<f64>() + if j == 3 { a[i][3] } else { 0.0 }))
}

fn inverse(m: &Matrix) -> Matrix {
    let minor = |i: usize, j: usize| {
        let (a, b, c, d) = ((i + 1) % 3, (i + 2) % 3, (j + 1) % 3, (j + 2) % 3);
        m[a][c] * m[b][d] - m[a][d] * m[b][c]
    };
    let size = (0..3).map(|j| m[0][j] * minor(0, j)).sum::<f64>();
    let turn: [V3; 3] = std::array::from_fn(|i| std::array::from_fn(|j| minor(j, i) / size));
    std::array::from_fn(|i| std::array::from_fn(|j| if j < 3 { turn[i][j] } else { -(0..3).map(|k| turn[i][k] * m[k][3]).sum::<f64>() }))
}

struct Bone {
    name: String,
    parent: Option<usize>,
    place: V3,
    /// where it is in the model
    world: Matrix,
}

struct Face {
    at: usize,
    bones: Vec<usize>,
    /// its indices, and the commands drawing them
    indices: usize,
    count: usize,
    commands: (usize, usize),
}

struct Mesh {
    material: usize,
    registers: HashMap<u32, u32>,
    commands: (usize, usize),
    faces: Vec<Face>,
}

struct Model {
    /// with its addresses set
    bytes: Vec<u8>,
    parts: Parts,
    bones: Vec<Bone>,
    /// the names in each material, its texture is the second
    materials: Vec<Vec<String>>,
    meshes: Vec<Mesh>,
}

impl Model {
    fn read(raw: &[u8]) -> Model {
        let parts = Parts::read(raw);
        let mut bytes = raw.to_vec();
        for (_, kind, at) in parts.relocations(raw) {
            let (at, by) = match kind {
                0 => (parts.main + at * 4, parts.main),
                1 => (parts.main + at, parts.strings.0),
                2 => (parts.main + at * 4, parts.commands),
                7 | 0xC => (parts.main + at * 4, parts.data.0),
                0x23..=0x28 => (parts.commands + at * 4, parts.data.0),
                0x2B..=0x2E => (parts.commands + at * 4, at32(raw, 8 + 4 * 4)),
                _ => continue,
            };
            if at + 4 <= bytes.len() {
                let value = get32(&bytes, at).wrapping_add(by as u32);
                put32(&mut bytes, at, value);
            }
        }
        let b = &bytes;
        let model = at32(b, at32(b, parts.main)) + 0x34;
        let mut bones: Vec<Bone> = Vec::new();
        for i in 0..at32(b, model + 64) {
            let at = at32(b, model + 60) + i * 100;
            let v = |k: usize| -> V3 { std::array::from_fn(|i| getf(b, at + 8 + 4 * (k + i))) };
            let parent = usize::try_from(get16(b, at + 4) as i16).ok();
            let (scale, turn, place) = (v(0), v(3), v(6));
            let own = bone_matrix(scale, turn, place);
            let world = parent.map_or(own, |parent| times(&bones[parent].world, &own));
            bones.push(Bone { name: text(b, at32(b, at + 92)), parent, place, world });
        }
        let materials = (0..at32(b, model + 4))
            .map(|i| (0..0x2C).step_by(4).filter_map(|k| parts.name(b, at32(b, model) + i * 0x2C + k)).collect())
            .collect();
        let meshes = (0..at32(b, model + 16))
            .map(|i| {
                let at = at32(b, model + 12) + i * 0x38;
                let commands = (at32(b, at + 8), at32(b, at + 12));
                let faces = (0..at32(b, at + 20))
                    .map(|j| {
                        let at = at32(b, at + 16) + j * 0x34;
                        let commands = (at32(b, at + 44), at32(b, at + 48));
                        let drawn = registers(b, commands.0, commands.1);
                        let bones = (0..get16(b, at + 2) as usize).map(|k| get16(b, at + 4 + 2 * k) as usize).collect();
                        Face { at, bones, indices: (drawn[&0x227] & 0x7FFF_FFFF) as usize, count: drawn[&0x228] as usize, commands }
                    })
                    .collect();
                Mesh { material: get16(b, at) as usize, registers: registers(b, commands.0, commands.1), commands, faces }
            })
            .collect();
        Model { bones, materials, meshes, parts, bytes }
    }

    fn bone(&self, name: &str) -> Option<usize> {
        self.bones.iter().position(|bone| bone.name == name)
    }

    fn textures(&self) -> Vec<Texture> {
        let b = &self.bytes;
        let table = self.parts.main + 3 * 12;
        (0..at32(b, table + 4))
            .map(|i| {
                let at = at32(b, at32(b, table) + 4 * i);
                let set = registers(b, at32(b, at), at32(b, at + 4));
                let name = [0x18, 0x1C, 0x20].into_iter().find_map(|k| self.parts.name(b, at + k)).unwrap_or_default();
                let size = set[&0x82];
                Texture { at, name, wide: (size >> 16) as usize, high: (size & 0x7FF) as usize, format: set[&0x8E], data: set[&0x85] as usize }
            })
            .collect()
    }
}

fn bone_matrix(scale: V3, turn: V3, place: V3) -> Matrix {
    let [(sx, cx), (sy, cy), (sz, cz)] = turn.map(f64::sin_cos);
    let plain = |m: [V3; 3]| -> Matrix { m.map(|row| [row[0], row[1], row[2], 0.0]) };
    let turned = times(
        &times(&plain([[cz, -sz, 0.0], [sz, cz, 0.0], [0.0, 0.0, 1.0]]), &plain([[cy, 0.0, sy], [0.0, 1.0, 0.0], [-sy, 0.0, cy]])),
        &plain([[1.0, 0.0, 0.0], [0.0, cx, -sx], [0.0, sx, cx]]),
    );
    std::array::from_fn(|i| std::array::from_fn(|j| if j < 3 { turned[i][j] * scale[j] } else { place[i] }))
}

/// how a vertex keeps one of its values: where, whether as floats, and how many
#[derive(Clone, Copy)]
struct Kept {
    at: usize,
    kind: usize,
    count: usize,
}

const POSITION: usize = 0;
const NORMAL: usize = 1;
const COLOUR: usize = 3;
const UV: usize = 4;
const BONES: usize = 7;
const WEIGHTS: usize = 8;

/// how a mesh keeps its vertices, and how long each is
fn layout(mesh: &Mesh) -> ([Option<Kept>; 16], usize) {
    let r = |at: u32| mesh.registers[&at] as u64;
    let formats = r(0x201) | (r(0x202) & 0xFFFF) << 32;
    let order = r(0x204) | (r(0x205) & 0xFFFF) << 32;
    let named = r(0x2BB);
    let mut kept = [None; 16];
    let mut at = 0;
    for i in 0..r(0x205) >> 28 {
        let a = order >> (4 * i) & 15;
        if a >= 12 {
            at += (a as usize - 11) * 4;
            continue;
        }
        let format = (formats >> (4 * a) & 15) as usize;
        let (kind, count) = (format & 3, (format >> 2) + 1);
        kept[(named >> (4 * a) & 15) as usize] = Some(Kept { at, kind, count });
        at += [1, 1, 2, 4][kind] * count;
    }
    (kept, (r(0x205) >> 16 & 0xFF) as usize)
}

#[derive(Clone, Copy)]
struct Vertex {
    at: V3,
    normal: V3,
    uv: [f64; 2],
    bones: [usize; 4],
    weights: [f64; 4],
}

/// some vertices and the triangles of them
#[derive(Clone, Default)]
struct Piece {
    vertices: Vec<Vertex>,
    triangles: Vec<[usize; 3]>,
}

impl Piece {
    fn join(pieces: impl IntoIterator<Item = Piece>) -> Piece {
        let mut all = Piece::default();
        for piece in pieces {
            let first = all.vertices.len();
            all.vertices.extend(piece.vertices);
            all.triangles.extend(piece.triangles.iter().map(|triangle| triangle.map(|i| i + first)));
        }
        all
    }

    /// only the triangles whose middle is where it's asked on the texture, from its top left
    fn only(&self, wanted: impl Fn(f64, f64) -> bool) -> Piece {
        let middle = |triangle: &[usize; 3], k: usize| (triangle.iter().map(|i| self.vertices[*i].uv[k]).sum::<f64>() / 3.0).rem_euclid(1.0);
        let triangles = self.triangles.iter().filter(|triangle| wanted(middle(triangle, 0), 1.0 - middle(triangle, 1))).copied().collect();
        Piece { vertices: self.vertices.clone(), triangles }
    }

    fn moved(mut self, to: impl Fn(V3) -> V3) -> Piece {
        for vertex in &mut self.vertices {
            vertex.at = to(vertex.at);
        }
        self
    }

    /// on the half of a texture twice as wide
    fn halved(mut self, from: f64) -> Piece {
        for vertex in &mut self.vertices {
            vertex.uv[0] = vertex.uv[0].rem_euclid(1.0) * 0.5 + from;
        }
        self
    }
}

/// what one face of a mesh draws
struct Drawn {
    mesh: usize,
    material: usize,
    piece: Piece,
}

fn drawn(model: &Model, raw: &[u8]) -> Vec<Drawn> {
    let b = &model.bytes;
    // the faces w/ two byte indices are told apart by their relocation
    let wide: BTreeSet<usize> =
        model.parts.relocations(raw).filter(|(_, kind, _)| *kind == 0x27).map(|(_, _, at)| model.parts.commands + at * 4).collect();
    let mut all = Vec::new();
    for (k, mesh) in model.meshes.iter().enumerate() {
        let (kept, length) = layout(mesh);
        let start = mesh.registers[&0x203] as usize;
        for face in &mesh.faces {
            let (from, count) = face.commands;
            let two = wide.range(from..from + count * 4).next().is_some();
            let index = |i: usize| if two { get16(b, face.indices + 2 * i) as usize } else { b[face.indices + i] as usize };
            let indices: Vec<usize> = (0..face.count).map(index).collect();
            let vertices = (0..=indices.iter().copied().max().unwrap_or(0))
                .map(|i| {
                    let value = |which: usize, k: usize| -> Option<f64> {
                        let kept = kept[which].filter(|kept| k < kept.count)?;
                        let at = start + i * length + kept.at;
                        Some(match kept.kind {
                            0 => b[at + k] as i8 as f64,
                            1 => b[at + k] as f64,
                            2 => get16(b, at + 2 * k) as i16 as f64,
                            _ => getf(b, at + 4 * k),
                        })
                    };
                    let three = |which: usize| std::array::from_fn(|k| value(which, k).unwrap_or(0.0));
                    let mut weights: [f64; 4] = match kept[WEIGHTS] {
                        Some(_) => std::array::from_fn(|k| value(WEIGHTS, k).unwrap_or(0.0)),
                        None => [100.0, 0.0, 0.0, 0.0],
                    };
                    let all = weights.iter().sum::<f64>().max(1.0);
                    weights = weights.map(|weight| weight / all);
                    let bones = std::array::from_fn(|k| {
                        let k = if weights[k] > 0.0 { k } else { 0 };
                        face.bones[(value(BONES, k).unwrap_or(0.0) as usize).min(face.bones.len() - 1)]
                    });
                    Vertex {
                        at: three(POSITION),
                        normal: three(NORMAL),
                        uv: std::array::from_fn(|k| value(UV, k).unwrap_or(0.0)),
                        bones,
                        weights,
                    }
                })
                .collect();
            let triangles = indices.chunks_exact(3).map(|three| [three[0], three[1], three[2]]).collect();
            all.push(Drawn { mesh: k, material: mesh.material, piece: Piece { vertices, triangles } });
        }
    }
    all
}

/// the bone each limb ends at, its length is taken from there
const NEXT: [(&str, &str); 11] = [
    ("LThigh", "LLeg"),
    ("LLeg", "LFoot"),
    ("RThigh", "RLeg"),
    ("RLeg", "RFoot"),
    ("LArmA", "LForeArm"),
    ("RArmA", "RForeArm"),
    ("LForeArm", "LHand"),
    ("RForeArm", "RHand"),
    ("Spine1", "Spine2"),
    ("Spine2", "Neck"),
    ("Neck", "Head"),
];

/// a piece of one model put on another's skeleton, each limb as long as the other's
fn fitted(piece: &Piece, from: &Model, to: &Model) -> Piece {
    let waist = |model: &Model| model.bones[model.bone("Waist").expect("a waist")].world[1][3];
    let size = waist(to) / waist(from);
    let moves: Vec<(usize, Matrix, Matrix)> = (0..from.bones.len())
        .map(|i| {
            // the nearest one up that the other has too
            let mut at = i;
            let other = loop {
                match (to.bone(&from.bones[at].name), from.bones[at].parent) {
                    (Some(other), _) => break other,
                    (None, Some(parent)) => at = parent,
                    (None, None) => {
                        at = from.bone("Origin").expect("an origin");
                        break to.bone("Origin").expect("an origin");
                    }
                }
            };
            let mut scale = [size; 3];
            let next = NEXT.iter().find(|(bone, _)| *bone == from.bones[at].name).map(|(_, next)| next);
            if let Some((mine, theirs)) = next.and_then(|next| from.bone(next).zip(to.bone(next))) {
                scale[0] = to.bones[theirs].place[0].abs() / from.bones[mine].place[0].abs().max(1e-3);
            }
            let scale: Matrix = std::array::from_fn(|i| std::array::from_fn(|j| if i == j { scale[i] } else { 0.0 }));
            let matrix = times(&times(&to.bones[other].world, &scale), &inverse(&from.bones[at].world));
            (other, matrix, inverse(&matrix))
        })
        .collect();
    let vertices = piece
        .vertices
        .iter()
        .map(|vertex| {
            let (mut at, mut normal) = ([0.0; 3], [0.0; 3]);
            for (bone, weight) in vertex.bones.iter().zip(vertex.weights) {
                let (_, matrix, back) = &moves[*bone];
                for k in 0..3 {
                    at[k] += ((0..3).map(|j| matrix[k][j] * vertex.at[j]).sum::<f64>() + matrix[k][3]) * weight;
                    normal[k] += (0..3).map(|j| vertex.normal[j] * back[j][k]).sum::<f64>() * weight;
                }
            }
            let length = normal.iter().map(|n| n * n).sum::<f64>().sqrt() + 1e-9;
            Vertex { at, normal: normal.map(|n| n / length), bones: vertex.bones.map(|bone| moves[bone].0), ..*vertex }
        })
        .collect();
    Piece { vertices, triangles: piece.triangles.clone() }
}

// ---- pictures

#[derive(Clone)]
struct Picture {
    wide: usize,
    high: usize,
    dots: Vec<[u8; 4]>,
}

impl Picture {
    fn grey(&self, i: usize) -> f64 {
        self.dots[i][..3].iter().map(|c| *c as f64).sum::<f64>() / 3.0
    }

    /// the places that are as asked: x, y and the colour
    fn places(&self, wanted: impl Fn(usize, usize, [f64; 3]) -> bool) -> Vec<bool> {
        let colour = |dot: &[u8; 4]| [dot[0] as f64, dot[1] as f64, dot[2] as f64];
        self.dots.iter().enumerate().map(|(i, dot)| wanted(i % self.wide, i / self.wide, colour(dot))).collect()
    }

    /// some places in another colour, with the shadows they had between low and high
    fn tinted(&self, places: &[bool], colour: V3, low: f64, high: f64) -> Picture {
        let mut greys: Vec<f64> = (0..self.dots.len()).filter(|i| places[*i]).map(|i| self.grey(i)).collect();
        greys.sort_by(f64::total_cmp);
        let percentile = |percent: f64| {
            let at = percent / 100.0 * (greys.len() - 1) as f64;
            let (a, b) = (greys[at as usize], greys[(at as usize + 1).min(greys.len() - 1)]);
            if at.fract() >= 0.5 { b - (b - a) * (1.0 - at.fract()) } else { a + (b - a) * at.fract() }
        };
        let (dark, bright) = (percentile(3.0), percentile(97.0));
        let mut new = self.clone();
        for (i, dot) in new.dots.iter_mut().enumerate().filter(|(i, _)| places[*i]) {
            let light = ((self.grey(i) - dark) / (bright - dark).max(1.0)).clamp(0.0, 1.0) * (high - low) + low;
            for k in 0..3 {
                dot[k] = (colour[k] * light).clamp(0.0, 255.0) as u8;
            }
        }
        new
    }

    fn beside(&self, other: &Picture) -> Picture {
        let rows = self.dots.chunks(self.wide).zip(other.dots.chunks(other.wide));
        Picture { wide: self.wide + other.wide, high: self.high, dots: rows.flat_map(|(a, b)| a.iter().chain(b)).copied().collect() }
    }

    /// as the GPU reads it, 565 or, with see-through places, 5551
    fn packed(&self) -> (u32, Vec<u8>) {
        let clear = self.dots.iter().any(|dot| dot[3] < 128);
        let mut out = Vec::with_capacity(self.dots.len() * 2);
        for (x, y) in tiled(self.wide, self.high) {
            let [r, g, b, a] = self.dots[y * self.wide + x].map(u16::from);
            let dot = if clear { (r >> 3) << 11 | (g >> 3) << 6 | (b >> 3) << 1 | (a > 127) as u16 } else { (r >> 3) << 11 | (g >> 2) << 5 | b >> 3 };
            out.extend_from_slice(&dot.to_le_bytes());
        }
        (if clear { 2 } else { 3 }, out)
    }
}

/// the order the GPU keeps a picture's dots in: tiles of 8, each in Z
fn tiled(wide: usize, high: usize) -> impl Iterator<Item = (usize, usize)> {
    let bits = |i: usize| (i & 1) | (i >> 1 & 2) | (i >> 2 & 4);
    (0..high).step_by(8).flat_map(move |y| (0..wide).step_by(8).flat_map(move |x| (0..64).map(move |i| (x + bits(i), y + bits(i >> 1)))))
}

struct Texture {
    /// its description in the file
    at: usize,
    name: String,
    wide: usize,
    high: usize,
    format: u32,
    data: usize,
}

const FORMAT_BITS: [usize; 14] = [32, 24, 16, 16, 16, 16, 16, 8, 8, 8, 4, 4, 4, 8];

impl Texture {
    fn size(&self) -> usize {
        self.wide * self.high * FORMAT_BITS[self.format as usize] / 8
    }

    fn picture(&self, bytes: &[u8]) -> Picture {
        let data = &bytes[self.data..self.data + self.size()];
        let mut dots = vec![[0; 4]; self.wide * self.high];
        if self.format >= 12 {
            let long = |i: usize| u64::from_le_bytes(data[i * 8..i * 8 + 8].try_into().unwrap());
            let blocks = tiled(self.wide, self.high).step_by(16);
            for (i, (x, y)) in blocks.enumerate() {
                let (block, alpha) = if self.format == 13 { (long(2 * i + 1), long(2 * i)) } else { (long(i), u64::MAX) };
                for (k, dot) in etc1(block, alpha).into_iter().enumerate() {
                    dots[(y + k % 4) * self.wide + x + k / 4] = dot;
                }
            }
        } else {
            let bits = FORMAT_BITS[self.format as usize];
            for (i, (x, y)) in tiled(self.wide, self.high).enumerate() {
                let v = if bits == 4 {
                    (data[i / 2] >> (4 * (i & 1)) & 15) as u32
                } else {
                    data[i * bits / 8..(i + 1) * bits / 8].iter().rev().fold(0, |v, byte| v << 8 | *byte as u32)
                };
                let five = |shift: u32| (v >> shift & 31) * 255 / 31;
                let four = |shift: u32| (v >> shift & 15) * 17;
                let dot = match self.format {
                    0 => [v >> 24, v >> 16 & 255, v >> 8 & 255, v & 255],
                    1 => [v >> 16, v >> 8 & 255, v & 255, 255],
                    2 => [five(11), five(6), five(1), (v & 1) * 255],
                    3 => [five(11), (v >> 5 & 63) * 255 / 63, five(0), 255],
                    4 => [four(12), four(8), four(4), four(0)],
                    5 => [v >> 8, v >> 8, v >> 8, v & 255],
                    7 => [v, v, v, 255],
                    8 => [255, 255, 255, v],
                    9 => [four(4), four(4), four(4), four(0)],
                    10 => [four(0), four(0), four(0), 255],
                    _ => [255, 255, 255, four(0)],
                };
                dots[y * self.wide + x] = dot.map(|c| c as u8);
            }
        }
        Picture { wide: self.wide, high: self.high, dots }
    }
}

/// a block of 4x4 dots, column by column
fn etc1(block: u64, alpha: u64) -> [[u8; 4]; 16] {
    const STEPS: [[i32; 2]; 8] = [[2, 8], [5, 17], [9, 29], [13, 42], [18, 60], [24, 80], [33, 106], [47, 183]];
    let (high, low) = ((block >> 32) as u32, block as u32);
    let (first, second): ([i32; 3], [i32; 3]) = if high & 2 != 0 {
        let five = |c: u32| (c << 3 | c >> 2) as i32;
        let base = [27, 19, 11].map(|shift| high >> shift & 31);
        let change = [24, 16, 8].map(|shift| high >> shift & 7);
        // three bits, with sign
        (base.map(five), std::array::from_fn(|k| five((base[k] + change[k] + if change[k] > 3 { 24 } else { 0 }) & 31)))
    } else {
        ([28, 20, 12].map(|shift| ((high >> shift & 15) * 17) as i32), [24, 16, 8].map(|shift| ((high >> shift & 15) * 17) as i32))
    };
    let steps = [STEPS[(high >> 5 & 7) as usize], STEPS[(high >> 2 & 7) as usize]];
    std::array::from_fn(|i| {
        let side = (if high & 1 != 0 { i % 4 } else { i / 4 }) > 1;
        let step = steps[side as usize][(low >> i & 1) as usize] * if low >> (i + 16) & 1 == 1 { -1 } else { 1 };
        let [r, g, b] = (if side { second } else { first }).map(|c| (c + step).clamp(0, 255) as u8);
        [r, g, b, ((alpha >> (4 * i) & 15) * 17) as u8]
    })
}

// ---- who they are

/// a model pieces are taken from
struct Source {
    model: Model,
    drawn: Vec<Drawn>,
    pictures: Vec<(String, Picture)>,
}

impl Source {
    fn read(raw: &[u8]) -> Source {
        let model = Model::read(raw);
        let pictures = model.textures().into_iter().map(|texture| (texture.picture(&model.bytes), texture.name)).map(|(p, n)| (n, p)).collect();
        Source { drawn: drawn(&model, raw), model, pictures }
    }

    fn picture(&self, name: &str) -> Picture {
        self.pictures.iter().find(|(at, _)| at.contains(name)).expect("a texture").1.clone()
    }

    /// what's drawn with a material
    fn with(&self, material: usize) -> impl Iterator<Item = &Piece> {
        self.drawn.iter().filter(move |drawn| drawn.material == material).map(|drawn| &drawn.piece)
    }

    fn fitted(&self, material: usize, to: &Model) -> Piece {
        Piece::join(self.with(material).map(|piece| fitted(piece, &self.model, to)))
    }
}

/// the pieces and textures of the body, the face and the head
type Looks = ([Piece; 3], [Picture; 3]);

fn steven(source: &Source, to: &Model) -> Looks {
    ([0, 1, 2].map(|material| source.fitted(material, to)), ZONES.map(|zone| source.picture(zone)))
}

/// the game has no N: a body, some hair and a cap of other people, moved and painted to be his, and Steven's face
fn n([body, hair, cap, steven]: [Source; 4], to: &Model) -> Looks {
    let world = |name: &str| to.bones[to.bone(name).expect("a bone")].world;
    let head = world("Head").map(|row| row[3]);
    let size = world("Waist")[1][3] / 15.87;
    // from the head, in the size of the models it was measured on
    let near = |at: V3| -> V3 { std::array::from_fn(|k| (at[k] - head[k]) / size) };
    let back = |at: V3| -> V3 { std::array::from_fn(|k| at[k] * size + head[k]) };
    let hair_to = |at: V3| {
        let [x, y, z] = near(at);
        let narrow = if y > 6.2 { 0.90 } else { 1.0 };
        let low = ((5.0 - y) / 6.0).clamp(0.0, 1.0);
        let tall = if y > 9.5 {
            9.5 + (y - 9.5) * 0.3
        } else if y < 1.0 {
            1.0 + (y - 1.0) * 1.45
        } else {
            y
        };
        back([x * narrow * (1.0 + 0.16 * low), tall, z * narrow * (1.0 + 0.10 * low)])
    };
    let cap_to = |at: V3| {
        let [x, y, z] = near(at);
        back([x * 1.10, y + 0.1, z * 1.08 - 0.1])
    };
    let ear = |u: f64, v: f64| u > 0.34 && u < 0.50 && v < 0.22;
    let skin = |u: f64, v: f64| u < 0.44 && v < 0.70 || ear(u, v);
    let of_hair = |wanted: &dyn Fn(f64, f64) -> bool| {
        Piece::join(hair.with(1).map(|piece| fitted(&piece.only(wanted), &hair.model, to).moved(hair_to))).halved(0.0)
    };
    let of_cap = Piece::join(cap.with(1).map(|piece| fitted(&piece.only(|_, v| v > 0.60), &cap.model, to).moved(cap_to))).halved(0.5);
    let pieces = [body.fitted(0, to), steven.fitted(1, to), Piece::join([of_hair(&|u, v| !skin(u, v)), of_hair(&ear), of_cap])];

    let clothes = body.picture("body");
    let red = |[r, g, _]: V3| r > g * 1.8 && r > 45.0;
    let shirt = |y: usize| y < 66;
    let trousers = |x: usize, y: usize| y >= 62 && x < 69 && !shirt(y);
    let shoes = |x: usize, y: usize| y >= 90 && x >= 78;
    let clothes = [
        (clothes.places(|_, y, c| red(c) && shirt(y)), [244.0, 246.0, 250.0], 0.70),
        (clothes.places(|x, y, c| red(c) && trousers(x, y)), [196.0, 180.0, 142.0], 0.62),
        (clothes.places(|x, y, c| red(c) && !shirt(y) && !trousers(x, y) && !shoes(x, y)), [60.0, 60.0, 64.0], 0.5),
        (clothes.places(|x, y, c| red(c) && shoes(x, y)), [96.0, 140.0, 84.0], 0.5),
    ]
    .iter()
    .fold(clothes, |clothes, (places, colour, low)| clothes.tinted(places, *colour, *low, 1.0));

    let mut green = hair.picture("head");
    for dot in green.dots.iter_mut().filter(|dot| dot[1] as i32 > dot[2] as i32 + 18) {
        for (k, (by, more)) in [(1.28, 6.0), (1.22, 14.0), (1.25, 10.0)].into_iter().enumerate() {
            dot[k] = (dot[k] as f64 * by + more).clamp(0.0, 255.0) as u8;
        }
    }
    let was = cap.picture("head");
    let peak = was.places(|x, y, [r, g, _]| y > 76 && r > g * 1.15 && r > 70.0 && x > 89);
    let dark = was.tinted(&peak, [52.0, 52.0, 60.0], 0.6, 1.0);
    let mut white = was.tinted(&was.places(|_, y, _| y > 76), [246.0, 247.0, 250.0], 0.80, 1.0);
    for (i, dot) in white.dots.iter_mut().enumerate() {
        let (x, y) = (i % was.wide, i / was.wide);
        if peak[i] {
            *dot = dark.dots[i];
        } else if y > 104 && x < 90 {
            *dot = [38, 38, 44, 255];
        } else if y > 76 && was.grey(i) < 75.0 {
            *dot = [34, 34, 40, 255];
        }
    }
    (pieces, [clothes, steven.picture("face"), green.beside(&white)])
}

// ---- putting them in

/// the room there is for what's new: what the replaced meshes and textures took, then past the end
struct Room {
    free: Vec<[usize; 2]>,
    /// where the data starts, what's new is told from there
    data: usize,
    end: usize,
    added: Vec<u8>,
}

impl Room {
    fn put(&mut self, raw: &mut [u8], bytes: &[u8], align: usize) -> u32 {
        for space in &mut self.free {
            let at = up(space[0], align);
            if at + bytes.len() <= space[1] {
                raw[at..at + bytes.len()].copy_from_slice(bytes);
                space[0] = at + bytes.len();
                return (at - self.data) as u32;
            }
        }
        self.added.resize(up(self.added.len(), align), 0);
        let at = self.added.len();
        self.added.extend_from_slice(bytes);
        (at + self.end - self.data) as u32
    }
}

/// the bones a face can draw with, the GPU takes 20
const MOST_BONES: usize = 18;

/// a model with other pieces in some of its meshes, other textures and some meshes drawing nothing,
/// its bones and so its movements stay as they were
fn graft(original: &[u8], meshes: &[(usize, Piece)], textures: &[(String, Picture)], hidden: &[usize]) -> Vec<u8> {
    let mut raw = original.to_vec();
    let model = Model::read(original);
    let parts = &model.parts;
    let b = &model.bytes;
    let data_end = parts.data.0 + parts.data.1;
    let relocations: HashMap<(u32, usize), usize> = parts.relocations(original).map(|(at, kind, to)| ((kind, to), at)).collect();
    let new_textures: Vec<(Texture, &Picture)> = model
        .textures()
        .into_iter()
        .filter_map(|texture| {
            let picture = textures.iter().find(|(name, _)| *name == texture.name).map(|(_, picture)| picture)?;
            Some((texture, picture))
        })
        .collect();

    let mut used: Vec<[usize; 2]> = new_textures.iter().map(|(texture, _)| [texture.data, texture.data + texture.size()]).collect();
    let was = drawn(&model, original);
    for (k, _) in meshes {
        let most = was.iter().filter(|drawn| drawn.mesh == *k).map(|drawn| drawn.piece.vertices.len()).max().unwrap_or(0);
        let start = model.meshes[*k].registers[&0x203] as usize;
        used.push([start, start + most * layout(&model.meshes[*k]).1]);
    }
    used.sort();
    let mut free: Vec<[usize; 2]> = Vec::new();
    for space in used {
        match free.last_mut() {
            Some(last) if space[0] <= last[1] => last[1] = last[1].max(space[1]),
            _ => free.push(space),
        }
    }
    let mut room = Room { free, data: parts.data.0, end: up(data_end, 128), added: Vec::new() };

    for (texture, picture) in &new_textures {
        let (format, bytes) = picture.packed();
        let at = room.put(&mut raw, &bytes, 128);
        raw[texture.at + 0x18] = format as u8;
        // the same for each of the three textures it can be drawn as
        for (i, [size, address, kind]) in [[0x82, 0x85, 0x8E], [0x92, 0x95, 0x96], [0x9A, 0x9D, 0x9E]].into_iter().enumerate() {
            let commands = (at32(b, texture.at + 8 * i), at32(b, texture.at + 8 * i + 4));
            for (register, value) in [(size, (picture.wide << 16 | picture.high) as u32), (address, at), (kind, format)] {
                let at = setting(&raw, commands, register);
                put32(&mut raw, at, value);
            }
        }
    }

    // draws count indices, two bytes each, from at
    let draw = |raw: &mut [u8], face: &Face, at: u32, count: usize| {
        let set = setting(raw, face.commands, 0x227);
        put32(raw, set, at);
        let length = setting(raw, face.commands, 0x228);
        put32(raw, length, count as u32);
        let to = (set - parts.commands) / 4;
        if let Some(at) = relocations.get(&(0x28, to)) {
            put32(raw, *at, 0x27 << 25 | to as u32);
        }
    };
    for (k, piece) in meshes {
        let mesh = &model.meshes[*k];
        let (kept, length) = layout(mesh);
        // what moves a vertex by less than this isn't worth a bone
        let weight = |vertex: &Vertex, k: usize| if vertex.weights[k] < 0.02 { 0.0 } else { vertex.weights[k] };
        // the triangles shared out among the faces, by the bones they need
        let mut groups: Vec<(BTreeSet<usize>, Vec<[usize; 3]>)> = vec![Default::default(); mesh.faces.len()];
        for triangle in &piece.triangles {
            let corners = triangle.iter().map(|i| &piece.vertices[*i]);
            let bones: BTreeSet<usize> = corners.flat_map(|v| (0..4).filter(|k| weight(v, *k) > 0.0).map(|k| v.bones[k])).collect();
            let group = groups.iter_mut().find(|(has, _)| has.union(&bones).count() <= MOST_BONES).expect("a face with room for its bones");
            group.0.extend(bones);
            group.1.push(*triangle);
        }
        let mut vertices: Vec<u8> = Vec::new();
        for ((bones, triangles), face) in groups.into_iter().zip(&mesh.faces) {
            let bones: Vec<usize> = if bones.is_empty() { vec![face.bones[0]] } else { bones.into_iter().collect() };
            let place = |bone: usize| bones.iter().position(|at| *at == bone).unwrap_or(0) as u8;
            let drawn: BTreeSet<usize> = triangles.iter().flatten().copied().collect();
            let first = vertices.len() / length;
            let places: HashMap<usize, usize> = drawn.iter().enumerate().map(|(i, vertex)| (*vertex, first + i)).collect();
            for i in &drawn {
                let vertex = &piece.vertices[*i];
                let start = vertices.len();
                vertices.resize(start + length, 0);
                let out = &mut vertices[start..];
                for (which, values) in [(POSITION, &vertex.at[..]), (NORMAL, &vertex.normal), (UV, &vertex.uv)] {
                    let Some(kept) = kept[which] else { continue };
                    for (k, value) in values.iter().enumerate().take(kept.count) {
                        put32(out, kept.at + 4 * k, (*value as f32).to_bits());
                    }
                }
                if let Some(kept) = kept[COLOUR] {
                    out[kept.at..kept.at + kept.count].fill(255);
                }
                let Some(held) = kept[BONES] else { continue };
                let Some(weighed) = kept[WEIGHTS] else {
                    out[held.at..held.at + held.count].fill(place(vertex.bones[0]));
                    continue;
                };
                let mut order = [0, 1, 2, 3];
                order.sort_by(|a, b| weight(vertex, *b).total_cmp(&weight(vertex, *a)));
                let order = &order[..weighed.count];
                let all: f64 = order.iter().map(|k| weight(vertex, *k)).sum();
                let mut shares: Vec<i32> = order.iter().map(|k| (weight(vertex, *k) / all * 100.0).round_ties_even() as i32).collect();
                shares[0] += 100 - shares.iter().sum::<i32>();
                for (i, (k, share)) in order.iter().zip(shares).enumerate() {
                    out[weighed.at + i] = share as u8;
                    if i < held.count && weight(vertex, *k) > 0.0 {
                        out[held.at + i] = place(vertex.bones[*k]);
                    }
                }
            }
            put16(&mut raw, face.at, 1);
            put16(&mut raw, face.at + 2, bones.len() as u16);
            for k in 0..20 {
                put16(&mut raw, face.at + 4 + 2 * k, bones.get(k).map_or(0, |bone| *bone as u16));
            }
            let mut indices: Vec<u8> = triangles.iter().flatten().flat_map(|i| (places[i] as u16).to_le_bytes()).collect();
            if indices.is_empty() {
                indices = vec![0; 6];
            }
            let at = room.put(&mut raw, &indices, 16);
            draw(&mut raw, face, at, indices.len() / 2);
        }
        let at = room.put(&mut raw, &vertices, 16);
        let set = setting(&raw, mesh.commands, 0x203);
        put32(&mut raw, set, at);
    }
    for face in hidden.iter().flat_map(|k| &model.meshes[*k].faces) {
        let at = room.put(&mut raw, &[0; 6], 16);
        draw(&mut raw, face, at, 3);
    }

    // the data, what's new, and the relocations after
    let mut out = raw[..data_end].to_vec();
    out.resize(room.end, 0);
    out.extend_from_slice(&room.added);
    out.resize(room.end + up(room.added.len(), 128), 0);
    let end = out.len();
    out.extend_from_slice(&raw[parts.relocations.0..parts.relocations.0 + parts.relocations.1]);
    put32(&mut out, 0x18, end as u32);
    put32(&mut out, 0x1C, end as u32);
    put32(&mut out, 8 + 4 * 9, (end - parts.data.0) as u32);
    out
}

// ---- portraits

/// a model standing, for the list of characters
fn portrait_of(raw: &[u8], without: &[usize]) -> image::RgbaImage {
    const SIDE: usize = 720;
    const SCALE: f64 = SIDE as f64 / 34.0;
    let source = Source::read(raw);
    let (sin, cos) = 0.35f64.sin_cos();
    let light = [0.3, 0.5, 0.8].map(|k: f64| k / (0.09f64 + 0.25 + 0.64).sqrt());
    let mut dots = vec![[0u8; 4]; SIDE * SIDE];
    let mut depth = vec![f64::NEG_INFINITY; SIDE * SIDE];
    for drawn in source.drawn.iter().filter(|drawn| !without.contains(&drawn.mesh)) {
        let names = source.model.materials[drawn.material].iter().filter(|name| !name.contains("proj"));
        let Some(texture) = names.filter_map(|name| source.pictures.iter().find(|(at, _)| at == name)).next().map(|(_, picture)| picture) else { continue };
        for triangle in &drawn.piece.triangles {
            let corners = triangle.map(|i| &drawn.piece.vertices[i]);
            let p: [V3; 3] = corners.map(|v| [v.at[0] * cos + v.at[2] * sin, v.at[1], v.at[2] * cos - v.at[0] * sin]);
            let x = p.map(|p| p[0] * SCALE + SIDE as f64 / 2.0);
            let y = p.map(|p| SIDE as f64 / 2.0 - (p[1] - 16.5) * SCALE);
            let area = (x[1] - x[0]) * (y[2] - y[0]) - (x[2] - x[0]) * (y[1] - y[0]);
            if area.abs() < 1e-6 {
                continue;
            }
            let range = |v: [f64; 3]| {
                let (low, high) = (v.iter().copied().fold(f64::MAX, f64::min), v.iter().copied().fold(f64::MIN, f64::max));
                low.max(0.0) as usize..(high + 2.0).clamp(0.0, SIDE as f64) as usize
            };
            let side = |a: usize| -> V3 { std::array::from_fn(|k| p[a][k] - p[0][k]) };
            let (s, t) = (side(1), side(2));
            let normal = [s[1] * t[2] - s[2] * t[1], s[2] * t[0] - s[0] * t[2], s[0] * t[1] - s[1] * t[0]];
            let length = normal.iter().map(|n| n * n).sum::<f64>().sqrt() + 1e-9;
            let lit = 0.65 + 0.35 * (0..3).map(|k| normal[k] / length * light[k]).sum::<f64>().abs();
            for py in range(y) {
                for px in range(x) {
                    let (fx, fy) = (px as f64, py as f64);
                    let a = ((x[1] - fx) * (y[2] - fy) - (x[2] - fx) * (y[1] - fy)) / area;
                    let b = ((x[2] - fx) * (y[0] - fy) - (x[0] - fx) * (y[2] - fy)) / area;
                    let share = [a, b, 1.0 - a - b];
                    let z: f64 = (0..3).map(|k| share[k] * p[k][2]).sum();
                    let at = py * SIDE + px;
                    if share.iter().any(|share| *share < -0.01) || z <= depth[at] {
                        continue;
                    }
                    let uv = |i: usize| (0..3).map(|k| share[k] * corners[k].uv[i]).sum::<f64>();
                    let across = ((uv(0).rem_euclid(1.0) * texture.wide as f64) as usize).min(texture.wide - 1);
                    let down = (((1.0 - uv(1)).rem_euclid(1.0) * texture.high as f64) as usize).min(texture.high - 1);
                    let dot = texture.dots[down * texture.wide + across];
                    if dot[3] > 60 {
                        let [r, g, b] = [dot[0], dot[1], dot[2]].map(|c| (c as f64 * lit) as u8);
                        dots[at] = [r, g, b, 255];
                        depth[at] = z;
                    }
                }
            }
        }
    }
    let big = image::RgbaImage::from_fn(576, 720, |x, y| image::Rgba(dots[y as usize * SIDE + x as usize + 72]));
    let mut small = image::imageops::resize(&big, 240, 300, image::imageops::FilterType::Lanczos3);
    // the edges were mixed with the nothing around them, which is black
    for dot in small.pixels_mut().filter(|dot| dot[3] != 0) {
        for k in 0..3 {
            dot[k] = (dot[k] as u32 * 255 / dot[3] as u32).min(255) as u8;
        }
    }
    small
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_compressed_comes_back() {
        let bytes: Vec<u8> = (0..9000u32).map(|i| if i % 700 < 400 { 7 } else { (i * i >> 5) as u8 }).collect();
        assert_eq!(decompress(&compress(&bytes)), bytes);
    }

    #[test]
    fn a_container_holds_what_was_put() {
        let parts = vec![vec![1; 130], vec![2; 5]];
        let packed = container(&parts);
        let found = contents(&packed);
        assert_eq!(found.len(), 2);
        assert!(found.iter().zip(&parts).all(|(found, part)| found.starts_with(part) && found.len() % 128 == 0));
    }

    #[test]
    fn a_matrix_and_its_inverse_undo_each_other() {
        let matrix = bone_matrix([1.0, 2.0, 0.5], [0.3, -1.2, 2.0], [4.0, -5.0, 6.0]);
        let same = times(&matrix, &inverse(&matrix));
        for (i, row) in same.iter().enumerate() {
            for (j, value) in row.iter().enumerate() {
                assert!((value - (i == j) as u8 as f64).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn other_games_are_left_alone() {
        assert_eq!(ensure(Path::new("nothing.3ds"), crate::rom_mods::OR_TITLE_ID, Path::new("nowhere")), Ok(false));
    }

    /// ORAS_ROM is the copy of the game to read, PEOPLE_OUT the data folder to write to
    #[test]
    #[ignore = "needs a copy of the game"]
    fn makes_the_characters() {
        let var = |name: &str| PathBuf::from(std::env::var(name).unwrap());
        assert_eq!(ensure(&var("ORAS_ROM"), AS_TITLE_ID, &var("PEOPLE_OUT")), Ok(true));
        assert_eq!(ensure(&var("ORAS_ROM"), AS_TITLE_ID, &var("PEOPLE_OUT")), Ok(false));
        assert!(portrait(2).is_some());
    }
}
