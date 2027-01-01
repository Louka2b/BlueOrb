#![allow(dead_code, unused_imports)]
//! the library, the menu over a game and the settings, drawn w/ egui

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

use egui::{Align, Color32, Layout, RichText, Vec2};
use winit::keyboard::KeyCode;
use zakuro_core::services::keyboard::Request;

use crate::library::{Game, Library, ICON_SIZE};
use crate::recompile::{Job, Stage, Wanted};
use crate::gamepad::button_name;
use crate::settings::{
    game_key, CameraSource, Filter, GameSettings, Keys, Language, MicrophoneSource, Orientation, PadButtons, Renderer, Screens, Settings, Stereo3d, TopShape,
};

/// what the user asked for
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Play(PathBuf),
    /// recompile these games of the library, one after another
    Recompile(Vec<Wanted>),
    /// download a compiler, then recompile these games of the library w/ it
    DownloadCompiler(Vec<Wanted>),
    /// show the mods folder of the game w/ this program id
    Mods(u64),
    /// stop recompiling the game w/ this id, or waiting to
    CancelRecompile(u64),
    /// leave only the game recompiling now, none of those waiting
    CancelWaiting,
    ChooseFolder,
    ChooseBackground,
    /// pick the picture the cameras see
    ChooseCameraPicture,
    /// save the game's state to the chosen slot, or load it from there
    SaveState,
    LoadState,
    /// open a room and join it, join someone else's, or leave the one joined
    HostRoom,
    JoinRoom,
    LeaveRoom,
    /// take part in the Download Play offer at this place in the list, or leave the one taken part in
    DlpJoin(usize),
    DlpLeave,
    Rescan,
    Resume,
    Reset,
    Library,
    Fullscreen,
    /// copy what a report on the game needs
    CopyReport,
    Quit,
    /// the settings changed, to save and apply
    Settings,
    /// close the game's keyboard w/ this text and the button pressed
    Keyboard(String, usize),
    /// turn the running game's cheat at this index on or off
    Cheat(usize, bool),
    /// add a cheat, its name and its code, to the running game
    AddCheat(String, String),
    DeleteCheat(usize),
    /// read the running game's cheats from their file again
    ReloadCheats,
    /// show the cheats folder (no judgment)
    CheatsFolder,
    PickRomFile,
    PickUpdateFile,
    ClearUpdateFile,
    CleanResiduals,
    InstallToApplications,
    ToggleDualWindows,
    SetLayout(Screens),
    SetTopShape(TopShape),
    OpenMultiplayer,
    JoinLanRoom(String),
    SetInstallMode(crate::storage::InstallMode),
    OpenDataDir,
    // BLUEORB_COOP_ACTIONS_V2
    ToggleCoopPreview,
    ToggleTogether,
    SetCoopLeader(zakuro_core::room::Mac),
    // BLUEORB_UPDATER_UI_V1
    // BLUEORB_MULTI_NO_PAUSE_V1
    // BLUEORB_MAC_HINTS_V1
    TeleportToLeader,
    // BLUEORB_NATIVE_NPC_V1
    // BLUEORB_HOTKEYS_V1
    // BLUEORB_NO_MULTI_V1
    TeleportToPeer(zakuro_core::room::Mac),
    ToggleNativeNpcSync,
    ForceRecompileRom(PathBuf),
    LaunchWithoutRecompile(PathBuf),
    CheckUpdates,
    InstallUpdate,
    /// add a texture pack, from a folder or from a file, read the one in use again, show their folder
    AddTextures(bool),
    ReadTextures,
    TexturesFolder,
    /// save the game's own textures as it draws them, or stop
    SaveTextures(bool),
    /// copy the saves, and save a picture of the screens
    BackUp,
    Photo,
    Slot(u8),
}

#[derive(Default)]
pub struct Menus {
    /// the menu over a running game
    pub menu_open: bool,
    pub tab: u8,
    /// the cheats window, and the cheat being written in it
    pub cheats_open: bool,
    cheat_name: String,
    cheat_code: String,
    pub settings_open: bool,
    /// the game whose own settings are open, its id and its name
    pub game_settings: Option<(u64, String)>,
    /// the binding waiting for a key, by its place in Keys::all_mut
    pub rebinding: Option<usize>,
    /// the controller binding waiting for a button, by its place in PadButtons::all_mut
    pub rebinding_pad: Option<usize>,
    pub rebinding_hotkey: Option<usize>,
    /// something to tell the user, till they close it
    pub message: Option<String>,
    /// something to tell the user for a moment, over the game, and since when
    pub toast: Option<(String, std::time::Instant)>,
    /// the slot states get saved to and loaded from, 1 to 9
    pub slot: u8,
    /// the multiplayer window, and the password typed in it
    pub multiplayer_open: bool,
    pub room_password: String,
    // BLUEORB_DISCORD_UI_V1
    pub update_status: crate::updater::UpdateStatus,
    // BLUEORB_CONTROLLER_UI_V2
    pub discord_state: crate::discord::RpcConnectionState,
    pub settings_tab: u8,
    pub feedback_open: bool,
    pub feedback_copied_at: Option<std::time::Instant>,
    pub mods_open: bool,
    pub mods: crate::mods::ModsRuntime,
    pub install_loc_open: bool,
    pub install_loc_choice: u8,
    pub install_loc_custom: Option<PathBuf>,
    pub recompile_prompt: Option<(u64, PathBuf)>,
    pub connected_controllers: Vec<crate::controller_ui::ConnectedController>,
    pub controller_ui: crate::controller_ui::ControllerUiState,
    /// the icons of the games offered for Download Play
    dlp_icons: HashMap<u64, egui::TextureHandle>,
    /// a report on the game, to copy from the message it goes w/, and from no other
    pub report: Option<(String, String)>,
    /// what's being typed into the game's keyboard, and what it asked for
    typing: Option<(Request, String)>,
    /// the library's games to recompile once the player agrees to download a compiler for them
    pub compiler_offer: Option<Vec<Wanted>>,
    icons: HashMap<PathBuf, egui::TextureHandle>,
    background: Background,
}

/// the room the player is in, as the multiplayer window shows it
pub struct RoomView {
    pub name: String,
    /// each member's nickname and the game they play
    pub members: Vec<(String, String)>,
    /// the port of the room this program holds open, when it's its own
    pub port: Option<u16>,
    /// Download Play, while no game runs
    pub download_play: Option<DlpView>,
}

/// the Download Play offers in the room, and where the guest is
pub struct DlpView {
    pub offers: Vec<OfferView>,
    /// what the guest is doing, and how far along, while it takes part
    pub doing: Option<(String, Option<f32>)>,
}

pub struct OfferView {
    pub child: u64,
    pub title: String,
    pub host: String,
    /// RGBA, ICON_SIZE square
    pub icon: Option<Vec<u8>>,
    pub guests: u8,
    pub most: u8,
    /// why the player can't take part, when they can't
    pub blocked: Option<String>,
}

/// the picture behind the library, decoded away from the UI
#[derive(Default)]
struct Background {
    /// the file shown or being read
    path: Option<PathBuf>,
    texture: Option<egui::TextureHandle>,
    loading: Option<Receiver<Result<egui::ColorImage, String>>>,
}

/// the longest side a background gets kept at, bigger ones get scaled down
const BACKGROUND_SIDE: u32 = 2560;

impl Background {
    /// the texture for path, starting to read it when it changed, none till it's ready or when there's no picture
    fn get(&mut self, ctx: &egui::Context, path: Option<&Path>) -> Result<Option<&egui::TextureHandle>, String> {
        if self.path.as_deref() != path {
            self.path = path.map(Path::to_owned);
            self.texture = None;
            self.loading = path.map(|path| {
                let (send, receive) = channel();
                let path = path.to_owned();
                std::thread::spawn(move || {
                    let _ = send.send(decode(&path));
                });
                receive
            });
        }
        if let Some(receive) = &self.loading {
            match receive.try_recv() {
                Ok(image) => {
                    self.loading = None;
                    self.texture = Some(ctx.load_texture("library background", image?, egui::TextureOptions::LINEAR));
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint(),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.loading = None,
            }
        }
        Ok(self.texture.as_ref())
    }
}

fn decode(path: &Path) -> Result<egui::ColorImage, String> {
    let image = image::open(path).map_err(|error| format!("could not open {}, {error}", path.display()))?;
    let image = if image.width().max(image.height()) > BACKGROUND_SIDE {
        image.resize(BACKGROUND_SIDE, BACKGROUND_SIDE, image::imageops::FilterType::Triangle)
    } else {
        image
    };
    let rgba = image.to_rgba8();
    Ok(egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
}

/// the part of a picture that fills an area w/o stretching it, cutting off what sticks out on either side
fn cover(area: Vec2, picture: [usize; 2]) -> egui::Rect {
    let (width, height) = (picture[0].max(1) as f32, picture[1].max(1) as f32);
    let area_ratio = area.x / area.y.max(1.0);
    let picture_ratio = width / height;
    if area_ratio > picture_ratio {
        // wider area, the picture's top and bottom are cut
        let shown = picture_ratio / area_ratio;
        egui::Rect::from_min_max(egui::pos2(0.0, (1.0 - shown) / 2.0), egui::pos2(1.0, (1.0 + shown) / 2.0))
    } else {
        let shown = area_ratio / picture_ratio;
        egui::Rect::from_min_max(egui::pos2((1.0 - shown) / 2.0, 0.0), egui::pos2((1.0 + shown) / 2.0, 1.0))
    }
}

impl Menus {
    /// is something open that stops the game while it is
    pub fn over_game(&self) -> bool {
        self.menu_open || self.settings_open || self.game_settings.is_some()
    }

    /// Full-bleed Apple Dark Glass 8-game Nintendo 3DS Pokémon launcher.
    pub fn library(&mut self, ui: &mut egui::Ui, library: &Library, settings: &mut Settings, jobs: &[Job], waiting: &[Wanted]) -> Vec<Action> {
        // BLUEORB_LAUNCHER_UI_V3
        let mut actions = Vec::new();
        let _ = (
            self.background.get(ui.ctx(), None),
            idle(library.games.iter().map(Game::wanted), jobs, waiting),
        );

        let show_install_apps = can_install_to_applications();

        let ws_frame = egui::Frame::NONE
            .fill(Color32::from_rgb(12, 14, 20))
            .inner_margin(egui::Margin::ZERO);

        egui::CentralPanel::default().frame(ws_frame).show(ui, |ui| {
            let bg_tex = {
                let ocean_tex = self.icons.entry(PathBuf::from("__blueorb_ocean_bg__")).or_insert_with(|| {
                    let img = blueorb_load_ocean_scenery();
                    ui.ctx().load_texture("blueorb_ocean_bg", img, egui::TextureOptions::LINEAR)
                });
                Some((ocean_tex.id(), ocean_tex.size()))
            };

            let launcher_actions = crate::launcher_ui::draw_multi_pokemon_launcher(
                ui,
                bg_tex,
                library,
                &mut self.icons,
                settings,
                jobs,
                &self.update_status,
                &mut self.settings_open,
                &mut self.mods_open,
                &mut self.feedback_open,
                &mut self.game_settings,
                show_install_apps,
                &mut self.toast,
            );
            actions.extend(launcher_actions);

            // Feedback & Support modal
            crate::controller_ui::draw_feedback_modal(
                ui.ctx(),
                &mut self.feedback_open,
                &mut self.feedback_copied_at,
            );

            // Recompile prompt modal (after BlueOrb update)
            if let Some(recomp_act) = crate::controller_ui::draw_recompile_prompt_modal(
                ui.ctx(),
                &mut self.recompile_prompt,
                settings,
            ) {
                actions.push(recomp_act);
            }

            // First-launch Install Location modal (Portable / Default / Custom)
            if let Some(loc_act) = crate::controller_ui::draw_install_location_modal(
                ui.ctx(),
                &mut self.install_loc_open,
                &mut self.install_loc_choice,
                &mut self.install_loc_custom,
            ) {
                actions.push(loc_act);
            }

            // Per-game Mods modal (Installed + GameBanana API v11)
            let data_dir = crate::storage::active_data_dir().unwrap_or_else(|| std::path::PathBuf::from("BlueOrbData"));
            let active_tid = crate::launcher_ui::active_selected_title(settings);
            let active_spec = crate::launcher_ui::spec_for_title(active_tid);
            crate::controller_ui::draw_mods_modal(
                ui.ctx(),
                &mut self.mods_open,
                &mut self.mods,
                &data_dir,
                active_spec.title_id,
                active_spec.full_name,
                active_spec.gamebanana_id,
            );
        });
        actions
    }

    /// BLUEORB_WIDE_CONSOLE_MENU: Clean native desktop pause overlay (English by default)
    #[allow(clippy::too_many_arguments)]
    pub fn game(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        program_id: Option<u64>,
        fps: Option<f32>,
        recompiled: bool,
        fast: bool,
        jobs: &[Job],
        waiting: usize,
        saved: Option<&str>,
        settings: &mut Settings,
        cheats: Option<&[(String, bool, String, bool)]>,
        active_layout: Screens,
        active_top_shape: TopShape,
    ) -> Vec<Action> {
        let mut actions = Vec::new();
        let before_settings = settings.clone();
        let ctx = ui.ctx().clone();

        let hud_frame = || {
            egui::Frame::NONE
                .fill(crate::controller_ui::GLASS_FILL)
                .stroke(egui::Stroke::new(1.0, crate::controller_ui::GLASS_BORDER))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(10, 5))
        };

        if let Some((text, since)) = &self.toast {
            if since.elapsed() < std::time::Duration::from_millis(2200) {
                egui::Area::new(egui::Id::new("toast"))
                    .order(egui::Order::Foreground)
                    .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, 12.0))
                    .interactable(false)
                    .show(&ctx, |ui| {
                        hud_frame().show(ui, |ui| {
                            ui.add(egui::Label::new(RichText::new(text).size(12.5).color(crate::controller_ui::TEXT_PRIMARY)).wrap_mode(egui::TextWrapMode::Extend));
                        });
                    });
                ctx.request_repaint();
            } else {
                self.toast = None;
            }
        }
        if fast && !self.menu_open {
            egui::Area::new(egui::Id::new("fast forward"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::RIGHT_TOP, Vec2::new(-10.0, 10.0))
                .interactable(false)
                .show(&ctx, |ui| {
                    hud_frame().show(ui, |ui| {
                        ui.label(RichText::new("Acelerado").size(12.0).monospace().color(crate::controller_ui::ACCENT_CYAN));
                    });
                });
        }
        if let Some(fps) = fps.filter(|_| !self.menu_open) {
            egui::Area::new(egui::Id::new("fps"))
                .order(egui::Order::Foreground)
                .fixed_pos(egui::pos2(10.0, 10.0))
                .interactable(false)
                .show(&ctx, |ui| {
                    hud_frame().show(ui, |ui| {
                        ui.label(RichText::new(format!("{fps:.0} FPS")).size(12.0).monospace().color(crate::controller_ui::TEXT_PRIMARY));
                    });
                });
        }
        if !self.menu_open {
            return actions;
        }

        let full = ctx.content_rect();
        egui::Area::new(egui::Id::new("pause_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(full.min)
            .interactable(true)
            .show(&ctx, |ui| {
                let (r, _) = ui.allocate_exact_size(full.size(), egui::Sense::click());
                ui.painter().rect_filled(r, egui::CornerRadius::ZERO, crate::controller_ui::SCRIM);
            });

        let panel_w = (full.width() - 36.0).clamp(360.0, 960.0);
        let panel_h = (full.height() - 32.0).clamp(280.0, 660.0);
        egui::Area::new(egui::Id::new("blueorb_pause_sheet"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(&ctx, |ui| {
                ui.set_min_size(Vec2::new(panel_w, panel_h));
                ui.set_max_size(Vec2::new(panel_w, panel_h));
                let sheet_rect = egui::Rect::from_min_size(ui.max_rect().min, Vec2::new(panel_w, panel_h));
                crate::controller_ui::paint_sapphire_backdrop(ui.painter(), sheet_rect, 10);

                egui::Frame::NONE.inner_margin(egui::Margin { left: 20, right: 20, top: 13, bottom: 16 }).show(ui, |ui| {
                    let inner_w = (panel_w - 40.0).max(300.0);
                    ui.set_min_width(inner_w);
                    ui.set_max_width(inner_w);

                    // ORAS Header Bar
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(name).size(17.5).strong().color(Color32::WHITE));
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(if recompiled { "NATIVE AOT" } else { "INTERPRETER" })
                                .size(10.5)
                                .monospace()
                                .color(Color32::from_rgb(196, 224, 255)),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if crate::controller_ui::primary_button(ui, 88.0, 30.0, "Resume") {
                                actions.push(Action::Resume);
                            }
                            ui.add_space(8.0);
                            if crate::controller_ui::secondary_button(ui, 84.0, 30.0, "Feedback", true) {
                                self.feedback_open = true;
                            }
                            ui.add_space(8.0);
                            let count = self.connected_controllers.len();
                            let status = if count == 0 { "Generic Pad".to_owned() } else { format!("{count} Connected") };
                            ui.label(RichText::new(status).size(11.5).color(Color32::from_rgb(208, 228, 250)));
                        });
                    });
                    ui.add_space(20.0);
                    let tabs = [(0u8, "Game"), (1, "Video"), (2, "Audio"), (3, "Controllers"), (4, "Cheats"), (5, "General")];
                    if let Some(t) = crate::controller_ui::segmented_pill(ui, inner_w, 32.0, self.tab, &tabs, "pause_nav_tabs") {
                        self.tab = t;
                    }
                    ui.add_space(14.0);

                    let scroll_h = (panel_h - 116.0).max(160.0);
                    let mut effective = settings.for_game(program_id);
                    let before_effective = effective.clone();
                    egui::ScrollArea::vertical()
                        .id_salt("blueorb_pause_scroll")
                        .max_height(scroll_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let body_w = (ui.available_width() - 8.0).max(280.0);
                            match self.tab {
                                0 => crate::controller_ui::draw_game_pause_tab(
                                    ui,
                                    body_w,
                                    program_id,
                                    jobs,
                                    waiting,
                                    saved,
                                    &mut self.slot,
                                    cheats,
                                    active_layout,
                                    active_top_shape,
                                    &mut actions,
                                ),
                                1 => crate::controller_ui::draw_video_tab(
                                    ui,
                                    body_w,
                                    &mut effective,
                                    active_layout,
                                    active_top_shape,
                                    true,
                                    cheats,
                                    &mut actions,
                                ),
                                2 => crate::controller_ui::draw_audio_tab(ui, body_w, &mut effective),
                                3 => crate::controller_ui::draw_controllers_tab(
                                    ui,
                                    body_w,
                                    &self.connected_controllers,
                                    &mut self.controller_ui,
                                    &mut effective,
                                    &mut self.rebinding,
                                    &mut self.rebinding_pad,
                                    &mut self.rebinding_hotkey,
                                    key_name,
                                ),
                                4 => {
                                    self.cheats_open = false;
                                    crate::controller_ui::draw_cheats_tab(
                                        ui,
                                        body_w,
                                        cheats,
                                        &mut self.cheat_name,
                                        &mut self.cheat_code,
                                        &mut actions,
                                    );
                                }
                                _ => crate::controller_ui::draw_general_tab(
                                    ui,
                                    body_w,
                                    &mut effective,
                                    &self.update_status,
                                    self.discord_state,
                                    &mut actions,
                                ),
                            }
                            ui.add_space(8.0);
                        });

                    if effective != before_effective {
                        if let Some(pid) = program_id {
                            // Save per-game video/language/engine overrides strictly to this title's profile
                            let own = settings.per_game.entry(game_key(pid)).or_default();
                            if effective.resolution != before_effective.resolution {
                                own.resolution = Some(effective.resolution);
                            }
                            if effective.hardware_rasterizer != before_effective.hardware_rasterizer {
                                own.hardware_rasterizer = Some(effective.hardware_rasterizer);
                            }
                            if effective.texture_packs != before_effective.texture_packs {
                                own.texture_packs = Some(effective.texture_packs);
                            }
                            if effective.frame_interpolation != before_effective.frame_interpolation {
                                own.frame_interpolation = Some(effective.frame_interpolation);
                            }
                            if effective.fast_forward_speed != before_effective.fast_forward_speed {
                                own.fast_forward_speed = Some(effective.fast_forward_speed);
                            }
                            if effective.scale != before_effective.scale {
                                own.scale = Some(effective.scale);
                            }
                            if effective.layout != before_effective.layout {
                                own.layout = Some(effective.layout);
                            }
                            if effective.orientation != before_effective.orientation {
                                own.orientation = Some(effective.orientation);
                            }
                            if effective.filter != before_effective.filter {
                                own.filter = Some(effective.filter);
                            }
                            if effective.integer_scale != before_effective.integer_scale {
                                own.integer_scale = Some(effective.integer_scale);
                            }
                            if effective.top_shape != before_effective.top_shape {
                                own.top_shape = Some(effective.top_shape);
                            }
                            if effective.stereo != before_effective.stereo {
                                own.stereo = Some(effective.stereo);
                            }
                            if effective.depth_3d != before_effective.depth_3d {
                                own.depth_3d = Some(effective.depth_3d);
                            }
                            if effective.language != before_effective.language {
                                own.language = Some(effective.language);
                            }
                            if effective.recompiled != before_effective.recompiled {
                                own.recompiled = Some(effective.recompiled);
                            }
                        }
                        // Propagate shared hardware/UI settings back to global settings
                        settings.renderer = effective.renderer;
                        settings.swap_eyes = effective.swap_eyes;
                        settings.volume = effective.volume;
                        settings.mute = effective.mute;
                        settings.show_fps = effective.show_fps;
                        settings.camera = effective.camera;
                        settings.camera_picture = effective.camera_picture;
                        settings.microphone = effective.microphone;
                        settings.keys = effective.keys;
                        settings.pad = effective.pad;
                        settings.hotkeys = effective.hotkeys;
                        settings.stick_deadzone = effective.stick_deadzone;
                        settings.vibration_enabled = effective.vibration_enabled;
                        settings.vibration_intensity = effective.vibration_intensity;
                        settings.glyph_style = effective.glyph_style;
                        settings.controller_profile = effective.controller_profile;
                        settings.controller_model_override = effective.controller_model_override;
                        settings.active_controller_id = effective.active_controller_id;
                        settings.auto_update = effective.auto_update;
                        settings.discord_rpc = effective.discord_rpc;
                        settings.discord_client_id = effective.discord_client_id;
                        settings.oras_include_omega_ruby = effective.oras_include_omega_ruby;
                        settings.oras_level_trade_evos = effective.oras_level_trade_evos;
                        actions.push(Action::Settings);
                    }
                });
            });

        let _ = before_settings;
        crate::controller_ui::draw_feedback_modal(&ctx, &mut self.feedback_open, &mut self.feedback_copied_at);
        let data_dir = crate::storage::active_data_dir().unwrap_or_else(|| std::path::PathBuf::from("BlueOrbData"));
        let active_tid = program_id.unwrap_or_else(|| crate::launcher_ui::active_selected_title(settings));
        let active_spec = crate::launcher_ui::spec_for_title(active_tid);
        crate::controller_ui::draw_mods_modal(
            &ctx,
            &mut self.mods_open,
            &mut self.mods,
            &data_dir,
            active_tid,
            active_spec.full_name,
            active_spec.gamebanana_id,
        );
        actions
    }

    /// the cheats window over a game, when open, its cheats by name, if each is on, and their notes
    pub fn cheats(&mut self, ctx: &egui::Context, cheats: &[(String, bool, String, bool)]) -> Vec<Action> {
        let mut actions = Vec::new();
        let mut open = self.cheats_open;
        egui::Window::new("Cheats").open(&mut open).default_width(380.0).show(ctx, |ui| {
            let mut checkbox = |ui: &mut egui::Ui, index: usize, name: &str, enabled: bool, notes: &str| {
                let mut on = enabled;
                let mut response = ui.checkbox(&mut on, name);
                if !notes.is_empty() {
                    response = response.on_hover_text(notes);
                }
                if response.changed() {
                    actions.push(Action::Cheat(index, on));
                }
            };
            // Zakuro's own, tested on this build of the game
            if cheats.iter().any(|cheat| cheat.3) {
                ui.label(RichText::new("Enhancements").strong());
                for (index, (name, enabled, notes, _)) in cheats.iter().enumerate().filter(|(_, cheat)| cheat.3) {
                    checkbox(ui, index, name, *enabled, "");
                    // what it does to the game and who made it, in sight b4 it gets turned on
                    ui.indent(index, |ui| ui.label(RichText::new(notes).weak().small()));
                }
                ui.separator();
            }
            if !cheats.iter().any(|cheat| !cheat.3) {
                ui.label(RichText::new("No cheats yet. Add one below, or put the cheat file Citra or Azahar has for this game in the cheats folder.").weak());
            }
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                for (index, (name, enabled, notes, _)) in cheats.iter().enumerate().filter(|(_, cheat)| !cheat.3) {
                    checkbox(ui, index, name, *enabled, notes);
                }
            });
            ui.separator();
            ui.label("Add a cheat");
            ui.add(egui::TextEdit::singleline(&mut self.cheat_name).hint_text("Name"));
            ui.add(egui::TextEdit::multiline(&mut self.cheat_code).hint_text("00000000 00000000").desired_rows(4).font(egui::TextStyle::Monospace));
            ui.horizontal(|ui| {
                if ui.button("Add").clicked() && !self.cheat_code.trim().is_empty() {
                    actions.push(Action::AddCheat(std::mem::take(&mut self.cheat_name), std::mem::take(&mut self.cheat_code)));
                }
                if ui.button("Reload").on_hover_text("Read the cheats again from their file, after changing it.").clicked() {
                    actions.push(Action::ReloadCheats);
                }
                if ui.button("Open the cheats folder").clicked() {
                    actions.push(Action::CheatsFolder);
                }
            });
        });
        self.cheats_open = open;
        actions
    }

    /// the multiplayer window, when open, the room the player's in, or joining one and opening one
    pub fn multiplayer(&mut self, ctx: &egui::Context, settings: &mut Settings, room: Option<&RoomView>) -> Vec<Action> {
        let mut actions = Vec::new();
        let before = settings.clone();
        let mut open = self.multiplayer_open;
        egui::Window::new("Multiplayer").open(&mut open).default_width(380.0).show(ctx, |ui| {
            ui.label(
                RichText::new("Local wireless play with others goes through a room, which one of you opens and the others join over the network.")
                    .weak(),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Nickname");
                ui.add(egui::TextEdit::singleline(&mut settings.nickname).char_limit(10).hint_text("Player"))
                    .on_hover_text("The name others see, and the console's own, which games show. It changes with the next game started.");
            });
            ui.separator();
            match room {
                Some(room) => {
                    ui.label(RichText::new(format!("In the room {}", room.name)).strong());
                    if let Some(port) = room.port {
                        ui.label(format!("Open on port {port}. Others join with this computer's address and that port. Over the internet the router has to let that port through."));
                    }
                    ui.add_space(4.0);
                    for (nickname, game) in &room.members {
                        match game.is_empty() {
                            true => ui.label(nickname),
                            false => ui.label(format!("{nickname}, playing {game}")),
                        };
                    }
                    ui.add_space(4.0);
                    let leave = if room.port.is_some() { "Close the room" } else { "Leave the room" };
                    if ui.button(leave).clicked() {
                        actions.push(Action::LeaveRoom);
                    }
                    if let Some(download_play) = &room.download_play {
                        ui.separator();
                        ui.label(RichText::new("Download Play").strong());
                        match &download_play.doing {
                            Some((doing, progress)) => {
                                ui.label(doing);
                                if let Some(progress) = progress {
                                    ui.add(egui::ProgressBar::new(*progress).show_percentage());
                                }
                                if ui.button("Leave").clicked() {
                                    actions.push(Action::DlpLeave);
                                }
                            }
                            None if download_play.offers.is_empty() => {
                                ui.label(RichText::new("No one in the room offers a game to download. A game offers one from its own Download Play menu.").weak());
                            }
                            None => {
                                for (index, offer) in download_play.offers.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        if let Some(pixels) = &offer.icon {
                                            let texture = self.dlp_icons.entry(offer.child).or_insert_with(|| {
                                                let image = egui::ColorImage::from_rgba_unmultiplied([ICON_SIZE, ICON_SIZE], pixels);
                                                ui.ctx().load_texture(format!("download play {:016X}", offer.child), image, egui::TextureOptions::LINEAR)
                                            });
                                            ui.add(egui::Image::new(&*texture).fit_to_exact_size(Vec2::splat(32.0)));
                                        }
                                        ui.vertical(|ui| {
                                            ui.label(RichText::new(&offer.title).strong());
                                            ui.label(RichText::new(format!("from {}, {} of {} joined", offer.host, offer.guests, offer.most)).weak());
                                        });
                                        if ui.add_enabled(offer.blocked.is_none(), egui::Button::new("Join")).clicked() {
                                            actions.push(Action::DlpJoin(index));
                                        }
                                    });
                                    if let Some(why) = &offer.blocked {
                                        ui.label(RichText::new(why).weak());
                                    }
                                }
                            }
                        }
                    }
                }
                None => {
                    ui.label(RichText::new("Join a room").strong());
                    ui.horizontal(|ui| {
                        ui.label("Address");
                        ui.add(egui::TextEdit::singleline(&mut settings.room_address).hint_text("192.168.0.10:24873"));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Password");
                        ui.add(egui::TextEdit::singleline(&mut self.room_password).password(true).hint_text("none"));
                    });
                    if ui.add_enabled(!settings.room_address.trim().is_empty(), egui::Button::new("Join")).clicked() {
                        actions.push(Action::JoinRoom);
                    }
                    ui.separator();
                    ui.label(RichText::new("Open a room").strong());
                    ui.horizontal(|ui| {
                        ui.label("Name");
                        ui.add(egui::TextEdit::singleline(&mut settings.room_name).hint_text("Zakuro"));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Port");
                        ui.add(egui::DragValue::new(&mut settings.room_port).range(1024..=65535));
                    });
                    ui.label(RichText::new("The password above, when there is one, is the room's.").weak());
                    if ui.button("Open").clicked() {
                        actions.push(Action::HostRoom);
                    }
                }
            }
        });
        self.multiplayer_open = open;
        if *settings != before {
            actions.push(Action::Settings);
        }
        actions
    }

    /// the settings window, when open, own says the running game has settings of its own, which go over these
    pub fn settings(&mut self, ctx: &egui::Context, settings: &mut Settings, own: bool) -> Vec<Action> {
        let mut actions = Vec::new();
        if !self.settings_open {
            return actions;
        }
        let before = settings.clone();
        let mut close_requested = false;
        let screen = ctx.content_rect();
        let win_w = (screen.width() - 28.0).clamp(320.0, 960.0);
        let win_h = (screen.height() - 24.0).clamp(240.0, 640.0);

        egui::Area::new(egui::Id::new("settings_scrim"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .interactable(true)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(r, egui::CornerRadius::ZERO, crate::controller_ui::SCRIM);
                if resp.clicked() && self.rebinding.is_none() && self.rebinding_pad.is_none() && self.rebinding_hotkey.is_none() {
                    close_requested = true;
                }
            });

        egui::Area::new(egui::Id::new("settings"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_min_size(Vec2::new(win_w, win_h));
                ui.set_max_size(Vec2::new(win_w, win_h));
                let panel_rect = egui::Rect::from_min_size(ui.max_rect().min, Vec2::new(win_w, win_h));
                crate::controller_ui::paint_sapphire_backdrop(ui.painter(), panel_rect, 10);

                egui::Frame::NONE.inner_margin(egui::Margin { left: 18, right: 18, top: 12, bottom: 16 }).show(ui, |ui| {
                    let inner_w = (win_w - 36.0).max(280.0);
                    ui.set_min_width(inner_w);
                    ui.set_max_width(inner_w);

                    // Launcher App Settings Navigation Bar (App & Artwork + Controllers; in-game settings are per-game!)
                    if self.settings_tab != 0 && self.settings_tab != 3 {
                        self.settings_tab = 0;
                    }
                    let fr = settings.app_language == 1;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(if fr { "Paramètres BlueOrb" } else { "App Settings" })
                                .size(18.5)
                                .strong()
                                .color(Color32::WHITE),
                        );
                        ui.add_space(14.0);
                        let tabs = [
                            (0u8, if fr { "App & Jaquettes" } else { "App & Artwork" }),
                            (3u8, if fr { "Manettes" } else { "Controllers" }),
                        ];
                        let pill_w = (inner_w - 280.0).clamp(200.0, 320.0);
                        if let Some(t) = crate::controller_ui::segmented_pill(ui, pill_w, 32.0, self.settings_tab, &tabs, "top_settings_tabs") {
                            self.settings_tab = t;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if crate::controller_ui::secondary_button(ui, 72.0, 30.0, if fr { "Fermer" } else { "Done" }, true) {
                                close_requested = true;
                            }
                            ui.add_space(10.0);
                            let count = self.connected_controllers.len();
                            let status = if count == 0 { "Generic Pad".to_owned() } else { format!("{count} Connected") };
                            ui.label(RichText::new(status).size(11.5).color(Color32::from_rgb(208, 228, 250)));
                        });
                    });
                    if own {
                        ui.add_space(4.0);
                        ui.label(RichText::new("Per-game overrides are active for the running title.").size(11.5).color(crate::controller_ui::TEXT_SECONDARY));
                    }
                    ui.add_space(20.0);

                    let scroll_h = (win_h - 86.0).max(120.0);
                    egui::ScrollArea::vertical()
                        .id_salt("blueorb_settings_scroll")
                        .max_height(scroll_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let width = (ui.available_width() - 8.0).max(260.0);
                            match self.settings_tab {
                                0 => crate::controller_ui::draw_app_settings_tab(
                                    ui,
                                    width,
                                    settings,
                                    &self.update_status,
                                    self.discord_state,
                                    &mut actions,
                                ),
                                1 => crate::controller_ui::draw_video_tab(
                                    ui,
                                    width,
                                    settings,
                                    settings.layout,
                                    settings.top_shape,
                                    false,
                                    None,
                                    &mut actions,
                                ),
                                2 => crate::controller_ui::draw_audio_tab(ui, width, settings),
                                _ => crate::controller_ui::draw_controllers_tab(
                                    ui,
                                    width,
                                    &self.connected_controllers,
                                    &mut self.controller_ui,
                                    settings,
                                    &mut self.rebinding,
                                    &mut self.rebinding_pad,
                                    &mut self.rebinding_hotkey,
                                    key_name,
                                ),
                            }
                            ui.add_space(6.0);
                        });
                });
            });
        self.settings_open = !close_requested;
        if !self.settings_open {
            self.rebinding = None;
            self.rebinding_pad = None;
            self.rebinding_hotkey = None;
        }
        if *settings != before {
            // Keep Alpha Sapphire & Omega Ruby per-game overrides in sync when user changes main Settings
            for pid in [crate::rom_mods::AS_TITLE_ID, crate::rom_mods::OR_TITLE_ID] {
                if let Some(own) = settings.per_game.get_mut(&game_key(pid)) {
                    if settings.resolution != before.resolution && own.resolution.is_some() {
                        own.resolution = Some(settings.resolution);
                    }
                    if settings.language != before.language {
                        own.language = Some(settings.language);
                    }
                    if settings.frame_interpolation != before.frame_interpolation && own.frame_interpolation.is_some() {
                        own.frame_interpolation = Some(settings.frame_interpolation);
                    }
                    if settings.fast_forward_speed != before.fast_forward_speed && own.fast_forward_speed.is_some() {
                        own.fast_forward_speed = Some(settings.fast_forward_speed);
                    }
                    if settings.scale != before.scale && own.scale.is_some() {
                        own.scale = Some(settings.scale);
                    }
                    if settings.filter != before.filter && own.filter.is_some() {
                        own.filter = Some(settings.filter);
                    }
                    if settings.integer_scale != before.integer_scale && own.integer_scale.is_some() {
                        own.integer_scale = Some(settings.integer_scale);
                    }
                    if settings.hardware_rasterizer != before.hardware_rasterizer && own.hardware_rasterizer.is_some() {
                        own.hardware_rasterizer = Some(settings.hardware_rasterizer);
                    }
                    if settings.texture_packs != before.texture_packs && own.texture_packs.is_some() {
                        own.texture_packs = Some(settings.texture_packs);
                    }
                }
            }
            actions.push(Action::Settings);
        }
        actions
    }

    /// the window of what a game has of its own, when open
    pub fn game_settings(&mut self, ctx: &egui::Context, settings: &mut Settings) -> Vec<Action> {
        let mut actions = Vec::new();
        let Some((program_id, name)) = self.game_settings.clone() else { return actions };
        let key = game_key(program_id);
        let mut game = settings.per_game.get(&key).cloned().unwrap_or_default();
        let before = game.clone();
        let general: &Settings = settings;
        let mut open = true;
        let room = ctx.content_rect().height() - 16.0;
        egui::Window::new(format!("Settings for {name}"))
            .id(egui::Id::new("game settings"))
            .open(&mut open)
            .vscroll(true)
            .default_size([420.0, room.min(540.0)])
            .max_height(room)
            .show(ctx, |ui| {
                ui.label(RichText::new("Tick what this game is to have of its own. The rest follows the general settings.").weak());
                ui.separator();
                ui.heading("Graphics");
                own(ui, &mut game.hardware_rasterizer, &general.hardware_rasterizer, rasterizer);
                own(ui, &mut game.resolution, &general.resolution, resolution);
                own(ui, &mut game.texture_packs, &general.texture_packs, texture_packs);
                own(ui, &mut game.frame_interpolation, &general.frame_interpolation, interpolation);
                own(ui, &mut game.scale, &general.scale, window_scale);
                own(ui, &mut game.layout, &general.layout, screens);
                own(ui, &mut game.orientation, &general.orientation, rotation);
                own(ui, &mut game.filter, &general.filter, filter);
                own(ui, &mut game.integer_scale, &general.integer_scale, integer_scale);
                own(ui, &mut game.top_shape, &general.top_shape, top_shape);
                own(ui, &mut game.stereo, &general.stereo, stereo_3d);
                own(ui, &mut game.depth_3d, &general.depth_3d, depth_3d);
                ui.separator();
                ui.heading("Emulation");
                own(ui, &mut game.language, &general.language, language);
                own(ui, &mut game.recompiled, &general.recompiled, code);
                ui.separator();
                ui.label(RichText::new("Where the 3D is drawn, its resolution, the texture packs, the language and what runs the code change the next time the game starts, or with Reset.").weak());
                if ui.add_enabled(game != GameSettings::default(), egui::Button::new("Follow the general settings in everything")).clicked() {
                    game = GameSettings::default();
                }
            });
        if !open {
            self.game_settings = None;
        }
        if game != before {
            match game == GameSettings::default() {
                true => drop(settings.per_game.remove(&key)),
                false => drop(settings.per_game.insert(key, game)),
            }
            actions.push(Action::Settings);
        }
        actions
    }

    /// a message box, when there's something to tell
    /// the keyboard a game opened to get text typed in, it waits till a button closes it
    pub fn keyboard(&mut self, ctx: &egui::Context, request: &Request) -> Option<Action> {
        let fresh = self.typing.as_ref().is_none_or(|(asked, _)| asked != request);
        if fresh {
            self.typing = Some((request.clone(), request.text.clone()));
        }
        let (_, text) = self.typing.as_mut()?;
        let confirm = request.buttons.len() - 1;
        let mut action = None;
        egui::Window::new("Keyboard")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                let field = ui.add(
                    egui::TextEdit::singleline(text)
                        .hint_text(&request.hint)
                        .char_limit(request.max_length)
                        .desired_width(260.0),
                );
                if fresh {
                    field.request_focus();
                }
                let valid = request.accepts(text);
                ui.horizontal(|ui| {
                    for (button, label) in request.buttons.iter().enumerate() {
                        if ui.add_enabled(button != confirm || valid, egui::Button::new(label)).clicked() {
                            action = Some(Action::Keyboard(text.clone(), button));
                        }
                    }
                });
                // enter confirms, when the text will do
                if valid && field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                    action = Some(Action::Keyboard(text.clone(), confirm));
                }
            });
        if action.is_some() {
            self.typing = None;
        }
        action
    }

    /// asks whether to download a compiler, since there's none to recompile w/
    pub fn compiler_offer(&mut self, ctx: &egui::Context) -> Option<Action> {
        let games = self.compiler_offer.clone()?;
        let size = crate::zig::download_size().map_or_else(String::new, |size| format!(", {} MB to download and around 400 MB once unpacked", size / 1_000_000));
        let mut action = None;
        egui::Window::new("Recompile")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(format!(
                    "Recompiling needs a C compiler, and Zakuro didn't find one on this computer. It can download Zig, a compiler that needs no installing, into its own folder{size}."
                ));
                ui.horizontal(|ui| {
                    if ui.button("Download it and recompile").clicked() {
                        action = Some(Action::DownloadCompiler(games));
                        self.compiler_offer = None;
                    }
                    if ui.button("Not now").clicked() {
                        self.compiler_offer = None;
                    }
                });
            });
        action
    }

    pub fn message(&mut self, ctx: &egui::Context) {
        let Some(text) = self.message.clone() else { return };
        // a line of recompiles that all fail makes it long, and it scrolls to keep the OK that closes it on the screen
        let room = (ctx.content_rect().height() - 120.0).max(60.0);
        egui::Window::new("Zakuro")
            .id(egui::Id::new("message"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().max_height(room).show(ui, |ui| ui.label(text.as_str()));
                ui.horizontal(|ui| {
                    if let Some((_, report)) = self.report.as_ref().filter(|(about, _)| *about == text) {
                        if ui.button("Copy info for a report").clicked() {
                            ui.ctx().copy_text(report.clone());
                        }
                    }
                    if ui.button("OK").clicked() {
                        self.message = None;
                        self.report = None;
                    }
                });
            });
    }
}

/// a row of a game's own settings
/// ticked, the game has a value of its own, starting from the general one
/// unticked, it follows the general one, which shows greyed out
fn own<T: Clone>(ui: &mut egui::Ui, own: &mut Option<T>, general: &T, row: impl FnOnce(&mut egui::Ui, &mut T)) {
    ui.horizontal(|ui| {
        let mut ticked = own.is_some();
        if ui.checkbox(&mut ticked, "").on_hover_text("This game's own, rather than the general setting.").changed() {
            *own = ticked.then(|| general.clone());
        }
        let mut value = own.clone().unwrap_or_else(|| general.clone());
        ui.add_enabled_ui(ticked, |ui| row(ui, &mut value));
        if ticked {
            *own = Some(value);
        }
    });
}

fn rasterizer(ui: &mut egui::Ui, value: &mut bool) {
    ui.checkbox(value, "Draw the 3D on the GPU");
}

fn resolution(ui: &mut egui::Ui, value: &mut u32) {
    ui.add(egui::Slider::new(value, 1..=8).text("Resolution").suffix("x"))
        .on_hover_text("How many times the console's resolution the 3D is drawn at. Past what the window shows, the extra pixels smooth the edges, at a cost to the GPU that grows fast.");
}

fn texture_packs(ui: &mut egui::Ui, value: &mut bool) {
    ui.checkbox(value, "Texture packs")
        .on_hover_text("Draw a game's texture pack, made for Citra or Azahar, put in the textures folder of the game's mods folder.");
}

fn interpolation(ui: &mut egui::Ui, value: &mut bool) {
    ui.checkbox(value, "Frame interpolation")
        .on_hover_text("A game at 30 frames a second gets a picture drawn in between each two of its own, with everything halfway between where it was in both, so it moves at 60. The screens show a 60th of a second late. It takes the 3D drawn on the GPU and the Vulkan presenter.");
}

fn window_scale(ui: &mut egui::Ui, value: &mut u32) {
    ui.add(egui::Slider::new(value, 1..=6).text("Window scale"));
}

fn screens(ui: &mut egui::Ui, value: &mut Screens) {
    egui::ComboBox::from_label("Screens").selected_text(value.name()).show_ui(ui, |ui| {
        for layout in Screens::ALL {
            ui.selectable_value(value, layout, layout.name());
        }
    });
}

fn rotation(ui: &mut egui::Ui, value: &mut Orientation) {
    egui::ComboBox::from_label("Rotation").selected_text(value.name()).show_ui(ui, |ui| {
        for orientation in Orientation::ALL {
            ui.selectable_value(value, orientation, orientation.name());
        }
    });
}

fn filter(ui: &mut egui::Ui, value: &mut Filter) {
    egui::ComboBox::from_label("Filter")
        .selected_text(value.name())
        .show_ui(ui, |ui| {
            for filter in Filter::ALL {
                ui.selectable_value(value, filter, filter.name());
            }
        })
        .response
        .on_hover_text("How the screens' pixels look scaled up: smooth, sharp with soft edges, or plain squares.");
}

fn integer_scale(ui: &mut egui::Ui, value: &mut bool) {
    ui.checkbox(value, "Scale by whole numbers only").on_hover_text("Every pixel gets the same size, with a border around the screens.");
}

fn top_shape(ui: &mut egui::Ui, value: &mut TopShape) {
    egui::ComboBox::from_label("Top screen shape")
        .selected_text(value.name())
        .show_ui(ui, |ui| {
            for shape in TopShape::ALL {
                ui.selectable_value(value, shape, shape.name());
            }
        })
        .response
        .on_hover_text("Shows the top screen wider than the console's. Games still draw it at the console's shape, so only turn this on with a widescreen code for the game, which draws a wider scene to match.");
}

fn stereo_3d(ui: &mut egui::Ui, value: &mut Stereo3d) {
    egui::ComboBox::from_label("3D")
        .selected_text(value.name())
        .show_ui(ui, |ui| {
            for stereo in Stereo3d::ALL {
                ui.selectable_value(value, stereo, stereo.name());
            }
        })
        .response
        .on_hover_text("The top screen in 3D, for games that draw it: red and cyan for glasses of those colors, side by side for 3D TVs and headsets, alternate rows for passive 3D monitors. Off, games draw flat, as with the console's 3D slider down.");
}

fn depth_3d(ui: &mut egui::Ui, value: &mut u32) {
    ui.add(egui::Slider::new(value, 0..=100).text("Depth").suffix("%")).on_hover_text("The console's 3D slider, how deep games draw the 3D.");
}

fn language(ui: &mut egui::Ui, value: &mut Language) {
    egui::ComboBox::from_label("Language")
        .selected_text(value.name())
        .show_ui(ui, |ui| {
            for language in Language::ALL {
                ui.selectable_value(value, language, language.name());
            }
        })
        .response
        .on_hover_text("The console's system language, which titles pick their localised text and files by. It changes with the next game started, or Reset.");
}

/// what runs the game's code
fn code(ui: &mut egui::Ui, recompiled: &mut bool) {
    ui.radio_value(recompiled, true, "Recompiled code when there is some");
    ui.radio_value(recompiled, false, "Interpreter only");
}

/// a line a GameOverlay keeps over the game, in the bottom right corner
pub fn corner(ctx: &egui::Context, text: &str) {
    egui::Area::new(egui::Id::new("overlay corner"))
        .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-8.0, -8.0))
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.label(text);
            });
        });
}

/// the games that aren't recompiling or waiting to, each once, the same game being in the folder twice as a .3ds and a .cci say
fn idle(games: impl Iterator<Item = Wanted>, jobs: &[Job], waiting: &[Wanted]) -> Vec<Wanted> {
    let busy = |id: u64| waiting.iter().any(|wanted| wanted.program_id == id) || jobs.iter().any(|job| job.program_id == id && !job.stage().finished());
    let mut idle: Vec<Wanted> = Vec::new();
    for game in games {
        if !busy(game.program_id) && !idle.iter().any(|wanted| wanted.program_id == game.program_id) {
            idle.push(game);
        }
    }
    idle
}

/// a recompile's progress bar w/ where it is
fn progress(ui: &mut egui::Ui, job: &Job) {
    let stage = job.stage();
    let text = match &stage {
        Stage::Downloading(arrived) => format!("downloading the compiler, {:.0}%", arrived * 100.0),
        Stage::Generating => "finding the code".to_owned(),
        Stage::Compiling { done, total } => format!("compiling {done} of {total}"),
        Stage::Installing => "installing".to_owned(),
        Stage::Done => "done".to_owned(),
        Stage::Failed(error) => format!("failed, {error}"),
    };
    let minutes = job.elapsed().as_secs() / 60;
    let seconds = job.elapsed().as_secs() % 60;
    ui.add(egui::ProgressBar::new(stage.fraction()).desired_width(220.0).text(format!("{text}, {minutes}:{seconds:02}")));
}

/// a key as a person would call it
pub fn key_name(key: KeyCode) -> String {
    let name = format!("{key:?}");
    for prefix in ["Key", "Digit", "Arrow"] {
        if let Some(rest) = name.strip_prefix(prefix) {
            return rest.to_owned();
        }
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_background_fills_the_area_without_stretching() {
        // a square picture in a wide area loses its top and bottom
        let wide = cover(Vec2::new(200.0, 100.0), [100, 100]);
        assert_eq!((wide.min.x, wide.max.x), (0.0, 1.0));
        assert_eq!((wide.min.y, wide.max.y), (0.25, 0.75));
        // and in a tall one its sides
        let tall = cover(Vec2::new(100.0, 200.0), [100, 100]);
        assert_eq!((tall.min.x, tall.max.x), (0.25, 0.75));
        assert_eq!((tall.min.y, tall.max.y), (0.0, 1.0));
    }

    #[test]
    fn big_pictures_are_scaled_down_keeping_their_shape() {
        let path = std::env::temp_dir().join(format!("zakuro-background-{}.png", std::process::id()));
        image::RgbaImage::from_pixel(BACKGROUND_SIDE * 2, BACKGROUND_SIDE, image::Rgba([10, 20, 30, 255])).save(&path).unwrap();
        let decoded = decode(&path);
        std::fs::remove_file(&path).ok();
        let decoded = decoded.unwrap();
        assert_eq!(decoded.size, [BACKGROUND_SIDE as usize, BACKGROUND_SIDE as usize / 2]);
        assert_eq!(decoded.pixels[0].to_array(), [10, 20, 30, 255]);
        assert!(decode(Path::new("/nowhere/at/all.png")).is_err());
    }

    /// the settings stay inside a short screen, scrolling in it instead of running past its bottom
    #[test]
    fn the_settings_fit_a_short_screen() {
        let ctx = egui::Context::default();
        let mut menus = Menus { settings_open: true, ..Menus::default() };
        let mut settings = Settings::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800.0, 360.0));
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            ctx.run_ui(input, |ui| {
                menus.settings(ui.ctx(), &mut settings, false);
            })
            .drop_without_applying_deltas();
        }
        let window = ctx.memory(|memory| memory.area_rect(egui::Id::new("settings"))).unwrap();
        assert!(screen.contains_rect(window), "{window:?} in {screen:?}");
    }

    /// runs a frame of a panel w/ one row of a game's settings, clicking where the row starts when asked to
    fn frame_of_a_row(ctx: &egui::Context, click: bool, mut row: impl FnMut(&mut egui::Ui)) {
        let at = egui::pos2(16.0, 16.0);
        let mut events = vec![egui::Event::PointerMoved(at)];
        if click {
            let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            events.extend([press(true), press(false)]);
        }
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(400.0, 200.0));
        let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
        let panel = egui::Frame::NONE.inner_margin(8.0);
        ctx.run_ui(input, |ui| drop(panel.show(ui, |ui| row(ui)))).drop_without_applying_deltas();
    }

    /// ticking a row gives the game the general value to start from, and unticking it has the game follow the general setting again
    #[test]
    fn ticking_a_row_gives_the_game_a_value_of_its_own() {
        let ctx = egui::Context::default();
        let mut value = None;
        for expected in [Some(3), None] {
            frame_of_a_row(&ctx, false, |ui| own(ui, &mut value, &3u32, resolution));
            frame_of_a_row(&ctx, true, |ui| own(ui, &mut value, &3u32, resolution));
            assert_eq!(value, expected);
        }
    }

    /// a game's settings only go in the file while it has some of its own, and fit a short screen like the general ones do
    #[test]
    fn a_games_settings_fit_a_short_screen() {
        let ctx = egui::Context::default();
        let mut menus = Menus { game_settings: Some((0x0004_0000_0012_3400, "A game".to_owned())), ..Menus::default() };
        let mut settings = Settings::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800.0, 360.0));
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            ctx.run_ui(input, |ui| {
                menus.game_settings(ui.ctx(), &mut settings);
            })
            .drop_without_applying_deltas();
        }
        let window = ctx.memory(|memory| memory.area_rect(egui::Id::new("game settings"))).unwrap();
        assert!(screen.contains_rect(window), "{window:?} in {screen:?}");
        assert!(settings.per_game.is_empty(), "opening the window gives the game nothing");
    }

    /// however long a message gets, its OK stays on the screen
    #[test]
    fn a_long_message_can_still_be_closed() {
        let ctx = egui::Context::default();
        let mut menus = Menus { message: Some("Recompiling a game failed, it did.\n\n".repeat(200)), ..Menus::default() };
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800.0, 480.0));
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            ctx.run_ui(input, |ui| menus.message(ui.ctx())).drop_without_applying_deltas();
        }
        let window = ctx.memory(|memory| memory.area_rect(egui::Id::new("message"))).unwrap();
        assert!(screen.contains_rect(window), "{window:?} in {screen:?}");
    }

    /// a game in line, or having its turn, doesn't get offered again
    #[test]
    fn games_already_in_line_are_left_out() {
        let wanted = |program_id, path: &str| Wanted { program_id, path: path.into() };
        let games = || [wanted(1, "a"), wanted(2, "b"), wanted(3, "c")].into_iter();
        let ids = |games: Vec<Wanted>| games.into_iter().map(|game| game.program_id).collect::<Vec<_>>();
        assert_eq!(ids(idle(games(), &[], &[])), [1, 2, 3]);
        let twice = idle([wanted(1, "a.3ds"), wanted(2, "b"), wanted(1, "a.cci")].into_iter(), &[], &[]);
        assert_eq!(twice, [wanted(1, "a.3ds"), wanted(2, "b")], "the same game twice in the folder");
        assert_eq!(ids(idle(games(), &[], &[wanted(2, "b")])), [1, 3]);
        let job = Job::at_stage(1, Stage::Compiling { done: 1, total: 2 });
        assert_eq!(ids(idle(games(), std::slice::from_ref(&job), &[wanted(2, "b")])), [3]);
        let job = Job::at_stage(1, Stage::Failed("no".to_owned()));
        assert_eq!(ids(idle(games(), std::slice::from_ref(&job), &[])), [1, 2, 3]);
    }

    #[test]
    fn keys_have_short_names() {
        assert_eq!(key_name(KeyCode::KeyX), "X");
        assert_eq!(key_name(KeyCode::ArrowUp), "Up");
        assert_eq!(key_name(KeyCode::Digit1), "1");
        assert_eq!(key_name(KeyCode::Enter), "Enter");
    }
}

fn friendly_control_name(raw: &str) -> &str {
    raw
}

fn can_install_to_applications() -> bool {
    #[cfg(target_os = "macos")]
    {
        if std::env::var_os("CI").is_some() || crate::prepare::managed_by_launcher() {
            return false;
        }
        let Ok(exe) = std::env::current_exe() else { return false };
        let Some(bundle) = exe.ancestors().nth(3) else { return false };
        if bundle.extension().and_then(|e| e.to_str()) != Some("app") {
            return false;
        }
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        !bundle.starts_with("/Applications") && !bundle.starts_with(home.join("Applications"))
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// Loads the embedded 16:9 hand-painted royalty-free twilight ocean illustration.
fn blueorb_load_ocean_scenery() -> egui::ColorImage {
    const BG_BYTES: &[u8] = include_bytes!("launcher_bg.jpg");
    if let Ok(img) = image::load_from_memory(BG_BYTES) {
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        return egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
    }
    egui::ColorImage::filled([2, 2], Color32::from_rgb(10, 20, 38))
}

#[allow(dead_code)]
fn paint_diveball_emblem(painter: &egui::Painter, center: egui::Pos2, r: f32) {
    // Clean geometric Dive-Ball vector icon painted directly via egui primitives
    painter.circle_filled(center, r, Color32::from_rgb(232, 238, 246));
    // Upper Sapphire hemisphere clip
    let top_clip = egui::Rect::from_min_max(
        egui::pos2(center.x - r - 1.0, center.y - r - 1.0),
        egui::pos2(center.x + r + 1.0, center.y - r * 0.04),
    );
    let tp = painter.with_clip_rect(top_clip);
    tp.circle_filled(center, r, Color32::from_rgb(24, 108, 218));
    // Aqua upper cap
    let cap_clip = egui::Rect::from_min_max(
        egui::pos2(center.x - r - 1.0, center.y - r - 1.0),
        egui::pos2(center.x + r + 1.0, center.y - r * 0.48),
    );
    painter.with_clip_rect(cap_clip).circle_filled(center, r, Color32::from_rgb(86, 184, 248));
    // White wave accent band
    let wave_clip = egui::Rect::from_min_max(
        egui::pos2(center.x - r - 1.0, center.y - r * 0.25),
        egui::pos2(center.x + r + 1.0, center.y - r * 0.14),
    );
    painter.with_clip_rect(wave_clip).circle_filled(center, r * 0.96, Color32::from_rgb(212, 242, 255));

    // Equatorial dark seam
    let seam_h = (r * 0.16).max(1.8);
    let ball_clip = egui::Rect::from_center_size(center, Vec2::splat(r * 2.0));
    painter.with_clip_rect(ball_clip).rect_filled(
        egui::Rect::from_center_size(center, Vec2::new(r * 2.0, seam_h)),
        egui::CornerRadius::ZERO,
        Color32::from_rgb(24, 28, 36),
    );
    painter.circle_stroke(center, r, egui::Stroke::new(1.0, Color32::from_rgb(20, 24, 32)));

    // Center clasp ring + sapphire button
    painter.circle_filled(center, r * 0.36, Color32::from_rgb(24, 28, 36));
    painter.circle_filled(center, r * 0.25, Color32::from_rgb(240, 244, 250));
    painter.circle_filled(center, r * 0.14, Color32::from_rgb(56, 182, 255));
}

#[allow(dead_code)]
fn paint_vertical_gradient(painter: &egui::Painter, rect: egui::Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

#[allow(dead_code)]
fn paint_horizontal_progress_bar(painter: &egui::Painter, rect: egui::Rect, fraction: f32) {
    let rounding = egui::CornerRadius::same(5);
    painter.rect_filled(rect, rounding, Color32::from_rgb(12, 24, 38));
    painter.rect_stroke(
        rect,
        rounding,
        egui::Stroke::new(1.2, Color32::from_rgb(42, 74, 112)),
        egui::StrokeKind::Inside,
    );
    let f = fraction.clamp(0.0, 1.0);
    if f <= 0.0 {
        return;
    }
    let inner = rect.shrink(2.0);
    let fill_w = (inner.width() * f).max(6.0).min(inner.width());
    let fill_rect = egui::Rect::from_min_size(inner.min, Vec2::new(fill_w, inner.height()));
    painter.rect_filled(fill_rect, egui::CornerRadius::same(3), Color32::from_rgb(30, 100, 180));
}

fn launcher_glass_button(ui: &mut egui::Ui, label: &str, enabled: bool) -> bool {
    // Apple-style button: clean, elevated, with subtle depth
    let font = egui::FontId::proportional(13.0);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE);
    let w = (galley.size().x + 32.0).max(84.0);
    let sense = if enabled { egui::Sense::click() } else { egui::Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 34.0), sense);
    if ui.is_rect_visible(rect) {
        let rounding = egui::CornerRadius::same(8);
        let down = enabled && resp.is_pointer_button_down_on();
        let face = if down {
            egui::Rect::from_min_max(egui::pos2(rect.left(), rect.top() + 1.0), rect.max)
        } else {
            egui::Rect::from_min_max(rect.min, egui::pos2(rect.right(), rect.bottom() - 1.0))
        };
        let (fill, stroke) = if !enabled {
            (Color32::from_rgb(28, 28, 30), Color32::from_rgb(48, 48, 52))
        } else if down {
            (Color32::from_rgb(8, 104, 216), Color32::from_rgb(64, 156, 255))
        } else if resp.hovered() {
            (Color32::from_rgb(32, 120, 232), Color32::from_rgb(64, 156, 255))
        } else {
            (Color32::from_rgb(10, 132, 255), Color32::from_rgb(10, 132, 255))
        };
        if !down && enabled {
            // Subtle shadow for depth
            ui.painter().rect_filled(rect, rounding, Color32::from_rgb(8, 100, 200));
        }
        ui.painter().rect_filled(face, rounding, fill);
        ui.painter().rect_stroke(face, rounding, egui::Stroke::new(0.5, stroke), egui::StrokeKind::Inside);
        let text_col = if enabled {
            Color32::WHITE
        } else {
            Color32::from_rgb(120, 120, 128)
        };
        ui.painter().text(face.center(), egui::Align2::CENTER_CENTER, label, font, text_col);
    }
    enabled && resp.clicked()
}

fn launcher_secondary_hero_button(ui: &mut egui::Ui, width: f32, height: f32, label: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let rounding = egui::CornerRadius::same(8);
        let down = resp.is_pointer_button_down_on();
        let face = if down {
            egui::Rect::from_min_max(egui::pos2(rect.left(), rect.top() + 3.0), rect.max)
        } else {
            egui::Rect::from_min_max(rect.min, egui::pos2(rect.right(), rect.bottom() - 3.0))
        };
        let (fill, stroke) = if down {
            (Color32::from_rgb(24, 44, 68), Color32::from_rgb(92, 164, 242))
        } else if resp.hovered() {
            (Color32::from_rgb(42, 74, 112), Color32::from_rgb(92, 164, 242))
        } else {
            (Color32::from_rgb(30, 54, 84), Color32::from_rgb(66, 108, 158))
        };
        if !down {
            ui.painter().rect_filled(rect, rounding, Color32::from_rgb(12, 24, 38));
        }
        ui.painter().rect_filled(face, rounding, fill);
        ui.painter().rect_stroke(face, rounding, egui::Stroke::new(1.3, stroke), egui::StrokeKind::Inside);
        ui.painter().text(
            face.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(13.5),
            Color32::from_rgb(240, 246, 252),
        );
    }
    resp.clicked()
}

fn launcher_hero_cta(ui: &mut egui::Ui, width: f32, height: f32, label: &str, with_play_icon: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let rounding = egui::CornerRadius::same(8);
        let down = resp.is_pointer_button_down_on();
        let face = if down {
            egui::Rect::from_min_max(egui::pos2(rect.left(), rect.top() + 3.0), rect.max)
        } else {
            egui::Rect::from_min_max(rect.min, egui::pos2(rect.right(), rect.bottom() - 4.0))
        };
        let (fill, stroke_col) = if down {
            (Color32::from_rgb(23, 80, 145), Color32::from_rgb(92, 164, 242))
        } else if resp.hovered() {
            (Color32::from_rgb(38, 117, 204), Color32::from_rgb(124, 186, 250))
        } else {
            (Color32::from_rgb(30, 100, 180), Color32::from_rgb(92, 164, 242))
        };
        if !down {
            ui.painter().rect_filled(rect, rounding, Color32::from_rgb(15, 54, 102));
        }
        ui.painter().rect_filled(face, rounding, fill);
        ui.painter().rect_stroke(face, rounding, egui::Stroke::new(1.4, stroke_col), egui::StrokeKind::Inside);

        let font = egui::FontId::proportional(15.5);
        if with_play_icon {
            let galley = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE);
            let total_w = 13.0 + 8.0 + galley.size().x;
            let start_x = face.center().x - total_w * 0.5;
            let cy = face.center().y;
            ui.painter().add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(start_x, cy - 6.0),
                    egui::pos2(start_x + 11.0, cy),
                    egui::pos2(start_x, cy + 6.0),
                ],
                Color32::WHITE,
                egui::Stroke::NONE,
            ));
            ui.painter().text(
                egui::pos2(start_x + 19.0, cy),
                egui::Align2::LEFT_CENTER,
                label,
                font,
                Color32::WHITE,
            );
        } else {
            ui.painter().text(face.center(), egui::Align2::CENTER_CENTER, label, font, Color32::WHITE);
        }
    }
    resp.clicked()
}

fn launcher_key_hint(ui: &mut egui::Ui, key: &str, desc: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        egui::Frame::NONE
            .fill(Color32::from_rgba_unmultiplied(24, 38, 64, 176))
            .stroke(egui::Stroke::new(1.0, Color32::from_rgba_unmultiplied(150, 200, 255, 48)))
            .corner_radius(egui::CornerRadius::same(4))
            .inner_margin(egui::Margin::symmetric(6, 1))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(key)
                        .size(10.5)
                        .strong()
                        .monospace()
                        .color(Color32::from_rgb(206, 224, 248)),
                );
            });
        ui.label(RichText::new(desc).size(11.5).color(Color32::from_rgb(154, 172, 198)));
    });
}

fn console_nav_button(ui: &mut egui::Ui, width: f32, label: &str, active: bool) -> bool {
    // Apple-style navigation button
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 36.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let bg = if active {
            Color32::from_rgb(44, 44, 46)
        } else if hovered {
            Color32::from_rgb(36, 36, 38)
        } else {
            Color32::TRANSPARENT
        };
        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, egui::CornerRadius::same(8), bg);
        }
        if active {
            // Apple-style accent bar
            let bar = egui::Rect::from_min_size(
                egui::pos2(rect.left() + 3.0, rect.top() + 8.0),
                Vec2::new(3.0, rect.height() - 16.0),
            );
            ui.painter().rect_filled(bar, egui::CornerRadius::same(2), Color32::from_rgb(10, 132, 255));
        }
        let text_col = if active || hovered {
            Color32::from_rgb(240, 240, 245)
        } else {
            Color32::from_rgb(152, 152, 160)
        };
        ui.painter().text(
            egui::pos2(rect.left() + 14.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(13.0),
            text_col,
        );
    }
    resp.clicked()
}

fn console_primary_button(ui: &mut egui::Ui, width: f32, height: f32, label: &str) -> bool {
    // Apple-style primary button
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let down = resp.is_pointer_button_down_on();
        let fill = if down {
            Color32::from_rgb(8, 104, 216)
        } else if resp.hovered() {
            Color32::from_rgb(32, 120, 232)
        } else {
            Color32::from_rgb(10, 132, 255)
        };
        ui.painter().rect_filled(rect, egui::CornerRadius::same(8), fill);
        ui.painter().rect_stroke(
            rect,
            egui::CornerRadius::same(8),
            egui::Stroke::new(0.5, Color32::from_rgb(64, 156, 255)),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(13.0),
            Color32::WHITE,
        );
    }
    resp.clicked()
}

fn console_secondary_button(ui: &mut egui::Ui, width: f32, height: f32, label: &str, enabled: bool) -> bool {
    let sense = if enabled { egui::Sense::click() } else { egui::Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), sense);
    if ui.is_rect_visible(rect) {
        let fill = if !enabled {
            Color32::from_rgb(28, 28, 32)
        } else if resp.is_pointer_button_down_on() {
            Color32::from_rgb(54, 54, 62)
        } else if resp.hovered() {
            Color32::from_rgb(46, 46, 53)
        } else {
            Color32::from_rgb(38, 38, 44)
        };
        ui.painter().rect_filled(rect, egui::CornerRadius::same(4), fill);
        ui.painter().rect_stroke(
            rect,
            egui::CornerRadius::same(4),
            egui::Stroke::new(1.0, Color32::from_rgb(62, 62, 71)),
            egui::StrokeKind::Inside,
        );
        let col = if enabled {
            Color32::from_rgb(232, 232, 238)
        } else {
            Color32::from_rgb(104, 104, 114)
        };
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(12.5),
            col,
        );
    }
    enabled && resp.clicked()
}

fn console_danger_button(ui: &mut egui::Ui, width: f32, height: f32, label: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if resp.hovered() {
            Color32::from_rgb(72, 32, 34)
        } else {
            Color32::from_rgb(46, 25, 27)
        };
        ui.painter().rect_filled(rect, egui::CornerRadius::same(4), fill);
        ui.painter().rect_stroke(
            rect,
            egui::CornerRadius::same(4),
            egui::Stroke::new(1.0, Color32::from_rgb(104, 50, 54)),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(12.5),
            Color32::from_rgb(244, 168, 168),
        );
    }
    resp.clicked()
}

fn console_card(ui: &mut egui::Ui, width: f32, body: impl FnOnce(&mut egui::Ui, f32)) {
    // Apple-style card: elevated, rounded, subtle border
    egui::Frame::NONE
        .fill(Color32::from_rgb(36, 36, 38))
        .stroke(egui::Stroke::new(0.5, Color32::from_rgb(56, 56, 60)))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            let cw = (width - 34.0).max(160.0);
            ui.set_min_width(cw);
            ui.set_max_width(cw);
            body(ui, cw);
        });
}

fn console_segmented<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    current: T,
    options: &[(T, &str)],
    id_salt: &str,
) -> Option<T> {
    // Apple-style segmented control: pill-shaped, clean
    let mut picked = None;
    let (outer_rect, _) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::hover());
    if ui.is_rect_visible(outer_rect) {
        // Subtle background container
        ui.painter().rect_filled(outer_rect, egui::CornerRadius::same(8), Color32::from_rgb(28, 28, 30));
        ui.painter().rect_stroke(
            outer_rect,
            egui::CornerRadius::same(8),
            egui::Stroke::new(0.5, Color32::from_rgb(56, 56, 60)),
            egui::StrokeKind::Inside,
        );
    }
    let inner = outer_rect.shrink(4.0);
    let n = options.len().max(1) as f32;
    let gap = 4.0;
    let item_w = ((inner.width() - gap * (n - 1.0)) / n).max(12.0);

    for (idx, &(val, label)) in options.iter().enumerate() {
        let x0 = inner.left() + (idx as f32) * (item_w + gap);
        let item_rect = egui::Rect::from_min_size(egui::pos2(x0, inner.top()), Vec2::new(item_w, inner.height()));
        let resp = ui.interact(item_rect, ui.make_persistent_id((id_salt, idx)), egui::Sense::click());
        let selected = val == current;
        if ui.is_rect_visible(item_rect) {
            if selected {
                // Apple's system blue for selected segment
                ui.painter().rect_filled(item_rect, egui::CornerRadius::same(6), Color32::from_rgb(10, 132, 255));
            } else if resp.hovered() {
                ui.painter().rect_filled(item_rect, egui::CornerRadius::same(6), Color32::from_rgb(44, 44, 46));
            }
            let col = if selected || resp.hovered() {
                Color32::WHITE
            } else {
                Color32::from_rgb(152, 152, 160)
            };
            ui.painter().text(
                item_rect.center(),
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional(12.0),
                col,
            );
        }
        if resp.clicked() && !selected {
            picked = Some(val);
        }
    }
    picked
}

fn console_toggle_row(ui: &mut egui::Ui, width: f32, title: &str, subtitle: &str, value: &mut bool) -> bool {
    // Apple-style toggle row: clean, iOS-like switch
    let row_h = if subtitle.is_empty() { 32.0 } else { 44.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, row_h), egui::Sense::click());
    let mut changed = false;
    if resp.clicked() {
        *value = !*value;
        changed = true;
    }
    if ui.is_rect_visible(rect) {
        // iOS-style switch: larger, more rounded
        let switch_w = 51.0;
        let switch_h = 31.0;
        let switch_rect = egui::Rect::from_min_size(
            egui::pos2(rect.right() - switch_w, rect.center().y - switch_h * 0.5),
            Vec2::new(switch_w, switch_h),
        );
        let track = if *value {
            Color32::from_rgb(48, 209, 88) // iOS green
        } else if resp.hovered() {
            Color32::from_rgb(88, 88, 92)
        } else {
            Color32::from_rgb(68, 68, 72)
        };
        ui.painter().rect_filled(switch_rect, egui::CornerRadius::same(16), track);
        // White knob with subtle shadow
        let knob_x = if *value { switch_rect.right() - 15.5 } else { switch_rect.left() + 15.5 };
        ui.painter().circle_filled(egui::pos2(knob_x, switch_rect.center().y), 13.5, Color32::WHITE);

        let text_clip = egui::Rect::from_min_max(rect.min, egui::pos2(switch_rect.left() - 16.0, rect.bottom()));
        let tp = ui.painter().with_clip_rect(text_clip);
        if subtitle.is_empty() {
            tp.text(
                egui::pos2(rect.left(), rect.center().y),
                egui::Align2::LEFT_CENTER,
                title,
                egui::FontId::proportional(13.0),
                Color32::from_rgb(235, 235, 240),
            );
        } else {
            tp.text(
                egui::pos2(rect.left(), rect.top() + 12.0),
                egui::Align2::LEFT_CENTER,
                title,
                egui::FontId::proportional(13.0),
                Color32::from_rgb(235, 235, 240),
            );
            tp.text(
                egui::pos2(rect.left(), rect.top() + 30.0),
                egui::Align2::LEFT_CENTER,
                subtitle,
                egui::FontId::proportional(11.5),
                Color32::from_rgb(142, 142, 150),
            );
        }
    }
    changed
}

fn console_binding_row(ui: &mut egui::Ui, width: f32, label: &str, badge: &str, active: bool) -> bool {
    // Apple-style binding row
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 34.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        if resp.hovered() {
            ui.painter().rect_filled(rect, egui::CornerRadius::same(8), Color32::from_rgb(44, 44, 46));
        }
        ui.painter().text(
            egui::pos2(rect.left() + 6.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(13.0),
            Color32::from_rgb(235, 235, 240),
        );
        let badge_rect = egui::Rect::from_min_size(
            egui::pos2(rect.right() - 124.0, rect.center().y - 13.0),
            Vec2::new(120.0, 26.0),
        );
        let fill = if active {
            Color32::from_rgb(10, 132, 255) // Apple system blue
        } else {
            Color32::from_rgb(28, 28, 30)
        };
        ui.painter().rect_filled(badge_rect, egui::CornerRadius::same(6), fill);
        ui.painter().rect_stroke(
            badge_rect,
            egui::CornerRadius::same(6),
            egui::Stroke::new(0.5, Color32::from_rgb(64, 64, 68)),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            badge_rect.center(),
            egui::Align2::CENTER_CENTER,
            badge,
            egui::FontId::monospace(11.5),
            Color32::WHITE,
        );
    }
    resp.clicked()
}

fn console_screen_layout_card(
    ui: &mut egui::Ui,
    size: Vec2,
    title: &str,
    subtitle: &str,
    kind: u8,
    selected: bool,
) -> bool {
    // Apple-style layout card: clean, elevated
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let bg = if selected {
            Color32::from_rgb(36, 48, 64) // Subtle blue tint for selected
        } else if resp.hovered() {
            Color32::from_rgb(44, 44, 46)
        } else {
            Color32::from_rgb(36, 36, 38)
        };
        let border = if selected {
            egui::Stroke::new(1.5, Color32::from_rgb(10, 132, 255)) // Apple blue
        } else if resp.hovered() {
            egui::Stroke::new(0.5, Color32::from_rgb(74, 74, 80))
        } else {
            egui::Stroke::new(0.5, Color32::from_rgb(56, 56, 60))
        };
        ui.painter().rect_filled(rect, egui::CornerRadius::same(12), bg);
        ui.painter().rect_stroke(rect, egui::CornerRadius::same(12), border, egui::StrokeKind::Inside);

        let cx = rect.left() + 36.0;
        let cy = rect.center().y;
        let top_fill = if selected {
            Color32::from_rgb(10, 132, 255) // Apple blue
        } else {
            Color32::from_rgb(142, 142, 150)
        };
        let bot_fill = if selected {
            Color32::from_rgba_unmultiplied(10, 132, 255, 165)
        } else {
            Color32::from_rgba_unmultiplied(142, 142, 150, 140)
        };

        match kind {
            0 => {
                let r_top = egui::Rect::from_center_size(egui::pos2(cx, cy - 10.0), Vec2::new(32.0, 16.0));
                let r_bot = egui::Rect::from_center_size(egui::pos2(cx, cy + 10.0), Vec2::new(24.0, 14.0));
                ui.painter().rect_filled(r_top, egui::CornerRadius::same(3), top_fill);
                ui.painter().rect_filled(r_bot, egui::CornerRadius::same(3), bot_fill);
            }
            1 => {
                let r_top = egui::Rect::from_center_size(egui::pos2(cx - 8.0, cy), Vec2::new(30.0, 20.0));
                let r_bot = egui::Rect::from_center_size(egui::pos2(cx + 15.0, cy + 4.0), Vec2::new(14.0, 12.0));
                ui.painter().rect_filled(r_top, egui::CornerRadius::same(3), top_fill);
                ui.painter().rect_filled(r_bot, egui::CornerRadius::same(3), bot_fill);
            }
            2 => {
                let r_top = egui::Rect::from_center_size(egui::pos2(cx - 12.0, cy), Vec2::new(22.0, 15.0));
                let r_bot = egui::Rect::from_center_size(egui::pos2(cx + 12.0, cy), Vec2::new(19.0, 15.0));
                ui.painter().rect_filled(r_top, egui::CornerRadius::same(3), top_fill);
                ui.painter().rect_filled(r_bot, egui::CornerRadius::same(3), bot_fill);
            }
            _ => {
                let w1 = egui::Rect::from_center_size(egui::pos2(cx - 8.0, cy - 4.0), Vec2::new(28.0, 18.0));
                let w2 = egui::Rect::from_center_size(egui::pos2(cx + 10.0, cy + 5.0), Vec2::new(23.0, 16.0));
                ui.painter().rect_filled(w1, egui::CornerRadius::same(3), top_fill);
                ui.painter().rect_filled(w2.expand(2.0), egui::CornerRadius::same(4), bg);
                ui.painter().rect_filled(w2, egui::CornerRadius::same(3), bot_fill);
            }
        }

        let text_clip = egui::Rect::from_min_max(
            egui::pos2(rect.left() + 68.0, rect.top() + 6.0),
            egui::pos2(rect.right() - 10.0, rect.bottom() - 6.0),
        );
        let tp = ui.painter().with_clip_rect(text_clip);
        tp.text(
            egui::pos2(rect.left() + 68.0, rect.center().y - 9.0),
            egui::Align2::LEFT_CENTER,
            title,
            egui::FontId::proportional(13.0),
            Color32::from_rgb(235, 235, 240),
        );
        tp.text(
            egui::pos2(rect.left() + 68.0, rect.center().y + 10.0),
            egui::Align2::LEFT_CENTER,
            subtitle,
            egui::FontId::proportional(11.5),
            Color32::from_rgb(142, 142, 150),
        );
    }
    resp.clicked()
}
