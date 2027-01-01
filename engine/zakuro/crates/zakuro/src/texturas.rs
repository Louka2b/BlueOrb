//! texture packs for the game: a folder each in <data>/texturas, added from a folder, a .zip or a .7z,
//! and swapped while the game runs
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use zakuro_gpu::pack::Pack;

/// the pack shown for what's in the game's mods folder, where packs went before
pub const MODS: &str = "(carpeta mods)";

struct State {
    root: Option<PathBuf>,
    mods: Option<PathBuf>,
    packs: Vec<String>,
    listed: Option<Instant>,
    /// what happened last, to tell in the menu
    said: String,
    busy: bool,
    /// a pack just added, to be chosen
    added: Option<String>,
    /// a pack read, and the folder it was asked for, to be drawn w/
    read: Option<(Option<PathBuf>, Option<Arc<Pack>>)>,
    /// how many times a pack was asked for, only the last one counts
    asked: u64,
}

static STATE: Mutex<State> =
    Mutex::new(State { root: None, mods: None, packs: Vec::new(), listed: None, said: String::new(), busy: false, added: None, read: None, asked: 0 });

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// where the packs are, and the game's own mods folder
pub fn start(data: &Path, program_id: u64) {
    let mut state = state();
    state.root = Some(data.join("texturas"));
    state.mods = Some(zakuro_core::mods::textures(data, program_id));
    state.listed = None;
}

/// the packs there are, looked for again now and then
pub fn packs() -> Vec<String> {
    let mut state = state();
    if state.listed.is_none_or(|at| at.elapsed().as_secs() >= 3) {
        state.listed = Some(Instant::now());
        let mut packs: Vec<String> = state.root.as_deref().map(folders).unwrap_or_default();
        packs.sort_by_key(|name| name.to_lowercase());
        if state.mods.as_deref().and_then(|dir| std::fs::read_dir(dir).ok()).is_some_and(|mut files| files.next().is_some()) {
            packs.push(MODS.to_owned());
        }
        state.packs = packs;
    }
    state.packs.clone()
}

fn folders(root: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(root) else { return Vec::new() };
    entries
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| !name.starts_with('.'))
        .collect()
}

pub fn folder(name: &str) -> Option<PathBuf> {
    let state = state();
    if name == MODS {
        return state.mods.clone();
    }
    // a name, never a way out of the folder
    let plain = !name.is_empty() && Path::new(name).components().eq([std::path::Component::Normal(name.as_ref())]);
    plain.then(|| state.root.as_ref().map(|root| root.join(name))).flatten()
}

/// the folder the packs go in, made if it isn't there
pub fn root() -> Option<PathBuf> {
    let root = state().root.clone()?;
    let _ = std::fs::create_dir_all(&root);
    Some(root)
}

pub fn said() -> String {
    state().said.clone()
}

pub fn busy() -> bool {
    state().busy
}

fn say(text: impl Into<String>) {
    let text = text.into();
    log::info!("textures: {text}");
    state().said = text;
}

pub fn take_added() -> Option<String> {
    state().added.take()
}

/// reads a pack's list of pictures off the game's thread, or none
pub fn read(folder: Option<PathBuf>) {
    let asked = {
        let mut state = state();
        state.asked += 1;
        state.asked
    };
    let Some(dir) = folder.clone() else {
        done(asked, folder, None, "Sin paquete: se ven los dibujos originales.".to_owned());
        return;
    };
    say("Leyendo el paquete…");
    std::thread::spawn(move || {
        let pack = Pack::open(&dir).map(Arc::new);
        let text = match &pack {
            Some(pack) => format!("Paquete puesto: {} imágenes.", pack.pictures()),
            None => "Esa carpeta no trae texturas: no hay ningún archivo tex1_….png".to_owned(),
        };
        done(asked, folder, pack, text);
    });
}

/// a big pack asked for first can be read after a small one asked for later, which is the one wanted
fn done(asked: u64, folder: Option<PathBuf>, pack: Option<Arc<Pack>>, text: String) {
    let mut state = state();
    if state.asked == asked {
        log::info!("textures: {text}");
        state.said = text;
        state.read = Some((folder, pack));
    }
}

pub fn take_read() -> Option<(Option<PathBuf>, Option<Arc<Pack>>)> {
    state().read.take()
}

/// how many of a pack's pictures are in a folder, and how many of a kind that isn't read
fn count(dir: &Path, deep: u32, found: &mut (usize, usize)) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if deep < 12 {
                count(&path, deep + 1, found);
            }
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let kind = path.extension().and_then(|kind| kind.to_str()).unwrap_or_default().to_ascii_lowercase();
        if name.starts_with("tex1_") {
            match kind.as_str() {
                "png" => found.0 += 1,
                "dds" | "ktx" => found.1 += 1,
                _ => {}
            }
        }
    }
}

fn copy(from: &Path, to: &Path, deep: u32) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            if deep < 12 {
                copy(&path, &to.join(entry.file_name()), deep + 1)?;
            }
        } else if path.extension().and_then(|kind| kind.to_str()).is_some_and(|kind| ["png", "json"].contains(&kind.to_ascii_lowercase().as_str())) {
            std::fs::copy(&path, to.join(entry.file_name()))?;
        }
    }
    Ok(())
}

/// Windows' own tar reads .zip and .7z, and leaves out what would land outside the folder
fn unpack(file: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|error| error.to_string())?;
    let tar = std::env::var_os("SystemRoot").map(|root| PathBuf::from(root).join("System32/tar.exe")).filter(|path| path.is_file());
    let mut command = std::process::Command::new(tar.unwrap_or_else(|| "tar".into()));
    command.arg("-xf").arg(file).arg("-C").arg(to).stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        // w/o a console window over the game
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    }
    let output = command.output().map_err(|error| error.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    Err(String::from_utf8_lossy(&output.stderr).lines().last().unwrap_or("archivo dañado").to_owned())
}

fn is_archive(path: &Path) -> bool {
    path.extension().and_then(|kind| kind.to_str()).is_some_and(|kind| ["zip", "7z"].contains(&kind.to_ascii_lowercase().as_str()))
}

/// could this be a pack dropped on the window
pub fn takes(path: &Path) -> bool {
    path.is_dir() || is_archive(path)
}

/// adds a pack from a folder or an archive, on a thread of its own
pub fn add(path: PathBuf) {
    let Some(root) = root() else { return };
    {
        let mut state = state();
        if state.busy {
            return;
        }
        state.busy = true;
    }
    say("Añadiendo el paquete… Si es grande tarda unos minutos. Puedes seguir jugando.");
    std::thread::spawn(move || {
        match bring(&path, &root) {
            Ok((name, pictures)) => {
                say(format!("«{name}» añadido: {pictures} imágenes."));
                let mut state = state();
                state.added = Some(name);
                state.listed = None;
            }
            Err(why) => say(why),
        }
        state().busy = false;
    });
}

fn bring(path: &Path, root: &Path) -> Result<(String, usize), String> {
    let none = |found: (usize, usize)| match found.1 {
        0 => "No trae texturas: no hay ningún archivo tex1_….png".to_owned(),
        others => format!("Trae {others} texturas DDS o KTX, y este juego solo lee PNG."),
    };
    if !path.is_dir() && !is_archive(path) {
        return Err("Solo se pueden añadir carpetas, .zip o .7z".to_owned());
    }
    let wanted = if path.is_dir() { path.file_name() } else { path.file_stem() };
    let wanted = wanted.map(|name| name.to_string_lossy().trim().trim_matches('.').to_owned()).filter(|name| !name.is_empty()).unwrap_or_else(|| "Paquete".to_owned());
    let partial = root.join(format!(".nuevo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&partial);
    let brought = (|| {
        let mut found = (0, 0);
        if path.is_dir() {
            if root.starts_with(path) || path.starts_with(root) {
                return Err("Esa carpeta ya es la de los paquetes: elige el paquete en la lista.".to_owned());
            }
            count(path, 0, &mut found);
            if found.0 == 0 {
                return Err(none(found));
            }
            copy(path, &partial, 0).map_err(|error| format!("No se pudo copiar: {error}"))?;
        } else {
            unpack(path, &partial).map_err(|error| format!("No se pudo descomprimir ({error}). Descomprímelo tú y usa «Añadir carpeta»."))?;
            count(&partial, 0, &mut found);
            if found.0 == 0 {
                return Err(none(found));
            }
        }
        let mut name = wanted.clone();
        let mut next = 2;
        while root.join(&name).exists() {
            name = format!("{wanted} {next}");
            next += 1;
        }
        std::fs::rename(&partial, root.join(&name)).map_err(|error| format!("No se pudo guardar: {error}"))?;
        Ok((name, found.0))
    })();
    if brought.is_err() {
        // only what was made here
        let _ = std::fs::remove_dir_all(&partial);
    }
    brought
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pack_asked_for_last_stays() {
        let (big, small) = (PathBuf::from("big"), PathBuf::from("small"));
        state().asked = 7;
        done(7, Some(small.clone()), None, "small".to_owned());
        done(6, Some(big), None, "big".to_owned());
        assert_eq!(said(), "small");
        assert!(take_read().is_some_and(|(folder, _)| folder == Some(small)));
    }

    #[test]
    fn packs_come_from_folders_and_archives() {
        let base = std::env::temp_dir().join(format!("blueorb-texturas-{}", std::process::id()));
        let (from, root) = (base.join("Mi paquete"), base.join("texturas"));
        std::fs::create_dir_all(from.join("Árboles/más")).unwrap();
        std::fs::create_dir_all(&root).unwrap();
        for name in ["tex1_8x8_0123456789ABCDEF_0.png", "Árboles/más/tex1_8x8_0123456789ABCDEE_0_mip0.png", "nota.txt"] {
            std::fs::write(from.join(name), b"x").unwrap();
        }
        assert_eq!(bring(&from, &root).unwrap(), ("Mi paquete".to_owned(), 2));
        assert_eq!(bring(&from, &root).unwrap().0, "Mi paquete 2");
        assert!(root.join("Mi paquete/Árboles/más").is_dir() && !root.join("Mi paquete/nota.txt").exists());
        for kind in ["zip", "7z"] {
            let file = base.join(format!("Otro.{kind}"));
            let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32/tar.exe");
            assert!(std::process::Command::new(tar).arg("-acf").arg(&file).arg("-C").arg(&from).arg(".").status().unwrap().success());
            assert_eq!(bring(&file, &root).unwrap().1, 2, "{kind}");
        }
        std::fs::create_dir_all(base.join("vacío")).unwrap();
        assert!(bring(&base.join("vacío"), &root).is_err());
        assert!(bring(&root, &root).is_err());
        assert!(folders(&root).iter().all(|name| !name.starts_with('.')) && folders(&root).len() == 4);
        std::fs::remove_dir_all(&base).unwrap();
    }
}
