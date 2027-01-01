//! the menu over the game (F1, Escape or the controller's Home), laid out like Dusklight's: tabs, what can be changed, and what it does
use std::sync::Mutex;
use std::time::Instant;

use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use zakuro_core::services::hid::{InputState, PadState};

use crate::menus::Action;
use crate::settings::{game_key, Filter, Screens, Settings, TopShape};

const TEXT: Color32 = Color32::from_rgb(224, 219, 200);
const SOFT: Color32 = Color32::from_rgb(160, 156, 140);
const GOLD: Color32 = Color32::from_rgb(214, 184, 75);
const BORDER: Color32 = Color32::from_rgb(146, 135, 91);

const TABS: [&str; 7] = ["Gráficos", "Texturas", "Pantalla", "Sonido", "Controles", "Juntos", "Juego"];

struct State {
    open: bool,
    /// closed with a button still down, which isn't for the game
    letting_go: bool,
    tab: usize,
    row: usize,
    held: PadState,
    since: Option<Instant>,
    repeats: u32,
    /// what the controller asked for since the last picture
    asked: Vec<Asked>,
    /// what loses something asks twice, which one did
    sure: &'static str,
    classic: bool,
    /// the first row shown, when they don't all fit
    top: usize,
    /// which bindings the list shows: the controller's, the keyboard's or the shortcuts
    bindings: u8,
    /// a binding to be taken, for the app, and whether one is being waited for
    rebind: Option<(u8, usize)>,
    waiting: Option<(u8, usize)>,
    scrolled: f32,
    /// how what was last asked for went
    note: String,
}

#[derive(Clone, Copy, PartialEq)]
enum Asked {
    Tab(i32),
    Row(i32),
    Side(i32),
    Press,
}

static STATE: Mutex<State> = Mutex::new(State {
    open: false,
    letting_go: false,
    tab: 0,
    row: 0,
    held: PadState::empty(),
    since: None,
    repeats: 0,
    asked: Vec::new(),
    sure: "",
    classic: false,
    top: 0,
    bindings: 0,
    rebind: None,
    waiting: None,
    scrolled: 0.0,
    note: String::new(),
});

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub fn is_open() -> bool {
    state().open
}

pub fn toggle() {
    let mut state = state();
    state.open = !state.open;
    state.letting_go = true;
    state.asked.clear();
    state.sure = "";
    state.note.clear();
    log::info!("menu {}", if state.open { "open" } else { "closed" });
}

/// did the player ask for the engine's own menu
pub fn take_classic() -> bool {
    std::mem::take(&mut state().classic)
}

/// tells in the menu how what was asked for went
pub fn note(text: &str) {
    state().note = text.to_owned();
}

/// the binding the player wants to change, which kind and its place
pub fn take_rebind() -> Option<(u8, usize)> {
    state().rebind.take()
}

/// is a binding waiting for its button, so the menu leaves them alone
pub fn set_waiting(waiting: Option<(u8, usize)>) {
    let mut state = state();
    if state.waiting.is_some() && waiting.is_none() {
        state.letting_go = true;
    }
    state.waiting = waiting;
}

/// what the game gets of the buttons, nothing while the menu has them
pub fn mask(input: InputState) -> InputState {
    let mut state = state();
    if !state.open && state.letting_go && input.buttons.is_empty() {
        state.letting_go = false;
    }
    if state.open || state.letting_go { InputState::default() } else { input }
}

/// the buttons, for the menu
pub fn pad(input: InputState) {
    let mut held = input.buttons;
    held.set(PadState::UP, held.contains(PadState::UP) || input.circle_y > 0.5);
    held.set(PadState::DOWN, held.contains(PadState::DOWN) || input.circle_y < -0.5);
    held.set(PadState::LEFT, held.contains(PadState::LEFT) || input.circle_x < -0.5);
    held.set(PadState::RIGHT, held.contains(PadState::RIGHT) || input.circle_x > 0.5);
    let mut state = state();
    if state.waiting.is_some() {
        state.held = held;
        return;
    }
    if state.letting_go {
        state.letting_go = !held.is_empty();
        state.held = held;
        return;
    }
    let mut new = held & !state.held;
    if held != state.held {
        state.since = Some(Instant::now());
        state.repeats = 0;
    } else if !held.is_empty() {
        // a direction held goes on
        let due = 0.35 + state.repeats as f32 * 0.09;
        if state.since.is_some_and(|since| since.elapsed().as_secs_f32() > due) {
            state.repeats += 1;
            new = held & (PadState::UP | PadState::DOWN | PadState::LEFT | PadState::RIGHT);
        }
    }
    state.held = held;
    for (button, asked) in [
        (PadState::L, Asked::Tab(-1)),
        (PadState::R, Asked::Tab(1)),
        (PadState::UP, Asked::Row(-1)),
        (PadState::DOWN, Asked::Row(1)),
        (PadState::LEFT, Asked::Side(-1)),
        (PadState::RIGHT, Asked::Side(1)),
        (PadState::A, Asked::Press),
        (PadState::START, Asked::Press),
    ] {
        if new.contains(button) {
            state.asked.push(asked);
        }
    }
    let close = new.contains(PadState::B);
    drop(state);
    if close {
        toggle();
    }
}

/// what the menu shows that isn't in the settings
pub struct Now {
    pub program_id: Option<u64>,
    pub layout: Screens,
    pub shape: TopShape,
    pub full: bool,
    pub together: bool,
    /// the code that takes the black outlines away, its place and whether it's on
    pub outlines: Option<(usize, bool)>,
    /// the texture packs there are, and what happened w/ them last
    pub packs: Vec<String>,
    pub textures: String,
    /// how many textures were saved, while they are
    pub saving: Option<usize>,
    /// how many times the console's res the running game draws at
    pub scale: u32,
    /// the controllers, by id and name
    pub pads: Vec<(String, String)>,
    pub in_room: bool,
    pub fighting: bool,
    pub slot: u8,
}

enum Kind {
    Choice(Vec<String>, usize),
    Percent(f32),
    Button,
    /// a button w/ what it has now
    Binding(String),
}

struct Row {
    id: &'static str,
    /// which of the rows w/ its id
    at: usize,
    name: String,
    help: String,
    kind: Kind,
}

const SHAPES: [TopShape; 3] = [TopShape::Console, TopShape::Wide16x9, TopShape::Wide21x9];
const SCALES: [u32; 7] = [1, 2, 3, 4, 5, 6, 8];
/// how many pictures each of the game's shows as
const PICTURES: [u32; 4] = [1, 2, 4, 6];
const SPEEDS: [u32; 4] = [2, 3, 4, 6];
const SIZES: [u32; 4] = [20, 30, 40, 50];
const MENU_SIZES: [u32; 3] = [85, 100, 120];
const LAYOUTS: [Screens; 7] = [Screens::LargeTop, Screens::Floating, Screens::Stacked, Screens::SideBySide, Screens::TopOnly, Screens::BottomOnly, Screens::SeparateWindows];

/// the console's buttons and the app's shortcuts as the settings list them, by the name they go by there
fn binding_name(name: &str) -> String {
    match name {
        "D-pad up" => "Cruceta arriba",
        "D-pad down" => "Cruceta abajo",
        "D-pad left" => "Cruceta izquierda",
        "D-pad right" => "Cruceta derecha",
        "Circle pad up" => "Palanca arriba",
        "Circle pad down" => "Palanca abajo",
        "Circle pad left" => "Palanca izquierda",
        "Circle pad right" => "Palanca derecha",
        "C-stick up" => "Palanca C arriba",
        "C-stick down" => "Palanca C abajo",
        "C-stick left" => "Palanca C izquierda",
        "C-stick right" => "Palanca C derecha",
        "Pause / Resume" => "Abrir este menú",
        "Top screen shape (Ultrawide)" => "Forma de la pantalla",
        "Dual window" => "Dos ventanas",
        "Fullscreen" => "Pantalla completa",
        "Screen layout" => "Disposición",
        "Top / bottom screen alone" => "Solo arriba / solo táctil",
        "Save state" => "Guardado rápido",
        "Load state" => "Cargar guardado rápido",
        other => return if other.len() <= 2 || other == "Start" || other == "Select" { format!("Botón {other}") } else { other.to_owned() },
    }
    .to_owned()
}

fn button_name(button: gilrs::Button) -> String {
    use gilrs::Button::*;
    match button {
        South => "Abajo (A / ✕)",
        East => "Derecha (B / ○)",
        North => "Arriba (Y / △)",
        West => "Izquierda (X / □)",
        DPadUp => "Cruceta arriba",
        DPadDown => "Cruceta abajo",
        DPadLeft => "Cruceta izquierda",
        DPadRight => "Cruceta derecha",
        LeftThumb => "Palanca izquierda",
        RightThumb => "Palanca derecha",
        other => crate::gamepad::button_name(other),
    }
    .to_owned()
}

/// the bindings of a kind, their names and what they're on
fn bindings(kind: u8, settings: &Settings) -> Vec<(String, String)> {
    let key = |(name, key): (&'static str, &mut winit::keyboard::KeyCode)| (binding_name(name), format!("{key:?}").trim_start_matches("Key").trim_start_matches("Digit").to_owned());
    match kind {
        0 => settings.pad.clone().all_mut().into_iter().map(|(name, button)| (binding_name(name), button_name(*button))).collect(),
        1 => settings.keys.clone().all_mut().into_iter().map(key).collect(),
        _ => settings.hotkeys.clone().all_mut().into_iter().map(key).collect(),
    }
}

/// what of the menu itself the rows show
#[derive(Clone, Copy, Default)]
struct Own {
    sure: &'static str,
    bindings: u8,
    waiting: Option<(u8, usize)>,
}

impl State {
    fn own(&self) -> Own {
        Own { sure: self.sure, bindings: self.bindings, waiting: self.waiting }
    }
}

fn rows(tab: usize, settings: &Settings, now: &Now, own: Own) -> Vec<Row> {
    let row = |id: &'static str, name: &str, help: &str, kind| Row { id, at: 0, name: name.to_owned(), help: help.to_owned(), kind };
    let owned = |all: &[&str]| all.iter().map(|&name| name.to_owned()).collect::<Vec<_>>();
    let on = |id, name, help, on: bool| row(id, name, help, Kind::Choice(owned(&["No", "Sí"]), on as usize));
    let choice = |id, name, help, all: &[&str], at: usize| row(id, name, help, Kind::Choice(owned(all), at));
    let percent = |id, name, help, value| row(id, name, help, Kind::Percent(value));
    let button = |id, name, help| row(id, name, help, Kind::Button);
    // one that loses something asks again
    let twice = |id, name: &str, help| row(id, if own.sure == id { "¿Seguro? Pulsa otra vez" } else { name }, help, Kind::Button);
    let active = settings.for_game(now.program_id);
    match tab {
        0 => {
            let mut all = vec![
                choice(
                    "fps",
                    "Imágenes por segundo",
                    "El juego original va a 30. Con más, el motor dibuja imágenes intermedias y todo se mueve más suave, sin acelerar el juego. Se nota al momento.\n\n120 y 180 necesitan una pantalla que llegue a eso.",
                    &["30 (original)", "60", "120", "180"],
                    PICTURES.iter().rposition(|&pictures| active.frame_interpolation && pictures <= active.pictures).unwrap_or(0),
                ),
                choice(
                    "scale",
                    "Resolución",
                    "Con cuánto detalle se dibuja el juego. Se aplica al reiniciar el juego.",
                    &["240p (original)", "480p", "720p", "960p", "1200p", "1440p", "1920p"],
                    SCALES.iter().rposition(|&scale| scale <= active.resolution.max(1)).unwrap_or(0),
                ),
            ];
            if now.scale != active.resolution.max(1) && !now.fighting {
                all.push(twice("restart", "Reiniciar para aplicarla", "Vuelve a la pantalla de título con la resolución nueva.\n\nGuarda antes tu partida desde el menú del juego: lo que no guardes se pierde."));
            }
            all.push(on("shadows", "Sombras", "Las sombras de las personas en el mapa y de los Pokémon en combate. Las que vienen pintadas en el suelo, como las de los árboles, siempre se quedan.", settings.shadows));
            if let Some((_, off)) = now.outlines {
                all.push(on("outlines", "Contornos negros", "La línea negra alrededor de los personajes, como en la consola. Sin ella la imagen se ve más limpia.", !off));
            }
            all.push(choice("filter", "Suavizado de imagen", "Cómo se estira la imagen hasta llenar la ventana.", &["Suave", "Nítido", "Píxeles"], Filter::ALL.iter().position(|&filter| filter == active.filter).unwrap_or(0)));
            all
        }
        1 => {
            let about = |help: &str| format!("{help}{}{}", if now.textures.is_empty() { "" } else { "\n\n" }, now.textures);
            let mut names = vec!["Ninguno".to_owned()];
            names.extend(now.packs.iter().cloned());
            let at = if active.texture_packs { now.packs.iter().position(|pack| *pack == settings.texture_pack).map_or(0, |at| at + 1) } else { 0 };
            vec![
                row("pack", "Paquete de texturas", &about("Cambia los dibujos del juego (suelo, árboles, ropa, iconos) por los de un paquete. Cada quien puede usar el suyo: no afecta al compañero. Se cambia al momento."), Kind::Choice(names, at)),
                row("pack_file", "Añadir .zip o .7z", &about("Elige el archivo que descargaste. Sirven los paquetes hechos para Citra o Azahar, con imágenes PNG. También puedes soltar el archivo sobre la ventana con este menú abierto."), Kind::Button),
                row("pack_folder", "Añadir carpeta", &about("Elige una carpeta que ya tengas descomprimida. Se copia, la original no se toca."), Kind::Button),
                row("pack_again", "Volver a leer", &about("Si cambiaste imágenes del paquete, las carga otra vez."), Kind::Button),
                button("pack_open", "Abrir la carpeta", "Donde están los paquetes, una carpeta por cada uno. Para quitar uno, borra su carpeta."),
                on("smooth", "Alisar las originales", "Redondea los dibujos del juego que ningún paquete reemplaza. En No se ven con sus píxeles, como en la consola.", settings.smooth_textures),
                row(
                    "dump",
                    "Guardar las del juego",
                    &format!(
                        "Mientras esté en Sí, guarda cada dibujo que aparece en la carpeta «Originales», con el nombre que necesita un paquete. Sirve para retocarlos y hacer el tuyo.{}",
                        now.saving.map_or(String::new(), |count| format!("\n\nGuardados: {count}"))
                    ),
                    Kind::Choice(owned(&["No", "Sí"]), now.saving.is_some() as usize),
                ),
            ]
        }
        2 => {
            let mut all = vec![
                on("full", "Pantalla completa", "También con F11.", now.full),
                choice(
                    "layout",
                    "Disposición",
                    "Cómo se acomodan las dos pantallas de la consola. También con F9.",
                    &["Grande arriba", "Táctil encima", "Una sobre otra", "Lado a lado", "Solo la de arriba", "Solo la táctil", "Dos ventanas"],
                    LAYOUTS.iter().position(|&layout| layout == now.layout).unwrap_or(0),
                ),
            ];
            if now.layout == Screens::Floating {
                all.push(choice("float_size", "Tamaño de la táctil", "Qué tanto de la ventana ocupa la pantalla táctil que va encima.", &["Pequeña", "Mediana", "Grande", "Muy grande"], SIZES.iter().rposition(|&size| size <= settings.floating_size).unwrap_or(0)));
                all.push(choice("float_corner", "Esquina de la táctil", "En qué esquina va.", &["Abajo a la derecha", "Abajo a la izquierda", "Arriba a la derecha", "Arriba a la izquierda"], settings.floating_corner.min(3) as usize));
            }
            all.push(choice("shape", "Forma de la pantalla", "La pantalla ancha muestra más escenario a los lados en el mapa. También con F6.", &["Original", "Ancha 16:9", "Muy ancha 21:9"], SHAPES.iter().position(|&shape| shape == now.shape).unwrap_or(0)));
            all.push(choice(
                "show_fps",
                "Mostrar velocidad",
                "Un número pequeño en una esquina de abajo.\n\nVelocidad: 100 % es la normal del juego.\n\nImágenes: cuántas distintas ves por segundo. Quieto, sin nada moviéndose, baja.",
                &["No", "Sí"],
                settings.show_pictures as usize,
            ));
            all.push(choice("menu_size", "Tamaño de este menú", "Letras más pequeñas o más grandes.", &["Pequeño", "Normal", "Grande"], MENU_SIZES.iter().rposition(|&size| size <= settings.menu_size).unwrap_or(0)));
            all
        }
        3 => vec![
            percent("volume", "Volumen general", "Todo el sonido del juego.", settings.volume),
            percent("music", "Música", "Solo la música: pueblos, rutas, combates y fanfarrias.", settings.music_volume),
            percent("effects", "Efectos", "Pasos, ataques, menús y gritos de los Pokémon.", settings.effects_volume),
            on("mute", "Silencio", "Apaga todo el sonido sin perder los volúmenes de arriba.", settings.mute),
            on("mute_out", "Silencio al salir", "Calla el juego mientras usas otro programa. El juego sigue.", settings.mute_unfocused),
        ],
        4 => {
            let mut all = Vec::new();
            if now.pads.len() > 1 {
                let mut names = vec!["Cualquiera".to_owned()];
                names.extend(now.pads.iter().map(|(_, name)| name.clone()));
                all.push(row("pad", "Control activo", "Qué control maneja este juego, si tienes varios conectados.", Kind::Choice(names, now.pads.iter().position(|(id, _)| *id == settings.active_controller_id).map_or(0, |at| at + 1))));
            }
            all.push(percent("deadzone", "Zona muerta", "Cuánto hay que mover la palanca para que cuente. Súbela si el personaje camina solo.", settings.stick_deadzone));
            all.push(on("pad_front", "Control solo al frente", "En Sí, el control no mueve este juego mientras usas otra ventana.", settings.pad_focused));
            all.push(choice("hold", "Acelerar con Tab", "Pulsar: una vez enciende y otra apaga.\n\nMantener: acelera solo mientras lo aprietas.", &["Pulsar", "Mantener"], settings.hold_fast_forward as usize));
            all.push(choice("bindings", "Botones de la lista", "Qué botones se cambian aquí abajo: los del control, las teclas que hacen de botones, o los atajos del programa (F1, F9…).", &["Del control", "Del teclado", "Atajos"], own.bindings as usize));
            let list = bindings(own.bindings, settings);
            for (at, (name, value)) in list.iter().enumerate() {
                let waiting = own.waiting == Some((own.bindings, at));
                let twins: Vec<&str> = list.iter().enumerate().filter(|(other, (_, same))| *other != at && same == value).map(|(_, (name, _))| name.as_str()).collect();
                let mut help = if own.bindings == 0 { "Elígelo y pulsa el botón nuevo en el control. Esc lo deja como estaba.".to_owned() } else { "Elígelo y pulsa la tecla nueva. Esc lo deja como estaba.".to_owned() };
                if !twins.is_empty() {
                    help += &format!("\n\nOjo: el mismo está puesto también en {}.", twins.join(", "));
                }
                all.push(Row { id: "bind", at, name: name.clone(), help, kind: Kind::Binding(if waiting { "Pulsa el nuevo…".to_owned() } else { value.clone() }) });
            }
            all.push(twice("bind_reset", "Dejarlos como venían", "Restablece los botones de la lista elegida."));
            all
        }
        5 => {
            let mut all = vec![
                button("who", "Elegir personaje", "Protagonista, Máximo o N. Tu compañero te ve cambiado al momento; para verte tú, guarda y vuelve a abrir el juego. También con F3."),
                choice("together", "Combates", "Unidos: cuando uno encuentra un combate, el otro entra al mismo. Los dos deben tenerlo unido. También con F2.", &["Separados", "Unidos"], now.together as usize),
            ];
            if now.in_room {
                all.push(button("go", "Ir con mi compañero", "Te lleva a donde está. No funciona en combates ni en escenas."));
            }
            all.extend([
                on("follow", "Seguir al anfitrión", "Cuando quien creó la sala cambia de zona, vas con él automáticamente.", settings.coop_follow_leader),
                on("scenes", "Esperar las escenas", "No te saca de una escena para seguir al anfitrión. Conviene dejarlo en Sí: saltarse escenas puede trabar la historia.", settings.coop_sync_cutscenes),
                on("names", "Nombres y flechas", "El nombre sobre tu compañero y la flecha cuando queda fuera de la pantalla.", settings.coop_show_names),
                on("hud", "Cuadro de estado", "El cuadro de arriba a la derecha con la conexión y el equipo.", settings.coop_show_hud),
                button("room", "Sala y conexión", "Crear una sala, unirse a otra o ver la dirección. También con F4."),
            ]);
            all
        }
        _ => {
            let mut all = vec![
                button("resume", "Seguir jugando", "Cierra este menú. También con F1, Esc o el botón B."),
                choice("speed", "Velocidad al acelerar", "Cuántas veces más rápido va el juego al acelerar con Tab o con el gatillo derecho.", &["2x", "3x", "4x", "6x"], SPEEDS.iter().position(|&speed| speed >= active.fast_forward_speed).unwrap_or(3)),
                on("pause", "Pausar con este menú", "Si lo activas, el juego se congela mientras el menú está abierto. Jugando juntos conviene dejarlo en No, para que tu compañero no se quede esperando.", settings.menu_pauses),
                button("backup", "Copiar mi partida", "Guarda una copia con fecha de tu última partida guardada, en la carpeta «copias». No se borran solas."),
                button("photo", "Foto de la pantalla", "Guarda una foto de las dos pantallas en la carpeta «fotos», sin este menú ni los letreros."),
            ];
            if !now.in_room {
                all.push(choice("slot", "Guardado rápido: hueco", "Guarda el momento exacto, aparte de la partida normal. Hay nueve huecos.\n\nSolo jugando solo: en una sala se desactiva porque los dos juegos dejarían de coincidir.", &["1", "2", "3", "4", "5", "6", "7", "8", "9"], now.slot.clamp(1, 9) as usize - 1));
                all.push(button("state_save", "Guardar este momento", "En el hueco elegido arriba. También con F5."));
                all.push(twice("state_load", "Volver a ese momento", "Carga el hueco elegido arriba. Lo que hayas hecho desde tu última partida guardada se pierde. También con F8."));
            }
            all.push(button("folder", "Abrir mi carpeta", "Partidas, copias, fotos y paquetes de texturas."));
            all.push(button("classic", "Más ajustes (en inglés)", "El menú original del motor. Mientras está abierto el juego se detiene, y tu compañero puede quedarse esperando."));
            if !now.fighting {
                all.push(twice("restart", "Reiniciar el juego", "Vuelve a la pantalla de título. Lo que no hayas guardado se pierde."));
            }
            all.push(twice("quit", "Salir del juego", "Cierra el juego. Guarda antes tu partida desde el menú del juego: lo que no guardes se pierde."));
            all
        }
    }
}

/// a game's own value would win over the general one
fn general(settings: &mut Settings, now: &Now, clear: impl Fn(&mut crate::settings::GameSettings)) {
    if let Some(own) = now.program_id.and_then(|id| settings.per_game.get_mut(&game_key(id))) {
        clear(own);
    }
}

/// puts a choice to use, its place among the ones shown
fn choose(id: &str, at: usize, settings: &mut Settings, now: &Now, state: &mut State, actions: &mut Vec<Action>) {
    let on = at == 1;
    match id {
        "fps" => {
            settings.frame_interpolation = at > 0;
            settings.pictures = PICTURES[at.min(3)].max(2);
            general(settings, now, |own| own.frame_interpolation = None);
        }
        "scale" => {
            settings.resolution = SCALES[at.min(SCALES.len() - 1)];
            general(settings, now, |own| own.resolution = None);
        }
        "shadows" => settings.shadows = on,
        "outlines" => {
            if let Some((index, _)) = now.outlines {
                actions.push(Action::Cheat(index, !on));
            }
            return;
        }
        "filter" => {
            settings.filter = Filter::ALL[at.min(2)];
            general(settings, now, |own| own.filter = None);
        }
        "full" => {
            actions.push(Action::Fullscreen);
            return;
        }
        "layout" => {
            actions.push(Action::SetLayout(LAYOUTS[at.min(LAYOUTS.len() - 1)]));
            return;
        }
        "shape" => {
            actions.push(Action::SetTopShape(SHAPES[at.min(SHAPES.len() - 1)]));
            return;
        }
        "pack" => {
            settings.texture_packs = at > 0;
            if let Some(name) = at.checked_sub(1).and_then(|at| now.packs.get(at)) {
                settings.texture_pack = name.clone();
            }
            general(settings, now, |own| own.texture_packs = None);
        }
        "smooth" => settings.smooth_textures = on,
        "dump" => {
            actions.push(Action::SaveTextures(on));
            return;
        }
        "float_size" => settings.floating_size = SIZES[at.min(SIZES.len() - 1)],
        "float_corner" => settings.floating_corner = at as u32,
        "menu_size" => settings.menu_size = MENU_SIZES[at.min(MENU_SIZES.len() - 1)],
        "show_fps" => {
            settings.show_fps = false;
            settings.show_pictures = on;
        }
        "mute_out" => settings.mute_unfocused = on,
        "pad" => settings.active_controller_id = at.checked_sub(1).and_then(|at| now.pads.get(at)).map_or(String::new(), |(id, _)| id.clone()),
        "pad_front" => settings.pad_focused = on,
        "hold" => settings.hold_fast_forward = on,
        "bindings" => {
            state.bindings = at as u8;
            return;
        }
        "scenes" => settings.coop_sync_cutscenes = on,
        "slot" => {
            actions.push(Action::Slot(at as u8 + 1));
            return;
        }
        "mute" => settings.mute = on,
        "together" => {
            actions.push(Action::ToggleTogether);
            return;
        }
        "names" => settings.coop_show_names = on,
        "hud" => settings.coop_show_hud = on,
        "follow" => settings.coop_follow_leader = on,
        "speed" => {
            settings.fast_forward_speed = SPEEDS[at.min(SPEEDS.len() - 1)];
            general(settings, now, |own| own.fast_forward_speed = None);
        }
        "pause" => settings.menu_pauses = on,
        _ => return,
    }
    actions.push(Action::Settings);
}

fn percent(id: &str, value: f32, settings: &mut Settings, actions: &mut Vec<Action>) {
    let value = (value.clamp(0.0, 1.0) * 100.0).round() / 100.0;
    match id {
        "deadzone" => settings.stick_deadzone = value.clamp(0.05, 0.4),
        "volume" => settings.volume = value,
        "music" => settings.music_volume = value,
        "effects" => settings.effects_volume = value,
        _ => return,
    }
    actions.push(Action::Settings);
}

fn press(id: &'static str, at: usize, state: &mut State, settings: &mut Settings, actions: &mut Vec<Action>) {
    if ["quit", "restart", "bind_reset", "state_load"].contains(&id) && state.sure != id {
        state.sure = id;
        return;
    }
    state.sure = "";
    state.note.clear();
    match id {
        "bind" => {
            state.rebind = Some((state.bindings, at));
            return;
        }
        "bind_reset" => {
            match state.bindings {
                0 => settings.pad = Default::default(),
                1 => settings.keys = Default::default(),
                _ => settings.hotkeys = Default::default(),
            }
            actions.push(Action::Settings);
            return;
        }
        "pack_file" | "pack_folder" | "pack_again" | "pack_open" | "backup" | "photo" | "folder" => {
            actions.push(match id {
                "pack_file" => Action::AddTextures(false),
                "pack_folder" => Action::AddTextures(true),
                "pack_again" => Action::ReadTextures,
                "pack_open" => Action::TexturesFolder,
                "backup" => Action::BackUp,
                "photo" => Action::Photo,
                _ => Action::OpenDataDir,
            });
            return;
        }
        "state_save" => actions.push(Action::SaveState),
        "state_load" => actions.push(Action::LoadState),
        "restart" => actions.push(Action::Reset),
        "go" => actions.push(Action::TeleportToLeader),
        "who" => crate::coop::ask_who(),
        "room" => actions.push(Action::OpenMultiplayer),
        "classic" => state.classic = true,
        "quit" => actions.push(Action::Quit),
        _ => {}
    }
    state.open = false;
    state.letting_go = true;
}

/// the speed and the pictures a second, in the bottom left corner, or the right one when the touch screen is there
pub fn speed(ctx: &egui::Context, fps: f32, pictures: f32, right: bool) {
    let (corner, x) = if right { (Align2::RIGHT_BOTTOM, -10.0) } else { (Align2::LEFT_BOTTOM, 10.0) };
    egui::Area::new(egui::Id::new("blueorb_speed")).anchor(corner, Vec2::new(x, -10.0)).interactable(false).show(ctx, |ui| {
        egui::Frame::NONE.fill(Color32::from_black_alpha(150)).corner_radius(CornerRadius::same(5)).inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
            ui.add(egui::Label::new(egui::RichText::new(format!("{:.0} %   {pictures:.0} img/s", fps / 59.83 * 100.0)).size(14.0).color(TEXT)).wrap_mode(egui::TextWrapMode::Extend));
        });
    });
}

pub fn draw(ctx: &egui::Context, settings: &mut Settings, now: &Now) -> Vec<Action> {
    let mut actions = Vec::new();
    let mut state = state();
    if !state.open {
        return actions;
    }
    ctx.request_repaint();

    // what the controller asked for
    for asked in std::mem::take(&mut state.asked) {
        if !state.open {
            break;
        }
        let all = rows(state.tab, settings, now, state.own());
        state.row = state.row.min(all.len() - 1);
        let row = &all[state.row];
        match asked {
            Asked::Tab(way) => {
                state.tab = (state.tab as i32 + way).rem_euclid(TABS.len() as i32) as usize;
                state.row = 0;
                state.sure = "";
    state.note.clear();
            }
            Asked::Row(way) => {
                state.row = (state.row as i32 + way).rem_euclid(all.len() as i32) as usize;
                state.sure = "";
    state.note.clear();
            }
            Asked::Side(way) => match &row.kind {
                Kind::Choice(names, at) => choose(row.id, (*at as i32 + way).rem_euclid(names.len() as i32) as usize, settings, now, &mut state, &mut actions),
                Kind::Percent(value) => percent(row.id, value + way as f32 * 0.05, settings, &mut actions),
                Kind::Button | Kind::Binding(_) => {}
            },
            Asked::Press => match &row.kind {
                Kind::Choice(names, at) => choose(row.id, (at + 1) % names.len(), settings, now, &mut state, &mut actions),
                Kind::Percent(_) => {}
                Kind::Button | Kind::Binding(_) => press(row.id, row.at, &mut state, settings, &mut actions),
            },
        }
    }
    if !state.open {
        return actions;
    }

    let full = ctx.content_rect();
    let s = (full.height() / 800.0).min(full.width() / 1100.0).clamp(0.42, 1.8) * settings.menu_size.clamp(60, 150) as f32 / 100.0;
    let size = Vec2::new((1000.0 * s).min(full.width() - 24.0 * s), (640.0 * s).min(full.height() - 24.0 * s));
    let window = Rect::from_center_size(full.center(), size);
    let font = |size: f32| FontId::proportional(size * s);
    let round = |by: f32| CornerRadius::same((by * s).round() as u8);

    egui::Area::new(egui::Id::new("blueorb_menu")).order(egui::Order::Tooltip).fixed_pos(full.min).constrain(false).show(ctx, |ui| {
        let (_, outside) = ui.allocate_exact_size(full.size(), Sense::click());
        let painter = ui.painter().clone();
        painter.rect_filled(full, CornerRadius::ZERO, Color32::from_black_alpha(90));
        painter.rect(window, round(14.0), Color32::from_rgba_unmultiplied(21, 22, 16, 238), Stroke::new(2.0 * s, BORDER), StrokeKind::Inside);

        // the tabs
        let bar = Rect::from_min_size(window.min, Vec2::new(size.x, 60.0 * s));
        painter.rect_filled(bar.shrink(2.0 * s), CornerRadius { nw: (12.0 * s) as u8, ne: (12.0 * s) as u8, sw: 0, se: 0 }, Color32::from_rgba_unmultiplied(217, 217, 217, 18));
        painter.hline(bar.x_range(), bar.bottom(), Stroke::new(2.0 * s, BORDER));
        painter.text(Pos2::new(bar.left() + 28.0 * s, bar.center().y), Align2::CENTER_CENTER, "L", font(15.0), SOFT);
        painter.text(Pos2::new(bar.right() - 28.0 * s, bar.center().y), Align2::CENTER_CENTER, "R", font(15.0), SOFT);
        let wide = (size.x - 100.0 * s) / TABS.len() as f32;
        for (i, name) in TABS.iter().enumerate() {
            let rect = Rect::from_min_size(Pos2::new(bar.left() + 50.0 * s + wide * i as f32, bar.top()), Vec2::new(wide, bar.height()));
            let response = ui.interact(rect, egui::Id::new(("blueorb_menu_tab", i)), Sense::click());
            let on = i == state.tab;
            painter.text(rect.center(), Align2::CENTER_CENTER, *name, font(18.0), if on { GOLD } else if response.hovered() { TEXT } else { SOFT });
            if on {
                painter.hline(rect.shrink2(Vec2::new(14.0 * s, 0.0)).x_range(), bar.bottom() - 2.0 * s, Stroke::new(4.0 * s, GOLD));
            }
            if response.clicked() {
                state.tab = i;
                state.row = 0;
                state.sure = "";
    state.note.clear();
            }
        }

        // what there is, on the left
        let all = rows(state.tab, settings, now, state.own());
        state.row = state.row.min(all.len() - 1);
        let middle = window.left() + size.x * 0.56;
        let tall = 58.0 * s;
        let mut top = bar.bottom() + 18.0 * s;
        // those that fit, the one chosen among them
        let fit = (((window.bottom() - 14.0 * s - top) / tall) as usize).max(1);
        state.scrolled += ui.input(|input| input.smooth_scroll_delta.y);
        while state.scrolled.abs() > 30.0 {
            let way = state.scrolled.signum();
            state.scrolled -= way * 30.0;
            state.row = if way > 0.0 { state.row.saturating_sub(1) } else { (state.row + 1).min(all.len() - 1) };
        }
        state.top = state.top.clamp((state.row + 1).saturating_sub(fit), state.row).min(all.len().saturating_sub(fit));
        if all.len() > fit {
            let track = Rect::from_min_max(Pos2::new(middle - 11.0 * s, top), Pos2::new(middle - 7.0 * s, top + fit as f32 * tall - 8.0 * s));
            let part = |at: usize| track.top() + track.height() * at as f32 / all.len() as f32;
            painter.rect_filled(track, round(2.0), Color32::from_white_alpha(14));
            painter.rect_filled(Rect::from_min_max(Pos2::new(track.left(), part(state.top)), Pos2::new(track.right(), part(state.top + fit))), round(2.0), BORDER);
        }
        let first = state.top;
        for (i, row) in all.iter().enumerate().skip(first).take(fit) {
            let rect = Rect::from_min_max(Pos2::new(window.left() + 18.0 * s, top), Pos2::new(middle - 18.0 * s, top + tall - 8.0 * s));
            top += tall;
            let response = ui.interact(rect, egui::Id::new(("blueorb_menu_row", state.tab, i)), Sense::click());
            let on = i == state.row;
            let fill = match (on, response.hovered()) {
                (true, _) => Color32::from_rgba_unmultiplied(204, 184, 119, 90),
                (_, true) => Color32::from_rgba_unmultiplied(204, 184, 119, 40),
                _ => Color32::from_rgba_unmultiplied(17, 16, 10, 90),
            };
            painter.rect(rect, round(7.0), fill, if on { Stroke::new(1.5 * s, GOLD) } else { Stroke::NONE }, StrokeKind::Inside);
            painter.text(Pos2::new(rect.left() + 16.0 * s, rect.center().y), Align2::LEFT_CENTER, &row.name, font(18.0), TEXT);
            let value = match &row.kind {
                Kind::Choice(names, at) => names[*at].to_owned(),
                Kind::Percent(value) => format!("{:.0} %", value * 100.0),
                Kind::Button => "▶".to_owned(),
                Kind::Binding(value) => value.clone(),
            };
            let value: String = if value.chars().count() > 22 { value.chars().take(21).chain(['…']).collect() } else { value };
            let value = if on && !matches!(row.kind, Kind::Button | Kind::Binding(_)) { format!("◀  {value}  ▶") } else { value };
            painter.text(Pos2::new(rect.right() - 16.0 * s, rect.center().y), Align2::RIGHT_CENTER, value, font(17.0), if on { GOLD } else { SOFT });
            if response.clicked() {
                if state.row != i {
                    state.sure = "";
    state.note.clear();
                }
                state.row = i;
                if let Kind::Button | Kind::Binding(_) = row.kind {
                    press(row.id, row.at, &mut state, settings, &mut actions);
                }
            }
        }

        // what it does, on the right
        painter.vline(middle, (bar.bottom() + 1.0)..=(window.bottom() - 2.0 * s), Stroke::new(1.0 * s, BORDER));
        let row = &all[state.row];
        let side = Rect::from_min_max(Pos2::new(middle + 26.0 * s, bar.bottom() + 24.0 * s), Pos2::new(window.right() - 26.0 * s, window.bottom() - 54.0 * s));
        painter.text(side.min, Align2::LEFT_TOP, &row.name, font(23.0), GOLD);
        let help = painter.layout(if state.note.is_empty() { row.help.clone() } else { format!("{}\n\n{}", row.help, state.note) }, font(16.5), TEXT, side.width());
        let mut y = side.top() + 42.0 * s;
        painter.galley(Pos2::new(side.left(), y), help.clone(), TEXT);
        y += help.size().y + 22.0 * s;
        match &row.kind {
            Kind::Choice(names, at) => {
                // those that fit around the one chosen
                let fit = (((side.bottom() - y) / (32.0 * s)) as usize).clamp(1, names.len());
                let high = (38.0 * s).min((side.bottom() - y) / fit as f32 - 6.0 * s).max(16.0 * s);
                let first = (at + 1).saturating_sub(fit.div_ceil(2)).min(names.len() - fit);
                for (i, name) in names.iter().enumerate().skip(first).take(fit) {
                    let rect = Rect::from_min_size(Pos2::new(side.left(), y), Vec2::new(side.width(), high));
                    y += high + 6.0 * s;
                    let response = ui.interact(rect, egui::Id::new(("blueorb_menu_choice", row.id, i)), Sense::click());
                    let on = i == *at;
                    let fill = Color32::from_rgba_unmultiplied(204, 184, 119, if on { 90 } else if response.hovered() { 45 } else { 14 });
                    painter.rect(rect, round(7.0), fill, if on { Stroke::new(1.5 * s, GOLD) } else { Stroke::NONE }, StrokeKind::Inside);
                    painter.text(rect.center(), Align2::CENTER_CENTER, name, font(16.5), if on { GOLD } else { TEXT });
                    if response.clicked() && !on {
                        choose(row.id, i, settings, now, &mut state, &mut actions);
                    }
                }
            }
            Kind::Percent(value) => {
                let rect = Rect::from_min_size(Pos2::new(side.left(), y), Vec2::new(side.width(), 30.0 * s));
                let response = ui.interact(rect, egui::Id::new(("blueorb_menu_bar", row.id)), Sense::click_and_drag());
                let line = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), 8.0 * s));
                painter.rect_filled(line, round(4.0), Color32::from_rgba_unmultiplied(255, 255, 255, 26));
                let x = line.left() + line.width() * value;
                painter.rect_filled(Rect::from_min_max(line.min, Pos2::new(x, line.bottom())), round(4.0), GOLD);
                painter.circle_filled(Pos2::new(x, rect.center().y), 11.0 * s, TEXT);
                if let Some(at) = response.interact_pointer_pos() {
                    percent(row.id, (at.x - line.left()) / line.width(), settings, &mut actions);
                }
            }
            Kind::Button | Kind::Binding(_) => {}
        }
        painter.text(
            Pos2::new(side.left(), window.bottom() - 26.0 * s),
            Align2::LEFT_CENTER,
            if state.waiting.is_some() { "Pulsa el botón nuevo   ·   Esc: dejarlo como estaba" } else { "Arriba y abajo: mover   ·   Lados: cambiar   ·   A: elegir   ·   B: cerrar" },
            font(13.5),
            SOFT,
        );
        if outside.clicked() && outside.interact_pointer_pos().is_some_and(|at| !window.contains(at)) {
            state.open = false;
            state.letting_go = true;
        }
    });
    actions
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> Now {
        Now { program_id: Some(1), layout: Screens::LargeTop, shape: TopShape::Console, full: false, together: true, outlines: Some((0, true)), packs: vec!["Uno".into(), "Dos".into()], textures: String::new(), saving: None, scale: 2, pads: vec![("a".into(), "A".into()), ("b".into(), "B".into())], in_room: false, fighting: false, slot: 1 }
    }

    #[test]
    fn every_choice_shown_sticks() {
        for tab in 0..TABS.len() {
            for row in rows(tab, &Settings::default(), &now(), Own::default()) {
                let Kind::Choice(names, _) = &row.kind else { continue };
                for at in 0..names.len() {
                    let mut settings = Settings::default();
                    let mut actions = Vec::new();
                    if row.id == "bindings" {
                        continue;
                    }
                    choose(row.id, at, &mut settings, &now(), &mut state(), &mut actions);
                    assert_eq!(actions.len(), 1, "{}", row.id);
                    if matches!(actions[0], Action::Settings) {
                        let again = rows(tab, &settings, &now(), Own::default()).into_iter().find(|again| again.id == row.id).unwrap();
                        assert!(matches!(again.kind, Kind::Choice(_, place) if place == at), "{} {at}", row.id);
                    }
                }
            }
        }
    }

    #[test]
    fn a_games_own_value_gives_way() {
        let mut settings = Settings::default();
        settings.per_game.entry(game_key(1)).or_default().frame_interpolation = Some(false);
        choose("fps", 1, &mut settings, &now(), &mut state(), &mut Vec::new());
        assert!(settings.for_game(Some(1)).frame_interpolation);
    }

    /// one click at a place of a 1100x800 window
    fn click(ctx: &egui::Context, settings: &mut Settings, at: Pos2) -> Vec<Action> {
        let mut actions = Vec::new();
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        for events in [vec![], vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]] {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1100.0, 800.0))), events, ..Default::default() };
            let _ = ctx.run_ui(input, |ui| actions.extend(draw(ui.ctx(), settings, &now())));
        }
        actions
    }

    #[test]
    fn the_mouse_works_it() {
        let ctx = egui::Context::default();
        let mut settings = Settings::default();
        toggle();
        // the window is 1000x640 from (50, 80): the fourth tab, its second row, half of the bar
        click(&ctx, &mut settings, Pos2::new(550.0, 110.0));
        assert_eq!(state().tab, 3);
        click(&ctx, &mut settings, Pos2::new(200.0, 240.0));
        assert_eq!(state().row, 1);
        let before = settings.music_volume;
        let mut moved = false;
        for y in (180..360).step_by(10) {
            moved |= !click(&ctx, &mut settings, Pos2::new(830.0, y as f32)).is_empty();
        }
        assert!(moved && settings.music_volume < before);
        click(&ctx, &mut settings, Pos2::new(10.0, 10.0));
        assert!(!is_open(), "outside closes it");

        // the last row of a long list shows once chosen, and a binding asks for its button
        toggle();
        (state().tab, state().row) = (4, rows(4, &settings, &now(), Own::default()).len() - 2);
        click(&ctx, &mut settings, Pos2::new(60.0, 90.0));
        assert!(state().top > 0);
        state().asked.push(Asked::Press);
        click(&ctx, &mut settings, Pos2::new(60.0, 90.0));
        assert_eq!(take_rebind(), Some((0, 13)));
        toggle();
    }
}
