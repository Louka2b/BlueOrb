//! Zakuro's frontend, a window showing the game library or a game w/ a menu over it,
//! plus the loop that drives the emulated console one frame at a time

mod audio;
mod camera;
mod cli;
mod gamepad;
// BLUEORB_DISCORD_V1
// BLUEORB_UPDATER_V1
mod discord;
// BLUEORB_COOP_MOD_V1
mod updater;
mod prepare;
mod storage;
// BLUEORB_COOP_MOD_V2
// BLUEORB_COOP_MOD_V3
// BLUEORB_COOP_MOD_V4
// BLUEORB_MAC_SHORTCUTS_V1
// BLUEORB_NATIVE_NPC_V1
// BLUEORB_HOTKEYS_V1
// BLUEORB_NO_MULTI_V1
mod coop;
mod gui;
mod input;
mod library;
mod menu;
mod texturas;
mod menus;
mod microphone;
mod present;
// BLUEORB_STEAM_CONTROLLER_V1
mod pro_controller;
mod steam_controller;
mod personajes_crear;
mod rom_mods;
mod controller_ui;
mod launcher_ui;
mod pokebank;
mod gb_recomp;
mod gba_recomp;
mod gb3d;
mod mods;
mod macos_gc;
mod recompile;
mod report;
mod settings;
mod zig;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Fullscreen, Window, WindowId};

use zakuro_common::Screen;
use zakuro_core::{loader, Config, FrameOutcome, System};
use zakuro_gpu::{layout, GpuScreen, Overlay, PresentError, RendererKind, ScreenImage};

use gui::Gui;
use input::Keyboard;
use library::Library;
use menus::{Action, Menus};
use present::Backend;
use recompile::{Job, Stage, Toolchain, Wanted};
use settings::{CameraSource, MicrophoneSource, Renderer, Screens, Settings};

pub use zakuro_core::memory::Memory;
pub use zakuro_core::recompiled::Linked;

use crate::settings::Orientation;

/// what a program built on Zakuro shows over its game, worked out from the game's memory,
/// a line kept in a corner and a notice shown for a moment
/// a recompiled game can show what the game keeps hidden this way (its alignment, a timer) w/o drawing into the game's own screens
pub trait GameOverlay {
    /// called after each frame the game runs, w/ its memory
    fn frame(&mut self, memory: &mut Memory) -> OverlayText;
}

/// what a GameOverlay shows after a frame
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct OverlayText {
    /// a line in the bottom right corner while it's some
    pub corner: Option<String>,
    /// a notice at the top for a moment, like a save state's
    pub notice: Option<String>,
}

/// runs the emulator like the command line says, on recompiled code linked into the program when there's some
pub fn run(linked: Option<Linked>) {
    run_with(linked, None)
}

/// runs the emulator like run does, w/ an overlay over the game
pub fn run_with(linked: Option<Linked>, overlay: Option<Box<dyn GameOverlay>>) {
    if discord::maybe_run_gb_rpc_watcher_from_args() {
        return;
    }
    report::init();

    let options = match cli::parse() {
        Ok(options) => options,
        Err(message) => {
            eprintln!("zakuro: {message}");
            std::process::exit(2);
        }
    };
    let storage_state = storage::init(options.data.as_deref().map(Path::new));
    let data_dir = Some(storage_state.root_dir.clone());
    if options.prepare {
        std::process::exit(prepare::run(&options, data_dir.as_deref()));
    }
    let mut settings = Settings::load();
    // this build is modified, the official one would replace it
    settings.auto_update = false;
    if let Some(name) = &options.nickname {
        settings.nickname = name.clone();
    }
    // the launcher names the update on every start, none when the player has none
    if options.update.is_some() || (options.game.is_some() && prepare::launcher_data_dir().is_some()) {
        settings.blueorb_update = options.update.clone().map(PathBuf::from);
    }
    // the console's own number, made the first time and kept, it tells this one apart from others over local wireless
    if settings.console_id == 0 {
        use std::hash::{BuildHasher, Hasher};
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_nanos()));
        settings.console_id = hasher.finish() | 1;
        settings.save();
    }

    if let Some(dir) = &data_dir {
        report::to_file(dir);
        if prepare::launcher_data_dir().is_none() {
            bring_saves(dir);
        }
    }

    let mut app = App {
        keyboard: Keyboard::new(settings.keys.clone()),
        gamepads: gamepad::Gamepads::new(settings.pad.clone()),
        scale: options.scale.unwrap_or(settings.scale).max(1),
        layout: settings.layout,
        last_combined_layout: if settings.layout == Screens::SeparateWindows { Screens::Stacked } else { settings.layout },
        orientation: settings.orientation,
        top_shape: settings.top_shape,
        options,
        active: settings.clone(),
        settings,
        linked,
        overlay,
        overlay_corner: None,
        library: Library::new(data_dir.clone()),
        data_dir,
        game: None,
        menus: {
            let mut menus = Menus::default();
            menus.slot = 1;
            menus.install_loc_open = storage_state.needs_first_run_prompt;
            menus
        },
        jobs: Vec::new(),
        waiting: Vec::new(),
        download_compiler: false,
        gui: None,
        backend: None,
        window: None,
        bottom_backend: None,
        bottom_window: None,
        bottom_cursor: (0.0, 0.0),
        bottom_mouse_down: false,
        f7_held: false,
        last_f7_press: None,
        last_dual_toggle: None,
        audio: None,
        mouse_down: false,
        tilting_from: None,
        cursor: (0.0, 0.0),
        last_title_update: Instant::now(),
        next_frame: Instant::now(),
        lag: Duration::ZERO,
        late: 0,
        real: 0,
        distinct: 0.0,
        last_top: None,
        textures: None,
        skipped: 0,
        shown: 0,
        spent: Spent::default(),
        paused: false,
        fast_forward_key: false,
        fast_forwarding: false,
        focused: true,
        next_shown: Instant::now(),
        stop: false,
        camera: None,
        microphone: None,
        blowing: std::sync::Arc::default(),
        room_server: None,
        room: None,
        auto_room_tried: Instant::now(),
        coop: coop::CoopRuntime::new(),
        updater: updater::UpdaterRuntime::new(),
        discord: discord::DiscordRpcRuntime::new(),
        modifiers: winit::keyboard::ModifiersState::empty(),
        pending_recompile: None,
        dlp_guest: None,
        dlp_own: None,
        wireless_reboot: None,
        maximized_before_full_screen: false,
        resize_after_full_screen: false,
    };

    if let Some(frames) = app.options.headless {
        app.start();
        if let Some(game) = &mut app.game {
            run_headless(&mut game.system, frames);
            if let Some(file) = app.options.state_save.clone() {
                // written beside it first, so a state cut short never replaces a whole one
                let partial = PathBuf::from(format!("{file}.new"));
                let saved = game.system.save_state().and_then(|bytes| {
                    std::fs::write(&partial, &bytes).and_then(|()| std::fs::rename(&partial, &file)).map_err(|error| error.to_string())
                });
                match saved {
                    Ok(()) => println!("zakuro: state saved"),
                    Err(error) => {
                        eprintln!("zakuro: state not saved, {error}");
                        std::process::exit(3);
                    }
                }
            }
        }
        return;
    }

    if let Some(folder) = app.settings.games.clone() {
        app.library.scan(&folder);
    }
    app.audio = if app.options.mute {
        None
    } else {
        audio::Audio::open(zakuro_core::AUDIO_SAMPLE_RATE).inspect_err(|error| log::warn!("no sound, {error}")).ok()
    };
    app.apply_volume();

    let event_loop = EventLoop::new().expect("create an event loop");
    event_loop.set_control_flow(ControlFlow::Poll);
    if let Err(error) = event_loop.run_app(&mut app) {
        eprintln!("zakuro: {error}");
    }
}

/// for tests, the buttons come from the file BLUEORB_PAD names: "<buttons in hex> <circle x> <circle y> [touch x] [touch y]"
fn test_pad() -> Option<zakuro_core::services::hid::InputState> {
    use std::sync::OnceLock;
    static FILE: OnceLock<Option<PathBuf>> = OnceLock::new();
    let file = FILE.get_or_init(|| std::env::var_os("BLUEORB_PAD").map(PathBuf::from)).as_ref()?;
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let mut words = text.split_whitespace();
    let mut input = zakuro_core::services::hid::InputState::default();
    let bits = words.next().and_then(|word| u32::from_str_radix(word, 16).ok()).unwrap_or(0);
    input.buttons = zakuro_core::services::hid::PadState::from_bits_truncate(bits);
    let mut number = || words.next().and_then(|word| word.parse::<f32>().ok());
    input.circle_x = number().unwrap_or(0.0);
    input.circle_y = number().unwrap_or(0.0);
    if let (Some(x), Some(y)) = (number(), number()) {
        input.touch = Some((x as u16, y as u16));
    }
    Some(input)
}

/// opens a folder in the system's file manager
fn show_folder(folder: &Path) {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    match std::process::Command::new(program).arg(folder).spawn() {
        // waited for so it leaves nothing behind when it closes (no zombies here)
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(error) => log::warn!("showing {}: {error}", folder.display()),
    }
}

/// the system's place for a program's data
#[allow(dead_code)]
fn default_data_dir() -> Option<PathBuf> {
    if let Some(data) = storage::active_data_dir() {
        return Some(data);
    }
    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let dir = if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|home| home.join(".local/share")))
    };
    dir.map(|dir| dir.join("zakuro"))
}

/// how long ago a state was saved, like a person would say it
fn ago(time: std::time::SystemTime) -> String {
    let seconds = time.elapsed().map_or(0, |elapsed| elapsed.as_secs());
    match seconds {
        0..60 => "saved just now".into(),
        60..120 => "saved a minute ago".into(),
        120..3600 => format!("saved {} minutes ago", seconds / 60),
        3600..7200 => "saved an hour ago".into(),
        7200..86400 => format!("saved {} hours ago", seconds / 3600),
        86400..172800 => "saved yesterday".into(),
        _ => format!("saved {} days ago", seconds / 86400),
    }
}

/// saves Zakuro kept in the cwd b4 it had a place for them, copied there the first time, the old ones stay as they were
fn bring_saves(data: &Path) {
    let (old, new) = (Path::new("user"), data.join("user"));
    if new.exists() || !old.is_dir() {
        return;
    }
    // a copy cut short is left under another name, and tried again
    let partial = data.join("user.copying");
    let copied = std::fs::remove_dir_all(&partial)
        .or_else(|error| if error.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(error) })
        .and_then(|()| copy_dir(old, &partial))
        .and_then(|()| std::fs::rename(&partial, &new));
    match copied {
        Ok(()) => log::info!("copied the saves in ./user to {}, the old ones stay as they were", new.display()),
        Err(error) => log::warn!("could not copy the saves in ./user to {}, {error}", new.display()),
    }
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// builds a System w/ no title loaded and both screens filled w/ a solid color,
/// to check the presentation path (framebuffer config => guest memory => window) apart from any title's boot
/// logic, and that the GPU starts, a packed release gets tried w/ it
fn paint_test_pattern(config: Config) -> System {
    use zakuro_core::memory::{MemoryRegion, MemoryState, Permission};

    let mut system = System::new(config);
    if system.config.hardware_renderer {
        match system.gpu.enable_hardware_renderer(system.config.resolution, system.config.device.clone(), None) {
            Ok(name) => log::info!("the 3D draws on {name}"),
            Err(error) => log::warn!("the 3D can't draw on the GPU, {error}"),
        }
    }

    // ABGR in memory for format 0 (Rgba8), red = 00 00 00 FF?
    let paint = |system: &mut System, screen: Screen, rgba: [u8; 4]| {
        let width = screen.width();
        let height = screen.height();
        let stride = height * 4;
        let size = stride * width;

        let block = system
            .memory
            .phys
            .allocate(MemoryRegion::Base, size)
            .expect("allocate test pattern framebuffer");

        let vaddr = zakuro_core::services::gsp::physical_to_virtual(system, block.addr);
        system.memory.map(
            vaddr,
            block.addr,
            size,
            Permission::READ | Permission::WRITE,
            MemoryState::Shared,
        );

        let mut pixel = [0u8; 4];
        pixel[3] = rgba[0]; // r
        pixel[2] = rgba[1]; // g
        pixel[1] = rgba[2]; // b
        pixel[0] = rgba[3]; // a
        let mut data = Vec::with_capacity(size as usize);
        for _ in 0..(size / 4) {
            data.extend_from_slice(&pixel);
        }
        system.memory.write_physical(block.addr, &data);

        let index = match screen {
            Screen::Top => 0,
            Screen::Bottom => 1,
        };
        system.set_framebuffer(index, 0, block.addr, block.addr, stride, 0);
    };

    paint(&mut system, Screen::Top, [220, 40, 40, 255]); // red
    paint(&mut system, Screen::Bottom, [40, 90, 220, 255]); // blue
    system
}

fn run_headless(system: &mut System, frames: u64) {
    let start = Instant::now();
    let mut outcome = FrameOutcome::Completed;
    let mut ran = 0;
    for _ in 0..frames {
        outcome = system.run_frame();
        ran += 1;
        if outcome != FrameOutcome::Completed {
            break;
        }
    }
    let elapsed = start.elapsed();
    println!("{outcome:?} after {ran} frames in {elapsed:.2?}");
    println!(
        "{:.1} MIPS, {}",
        system.cpu.cycles as f64 / elapsed.as_secs_f64() / 1e6,
        system.status_line()
    );
    if !system.fatal_errors.is_empty() {
        println!("fatal errors: {}", system.fatal_errors.join("; "));
    }
    for (thread, pc, hits) in system.hot_spots(10) {
        println!("  hot {thread:<8} 0x{pc:08X} {hits}");
    }
}

/// a game being played
struct Running {
    system: System,
    path: PathBuf,
    name: String,
    /// the inputs written down, ZAKURO_RECORD=file, for playing the run back
    recorder: Option<zakuro_core::replay::Recorder>,
    /// the inputs a recording wrote down, ZAKURO_REPLAY=file,
    /// played back in place of the keyboard's and the controllers', and the frames run
    replay: Option<zakuro_core::replay::Replay>,
    frame: u64,
    /// frames run since counting_since, for the frame rate
    frames: u32,
    counting_since: Instant,
    fps: f32,
}

impl Running {
    fn new(system: System, path: PathBuf, name: String) -> Running {
        Running {
            system,
            path,
            name,
            recorder: None,
            replay: None,
            frame: 0,
            frames: 0,
            counting_since: Instant::now(),
            fps: 0.0,
        }
    }

    fn count_frame(&mut self) {
        self.frames += 1;
        let elapsed = self.counting_since.elapsed();
        if elapsed >= Duration::from_millis(500) {
            self.fps = self.frames as f32 / elapsed.as_secs_f32();
            self.frames = 0;
            self.counting_since = Instant::now();
        }
    }
}

struct App {
    options: cli::Options,
    /// the settings as the user left them, those get saved
    settings: Settings,
    /// the settings in force, what the running game has of its own over the general ones, which is all there is w/o a game
    active: Settings,
    linked: Option<Linked>,
    /// what the program built on Zakuro shows over the game, and the line it keeps in the corner now
    overlay: Option<Box<dyn GameOverlay>>,
    overlay_corner: Option<String>,
    data_dir: Option<PathBuf>,
    game: Option<Running>,
    library: Library,
    menus: Menus,
    jobs: Vec<Job>,
    /// the games waiting for their turn to recompile, the next one first
    waiting: Vec<Wanted>,
    /// the player said yes to downloading a compiler for the next recompile
    download_compiler: bool,
    gui: Option<Gui>,
    // backend must be declared (and so dropped) b4 window, Rust drops struct fields in declaration order,
    // and the GL surface's Drop calls eglDestroySurface,
    // which on Wayland does a protocol round trip against the window's wl_surface
    backend: Option<Backend>,
    window: Option<Window>,
    bottom_backend: Option<Backend>,
    bottom_window: Option<Window>,
    bottom_cursor: (f32, f32),
    bottom_mouse_down: bool,
    f7_held: bool,
    last_f7_press: Option<Instant>,
    last_dual_toggle: Option<Instant>,
    keyboard: Keyboard,
    gamepads: gamepad::Gamepads,
    audio: Option<audio::Audio>,
    /// the window's size, times the console's
    scale: u32,
    /// how the screens are arranged
    layout: Screens,
    last_combined_layout: Screens,
    orientation: Orientation,
    /// how wide the top screen shows
    top_shape: settings::TopShape,
    /// the left button is down, and where the pointer is, in window pixels
    mouse_down: bool,
    /// where the pointer was when the right button went down, it tilts the console while held
    tilting_from: Option<(f32, f32)>,
    cursor: (f32, f32),
    last_title_update: Instant,
    /// when the next frame is due
    /// frames run to a schedule instead of one after another,
    /// so a slow one gets made up by the ones after it and the sound (made as the console runs) keeps up
    next_frame: Instant,
    /// how long after a refresh starts its first picture goes up, see present_parts
    lag: Duration,
    /// parts that came too late to show, and pictures that went up since the title last changed, each another than the one b4
    late: u32,
    real: u32,
    /// those a second
    distinct: f32,
    last_top: Option<zakuro_gpu::ScreenRef>,
    /// the texture pack asked for, its folder or none
    textures: Option<Option<PathBuf>>,
    /// frames in a row not shown while catching up
    skipped: u32,
    /// frames shown since the title was last updated
    shown: u32,
    /// how long emulating and showing frames took since the title was last updated, for the frame rate's log
    spent: Spent,
    /// stopped w/ F1, w/o the menu
    paused: bool,
    /// Tab is held down, for fast forward
    fast_forward_key: bool,
    /// whether the window is in front, for --focus-pad
    focused: bool,
    /// the game runs as fast as it can, its sound left out
    fast_forwarding: bool,
    /// when fast forward shows its next frame, on a grid at the console's frame rate
    next_shown: Instant,
    stop: bool,
    /// what the running game's cameras were given to see, to give them another only when the settings change it
    camera: Option<(CameraSource, Option<PathBuf>)>,
    /// what the running game's mic was given to hear, same way
    microphone: Option<MicrophoneSource>,
    /// set while the blowing key is held, the mic hears it
    blowing: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// the room this program holds open, and the one it's in
    room_server: Option<zakuro_core::room::Server>,
    room: Option<zakuro_core::room::Connection>,
    auto_room_tried: Instant,
    coop: coop::CoopRuntime,
    updater: updater::UpdaterRuntime,
    discord: discord::DiscordRpcRuntime,
    modifiers: winit::keyboard::ModifiersState,
    pending_recompile: Option<Wanted>,
    /// Download Play as a guest, while in a room w/ no game running
    dlp_guest: Option<zakuro_core::download_play::Guest>,
    /// the player's own copy of the child joined for, played instead of one sent
    dlp_own: Option<PathBuf>,
    /// the network the next game joins as it starts, the host's of a Download Play child
    wireless_reboot: Option<[u8; 16]>,
    /// the window was maximized when it went full screen, leaving full screen brings that back
    maximized_before_full_screen: bool,
    /// the layout or the scale changed while the window was full screen, which kept its size,
    /// so leaving full screen fits the window to them
    resize_after_full_screen: bool,
}

/// how long each step of the loop took, its mean and its longest
#[derive(Default)]
struct Spent {
    emulating: Times,
    showing: Times,
}

#[derive(Default)]
struct Times {
    total: Duration,
    longest: Duration,
    count: u32,
}

impl Times {
    fn add(&mut self, time: Duration) {
        self.total += time;
        self.longest = self.longest.max(time);
        self.count += 1;
    }
}

impl std::fmt::Display for Times {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mean = self.total.as_secs_f64() * 1e3 / self.count.max(1) as f64;
        write!(f, "{mean:.1} ms, at most {:.1}", self.longest.as_secs_f64() * 1e3)
    }
}

/// one 3DS frame, about 16.71 ms
const FRAME_TIME: Duration =
    Duration::from_nanos(zakuro_core::CYCLES_PER_FRAME * 1_000_000_000 / zakuro_core::kernel::thread::CPU_CLOCK_HZ);
/// how far behind the schedule may fall b4 it starts over instead of running fast to catch up, after a pause say
const CATCH_UP_LIMIT: Duration = Duration::from_millis(200);
/// frames that may go unshown in a row while catching up
const MAX_SKIPPED: u32 = 4;

/// does a frame go unshown, the game running behind the schedule w/ a presenter that waits for the display,
/// and fewer than MAX_SKIPPED unshown b4 it
fn skips_showing(playing: bool, behind: bool, waits: bool, skipped: u32) -> bool {
    playing && behind && waits && skipped < MAX_SKIPPED
}

/// what the player is told when the 3D can't be drawn on the GPU
const GPU_FALLBACK: &str = "The 3D can't be drawn on the GPU, as Vulkan isn't working on this computer, so it's drawn in software. \
Games run much slower that way, and texture packs are left out. Updating the graphics driver usually fixes it; the log says \
what went wrong. To draw in software without this message, turn off \"Draw the 3D on the GPU\" in Settings, Graphics.";

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }

        let size = if self.game.is_none() && self.options.game.is_none() && self.options.rom.is_none() {
            winit::dpi::LogicalSize::new(1080u32, 820u32).into()
        } else {
            self.window_size()
        };
        let mut attributes = Window::default_attributes().with_title("BlueOrb").with_window_icon(blueorb_initial_window_icon(self.settings.blueorb_rom.as_deref())).with_inner_size(size);
        if let Some((x, y)) = self.options.at {
            attributes = attributes.with_position(winit::dpi::PhysicalPosition::new(x, y));
            if std::env::var_os("BLUEORB_PAD").is_some() {
                attributes = attributes.with_active(false);
            }
        }
        let renderer = self.options.renderer.unwrap_or(match self.settings.renderer {
            Renderer::Vulkan => RendererKind::Vulkan,
            Renderer::OpenGl => RendererKind::OpenGl,
        });

        let backend = Backend::create(event_loop, attributes.clone(), renderer).or_else(|error| {
            if renderer != RendererKind::Vulkan {
                return Err(error);
            }
            // a machine w/o a working Vulkan driver still gets a window
            log::warn!("could not start the Vulkan backend, {error}, presenting with OpenGL instead");
            Backend::create(event_loop, attributes, RendererKind::OpenGl)
        });
        match backend {
            Ok((window, mut backend)) => {
                log::info!("presenting with the {} backend", backend.name());
                backend.set_layout(self.layout.screens());
                backend.set_orientation(self.orientation.screen_orientation());
                zakuro_gpu::set_top_aspect_scale(self.active.top_shape.width());
                backend.set_top_width(self.active.top_shape.width());
                backend.set_scaling(self.active.filter.screens(), self.active.integer_scale);
                backend.set_stereo(self.active.stereo());
                self.gui = Some(Gui::new(&window));
                self.window = Some(window);
                self.backend = Some(backend);
                if self.options.fullscreen {
                    self.toggle_fullscreen();
                }
                // the game the command line names starts on the device the presenter may lend the renderer, once there's one
                self.gamepads.set_deadzone(self.settings.stick_deadzone);
                self.gamepads.set_active_device(self.settings.active_controller_id.clone());
                self.start();
                self.updater.start_check(false);
            }
            Err(error) => {
                eprintln!("zakuro: could not start the {renderer:?} backend: {error}");
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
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
                    self.modifiers = winit::keyboard::ModifiersState::empty();
                    self.keyboard.release();
                }
                WindowEvent::Resized(size) => {
                    if let Some(bot) = &mut self.bottom_backend {
                        bot.resize(size.width, size.height);
                    }
                }
                WindowEvent::ScaleFactorChanged { .. } => {
                    if let (Some(bot), Some(bw)) = (&mut self.bottom_backend, &self.bottom_window) {
                        let size = bw.inner_size();
                        bot.resize(size.width, size.height);
                    }
                }
                WindowEvent::ModifiersChanged(mods) => self.modifiers = mods.state(),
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
        }
        // Tab is fast forward while a game runs, not a key for moving the UI's focus around
        let (tab, repeat) = match &event {
            WindowEvent::KeyboardInput { event, .. } => (event.physical_key == PhysicalKey::Code(KeyCode::Tab), event.repeat),
            _ => (false, false),
        };
        let in_game = self.game.as_ref().is_some_and(|game| game.system.keyboard_request().is_none())
            && !self.menus.over_game();
        // a Tab held down keeps repeating over a message too
        let rebinding_any = self.menus.rebinding.is_some() || self.menus.rebinding_hotkey.is_some() || self.menus.rebinding_pad.is_some();
        let withheld = (tab && (in_game || (repeat && self.game.is_some()))) || (rebinding_any && matches!(event, WindowEvent::KeyboardInput { .. }));
        let consumed = match (&mut self.gui, &self.window) {
            (Some(gui), Some(window)) if !withheld => gui.event(window, &event),
            _ => false,
        };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            // keys let go while another window has the keyboard never come
            WindowEvent::Focused(true) => {
                self.focused = true;
                self.apply_volume();
            }
            WindowEvent::Focused(false) => {
                self.focused = false;
                self.apply_volume();
                self.fast_forward_key = false;
                self.blow(false);
                self.keyboard.release();
            }
            WindowEvent::Resized(size) => {
                if let Some(backend) = &mut self.backend {
                    backend.resize(size.width, size.height);
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                // BLUEORB_SCALE_FACTOR_RESIZE
                if let (Some(backend), Some(window)) = (&mut self.backend, &self.window) {
                    let size = window.inner_size();
                    backend.resize(size.width, size.height);
                }
            }
            WindowEvent::ModifiersChanged(mods) => self.modifiers = mods.state(),
            WindowEvent::KeyboardInput { event, .. } => self.key(event, consumed),
            WindowEvent::MouseInput { state, button, .. } => {
                if button == MouseButton::Left {
                    self.mouse_down = state == ElementState::Pressed && !self.pointer_taken(consumed);
                    self.touch();
                }
                if button == MouseButton::Right {
                    let pressed = state == ElementState::Pressed && !self.pointer_taken(consumed);
                    self.tilting_from = pressed.then_some(self.cursor);
                    self.tilt();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                self.touch();
                self.tilt();
            }
            WindowEvent::DroppedFile(path) if self.game.is_some() && menu::is_open() && texturas::takes(&path) => texturas::add(path),
            WindowEvent::DroppedFile(path) => {
                if self.game.is_none() || self.menus.menu_open {
                    let is_cia = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("cia"));
                    if is_cia {
                        self.accept_update_file(path);
                    } else {
                        self.accept_rom_file(path, None);
                    }
                }
            }
            WindowEvent::RedrawRequested => self.step(event_loop),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.game.is_some() {
            event_loop.set_control_flow(ControlFlow::Poll);
        } else {
            // Pace launcher at 60 Hz so resizing is silky-smooth and idle CPU/GPU stays near 0%
            event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(16)));
        }
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}

impl App {
    /// the id of the running game, none w/o one or w/ the test pattern
    fn program_id(&self) -> Option<u64> {
        Some(self.game.as_ref()?.system.title.as_ref()?.program_id())
    }

    /// the console's settings for a game, from the command line and the settings it plays w/
    fn config(&self, settings: &Settings) -> Config {
        let interpret = self.options.interpreter || !settings.recompiled;
        Config {
            new3ds: true,
            data_dir: self.data_dir.clone(),
            language: settings.language.code(),
            recompiled: self.options.recompiled.clone().filter(|_| !interpret).map(Into::into),
            linked: self.linked.filter(|_| !interpret),
            find_recompiled: !interpret,
            hardware_renderer: self.options.hardware_rasterizer.unwrap_or(settings.hardware_rasterizer),
            // put on once the game runs, see apply_textures
            texture_packs: false,
            interpolate: pictures(settings),
            enhancements: settings
                .enhancements
                .iter()
                .filter_map(|(id, names)| Some((u64::from_str_radix(id, 16).ok()?, names.clone())))
                .collect(),
            resolution: settings.resolution,
            device: self.backend.as_ref().and_then(Backend::shared_device),
            username: self.nickname(),
            console_id: settings.console_id,
            slider_3d: settings.slider_3d(),
            ..Config::default()
        }
    }

    /// starts what the command line asks for, the test pattern or a game
    fn start(&mut self) {
        if self.options.test_pattern {
            // the test pattern has no CPU program to run, paused keeps just presenting what's there
            let system = paint_test_pattern(self.config(&self.settings));
            self.game = Some(Running::new(system, PathBuf::new(), "test pattern".to_owned()));
            self.paused = true;
        } else if let Some(rom) = self.options.game.clone() {
            self.accept_rom_file(PathBuf::from(rom), None);
        } else if let Some(rom) = self.options.rom.clone() {
            if let Err(error) = self.play(Path::new(&rom)) {
                eprintln!("zakuro: {error}");
                std::process::exit(1);
            }
            if let (Some(file), Some(game)) = (self.options.state_load.clone(), &mut self.game) {
                // a state that doesn't load leaves the game booting as usual
                match std::fs::read(&file).map_err(|error| error.to_string()).and_then(|bytes| game.system.load_state(&bytes)) {
                    Ok(()) => println!("zakuro: state loaded"),
                    Err(error) => println!("zakuro: state not loaded, {error}"),
                }
            }
        }
        if self.options.profile {
            if let Some(game) = &mut self.game {
                game.system.enable_profiler();
            }
        }
    }

    /// starts the game at path in place of any other, w/ what it has of its own in the settings
    fn play(&mut self, path: &Path) -> Result<(), String> {
        // the old game and what it holds on the GPU go first, its sound too, and the overlay's line about it
        self.game = None;
        self.overlay_corner = None;
        self.coop.reset_game();
        if let Some(audio) = &self.audio {
            audio.clear();
        }
        // a Download Play guest goes with the game
        self.dlp_guest = None;
        // one from the command line isn't in the library (or not yet),
        // and a Download Play child listed apart from its game is there w/ no id
        let known = self.library.games.iter().find(|game| game.path == path && game.problem.is_none()).map(|game| game.program_id);
        let program_id = known.or_else(|| Some(zakuro_fs::Title::load(path).ok()?.program_id()));
        self.active = self.settings.for_game(program_id);
        if let Some(dir) = self.data_dir.as_deref() {
            let sync_res = match program_id {
                Some(pid) => mods::sync_active_mods_for_title(dir, pid),
                None => mods::sync_active_mods(dir),
            };
            if let Err(err) = sync_res {
                log::warn!("mods sync skipped: {err}");
            }
            if let Some(Err(error)) = program_id.map(|id| personajes_crear::ensure(path, id, dir)) {
                log::warn!("people: the characters can't be made: {error}");
                self.menus.toast = Some(("No se pudieron crear Máximo y N, se juega con el protagonista".to_owned(), Instant::now()));
            }
        }
        if let Some(pid) = program_id {
            if let Err(err) = rom_mods::sync_oras_save_language(self.data_dir.as_deref(), pid, self.active.language.code()) {
                log::warn!("ORAS save language sync skipped: {err}");
            }
        }
        let started = self.start_game(path);
        zakuro_gpu::pack::save_textures(None);
        self.textures = None;
        if let (Some(dir), Some(id), true) = (self.data_dir.as_deref(), program_id, started.is_ok()) {
            texturas::start(dir, id);
            self.apply_textures();
        }
        if started.is_err() {
            self.active = self.settings.clone();
        }
        self.apply_layout();
        if started.is_ok() {
            if let Some(window) = &self.window {
                if window.fullscreen().is_none() && !window.is_maximized() {
                    if let Some(phys) = window.request_inner_size(self.window_size()) {
                        if let Some(backend) = &mut self.backend {
                            backend.resize(phys.width, phys.height);
                        }
                    }
                }
            }
        }
        started
    }

    /// loads the game at path, the settings in force are for it
    fn start_game(&mut self, path: &Path) -> Result<(), String> {
        let mut config = self.config(&self.active);
        config.wireless_reboot = self.wireless_reboot.take();
        // the update, DLC and Download Play child found w/ the game in the library
        if let Some(game) = self.library.games.iter().find(|game| game.path == path) {
            config.update = game.update.as_ref().map(|update| update.path.clone());
            config.dlc = game.dlc.iter().map(|dlc| dlc.path.clone()).collect();
            config.dlp_child = game.dlp_child.as_ref().map(|child| child.path.clone());
        } else if let Some((update, dlc, dlp_child)) = library::addons_beside(path) {
            // one from the command line starts b4 the library's scan is in, or isn't in its folder, what's next to it goes w/ it
            config.update = update.map(|update| update.path);
            config.dlc = dlc.into_iter().map(|dlc| dlc.path).collect();
            config.dlp_child = dlp_child.map(|child| child.path);
        }
        if let Some(explicit_update) = zakuro_fs::Title::load(path)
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
        // a recording starts the clock at a known time, for playing it back
        let record = std::env::var_os("ZAKURO_RECORD").map(PathBuf::from);
        let clock = zakuro_core::memory::config::host_clock();
        if record.is_some() {
            config.clock = Some(clock);
        }
        // and plays back from the clock it was made at
        let replay = match std::env::var_os("ZAKURO_REPLAY").map(PathBuf::from) {
            Some(file) => {
                let replay = zakuro_core::replay::Replay::open(&file).map_err(|error| format!("could not read {}, {error}", file.display()))?;
                log::info!("playing back the inputs in {}", file.display());
                config.clock = Some(replay.clock());
                Some(replay)
            }
            None => None,
        };
        let system = loader::load(path, config).map_err(|error| format!("could not open {}, {error}", path.display()))?;
        let outdated = system.recompiled.as_ref().is_some_and(|code| code.outdated());
        // the settings ask for the 3D on the GPU but Vulkan didn't start, only the log said so while the game ran slow
        let in_software = system.config.hardware_renderer && !system.gpu.draws_on_gpu();
        let name = self
            .library
            .games
            .iter()
            .find(|game| game.path == path)
            .map(|game| game.name.clone())
            .or_else(|| Some(library::Smdh::parse(system.title.as_ref()?.exefs_file("icon")?)?.name).filter(|name| !name.is_empty()))
            .or_else(|| path.file_stem().map(|stem| stem.to_string_lossy().into_owned()))
            .unwrap_or_default();
        let mut game = Running::new(system, path.to_owned(), name);
        game.replay = replay;
        if let Some(record) = record {
            match zakuro_core::replay::Recorder::create(&record, clock) {
                Ok(recorder) => {
                    log::info!("recording the inputs to {}", record.display());
                    game.recorder = Some(recorder);
                }
                Err(error) => log::warn!("could not record to {}, {error}", record.display()),
            }
        }
        // both can be true, and the GPU's is what explains a slow game
        let notes: Vec<String> = [
            in_software.then(|| GPU_FALLBACK.to_owned()),
            outdated.then(|| {
                format!(
                    "{} was recompiled by an older version of Zakuro. Recompile it again from the library to get the newest improvements.",
                    game.name
                )
            }),
        ]
        .into_iter()
        .flatten()
        .collect();
        if !notes.is_empty() {
            self.menus.message = Some(notes.join("\n\n"));
        }
        self.game = Some(game);
        // the new game's cameras see what the settings say, and it plays in the room the player's in
        self.camera = None;
        self.apply_camera();
        self.microphone = None;
        self.apply_microphone();
        self.link_room();
        // nothing left open holds the game back
        self.menus.menu_open = false;
        self.menus.settings_open = false;
        self.menus.game_settings = None;
        self.keyboard.release();
        self.paused = false;
        self.next_frame = Instant::now();
        Ok(())
    }

    fn back_to_library(&mut self) {
        self.game = None;
        self.overlay_corner = None;
        self.coop.reset_game();
        if let Some(room) = &self.room {
            room.playing("");
        }
        if let Some(audio) = &self.audio {
            audio.clear();
        }
        self.menus.menu_open = false;
        self.keyboard.release();
        // what the game had of its own goes w/ it
        self.active = self.settings.clone();
        self.apply_layout();
    }

    /// arranges the screens another way, for the running game alone when it has an arrangement of its own
    fn accept_rom_file(&mut self, path: PathBuf, expected_title: Option<u64>) {
        let fallback_tid = expected_title.unwrap_or_else(|| launcher_ui::active_selected_title(&self.settings));
        if let Some(handheld_tid) = launcher_ui::detect_handheld_rom_title(&path, fallback_tid) {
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
                        "Could not open ROM ({err_s}).\n\nPlease select a valid Pokémon ROM (.gb, .gbc, .gba, or decrypted .3ds / .cci / .cxi)."
                    ));
                }
                return;
            }
        };
        let program_id = title.program_id();
        let Some(spec) = launcher_ui::POKEMON_3DS_GAMES.iter().find(|g| g.title_id == program_id) else {
            self.menus.message = Some(format!(
                "Unsupported 3DS ROM (Title ID {program_id:016X}).\n\nBlueOrb supports Pokémon X, Y, Omega Ruby, Alpha Sapphire, Sun, Moon, Ultra Sun & Ultra Moon (.3ds)."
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
            prepare::forget_build(id);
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
        self.menus.toast = Some((format!("Forma de la pantalla: {}", shape.name()), Instant::now()));
    }

    fn set_layout(&mut self, layout: Screens) {
        if layout != Screens::SeparateWindows {
            self.last_combined_layout = layout;
        }
        let own = self.program_id().and_then(|id| self.settings.per_game.get_mut(&settings::game_key(id)));
        match own.filter(|own| own.layout.is_some()) {
            Some(own) => own.layout = Some(layout),
            None => self.settings.layout = layout,
        }
        self.settings.save();
        self.active = self.settings.for_game(self.program_id());
        self.apply_layout();
    }

    /// opens the menu over the game, or closes whichever is open
    fn open_menu(&mut self) {
        if self.paused || self.menus.menu_open {
            self.paused = false;
            self.menus.menu_open = false;
        } else if self.game.is_some() {
            menu::toggle();
        }
        self.keyboard.release();
    }

    fn key(&mut self, event: KeyEvent, consumed: bool) {
        let pressed = event.state == ElementState::Pressed;
        let PhysicalKey::Code(code) = event.physical_key else { return };
        // Escape leaves a controller binding waiting for a button as it was
        if pressed && code == KeyCode::Escape && self.menus.rebinding_pad.take().is_some() {
            return;
        }
        if !(self.menus.settings_open || self.menus.menu_open || menu::is_open()) {
            self.menus.rebinding_hotkey = None;
            self.menus.rebinding = None;
            self.menus.rebinding_pad = None;
        }
        if let (true, Some(index)) = (pressed, self.menus.rebinding_hotkey) {
            self.menus.rebinding_hotkey = None;
            if code != KeyCode::Escape {
                if let Some((action_name, key)) = self.settings.hotkeys.all_mut().into_iter().nth(index) {
                    *key = code;
                    self.menus.toast = Some((format!("{action_name}: {code:?}"), Instant::now()));
                }
                self.apply_settings();
            }
            return;
        }
        // a binding waiting for a key takes it, Escape leaves it as it was
        if let (true, Some(index)) = (pressed, self.menus.rebinding) {
            self.menus.rebinding = None;
            if code != KeyCode::Escape {
                if let Some((action_name, key)) = self.settings.keys.all_mut().into_iter().nth(index) {
                    *key = code;
                    self.menus.toast = Some((format!("{action_name}: {code:?}"), Instant::now()));
                }
                self.apply_settings();
            }
            return;
        }
        if code == KeyCode::Tab && !event.repeat && !self.settings.keys.binds(KeyCode::Tab) {
            // Toggle fast forward on Tab press
            if self.settings.hold_fast_forward {
                self.fast_forward_key = pressed && self.game.is_some();
            } else if pressed && self.game.is_some() {
                self.fast_forward_key = !self.fast_forward_key;
                self.menus.toast = Some((
                    if self.fast_forward_key {
                        format!("Acelerado {}x", self.active.fast_forward_speed.clamp(2, 6))
                    } else {
                        "Velocidad normal".to_owned()
                    },
                    Instant::now(),
                ));
            }
        }
        if code == self.settings.hotkeys.multiplayer {
            if pressed && !event.repeat {
                self.menus.multiplayer_open = !self.menus.multiplayer_open;
            }
            return;
        }
        // BLUEORB_DUAL_WIN_FIX_V2
        if code == self.settings.hotkeys.dual_screen {
            if !pressed {
                self.f7_held = false;
            } else {
                let still_holding = self.f7_held
                    && self.last_f7_press.is_some_and(|t| t.elapsed() < Duration::from_millis(600));
                self.last_f7_press = Some(Instant::now());
                if !event.repeat && !still_holding {
                    self.f7_held = true;
                    let cooled = self.last_dual_toggle.is_none_or(|t| t.elapsed() >= Duration::from_millis(350));
                    if cooled && self.game.is_some() {
                        self.last_dual_toggle = Some(Instant::now());
                        self.toggle_dual_windows();
                    }
                }
            }
            return;
        }
        if pressed && !event.repeat && (self.modifiers.super_key() || self.modifiers.control_key()) {
            match code {
                KeyCode::Digit6 => {
                    let shapes = settings::TopShape::ALL;
                    let idx = shapes.iter().position(|&s| s == self.active.top_shape).unwrap_or(0);
                    self.set_top_shape(shapes[(idx + 1) % shapes.len()]);
                    return;
                }
                KeyCode::Digit7 => {
                    let cooled = self.last_dual_toggle.is_none_or(|t| t.elapsed() >= Duration::from_millis(350));
                    if cooled && self.game.is_some() {
                        self.last_dual_toggle = Some(Instant::now());
                        self.toggle_dual_windows();
                    }
                    return;
                }
                KeyCode::KeyD if self.modifiers.shift_key() => {
                    let cooled = self.last_dual_toggle.is_none_or(|t| t.elapsed() >= Duration::from_millis(350));
                    if cooled && self.game.is_some() {
                        self.last_dual_toggle = Some(Instant::now());
                        self.toggle_dual_windows();
                    }
                    return;
                }
                KeyCode::KeyF if self.modifiers.shift_key() => {
                    self.toggle_fullscreen();
                    return;
                }
                KeyCode::KeyP => {
                    self.paused = !self.paused;
                    log::info!("{}", if self.paused { "paused" } else { "resumed" });
                    return;
                }
                _ => {}
            }
        }
        if pressed && !event.repeat {
            let hk = self.settings.hotkeys.clone();
            let mut handled = true;
            if code == hk.pause {
                self.open_menu();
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
                KeyCode::Escape if self.game.is_none() => {
                    if self.menus.mods_open || self.menus.feedback_open || self.menus.install_loc_open || self.menus.recompile_prompt.is_some() || launcher_ui::is_any_modal_open() {
                        return;
                    }
                    self.menus.settings_open = !self.menus.settings_open;
                    return;
                }
                KeyCode::Escape if self.game.is_some() => {
                    self.open_menu();
                    return;
                }
                _ => {}
            }
        }
        let to_game = self.game.is_some()
            && !self.menus.over_game()
            && !consumed
            && !self.gui.as_ref().is_some_and(Gui::wants_keyboard);
        // blowing into the mic while M is held
        if code == KeyCode::KeyM && !event.repeat && !self.settings.keys.binds(KeyCode::KeyM) && (to_game || !pressed) {
            self.blow(pressed);
        }
        // letting go always gets thru, so no button stays held
        if to_game || !pressed {
            self.keyboard.key(event.physical_key, pressed);
        }
    }

    /// takes in the controllers' buttons, a binding waiting for one takes it, and Home opens and closes the menu over the game
    fn poll_gamepads(&mut self) {
        let rebinding_pad_now = self.menus.rebinding_pad.is_some();
        for button in self.gamepads.poll_with_rebind(rebinding_pad_now) {
            if let Some(index) = self.menus.rebinding_pad.take() {
                if let Some((action_name, bound)) = self.settings.pad.all_mut().into_iter().nth(index) {
                    *bound = button;
                    self.menus.toast = Some((format!("{action_name}: {}", gamepad::button_name(button)), Instant::now()));
                }
                self.apply_settings();
            } else if button == gilrs::Button::Mode && self.game.is_some() {
                self.open_menu();
            } else if self.game.is_none() {
                launcher_ui::handle_gamepad_button(
                    button,
                    &mut self.settings,
                    &mut self.menus.settings_open,
                    &mut self.menus.mods_open,
                    &mut self.menus.feedback_open,
                    &mut self.menus.install_loc_open,
                );
            }
        }
        if self.game.is_none() && !rebinding_pad_now {
            let pad_state = self.gamepads.apply(zakuro_core::services::hid::InputState::default());
            let modal_open = self.menus.settings_open || self.menus.mods_open || self.menus.feedback_open || self.menus.install_loc_open;
            launcher_ui::handle_gamepad_stick(pad_state.circle_x, pad_state.circle_y, &mut self.settings, modal_open);
        }
    }

    /// is the pointer busy w/ something other than the game
    fn pointer_taken(&self, consumed: bool) -> bool {
        consumed || self.game.is_none() || self.menus.menu_open || menu::is_open() || self.gui.as_ref().is_some_and(Gui::wants_pointer)
    }

    /// touches the bottom screen while the button is down over it
    fn touch_bottom_window(&mut self) {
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
        let Some(window) = &self.window else { return };
        let size = window.inner_size();
        let (_, bottom) = layout(size.width, size.height, self.layout.screens(), self.orientation.screen_orientation(), self.top_shape.width(), self.active.integer_scale);
        // w/ the top screen alone there's nothing to touch
        let Some(bottom) = bottom else {
            self.keyboard.touch(None);
            return;
        };
        let x = self.cursor.0 - bottom.x;
        let y = self.cursor.1 - bottom.y;
        let inside = x >= 0.0 && y >= 0.0 && x < bottom.width && y < bottom.height;
        self.keyboard.touch((self.mouse_down && inside).then(|| {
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

    /// tilts the console while the right button's held, toward where the pointer went and by how far,
    /// like Citra's motion emulation, which titles were tried w/, letting go stands it upright again
    fn tilt(&mut self) {
        // radians a pixel, and the furthest it goes, a quarter turn
        const PER_PIXEL: f32 = 0.01;
        let tilt = match (self.tilting_from, &self.window) {
            (Some((x, y)), Some(window)) => {
                let scale = window.scale_factor() as f32;
                let (dx, dy) = ((self.cursor.0 - x) / scale, (self.cursor.1 - y) / scale);
                let distance = dx.hypot(dy);
                let angle = (distance * PER_PIXEL).min(std::f32::consts::FRAC_PI_2);
                if distance > 0.0 { [dx / distance * angle, dy / distance * angle] } else { [0.0; 2] }
            }
            _ => [0.0; 2],
        };
        self.keyboard.tilt(tilt);
    }

    fn toggle_fullscreen(&mut self) {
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
    }

    /// has the texture pack chosen read, when it isn't the one in use
    fn apply_textures(&mut self) {
        if self.game.is_none() {
            return;
        }
        let wanted = Some(&self.settings.texture_pack).filter(|_| self.active.texture_packs).and_then(|name| texturas::folder(name));
        if self.textures.as_ref() != Some(&wanted) {
            self.textures = Some(wanted.clone());
            texturas::read(wanted);
        }
    }

    /// puts a texture pack read meanwhile to use, and chooses one just added
    fn poll_textures(&mut self) {
        if let Some(name) = texturas::take_added() {
            self.settings.texture_pack = name;
            self.settings.texture_packs = true;
            if let Some(own) = self.program_id().and_then(|id| self.settings.per_game.get_mut(&settings::game_key(id))) {
                own.texture_packs = None;
            }
            self.apply_settings();
        }
        if let (Some(game), Some((folder, pack))) = (&mut self.game, texturas::take_read()) {
            // another may have been chosen since
            if self.textures.as_ref() == Some(&folder) {
                game.system.gpu.set_texture_pack(pack);
            }
        }
    }

    fn apply_volume(&self) {
        if let Some(audio) = &self.audio {
            audio.set_volume(if self.settings.mute || (self.settings.mute_unfocused && !self.focused) { 0.0 } else { self.settings.volume });
        }
    }

    /// saves the settings and puts to use what can change right away
    fn apply_settings(&mut self) {
        self.settings.save();
        self.active = self.settings.for_game(self.program_id());
        if let Some(game) = &mut self.game {
            if game.system.pictures() != pictures(&self.active) {
                let pictures = pictures(&self.active);
                let on = game.system.set_interpolation(pictures);
                log::info!("frame interpolation {}", if on { format!("on, {pictures} pictures of each") } else { "off".to_owned() });
            }
            // games read the 3D slider every frame
            let slider = self.active.slider_3d();
            if game.system.config.slider_3d != slider {
                game.system.set_slider_3d(slider);
            }
        }
        self.apply_camera();
        self.apply_microphone();
        self.keyboard.set_keys(self.settings.keys.clone());
        self.gamepads.set_buttons(self.settings.pad.clone());
        self.gamepads.set_deadzone(self.settings.stick_deadzone);
        self.gamepads.set_active_device(self.settings.active_controller_id.clone());
        self.apply_textures();
        self.apply_volume();
        self.apply_layout();
    }

    /// gives the running game's cameras what the settings say they see, when it isn't what they have
    fn apply_camera(&mut self) {
        let wanted = (self.settings.camera, self.settings.camera_picture.clone());
        let Some(game) = &mut self.game else { return };
        if self.camera.as_ref() == Some(&wanted) {
            return;
        }
        game.system.camera = match &wanted {
            (CameraSource::Webcam, _) => Some(Box::new(camera::Webcam::default())),
            (CameraSource::Picture, Some(path)) => match camera::picture(path) {
                Ok(picture) => {
                    log::info!("the cameras see {}", path.display());
                    Some(Box::new(picture))
                }
                Err(error) => {
                    self.menus.message = Some(error);
                    None
                }
            },
            _ => None,
        };
        self.camera = Some(wanted);
    }

    /// gives the running game's mic what the settings say it hears, when it isn't what it has
    fn apply_microphone(&mut self) {
        let wanted = self.settings.microphone;
        let Some(game) = &mut self.game else { return };
        if self.microphone == Some(wanted) {
            return;
        }
        let device = wanted == MicrophoneSource::Computer;
        let mut microphone = microphone::HostMicrophone::new(device, self.blowing.clone());
        // a game already listening goes on listening to the new one
        if game.system.services.mic.is_sampling() {
            zakuro_core::microphone::Microphone::sampling(&mut microphone, true);
        }
        game.system.microphone = Some(Box::new(microphone));
        self.microphone = Some(wanted);
    }

    /// starts or stops blowing into the mic
    fn blow(&mut self, on: bool) {
        if self.blowing.swap(on, std::sync::atomic::Ordering::Relaxed) != on {
            log::debug!("{} into the microphone", if on { "blowing" } else { "no longer blowing" });
        }
    }

    /// puts the screens' arrangement and the window scale to use, sizing the window to them
    fn apply_layout(&mut self) {
        zakuro_gpu::set_top_aspect_scale(self.active.top_shape.width());
        if let Some(bot) = &mut self.bottom_backend {
            bot.set_scaling(self.active.filter.screens(), self.active.integer_scale);
            bot.set_orientation(self.orientation.screen_orientation());
        }
        if let Some(backend) = &mut self.backend {
            zakuro_gpu::set_top_aspect_scale(self.active.top_shape.width());
                backend.set_top_width(self.active.top_shape.width());
            backend.set_scaling(self.active.filter.screens(), self.active.integer_scale);
            backend.set_stereo(self.active.stereo());
        }
        let scale = if self.options.scale.is_none() { self.active.scale.max(1) } else { self.scale };
        if scale != self.scale || self.active.layout != self.layout || self.active.orientation != self.orientation || self.active.top_shape != self.top_shape {
            self.scale = scale;
            self.layout = self.active.layout;
            self.orientation = self.active.orientation;
            self.top_shape = self.active.top_shape;
            if let Some(backend) = &mut self.backend {
                backend.set_layout(self.layout.screens());
                backend.set_orientation(self.orientation.screen_orientation());
            }
            // a full screen or maximized window keeps its size, resizing it would take it out of that, full screen fits it on leaving
            match &self.window {
                Some(window) if window.fullscreen().is_some() => self.resize_after_full_screen = true,
                Some(window) if !window.is_maximized() => {
                    if let Some(phys) = window.request_inner_size(self.window_size()) {
                        if let Some(backend) = &mut self.backend {
                            backend.resize(phys.width, phys.height);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// the window size that fits the screens at the chosen scale
    fn window_size(&self) -> winit::dpi::Size {
        let (width, height) = self.layout.screens().size(self.top_shape.width());
        let (width, height) = match self.orientation.screen_orientation().is_portrait() {
            true => (height, width),
            false => (width, height)
        };
        // scaled by whole numbers, a desktop scaled by 125% say would leave a border,
        // so the window gets whole multiples of the screens' pixels
        if let (true, Some(window)) = (self.active.integer_scale, &self.window) {
            let times = (self.scale as f64 * window.scale_factor()).round().max(1.0) as u32;
            return winit::dpi::PhysicalSize::new(width * times, height * times).into();
        }
        winit::dpi::LogicalSize::new(width * self.scale, height * self.scale).into()
    }

    /// what to recompile w/, the computer's C compiler, or the Zig Zakuro downloaded,
    /// or else Zig downloaded first when the player said yes to it
    /// w/ none of those there's none, it asks whether to download Zig for games, or says what's missing
    fn toolchain(&mut self, games: &[Wanted]) -> Option<Toolchain> {
        let tools = zig::tools_dir(self.data_dir.as_deref());
        let error = match recomp3ds::compile::check(None) {
            Ok(compiler) => return Some(Toolchain::Ready(compiler)),
            Err(error) => error,
        };
        if let Some(compiler) = tools.as_deref().and_then(zig::installed) {
            return Some(Toolchain::Ready(compiler));
        }
        match tools {
            Some(tools) if self.download_compiler && zig::download_size().is_some() && zig::can_download() => return Some(Toolchain::Download(tools)),
            Some(_) if zig::download_size().is_some() && zig::can_download() => self.menus.compiler_offer = Some(games.to_vec()),
            Some(_) if zig::download_size().is_some() => {
                self.menus.message = Some(format!("Recompiling needs a C compiler, gcc or clang, or curl or wget for Zakuro to download one: {error}."));
            }
            _ => self.menus.message = Some(format!("Recompiling needs a C compiler: {error}.")),
        }
        None
    }

    /// puts games in line to recompile after the ones already there, each getting its turn once the one b4 it is done
    /// download says the player agreed to download a compiler if there's none
    fn recompile(&mut self, games: Vec<Wanted>, download: bool) {
        self.download_compiler = download;
        if self.toolchain(&games).is_none() {
            return;
        }
        for game in games {
            let running = self.jobs.iter().any(|job| job.program_id == game.program_id && !job.stage().finished());
            if !running && !self.waiting.iter().any(|waiting| waiting.program_id == game.program_id) {
                self.waiting.push(game);
            }
        }
        self.next_recompile();
    }

    /// starts the game next in line, when none is recompiling
    fn next_recompile(&mut self) {
        if self.waiting.is_empty() || self.jobs.iter().any(|job| !job.stage().finished()) {
            return;
        }
        // a compiler can have stopped being there (its download failed or got cancelled), and it asks again for the ones left
        let Some(toolchain) = self.toolchain(&self.waiting.clone()) else {
            self.waiting.clear();
            return;
        };
        self.download_compiler = false;
        let wanted = self.waiting.remove(0);
        self.jobs.retain(|job| job.program_id != wanted.program_id);
        // a scan may have taken it out of the library meanwhile
        let explicit_upd = launcher_ui::update_for_title(&self.settings, wanted.program_id);
        if let Some(game) = self.library.games.iter().find(|game| game.path == wanted.path) {
            let update = explicit_upd.as_deref().or_else(|| game.update.as_ref().map(|update| update.path.as_path()));
            // BLUEORB_ROM_MODS_V1
            let _ = rom_mods::sync_oras_mods(&game.path, game.program_id, self.data_dir.as_deref(), self.settings.oras_include_omega_ruby, self.settings.oras_level_trade_evos);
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
        }
    }

    /// tells about recompiles as they finish, and starts the next
    fn poll_jobs(&mut self) {
        let mut finished = Vec::new();
        for job in &mut self.jobs {
            if !job.announced && job.stage().finished() {
                job.announced = true;
                finished.push((job.program_id, job.name.clone(), job.stage()));
            }
        }
        for (program_id, name, stage) in finished {
            match stage {
                Stage::Done => {
                    self.settings.last_recompiled_version = controller_ui::BLUEORB_RECOMP_VERSION;
                    self.settings.save();
                    prepare::remember_build(&self.settings);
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
                    }
                    // a game told to run on the interpreter stays on it
                    let playing = self.game.as_ref().is_some_and(|game| {
                        game.system.config.find_recompiled && game.system.title.as_ref().is_some_and(|title| title.program_id() == program_id)
                    });
                    let installed = zakuro_core::recompiled::installed(program_id);
                    if let (true, Some(game), Some(path)) = (playing, self.game.as_mut(), installed) {
                        // from here on the game runs on the new code, no reset needed
                        match zakuro_core::loader::swap_recompiled(&mut game.system, &path) {
                            Ok(()) => self.menus.message = Some(format!("{name} is recompiled, and it runs on the new code now.")),
                            Err(error) => {
                                log::warn!("could not switch {name} to its new code, {error}");
                                self.menus.message = Some(format!("{name} is recompiled. Reset it from the menu, Esc, to run it on the new code."));
                            }
                        }
                    }
                }
                // others can fail b4 anyone reads this, in a long line
                Stage::Failed(error) if error != "cancelled" => {
                    let failed = format!("Recompiling {name} failed, {error}");
                    self.menus.message = Some(self.menus.message.take().map_or(failed.clone(), |earlier| format!("{earlier}\n\n{failed}")));
                }
                _ => {}
            }
        }
        self.next_recompile();
    }

    fn act(&mut self, action: Action, event_loop: &ActiveEventLoop) {
        match action {
            Action::Play(path) => {
                let pid = self.library.games.iter().find(|g| g.path == path).map(|g| g.program_id)
                    .or_else(|| zakuro_fs::Title::load(&path).ok().map(|t| t.program_id()));
                if let Some(pid) = pid {
                    let _ = rom_mods::sync_oras_mods(&path, pid, self.data_dir.as_deref(), self.settings.oras_include_omega_ruby, self.settings.oras_level_trade_evos);
                    let already_recompiled = self.linked.is_some_and(|l| l.program_id() == pid)
                        || zakuro_core::recompiled::installed(pid).is_some();
                    if !already_recompiled {
                        self.request_recompile(Wanted { program_id: pid, path });
                    } else if self.settings.last_recompiled_version < controller_ui::BLUEORB_RECOMP_VERSION {
                        self.menus.recompile_prompt = Some((pid, path));
                    } else if let Err(error) = self.play(&path) {
                        self.menus.message = Some(error);
                    }
                } else if let Err(error) = self.play(&path) {
                    self.menus.message = Some(error);
                }
            }
            Action::ForceRecompileRom(path) => {
                let pid = self.library.games.iter().find(|g| g.path == path).map(|g| g.program_id)
                    .or_else(|| zakuro_fs::Title::load(&path).ok().map(|t| t.program_id()));
                if let Some(pid) = pid {
                    prepare::forget_build(pid);
                    if let Some(old_lib) = zakuro_core::recompiled::installed(pid) {
                        let _ = std::fs::remove_file(&old_lib);
                    }
                    let _ = rom_mods::sync_oras_mods(&path, pid, self.data_dir.as_deref(), self.settings.oras_include_omega_ruby, self.settings.oras_level_trade_evos);
                    self.request_recompile(Wanted { program_id: pid, path });
                }
            }
            Action::LaunchWithoutRecompile(path) => {
                self.settings.last_recompiled_version = controller_ui::BLUEORB_RECOMP_VERSION;
                self.settings.save();
                let pid = self.library.games.iter().find(|g| g.path == path).map(|g| g.program_id)
                    .or_else(|| zakuro_fs::Title::load(&path).ok().map(|t| t.program_id()));
                if let Some(pid) = pid {
                    let _ = rom_mods::sync_oras_mods(&path, pid, self.data_dir.as_deref(), self.settings.oras_include_omega_ruby, self.settings.oras_level_trade_evos);
                }
                if let Err(error) = self.play(&path) {
                    self.menus.message = Some(error);
                }
            }
            Action::Recompile(games) => self.recompile(games, false),
            Action::DownloadCompiler(games) => self.recompile(games, true),
            Action::Mods(program_id) => {
                if let Some(data_dir) = &self.data_dir {
                    let folder = zakuro_core::mods::dir(data_dir, program_id);
                    let made = std::fs::create_dir_all(folder.join("romfs")).and_then(|()| std::fs::create_dir_all(folder.join("textures")));
                    match made {
                        Ok(()) => show_folder(&folder),
                        Err(error) => self.menus.message = Some(format!("The mods folder can't be made: {error}")),
                    }
                }
            }
            Action::CancelRecompile(program_id) => {
                self.waiting.retain(|waiting| waiting.program_id != program_id);
                for job in self.jobs.iter().filter(|job| job.program_id == program_id) {
                    job.cancel();
                }
            }
            Action::CancelWaiting => self.waiting.clear(),
            Action::ChooseFolder => {
                if let Some(folder) = rfd::FileDialog::new().set_title("Where your games are").pick_folder() {
                    self.settings.games = Some(folder.clone());
                    self.settings.save();
                    self.library.scan(&folder);
                }
            }
            Action::SaveState => self.save_state(),
            Action::LoadState => self.load_state(),
            Action::HostRoom => self.host_room(),
            Action::OpenMultiplayer => {
                self.menus.multiplayer_open = true;
                self.menus.menu_open = false;
            }
            Action::JoinLanRoom(address) => {
                self.settings.room_address = address.clone();
                self.settings.save();
                self.join_room(&address);
            }
            Action::ToggleTogether => {
                // the other switch for it would leave this one saying what isn't so
                if !self.settings.coop_double_battle {
                    self.settings.coop_double_battle = true;
                    self.settings.save();
                }
                self.coop.toggle_together();
            }
            Action::AddTextures(folder) => {
                // its window runs on a thread of its own, the partner's game doesn't wait for it
                std::thread::spawn(move || {
                    let dialog = rfd::FileDialog::new().set_title("Elige el paquete de texturas");
                    let picked = if folder { dialog.pick_folder() } else { dialog.add_filter("Paquete", &["zip", "7z"]).pick_file() };
                    if let Some(path) = picked {
                        texturas::add(path);
                    }
                });
            }
            Action::ReadTextures => {
                self.textures = None;
                self.apply_textures();
            }
            Action::TexturesFolder => {
                if let Some(root) = texturas::root() {
                    show_folder(&root);
                }
            }
            Action::SaveTextures(on) => {
                let folder = texturas::root().filter(|_| on).map(|root| root.join("Originales"));
                if let Some(folder) = &folder {
                    let _ = std::fs::create_dir_all(folder);
                }
                zakuro_gpu::pack::save_textures(folder);
                if let Some(game) = self.game.as_mut().filter(|_| on) {
                    // those on screen too
                    game.system.gpu.forget_textures();
                }
            }
            Action::BackUp => {
                let text = match self.back_up() {
                    Ok(name) => format!("Partida copiada en copias\\{name}"),
                    Err(why) => format!("No se pudo copiar la partida: {why}"),
                };
                menu::note(&text);
            }
            Action::Photo => self.photo(),
            Action::Slot(slot) => self.menus.slot = slot.clamp(1, 9),
            Action::ToggleCoopPreview => self.coop.preview_buddy = !self.coop.preview_buddy,
            Action::ToggleNativeNpcSync => self.coop.native_3d_npc_sync = !self.coop.native_3d_npc_sync,
            Action::SetCoopLeader(mac) => {
                if let Some(room) = &self.room {
                    room.set_leader(mac);
                }
            }
            Action::TeleportToLeader => {
                self.menus.menu_open = false;
                self.paused = false;
                self.coop.request_manual_warp();
            }
            Action::TeleportToPeer(mac) => {
                self.menus.menu_open = false;
                self.paused = false;
                self.coop.request_warp_to_peer(mac);
            }
            Action::CheckUpdates => self.updater.start_check(true),
            Action::InstallUpdate => self.updater.start_install(false),
            Action::JoinRoom => {
                let address = self.settings.room_address.clone();
                self.join_room(&address);
            }
            Action::LeaveRoom => self.leave_room(),
            Action::DlpJoin(index) => self.join_download_play(index),
            Action::DlpLeave => {
                if let Some(guest) = &mut self.dlp_guest {
                    guest.leave();
                }
                self.dlp_own = None;
            }
            Action::ChooseCameraPicture => {
                let picked = rfd::FileDialog::new()
                    .set_title("A picture for the cameras")
                    .add_filter("Pictures", &["png", "jpg", "jpeg", "webp", "bmp"])
                    .pick_file();
                if let Some(file) = picked {
                    self.settings.camera = CameraSource::Picture;
                    self.settings.camera_picture = Some(file);
                    self.apply_settings();
                }
            }
            Action::ChooseBackground => {
                let picked = rfd::FileDialog::new()
                    .set_title("A picture for the library")
                    .add_filter("Pictures", &["png", "jpg", "jpeg", "webp", "bmp"])
                    .pick_file();
                if let Some(file) = picked {
                    self.settings.background = Some(file);
                    self.settings.save();
                }
            }
            Action::Rescan => {
                if let Some(folder) = self.settings.games.clone() {
                    self.library.scan(&folder);
                }
            }
            Action::Resume => {
                self.menus.menu_open = false;
                self.keyboard.release();
            }
            Action::Reset => {
                if let Some(path) = self.game.as_ref().map(|game| game.path.clone()) {
                    if let Err(error) = self.play(&path) {
                        self.menus.message = Some(error);
                    }
                }
            }
            Action::Library => self.back_to_library(),
            Action::Fullscreen => self.toggle_fullscreen(),
            Action::CopyReport => {
                if let (Some(game), Some(gui)) = (&self.game, &self.gui) {
                    gui.ctx.copy_text(report::text(&game.name, &game.system));
                    self.menus.message = Some("The game's details and the end of the log are copied. Paste them in your report and fill in what happens.".into());
                }
            }
            Action::Cheat(index, on) => {
                let Some(game) = &mut self.game else { return };
                let program_id = game.system.title.as_ref().map_or(0, |title| title.program_id());
                let Some(cheat) = game.system.cheats.get_mut(index) else { return };
                cheat.enabled = on;
                log::info!("{} {} {}", if cheat.builtin { "enhancement" } else { "cheat" }, cheat.name, if on { "on" } else { "off" });
                if cheat.builtin {
                    // an enhancement stays on for the game in the settings
                    let names = self.settings.enhancements.entry(format!("{program_id:016X}")).or_default();
                    names.retain(|name| *name != cheat.name);
                    if on {
                        names.push(cheat.name.clone());
                    }
                    self.settings.save();
                } else {
                    self.save_cheats();
                }
            }
            Action::AddCheat(name, code) => {
                let lines: Vec<String> = code.lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_owned).collect();
                if lines.iter().any(|line| !zakuro_core::cheats::is_code(line)) {
                    self.menus.message = Some("Some of those lines aren't codes like 00000000 00000000, the cheat skips them.".into());
                }
                if let Some(game) = &mut self.game {
                    let name = match name.trim() {
                        "" => format!("Cheat {}", game.system.cheats.len() + 1),
                        name => name.to_owned(),
                    };
                    let mut cheat = zakuro_core::cheats::Cheat::new(&name, lines, Vec::new());
                    cheat.enabled = true;
                    game.system.cheats.push(cheat);
                }
                self.save_cheats();
            }
            Action::DeleteCheat(index) => {
                let Some(game) = &mut self.game else { return };
                if index < game.system.cheats.len() && !game.system.cheats[index].builtin {
                    let removed = game.system.cheats.remove(index);
                    log::info!("cheat deleted: {}", removed.name);
                    self.save_cheats();
                }
            }
            Action::ReloadCheats => {
                if let (Some(path), Some(game)) = (self.cheats_path(), &mut self.game) {
                    let enhancements: Vec<_> = game.system.cheats.drain(..).filter(|cheat| cheat.builtin).collect();
                    game.system.cheats = zakuro_core::cheats::load(&path);
                    game.system.cheats.extend(enhancements);
                }
            }
            Action::CheatsFolder => {
                if let Some(folder) = self.cheats_path().and_then(|path| path.parent().map(Path::to_owned)) {
                    match std::fs::create_dir_all(&folder) {
                        Ok(()) => show_folder(&folder),
                        Err(error) => self.menus.message = Some(format!("The cheats folder can't be made: {error}")),
                    }
                }
            }
            Action::PickRomFile => {
                let sel_tid = launcher_ui::active_selected_title(&self.settings);
                if self.game.is_none() && launcher_ui::is_gb_gen1_title(sel_tid) {
                    let _ = launcher_ui::pick_gb_rom(&mut self.settings, sel_tid);
                } else if self.game.is_none() && launcher_ui::is_gba_gen3_title(sel_tid) {
                    let _ = launcher_ui::pick_gba_rom(&mut self.settings, sel_tid);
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
            Action::Quit => event_loop.exit(),
            Action::Settings => self.apply_settings(),
            Action::Keyboard(text, button) => {
                if let Some(game) = &mut self.game {
                    game.system.answer_keyboard(&text, button);
                }
            }
        }
    }

    fn step(&mut self, event_loop: &ActiveEventLoop) {
        if self.stop {
            event_loop.exit();
            return;
        }
        let now = Instant::now();
        if now > self.next_frame + CATCH_UP_LIMIT {
            self.next_frame = now;
        }
        self.library.poll();
        self.poll_jobs();
        self.menus.update_status = self.updater.status();
        if self.updater.should_exit_for_restart() {
            event_loop.exit();
            return;
        }
        if self.settings.auto_update
            && self.game.is_none()
            && self.jobs.iter().all(|j| j.stage().finished())
            && !self.updater.auto_started()
            && matches!(self.updater.status(), updater::UpdateStatus::Available { .. })
        {
            self.updater.start_install(true);
        }
        self.poll_gamepads();
        // a room that went away takes the game's local wireless w/ it
        if self.room.as_ref().is_some_and(|room| !room.open()) {
            self.leave_room();
            self.menus.message = Some("The room closed, or the connection to it was lost.".into());
        }
        self.download_play();
        let hosting_info = self.room_server.as_ref().map(|srv| {
            let rname = match self.settings.room_name.trim() {
                "" => "BlueOrb Room",
                n => n,
            };
            (rname, srv.port(), self.room.as_ref().map_or(1, |r| r.members().len().max(1)))
        });
        self.coop.tick(self.room.as_ref(), hosting_info, (self.menus.multiplayer_open || self.options.join_room.is_some()) && self.room.is_none());
        self.auto_room();
        let rpc_frame = self.coop.build_frame(&self.settings, self.room.as_ref());
        self.discord.update(
            self.settings.discord_rpc,
            &self.settings.discord_client_id,
            discord::RpcSnapshot {
                in_game: self.game.is_some(),
                title_id: self.program_id(),
                zone_id: rpc_frame.local_zone,
                in_battle: rpc_frame.local_in_battle,
                in_cutscene: rpc_frame.local_in_cutscene,
                party_count: rpc_frame.local_party_count,
                coop_members: self.room.as_ref().map_or(0, |r| r.members().len()),
                is_leader: rpc_frame.local_is_leader,
            },
        );
        self.menus.discord_state = self.discord.state();

        // a game waiting on its keyboard waits for the user, not running
        let typing = self.game.as_ref().is_some_and(|game| game.system.keyboard_request().is_some());
        let in_menu = self.game.is_some() && menu::is_open();
        if in_menu {
            menu::pad(test_pad().unwrap_or_else(|| self.gamepads.apply(self.keyboard.state())));
        }
        if in_menu {
            // the menu itself shows what changed
            self.menus.toast = None;
        }
        zakuro_core::services::dsp_voices::set_volumes(self.settings.music_volume, self.settings.effects_volume);
        zakuro_gpu::set_shadows(self.settings.shadows);
        zakuro_gpu::set_smooth_textures(self.settings.smooth_textures);
        zakuro_gpu::backend::set_floating(self.settings.floating_size, self.settings.floating_corner);
        self.poll_textures();
        menu::set_waiting(
            self.menus.rebinding_pad.map(|at| (0, at)).or(self.menus.rebinding.map(|at| (1, at))).or(self.menus.rebinding_hotkey.map(|at| (2, at))).filter(|_| menu::is_open()),
        );
        let playing = self.game.is_some() && !self.paused && !self.menus.over_game() && !typing && !(in_menu && self.settings.menu_pauses);
        // Tab or a controller's right trigger, or the right stick's click while ZR has the trigger, whichever no console button is on
        let free = |button: gilrs::Button| self.settings.pad.map().iter().all(|&(_, bound)| bound != button);
        let trigger = [gilrs::Button::RightTrigger2, gilrs::Button::RightThumb].into_iter().find(|&button| free(button));
        let pad = self.focused || !(self.options.focus_pad || self.settings.pad_focused);
        let fast = playing && (self.fast_forward_key || (pad && trigger.is_some_and(|trigger| self.gamepads.holding(trigger))));
        if fast {
            // the output waits out fast forward instead of running dry
            if let Some(audio) = &self.audio {
                audio.hold();
            }
        }
        if fast != self.fast_forwarding {
            self.fast_forwarding = fast;
            self.next_frame = Instant::now();
            self.next_shown = Instant::now();
            if !fast {
                // back at the console's pace, w/ no sound piled up
                if let Some(audio) = &self.audio {
                    audio.clear();
                }
            }
        }
        let base = self.next_frame;
        if playing {
            let start = Instant::now();
            self.emulate();
            self.spent.emulating.add(start.elapsed());
        } else if let Some(audio) = &self.audio {
            // the sound stops w/ the game, which isn't falling behind
            audio.hold();
        }

        self.next_frame += FRAME_TIME;
        if fast {
            self.next_frame = match self.options.fast_forward.or(Some(self.active.fast_forward_speed.clamp(2, 6))) {
                // n frames in one frame's time, never more than a frame behind
                Some(times) => (self.next_frame - FRAME_TIME + FRAME_TIME / times).max(Instant::now() - FRAME_TIME),
                // nothing to wait for
                None => Instant::now(),
            };
        }
        // behind the schedule, showing the frame would wait on the display, so it goes unshown, a few at most
        // a presenter that doesn't wait (mailbox mode) shows them all, a game that couldn't keep up showed a fifth of its frames
        // fast forward shows them at the console's frame rate, waiting on the display for no more
        let behind = Instant::now() > self.next_frame;
        let waits = self.backend.as_ref().is_some_and(Backend::waits_for_display);
        let unshown = if fast { Instant::now() < self.next_shown } else { skips_showing(playing, behind, waits, self.skipped) };
        let parts = self.game.as_ref().and_then(|game| game.system.parts()).filter(|_| playing && !fast && !behind);
        if let Some((refresh, pictures)) = parts {
            self.skipped = 0;
            let start = Instant::now();
            self.present_parts(event_loop, base, refresh, pictures, waits);
            self.next_shown = Instant::now();
            self.spent.showing.add(start.elapsed());
        } else if unshown {
            self.skipped += 1;
        } else {
            if let Some(game) = self.game.as_mut().filter(|game| game.system.parts().is_some()) {
                // nothing moves, the title's own stays
                let pictures = game.system.pictures();
                game.system.show_part(pictures - 1);
            }
            self.skipped = 0;
            let start = Instant::now();
            self.present(event_loop);
            // the next one a frame later, or right away after falling behind, at the console's rate on average
            self.next_shown = (self.next_shown + FRAME_TIME).max(Instant::now() - FRAME_TIME);
            self.spent.showing.add(start.elapsed());
            self.shown += 1;
            let top = self.game.as_mut().and_then(|game| game.system.top_picture());
            self.real += (top != self.last_top) as u32;
            self.last_top = top;
        }

        if self.last_title_update.elapsed() >= Duration::from_millis(500) {
            let shown = self.shown as f32 / self.last_title_update.elapsed().as_secs_f32();
            self.shown = 0;
            self.distinct = self.real as f32 / self.last_title_update.elapsed().as_secs_f32();
            self.real = 0;
            self.last_title_update = Instant::now();
            if let Some(game) = &self.game {
                let Spent { emulating, showing } = std::mem::take(&mut self.spent);
                log::debug!(
                    target: "zakuro::fps",
                    "{:.1} frames emulated and {shown:.1} shown a second, emulating took {emulating}, showing {showing}, lag {:?}, {} late",
                    game.fps, self.lag, std::mem::take(&mut self.late)
                );
            }
            if let Some(window) = &self.window {
                let title = match &self.game {
                    Some(game) => game.name.clone(),
                    None => "BlueOrb".to_owned(),
                };
                window.set_title(&title);
            }
            let underruns = self.audio.as_ref().map_or(0, |audio| audio.take_underruns());
            if underruns > 0 && playing {
                log::warn!("the sound ran dry {underruns} times, the emulation is falling behind");
            }
        }

        let now = Instant::now();
        if now < self.next_frame {
            std::thread::sleep(self.next_frame - now);
        }
    }

    /// shows a refresh's share of the pictures in between two of the game's, evenly over the two refreshes they have
    /// the first of a picture waits till the GPU is mostly done w/ it (lag), so each goes up on time however long the drawing took
    fn present_parts(&mut self, event_loop: &ActiveEventLoop, base: Instant, refresh: u32, pictures: u32, waits: bool) {
        let all = parts_of(refresh, pictures);
        // on a display that makes presents wait, one a refresh, or the game would slow down
        let count = if waits { 1 } else { all.len() };
        if let (0, true, Some(game)) = (refresh, test_pad().is_some(), &mut self.game) {
            save_parts(&mut game.system, pictures);
        }
        let latest = all.clone().map(|part| part_at(part, refresh, pictures)).max().unwrap_or_default();
        let room = FRAME_TIME.saturating_sub(latest + Duration::from_micros(1500));
        let mut done = None;
        for part in all.take(count) {
            let due = base + part_at(part, refresh, pictures) + self.lag.min(room);
            let own = part + 1 == pictures;
            if !own && Instant::now() > due + FRAME_TIME * 2 / pictures {
                self.late += 1;
                continue;
            }
            loop {
                let Some(game) = &mut self.game else { return };
                if done.is_none() && game.system.gpu.drawn() {
                    done = Some(Instant::now());
                }
                let now = Instant::now();
                if now >= due {
                    break;
                }
                let left = due - now;
                if left > Duration::from_micros(700) {
                    std::thread::sleep((left - Duration::from_micros(500)).min(Duration::from_micros(if done.is_none() { 300 } else { 20_000 })));
                } else {
                    std::hint::spin_loop();
                }
            }
            let Some(game) = &mut self.game else { return };
            if game.system.parts() != Some((refresh, pictures)) {
                // a menu loaded a state or changed this meanwhile
                return;
            }
            game.system.show_part(part);
            log::trace!(target: "zakuro::parts", "{refresh} {part}/{pictures} {:?} late {:?}", Instant::now() - base, Instant::now() - due);
            self.present(event_loop);
            self.shown += 1;
            self.real += 1;
        }
        // up at once, down slowly, a little at a time so it doesn't show
        let took = done.unwrap_or_else(Instant::now).saturating_duration_since(base) + Duration::from_micros(400);
        if took > self.lag {
            self.lag += (took - self.lag).min(Duration::from_micros(250));
        } else {
            self.lag -= (self.lag - took).min(Duration::from_micros(10));
        }
    }

    /// runs one frame of the game
    fn emulate(&mut self) {
        let Some(game) = &mut self.game else { return };
        let input = match &mut game.replay {
            Some(replay) => replay.input(game.frame),
            // with --focus-pad, a window in front of the game keeps the controller
            None if (self.options.focus_pad || self.settings.pad_focused) && !self.focused => self.keyboard.state(),
            None => self.gamepads.apply(self.keyboard.state()),
        };
        let input = test_pad().unwrap_or(input);
        let input = self.coop.choose(input, &mut self.settings);
        let input = menu::mask(input);
        game.frame += 1;
        if let Some(recorder) = &mut game.recorder {
            recorder.record(input);
        }
        game.system.set_input(input);
        let outcome = game.system.run_frame();
        self.coop.sample_game(&mut game.system.memory, &mut game.system.shared_battle, &mut game.system.people, self.room.as_ref(), &self.settings);
        // the overlay reads the game the program was built on, not another one its library opened
        let ours = self.linked.as_ref().is_none_or(|linked| game.system.title.as_ref().is_some_and(|title| title.program_id() == linked.program_id()));
        if let Some(overlay) = self.overlay.as_mut().filter(|_| ours) {
            let text = overlay.frame(&mut game.system.memory);
            self.overlay_corner = text.corner;
            if let Some(notice) = text.notice {
                self.menus.toast = Some((notice, Instant::now()));
            }
        }
        game.count_frame();
        let sound = game.system.take_audio();
        if game.frame % 7 == 0 {
            log::debug!(target: "zakuro::sonido", "peak {}, in between {}", sound.iter().flatten().map(|s| s.unsigned_abs()).max().unwrap_or(0), game.system.shows_between());
        }
        // fast forward plays no sound, there's too much of it too soon
        if let (Some(audio), false) = (&self.audio, self.fast_forwarding) {
            audio.push(&sound);
        }
        match outcome {
            FrameOutcome::Completed => {}
            FrameOutcome::Exited => {
                log::info!("the title exited");
                self.back_to_library();
            }
            FrameOutcome::Faulted => {
                log::error!("the title stopped on a fault");
                let errors = game.system.fatal_errors.join("; ");
                if !errors.is_empty() {
                    log::error!("{errors}");
                }
                let message = format!("The game stopped on a fault. {errors}");
                self.menus.report = Some((message.clone(), report::text(&game.name, &game.system)));
                self.menus.message = Some(message);
                self.back_to_library();
            }
        }
    }

    /// the name the player goes by, the console's too
    fn nickname(&self) -> String {
        match self.settings.nickname.trim() {
            "" => "Player".into(),
            name => name.chars().take(10).collect(),
        }
    }

    /// gives the running game the room the player's in, and tells the room the game
    fn link_room(&mut self) {
        let Some(game) = &mut self.game else { return };
        game.system.room = self.room.as_ref().map(|room| room.link());
        if let Some(room) = &self.room {
            room.playing(&game.name);
        }
    }

    /// opens or joins the room asked for in the command line, and comes back to it when the connection drops
    fn auto_room(&mut self) {
        if self.room.is_some() || self.game.is_none() || self.auto_room_tried.elapsed() < Duration::from_secs(4) {
            return;
        }
        if self.options.host_room {
            self.auto_room_tried = Instant::now();
            self.host_room();
        } else if let Some(address) = self.options.join_room.clone() {
            let address = if address.is_empty() { self.coop.lan_rooms.first().map(|room| room.address.clone()) } else { Some(address) };
            let Some(address) = address else { return };
            self.auto_room_tried = Instant::now();
            self.join_room(&address);
            if self.room.is_none() {
                // tried again in a moment, w/o a message in the way each time
                log::warn!("room: {}", self.menus.message.take().unwrap_or_default());
            }
        }
        if self.room.is_some() {
            log::info!("room: connected");
        }
    }

    /// opens a room on the port chosen, and joins it
    fn host_room(&mut self) {
        let name = match self.settings.room_name.trim() {
            "" => format!("{}'s room", self.nickname()),
            name => name.to_owned(),
        };
        let password = self.menus.room_password.clone();
        match zakuro_core::room::Server::start(self.settings.room_port, &name, &password, 16) {
            Ok(server) => {
                let address = format!("127.0.0.1:{}", server.port());
                self.room_server = Some(server);
                self.join_room(&address);
                if self.room.is_none() {
                    self.room_server = None;
                }
            }
            Err(error) => self.menus.message = Some(format!("The room could not be opened on port {}, {error}", self.settings.room_port)),
        }
    }

    /// joins the room at address
    fn join_room(&mut self, address: &str) {
        let password = self.menus.room_password.clone();
        let addr = address.trim();
        let base_nick = self.nickname();
        let mut joined: Option<(zakuro_core::room::Connection, String)> = None;
        let mut last_err = String::new();
        for attempt in 0..8u32 {
            let nick = if attempt == 0 {
                base_nick.clone()
            } else {
                let max_prefix = base_nick.chars().take(8).collect::<String>();
                format!("{max_prefix}{}", attempt + 1)
            };
            match zakuro_core::room::Connection::join(addr, &nick, &password) {
                Ok(room) => {
                    joined = Some((room, nick));
                    break;
                }
                Err(error) => {
                    let dup = error.contains("has that nickname");
                    last_err = error;
                    if !dup {
                        break;
                    }
                }
            }
        }
        match joined {
            Some((room, used_nick)) => {
                let room_title = room.room().to_owned();
                let count = room.members().len().max(1);
                self.room = Some(room);
                self.link_room();
                self.menus.toast = Some((
                    format!("Connected to '{room_title}' as {used_nick} ({count} online)"),
                    Instant::now(),
                ));
            }
            None => {
                self.menus.message = Some(format!("Could not join the room, {last_err}."));
            }
        }
    }

    /// leaves the room, and closes it when it's this program's
    fn leave_room(&mut self) {
        self.dlp_guest = None;
        self.room = None;
        self.room_server = None;
        if let Some(game) = &mut self.game {
            game.system.room = None;
        }
    }

    /// Download Play as a guest, hears the offers in the room while no game runs and starts the child once the host's game begins
    fn download_play(&mut self) {
        let Some(room) = self.room.as_ref().filter(|_| self.game.is_none()) else {
            self.dlp_guest = None;
            return;
        };
        let guest = self.dlp_guest.get_or_insert_with(|| zakuro_core::download_play::Guest::new(room.link()));
        guest.poll();
        match guest.end() {
            Some(zakuro_core::download_play::Phase::Begun { child, reboot }) => {
                let own = self.dlp_own.take();
                let path = match child {
                    Some(child) => self.keep_child(&child),
                    None => own.ok_or_else(|| "the game to download went missing".to_owned()),
                };
                let started = path.and_then(|path| {
                    self.wireless_reboot = Some(reboot);
                    self.play(&path)
                });
                if let Err(error) = started {
                    self.wireless_reboot = None;
                    self.menus.message = Some(format!("Download Play could not start the game, {error}."));
                }
            }
            Some(zakuro_core::download_play::Phase::Failed(why)) => {
                self.dlp_own = None;
                self.menus.message = Some(format!("Download Play stopped, {why}."));
            }
            _ => {}
        }
    }

    /// takes part in the Download Play offer at index, w/ the player's own copy of the child when the folder has one
    fn join_download_play(&mut self, index: usize) {
        let node = zakuro_core::download_play::node(self.settings.console_id, &self.nickname());
        let Some(guest) = &mut self.dlp_guest else { return };
        let Some(heard) = guest.offers().get(index) else { return };
        let (host, child) = (heard.host, heard.offer.child);
        self.dlp_own = self.library.children.iter().find(|own| own.title_id == child).map(|own| own.path.clone());
        guest.join(host, node, self.dlp_own.is_some());
    }

    /// keeps a child the host sent, for it to run from
    fn keep_child(&self, child: &[u8]) -> Result<PathBuf, String> {
        let cia = zakuro_fs::Cia::read(child).map_err(|_| "the host sent something that isn't a game".to_owned())?;
        let folder = self.data_dir.clone().unwrap_or_else(std::env::temp_dir).join("dlp");
        let path = folder.join(format!("{:016X}.cia", cia.title_id));
        std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&path, child)).map_err(|error| error.to_string())?;
        Ok(path)
    }

    /// the file of a slot of the running game's save states
    fn state_path(&self, slot: u8) -> Option<PathBuf> {
        let program_id = self.game.as_ref()?.system.title.as_ref()?.program_id();
        Some(self.data_dir.as_ref()?.join("states").join(format!("{program_id:016X}")).join(format!("{slot}.state")))
    }

    /// copies what the game saved last to a folder of its own, its name
    fn back_up(&self) -> Result<String, String> {
        let data = self.data_dir.as_ref().ok_or("no hay carpeta de datos")?;
        let id = self.program_id().ok_or("no hay ningún juego abierto")?;
        let saves = data.join("user").join("savedata").join(format!("{id:016X}"));
        if !saves.is_dir() {
            return Err("todavía no has guardado".to_owned());
        }
        let name = stamp();
        copy_all(&saves, &data.join("copias").join(&name)).map_err(|error| error.to_string())?;
        Ok(name)
    }

    /// saves both screens as the game drew them
    fn photo(&mut self) {
        let (Some(data), Some(game)) = (self.data_dir.clone(), &mut self.game) else { return };
        let mut picture = |screen| game.system.upright_screen(screen, None).or_else(|| Some(game.system.read_screen_scaled(screen)));
        let (Some(top), Some(bottom)) = (picture(Screen::Top), picture(Screen::Bottom)) else { return };
        let folder = data.join("fotos");
        let path = folder.join(format!("{}.png", stamp()));
        menu::note(&format!("Foto guardada en fotos\\{}", path.file_name().unwrap_or_default().to_string_lossy()));
        std::thread::spawn(move || {
            let mut whole = image::RgbaImage::from_pixel(top.1.max(bottom.1), top.2 + bottom.2, image::Rgba([0, 0, 0, 255]));
            let mut y = 0;
            for (pixels, width, height) in [top, bottom] {
                let x = (whole.width() - width) / 2;
                if let Some(mut picture) = image::RgbaImage::from_raw(width, height, pixels.to_vec()) {
                    picture.pixels_mut().for_each(|pixel| pixel.0[3] = 255);
                    image::imageops::replace(&mut whole, &picture, x as i64, y as i64);
                }
                y += height;
            }
            let saved = std::fs::create_dir_all(&folder).map_err(|error| error.to_string()).and_then(|()| whole.save(&path).map_err(|error| error.to_string()));
            if let Err(error) = saved {
                log::warn!("the picture of the screens could not be saved, {error}");
            }
        });
    }

    /// saves the running game's state to the slot chosen
    fn save_state(&mut self) {
        if self.room.is_some() {
            // the partner's game would go on from another moment
            self.menus.toast = Some(("El guardado rápido no funciona jugando juntos.".to_owned(), Instant::now()));
            return;
        }
        let slot = self.menus.slot;
        let Some(path) = self.state_path(slot) else { return };
        let Some(game) = &mut self.game else { return };
        let started = Instant::now();
        let saved = game.system.save_state().and_then(|bytes| {
            let parent = path.parent().expect("a state's file is in a folder");
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            // written beside it first, so a state cut short never replaces a whole one
            let partial = path.with_extension("state.new");
            std::fs::write(&partial, &bytes).and_then(|()| std::fs::rename(&partial, &path)).map_err(|error| error.to_string())
        });
        match saved {
            Ok(()) => {
                log::info!("saved the state to {} in {:?}", path.display(), started.elapsed());
                self.menus.toast = Some((format!("Guardado en el hueco {slot}"), Instant::now()));
            }
            Err(error) => self.menus.message = Some(format!("The state could not be saved, {error}")),
        }
        // the time it took isn't the game's to make up
        self.next_frame = Instant::now();
    }

    /// loads the running game's state from the slot chosen
    fn load_state(&mut self) {
        if self.room.is_some() {
            // the partner's game would go on from another moment
            self.menus.toast = Some(("El guardado rápido no funciona jugando juntos.".to_owned(), Instant::now()));
            return;
        }
        let slot = self.menus.slot;
        let Some(path) = self.state_path(slot) else { return };
        let Some(game) = &mut self.game else { return };
        let loaded = std::fs::read(&path)
            .map_err(|error| match error.kind() {
                std::io::ErrorKind::NotFound => format!("El hueco {slot} está vacío."),
                _ => format!("The state could not be read, {error}"),
            })
            .and_then(|bytes| game.system.load_state(&bytes).map_err(|error| format!("The state could not be loaded, {error}.")));
        match loaded {
            Ok(()) => {
                log::info!("loaded the state from {}", path.display());
                self.menus.toast = Some((format!("Cargado el hueco {slot}"), Instant::now()));
                self.menus.menu_open = false;
                // the overlay's line was about the memory b4, the next frame gives the one about the state
                self.overlay_corner = None;
                if let Some(audio) = &self.audio {
                    audio.clear();
                }
            }
            Err(error) => self.menus.message = Some(error),
        }
        self.next_frame = Instant::now();
    }

    /// the file of the running game's cheats
    fn cheats_path(&self) -> Option<PathBuf> {
        let program_id = self.game.as_ref()?.system.title.as_ref()?.program_id();
        Some(zakuro_core::cheats::path(self.data_dir.as_ref()?, program_id))
    }

    /// writes the running game's cheats to their file
    fn save_cheats(&mut self) {
        let (Some(path), Some(game)) = (self.cheats_path(), &self.game) else { return };
        if let Err(error) = zakuro_core::cheats::save(&path, &game.system.cheats) {
            self.menus.message = Some(format!("The cheats can't be saved: {error}"));
        }
    }

    /// the menus, and the actions they asked for, done
    fn interface(&mut self, event_loop: &ActiveEventLoop) -> Overlay {
        // when the chosen slot was saved to, while the menu shows it
        let saved = self
            .menus
            .menu_open
            .then(|| self.state_path(self.menus.slot))
            .flatten()
            .and_then(|path| std::fs::metadata(path).ok()?.modified().ok())
            .map(ago);
        let program_id = self.program_id();
        let (Some(gui), Some(window)) = (&mut self.gui, &self.window) else { return Overlay::default() };
        let show_fps = self.settings.show_fps;
        let (open, distinct) = (menu::is_open(), self.distinct);
        let drawn_scale = self.game.as_ref().map_or(1, |game| game.system.gpu.scale());
        let pads: Vec<(String, String)> = if open { self.gamepads.connected_devices().into_iter().map(|pad| (pad.id, pad.name)).collect() } else { Vec::new() };
        let game = self.game.as_ref().map(|game| (game.name.clone(), game.fps, game.system.recompiled.is_some()));
        let fast = self.fast_forwarding;
        let keyboard = self.game.as_ref().and_then(|game| game.system.keyboard_request().cloned());
        let room = self.room.as_ref().filter(|_| self.menus.multiplayer_open).map(|connection| {
            let members = connection.members();
            menus::RoomView {
                name: connection.room().to_owned(),
                download_play: self.dlp_guest.as_ref().map(|guest| download_play_view(guest, &members, &self.library)),
                members: members.into_iter().map(|member| (member.nickname, member.game)).collect(),
                port: self.room_server.as_ref().map(|server| server.port()),
            }
        });
        let cheats = self.game.as_ref().filter(|_| self.menus.cheats_open || self.menus.menu_open || menu::is_open()).map(|game| {
            game.system.cheats.iter().map(|cheat| (cheat.name.clone(), cheat.enabled, cheat.notes.join("\n"), cheat.builtin)).collect::<Vec<_>>()
        });
        let corner = self.overlay_corner.clone().filter(|_| game.is_some());
        let (active_layout, active_top_shape) = (self.active.layout, self.active.top_shape);
        let coop_frame = self.coop.build_frame(&self.settings, self.room.as_ref());
        let coop_ref = &self.coop;
        let room_conn = self.room.as_ref();
        self.menus.connected_controllers = self.gamepads.connected_devices();
        let (menus, library, settings, jobs, waiting) = (&mut self.menus, &self.library, &mut self.settings, &self.jobs, &self.waiting);
        let mut actions = Vec::new();
        let overlay = gui.frame(window, |ui| {
            match &game {
                Some((name, fps, recompiled)) => {
                    actions.extend(menus.game(ui, name, program_id, show_fps.then_some(*fps), *recompiled, fast, jobs, waiting.len(), saved.as_deref(), settings, cheats.as_deref(), active_layout, active_top_shape));
                    if settings.coop_enabled {
                        if let Some(top_rect) = coop::top_screen_rect_points(window, settings, active_layout, active_top_shape) {
                            if coop::render_overworld_coop(ui.ctx(), top_rect, &coop_frame, settings) {
                                actions.push(Action::ToggleTogether);
                            }
                        }
                    }
                    if let Some(text) = &corner {
                        menus::corner(ui.ctx(), text);
                    }
                    let now = menu::Now {
                        program_id,
                        layout: active_layout,
                        shape: active_top_shape,
                        full: window.fullscreen().is_some(),
                        together: coop_frame.together.0,
                        outlines: cheats.as_ref().and_then(|cheats| cheats.iter().position(|cheat| cheat.0.contains("No Outlines")).map(|at| (at, cheats[at].1))),
                        packs: if open { texturas::packs() } else { Vec::new() },
                        textures: texturas::said(),
                        saving: zakuro_gpu::pack::saved_textures(),
                        scale: drawn_scale,
                        pads: pads.clone(),
                        in_room: room_conn.is_some(),
                        fighting: coop_ref.fighting,
                        slot: menus.slot,
                    };
                    actions.extend(menu::draw(ui.ctx(), settings, &now));
                    if menu::take_classic() {
                        menus.menu_open = true;
                    }
                    match menu::take_rebind() {
                        Some((0, at)) => menus.rebinding_pad = Some(at),
                        Some((1, at)) => menus.rebinding = Some(at),
                        Some((_, at)) => menus.rebinding_hotkey = Some(at),
                        None => {}
                    }
                    if settings.show_pictures {
                        menu::speed(ui.ctx(), *fps, distinct, active_layout == Screens::Floating && settings.floating_corner == 1);
                    }
                }
                None => actions.extend(menus.library(ui, library, settings, jobs, waiting)),
            }
            let own = program_id.is_some_and(|id| settings.has_own(id));
            actions.extend(menus.settings(ui.ctx(), settings, own));
            actions.extend(menus.game_settings(ui.ctx(), settings));
            if menus.multiplayer_open {
                actions.extend(coop::draw_multiplayer_window(ui.ctx(), &mut menus.multiplayer_open, &mut menus.room_password, settings, room.as_ref(), room_conn, coop_ref));
            }
            if let Some(cheats) = &cheats {
                actions.extend(menus.cheats(ui.ctx(), cheats));
            }
            if let Some(request) = &keyboard {
                actions.extend(menus.keyboard(ui.ctx(), request));
            }
            actions.extend(menus.compiler_offer(ui.ctx()));
            menus.message(ui.ctx());
        });
        self.library.changed = false;
        for action in actions {
            self.act(action, event_loop);
        }
        overlay
    }

    fn sync_bottom_window(&mut self, event_loop: &ActiveEventLoop) {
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
    }

    fn present(&mut self, event_loop: &ActiveEventLoop) {
        let overlay = self.interface(event_loop);
        self.sync_bottom_window(event_loop);
        let blank = |screen: Screen| ((std::sync::Arc::new(Vec::new()), screen.width(), screen.height()), None);
        // the right eye's picture only while the 3D shows
        let stereo = self.active.stereo != settings::Stereo3d::Off;
        let (top, bottom, right) = match &mut self.game {
            Some(game) => (
                shown(&mut game.system, Screen::Top),
                shown(&mut game.system, Screen::Bottom),
                stereo.then(|| shown_right(&mut game.system)).flatten(),
            ),
            None => (blank(Screen::Top), blank(Screen::Bottom), None),
        };
        let right = right.unwrap_or_else(|| blank(Screen::Top));
        let Some(backend) = &mut self.backend else { return };
        let (((top, top_width, top_height), top_gpu), ((bottom, bottom_width, bottom_height), bottom_gpu)) = (top, bottom);
        let ((right, right_width, right_height), right_gpu) = right;
        let result = backend.present(
            ScreenImage { width: top_width, height: top_height, pixels: &top, gpu: top_gpu },
            ScreenImage { width: bottom_width, height: bottom_height, pixels: &bottom, gpu: bottom_gpu },
            ScreenImage { width: right_width, height: right_height, pixels: &right, gpu: right_gpu },
            &overlay,
        );
        match result {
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
    }
}

/// what the multiplayer window shows of Download Play, the offers in the room and where the guest is
fn download_play_view(guest: &zakuro_core::download_play::Guest, members: &[zakuro_core::room::Member], library: &Library) -> menus::DlpView {
    use zakuro_core::download_play::Phase;
    let offers = guest
        .offers()
        .iter()
        .map(|heard| {
            let offer = &heard.offer;
            let smdh = library::Smdh::parse(&offer.smdh);
            let own = library.children.iter().any(|own| own.title_id == offer.child);
            let blocked = if offer.guests >= offer.most {
                Some("The host's game takes no more guests.".to_owned())
            } else if !offer.sends_child && !own {
                Some(
                    "The game to download is encrypted on the card, so either player needs a decrypted copy of it: \
                     decrypt the .cia in the card's Download Play partition with GodMode9 and put it in the games folder."
                        .to_owned(),
                )
            } else {
                None
            };
            menus::OfferView {
                child: offer.child,
                title: smdh.as_ref().map(|smdh| smdh.name.clone()).filter(|name| !name.is_empty()).unwrap_or_else(|| format!("{:016X}", offer.child)),
                host: members.iter().find(|member| member.mac == heard.host).map(|member| member.nickname.clone()).unwrap_or_default(),
                icon: smdh.map(|smdh| smdh.icon),
                guests: offer.guests,
                most: offer.most,
                blocked,
            }
        })
        .collect();
    let doing = guest.phase().map(|phase| match phase {
        Phase::Asking => ("Asking the host to join.".to_owned(), None),
        Phase::Waiting => ("Joined. The game downloads once the host starts it.".to_owned(), None),
        Phase::Receiving { got, total } => ("Downloading the game.".to_owned(), Some(*got as f32 / (*total).max(1) as f32)),
        Phase::Ready => ("Ready. Waiting for the host to start the game.".to_owned(), None),
        Phase::Begun { .. } => ("Starting the game.".to_owned(), None),
        Phase::Failed(why) => (why.clone(), None),
    });
    menus::DlpView { offers, doing }
}

/// a screen as the presenter takes it, straight from the GPU when it shares the renderer's device and the GPU drew
/// what the screen shows, otherwise its pixels
/// the date and time here, for a file's name
fn stamp() -> String {
    #[cfg(windows)]
    {
        #[repr(C)]
        #[derive(Default)]
        struct SystemTime([u16; 8]);
        unsafe extern "system" {
            fn GetLocalTime(time: *mut SystemTime);
        }
        let mut now = SystemTime::default();
        // safe bc it fills in the eight words it's given
        unsafe { GetLocalTime(&mut now) };
        let [year, month, _, day, hour, minute, second, milli] = now.0;
        format!("{year}-{month:02}-{day:02} {hour:02}.{minute:02}.{second:02}.{milli:03}")
    }
    #[cfg(not(windows))]
    format!("{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_millis()))
}

fn copy_all(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            copy_all(&entry.path(), &to.join(entry.file_name()))?;
        } else {
            std::fs::copy(entry.path(), to.join(entry.file_name()))?;
        }
    }
    Ok(())
}

/// which of a picture's parts go up in its first refresh or its second
fn parts_of(refresh: u32, pictures: u32) -> std::ops::Range<u32> {
    (refresh * pictures).div_ceil(2)..((refresh + 1) * pictures).div_ceil(2)
}

/// how long after the refresh starts a part goes up
fn part_at(part: u32, refresh: u32, pictures: u32) -> Duration {
    FRAME_TIME * (2 * part - refresh * pictures) / pictures
}

/// for the tests, saves the pictures in between and the game's own once a file asks for it
fn save_parts(system: &mut System, pictures: u32) {
    if std::fs::remove_file("partes.pedir").is_err() {
        return;
    }
    for part in 0..pictures {
        let between = (part + 1 < pictures).then_some(part as usize);
        if let Some((pixels, width, height)) = system.upright_screen(Screen::Top, between) {
            let _ = std::fs::write(format!("parte-{part}-{width}x{height}.rgba"), &pixels[..]);
        }
    }
}

/// how many pictures each of a game's own shows as
fn pictures(settings: &Settings) -> u32 {
    if settings.frame_interpolation { settings.pictures.clamp(2, 6) } else { 1 }
}

fn shown(system: &mut System, screen: Screen) -> (zakuro_core::Screen, Option<GpuScreen>) {
    if let Some(gpu) = system.gpu_screen(screen) {
        let scale = system.gpu.scale();
        return ((std::sync::Arc::new(Vec::new()), screen.width() * scale, screen.height() * scale), Some(gpu));
    }
    (system.read_screen_scaled(screen), None)
}

/// the top screen's picture for the right eye, like shown gives the screens, when the game draws in 3D
fn shown_right(system: &mut System) -> Option<(zakuro_core::Screen, Option<GpuScreen>)> {
    if let Some(gpu) = system.gpu_right_eye() {
        let scale = system.gpu.scale();
        return Some(((std::sync::Arc::new(Vec::new()), Screen::Top.width() * scale, Screen::Top.height() * scale), Some(gpu)));
    }
    system.read_right_eye_scaled().map(|screen| (screen, None))
}

/// keeps the renderer kind referenced even when a backend feature is off
const _: RendererKind = RendererKind::Software;

#[cfg(test)]
mod tests {
    use super::*;

    /// a frame only goes unshown while the game runs behind w/ a presenter that waits for the display, a few in a row at most
    #[test]
    fn frames_go_unshown_only_when_showing_would_wait() {
        assert!(skips_showing(true, true, true, 0));
        assert!(skips_showing(true, true, true, MAX_SKIPPED - 1));
        assert!(!skips_showing(true, true, true, MAX_SKIPPED), "a few in a row at most");
        assert!(!skips_showing(true, true, false, 0), "mailbox shows every frame");
        assert!(!skips_showing(true, false, true, 0), "on time");
        assert!(!skips_showing(false, true, true, 0), "paused");
    }
}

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

// BLUEORB_RECOMPLAUNCHER_V1
