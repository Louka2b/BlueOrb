//! BlueOrb Apple macOS Sequoia / visionOS Dark Glass Pause Menu for GBA (`gba-recomp`).
//!
//! 1:1 visual and structural port of BlueOrb's 3DS & GB/GBC pause menu and
//! Controller Blueprint UI (`tools/blueorb/src/blueorb_controller_ui.rs`):
//! - Same Apple Dark Glass palette (`BG_PANEL`, `BG_HEADER`, `BG_CARD`, `BG_WELL`, `SAPPHIRE_BLUE`, `APPLE_GREEN`)
//! - Same `paint_sapphire_backdrop`, `frosted_card`, `segmented_pill`, `toggle_row`, `binding_row`
//! - Same `Gamepad & Schematic` / `Keyboard & Shortcuts` sub-tabs
//! - Same `Active Input Device` chip strip, `Button Glyph Style`, `Stick Deadzone`,
//!   and calibrated technical blueprint grid with leader-line callouts & live button highlights!

use std::collections::HashMap;
use std::sync::Arc;

use egui::{
    Align, Align2, Color32, ColorImage, CornerRadius, FontId, Layout, Pos2, Rect, RichText, Sense,
    Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2,
};
use input_config::{AvConfig, Button as GbaButton, InputConfig};
use winit::window::Window;

const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    let alpha = a as u16;
    Color32::from_rgba_premultiplied(
        ((r as u16 * alpha + 127) / 255) as u8,
        ((g as u16 * alpha + 127) / 255) as u8,
        ((b as u16 * alpha + 127) / 255) as u8,
        a,
    )
}

// Apple macOS Sequoia / visionOS Dark Glass Design System (identical to 3DS & GB/GBC)
const BG_PANEL: Color32 = rgba(22, 24, 30, 244);
const BG_HEADER: Color32 = rgba(30, 33, 42, 242);
const BG_HEADER_LINE: Color32 = rgba(255, 255, 255, 22);
const BG_CARD: Color32 = rgba(36, 39, 48, 228);
const BG_WELL: Color32 = rgba(14, 16, 22, 215);
const SCRIM: Color32 = rgba(4, 6, 12, 168);
const BORDER_SUBTLE: Color32 = rgba(255, 255, 255, 24);
const BORDER_STRONG: Color32 = rgba(255, 255, 255, 48);
const SAPPHIRE_BLUE: Color32 = Color32::from_rgb(10, 132, 255);
const SAPPHIRE_BLUE_HOVER: Color32 = Color32::from_rgb(42, 150, 255);
const SAPPHIRE_BLUE_DOWN: Color32 = Color32::from_rgb(0, 113, 227);
const SAPPHIRE_LIGHT: Color32 = Color32::from_rgb(100, 181, 255);
const APPLE_GREEN: Color32 = Color32::from_rgb(48, 209, 88);
const SEC_FILL: Color32 = rgba(255, 255, 255, 22);
const SEC_HOVER: Color32 = rgba(255, 255, 255, 36);
const SEC_DOWN: Color32 = rgba(255, 255, 255, 16);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(245, 245, 247);
const TEXT_SECONDARY: Color32 = Color32::from_rgb(156, 160, 172);
const TEXT_MUTED: Color32 = Color32::from_rgb(104, 108, 120);
const WIRE_PRIMARY: Color32 = Color32::from_rgb(235, 238, 245);
const WIRE_CALLOUT: Color32 = Color32::from_rgb(156, 164, 180);
const GRID_LINE: Color32 = rgba(255, 255, 255, 12);
const DANGER_FILL: Color32 = Color32::from_rgb(255, 69, 58);
const DANGER_HOVER: Color32 = Color32::from_rgb(255, 96, 86);
const DANGER_BORDER: Color32 = rgba(255, 138, 130, 140);
const ACCENT_CYAN: Color32 = SAPPHIRE_LIGHT;

// Embedded MIT controller blueprints (same artwork as BlueOrb 3DS & GB/GBC)
const PNG_STEAM_DECK: &[u8] = include_bytes!("controllers/steam_deck.png");
const PNG_STEAM_CTRL: &[u8] = include_bytes!("controllers/steam_controller.png");
const PNG_PLAYSTATION: &[u8] = include_bytes!("controllers/playstation.png");
const PNG_XBOX: &[u8] = include_bytes!("controllers/xbox.png");
const PNG_SWITCH_PRO: &[u8] = include_bytes!("controllers/switch_pro.png");
const PNG_GENERIC: &[u8] = include_bytes!("controllers/generic.png");

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum ControllerKind {
    SteamDeck,
    SteamController,
    PlayStation,
    Xbox,
    NintendoSwitch,
    Generic,
}

impl ControllerKind {
    fn detect(name: Option<&str>) -> Self {
        let Some(n) = name else {
            return Self::Generic;
        };
        let lo = n.to_ascii_lowercase();
        if lo.contains("steam deck") || lo.contains("steamdeck") || lo.contains("neptune") {
            Self::SteamDeck
        } else if lo.contains("steam") || lo.contains("valve") || lo.contains("triton") {
            Self::SteamController
        } else if lo.contains("dualsense")
            || lo.contains("dual sense")
            || lo.contains("dualshock")
            || lo.contains("dual shock")
            || lo.contains("playstation")
            || lo.contains("sony")
            || lo.contains("ps4")
            || lo.contains("ps5")
            || lo == "wireless controller"
        {
            Self::PlayStation
        } else if lo.contains("xbox")
            || lo.contains("x-box")
            || lo.contains("xinput")
            || lo.contains("microsoft")
            || lo.contains("series x")
            || lo.contains("ally")
        {
            Self::Xbox
        } else if lo.contains("switch")
            || lo.contains("nintendo")
            || lo.contains("pro controller")
            || lo.contains("joy-con")
        {
            Self::NintendoSwitch
        } else {
            Self::Generic
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::SteamDeck => "Steam Deck",
            Self::SteamController => "Steam Controller",
            Self::PlayStation => "PlayStation",
            Self::Xbox => "Xbox",
            Self::NintendoSwitch => "Nintendo Switch",
            Self::Generic => "Generic Controller",
        }
    }

    fn png_bytes(self) -> &'static [u8] {
        match self {
            Self::SteamDeck => PNG_STEAM_DECK,
            Self::SteamController => PNG_STEAM_CTRL,
            Self::PlayStation => PNG_PLAYSTATION,
            Self::Xbox => PNG_XBOX,
            Self::NintendoSwitch => PNG_SWITCH_PRO,
            Self::Generic => PNG_GENERIC,
        }
    }

    fn default_glyph_style(self) -> GlyphStyle {
        match self {
            Self::SteamDeck | Self::SteamController => GlyphStyle::Steam,
            Self::PlayStation => GlyphStyle::PlayStation,
            Self::NintendoSwitch => GlyphStyle::Switch,
            Self::Xbox | Self::Generic => GlyphStyle::Xbox,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GlyphStyle {
    Auto = 0,
    Xbox = 1,
    PlayStation = 2,
    Switch = 3,
    Steam = 4,
}

impl GlyphStyle {
    const ALL: [(u8, &'static str); 5] = [
        (0, "Auto"),
        (1, "Xbox"),
        (2, "PS"),
        (3, "Switch"),
        (4, "Steam"),
    ];

    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Xbox,
            2 => Self::PlayStation,
            3 => Self::Switch,
            4 => Self::Steam,
            _ => Self::Auto,
        }
    }

    fn resolve(self, kind: ControllerKind) -> Self {
        match self {
            Self::Auto => kind.default_glyph_style(),
            other => other,
        }
    }

    fn schematic_kind(self, detected: ControllerKind) -> ControllerKind {
        match self {
            Self::Auto => detected,
            Self::Xbox => ControllerKind::Xbox,
            Self::PlayStation => ControllerKind::PlayStation,
            Self::Switch => ControllerKind::NintendoSwitch,
            Self::Steam => ControllerKind::SteamDeck,
        }
    }
}

fn format_pad_glyph(token: &str, style: GlyphStyle) -> String {
    match (style, token) {
        (GlyphStyle::PlayStation, "South") => "Cross".to_owned(),
        (GlyphStyle::PlayStation, "East") => "Circle".to_owned(),
        (GlyphStyle::PlayStation, "West") => "Square".to_owned(),
        (GlyphStyle::PlayStation, "North") => "Triangle".to_owned(),
        (GlyphStyle::PlayStation, "LeftTrigger") => "L1".to_owned(),
        (GlyphStyle::PlayStation, "RightTrigger") => "R1".to_owned(),
        (GlyphStyle::PlayStation, "LeftTrigger2") => "L2".to_owned(),
        (GlyphStyle::PlayStation, "RightTrigger2") => "R2".to_owned(),
        (GlyphStyle::PlayStation, "Select") => "Share".to_owned(),
        (GlyphStyle::PlayStation, "Start") => "Options".to_owned(),

        (GlyphStyle::Switch, "South") => "B".to_owned(),
        (GlyphStyle::Switch, "East") => "A".to_owned(),
        (GlyphStyle::Switch, "West") => "Y".to_owned(),
        (GlyphStyle::Switch, "North") => "X".to_owned(),
        (GlyphStyle::Switch, "LeftTrigger") => "L".to_owned(),
        (GlyphStyle::Switch, "RightTrigger") => "R".to_owned(),
        (GlyphStyle::Switch, "LeftTrigger2") => "ZL".to_owned(),
        (GlyphStyle::Switch, "RightTrigger2") => "ZR".to_owned(),
        (GlyphStyle::Switch, "Select") => "Minus".to_owned(),
        (GlyphStyle::Switch, "Start") => "Plus".to_owned(),

        (_, "South") => "A".to_owned(),
        (_, "East") => "B".to_owned(),
        (_, "West") => "X".to_owned(),
        (_, "North") => "Y".to_owned(),
        (_, "LeftTrigger") => "LB".to_owned(),
        (_, "RightTrigger") => "RB".to_owned(),
        (_, "LeftTrigger2") => "LT".to_owned(),
        (_, "RightTrigger2") => "RT".to_owned(),
        (_, "Select") => "View".to_owned(),
        (_, "Start") => "Menu".to_owned(),
        (_, "LeftThumb") => "LS".to_owned(),
        (_, "RightThumb") => "RS".to_owned(),
        (_, "DPadUp") => "D-Up".to_owned(),
        (_, "DPadDown") => "D-Down".to_owned(),
        (_, "DPadLeft") => "D-Left".to_owned(),
        (_, "DPadRight") => "D-Right".to_owned(),
        (_, other) => other.to_owned(),
    }
}

fn gba_action_label(btn: GbaButton) -> &'static str {
    match btn {
        GbaButton::A => "A (Confirm)",
        GbaButton::B => "B (Cancel / Run)",
        GbaButton::L => "L-Button",
        GbaButton::R => "R-Button",
        GbaButton::Start => "Start / Menu",
        GbaButton::Select => "Select",
        GbaButton::Up => "D-Pad Up",
        GbaButton::Down => "D-Pad Down",
        GbaButton::Left => "D-Pad Left",
        GbaButton::Right => "D-Pad Right",
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Game = 0,
    Video = 1,
    Audio = 2,
    Controls = 3,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RebindTarget {
    Key(GbaButton),
    Pad(GbaButton),
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum UiAction {
    Resume,
    ToggleFullscreen,
    ReturnToLauncher,
    Quit,
    AvChanged(menu::Changed),
    InputChanged,
    SetBorderEnabled(bool),
    SetBorderThickness(i32),
    SetBorderInnerFit(i32),
    BorderAutoFit,
    BorderAutoDownload,
    BorderImport,
    BorderRemove,
    BorderApplyFromLibrary(std::path::PathBuf),
    BorderDeleteFromLibrary(std::path::PathBuf),
}

pub struct BlueOrbGbaUi {
    ctx: egui::Context,
    winit_state: egui_winit::State,
    renderer: egui_wgpu::Renderer,
    tab: Tab,
    ctrl_sub_tab: u8,
    glyph_style: u8,
    hovered_btn: Option<GbaButton>,
    game_title: String,
    has_launcher: bool,
    ctrl_textures: HashMap<ControllerKind, TextureHandle>,
    border_thumbs: HashMap<std::path::PathBuf, (TextureHandle, [usize; 2])>,
    border_gallery_open: bool,
    border_adjust_mode: bool,
    rebind_armed: Option<RebindTarget>,
}

impl BlueOrbGbaUi {
    pub fn new(
        window: &Arc<Window>,
        device: &wgpu::Device,
        surface_format: wgpu::TextureFormat,
        fallback_title: &str,
    ) -> Self {
        let ctx = egui::Context::default();
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = Color32::TRANSPARENT;
        visuals.window_fill = BG_PANEL;
        visuals.override_text_color = Some(TEXT_PRIMARY);
        ctx.set_visuals(visuals);

        let winit_state = egui_winit::State::new(
            ctx.clone(),
            egui::ViewportId::ROOT,
            window,
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        let renderer = egui_wgpu::Renderer::new(
            device,
            surface_format,
            egui_wgpu::RendererOptions::default(),
        );
        let game_title = std::env::var("BLUEORB_GAME_TITLE")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| fallback_title.to_owned());
        let has_launcher = std::env::var_os("BLUEORB_LAUNCHER_EXE")
            .is_some_and(|v| !v.is_empty());

        Self {
            ctx,
            winit_state,
            renderer,
            tab: Tab::Game,
            ctrl_sub_tab: 0,
            glyph_style: 0,
            hovered_btn: None,
            game_title,
            has_launcher,
            ctrl_textures: HashMap::new(),
            border_thumbs: HashMap::new(),
            border_gallery_open: false,
            border_adjust_mode: false,
            rebind_armed: None,
        }
    }

    pub fn on_window_event(&mut self, window: &Window, event: &winit::event::WindowEvent) -> bool {
        self.winit_state.on_window_event(window, event).consumed
    }

    pub fn reset(&mut self) {
        self.tab = Tab::Game;
        self.rebind_armed = None;
        self.hovered_btn = None;
        self.border_gallery_open = false;
        self.border_adjust_mode = false;
    }

    pub fn is_capturing_rebind(&self) -> bool {
        self.rebind_armed.is_some()
    }

    pub fn try_capture_key(&mut self, token: &str, icfg: &mut InputConfig) -> bool {
        if let Some(RebindTarget::Key(btn)) = self.rebind_armed {
            icfg.keys[btn.index()] = token.to_owned();
            self.rebind_armed = None;
            return true;
        }
        false
    }

    pub fn try_capture_pad(&mut self, token: &str, icfg: &mut InputConfig) -> bool {
        if let Some(RebindTarget::Pad(btn)) = self.rebind_armed {
            icfg.pads[btn.index()] = token.to_owned();
            self.rebind_armed = None;
            return true;
        }
        false
    }

    pub fn cancel_rebind(&mut self) {
        self.rebind_armed = None;
    }

    fn controller_texture(
        &mut self,
        ctx: &egui::Context,
        kind: ControllerKind,
    ) -> Option<TextureHandle> {
        if let Some(tex) = self.ctrl_textures.get(&kind) {
            return Some(tex.clone());
        }
        let decoder = png::Decoder::new(kind.png_bytes());
        let mut reader = decoder.read_info().ok()?;
        let mut buf = vec![0u8; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buf).ok()?;
        let bytes = &buf[..info.buffer_size()];
        let rgba_px: Vec<u8> = match info.color_type {
            png::ColorType::Rgba => bytes.to_vec(),
            png::ColorType::Rgb => {
                let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
                for px in bytes.chunks_exact(3) {
                    out.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
                out
            }
            png::ColorType::GrayscaleAlpha => {
                let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
                for px in bytes.chunks_exact(2) {
                    out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
                }
                out
            }
            png::ColorType::Grayscale => {
                let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
                for &g in bytes {
                    out.extend_from_slice(&[g, g, g, 255]);
                }
                out
            }
            _ => return None,
        };
        let img = ColorImage::from_rgba_unmultiplied(
            [info.width as usize, info.height as usize],
            &rgba_px,
        );
        let tex = ctx.load_texture(
            format!("blueorb_gba_ctrl_{}", kind.label()),
            img,
            TextureOptions::LINEAR,
        );
        self.ctrl_textures.insert(kind, tex.clone());
        Some(tex)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_overlay(
        &mut self,
        window: &Window,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        phys_size: (u32, u32),
        is_fullscreen: bool,
        av: &mut AvConfig,
        icfg: &mut InputConfig,
        connected_pad_name: Option<&str>,
        live_gba_pressed_mask: u16,
        has_border: bool,
        border_enabled: bool,
        border_thickness_pct: f32,
        border_inner_fit_pct: f32,
    ) -> Vec<UiAction> {
        let mut actions = Vec::new();
        let raw_input = self.winit_state.take_egui_input(window);
        let egui_ctx = self.ctx.clone();
        let full_output = egui_ctx.run(raw_input, |ctx| {
            let screen = ctx.content_rect();

            if self.border_adjust_mode {
                // Hide the entire pause menu + dark scrim so the full game & border stay unobstructed!
                let bar_w = (screen.width() - 32.0).clamp(360.0, 560.0);
                let bar_pos = Pos2::new(
                    screen.center().x - bar_w * 0.5,
                    (screen.max.y - 96.0).max(screen.min.y + 12.0),
                );
                egui::Area::new(egui::Id::new("blueorb_gba_border_adjust_bar"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(bar_pos)
                    .show(ctx, |ui| {
                        egui::Frame::new()
                            .fill(rgba(18, 20, 26, 232))
                            .stroke(Stroke::new(1.5_f32, SAPPHIRE_BLUE))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(egui::Margin::symmetric(14, 10))
                            .show(ui, |ui| {
                                ui.set_min_width(bar_w - 28.0);
                                ui.set_max_width(bar_w - 28.0);
                                let mut thick = border_thickness_pct.round() as i32;
                                let mut fit = border_inner_fit_pct.round() as i32;
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Thickness")
                                            .size(12.0)
                                            .color(TEXT_PRIMARY),
                                    );
                                    if ui
                                        .add(
                                            egui::Slider::new(&mut thick, 25..=150)
                                                .suffix("%")
                                                .clamping(egui::SliderClamping::Always),
                                        )
                                        .changed()
                                    {
                                        actions.push(UiAction::SetBorderThickness(thick));
                                    }
                                    ui.add_space(10.0);
                                    ui.label(
                                        RichText::new("Inner Fit")
                                            .size(12.0)
                                            .color(TEXT_PRIMARY),
                                    );
                                    if ui
                                        .add(
                                            egui::Slider::new(&mut fit, -25..=60)
                                                .suffix("%")
                                                .clamping(egui::SliderClamping::Always),
                                        )
                                        .changed()
                                    {
                                        actions.push(UiAction::SetBorderInnerFit(fit));
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    if secondary_button(ui, 74.0, 24.0, "Auto-Fit", true) {
                                        actions.push(UiAction::BorderAutoFit);
                                    }
                                    if secondary_button(ui, 58.0, 24.0, "Reset", true) {
                                        actions.push(UiAction::SetBorderThickness(100));
                                        actions.push(UiAction::SetBorderInnerFit(0));
                                    }
                                    ui.label(
                                        RichText::new("Hide black edges")
                                            .size(11.5)
                                            .color(TEXT_SECONDARY),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if primary_button(ui, 68.0, 24.0, "Done") {
                                            self.border_adjust_mode = false;
                                        }
                                    });
                                });
                            });
                    });
                return;
            }

            // Dimmed macOS sheet scrim over frozen GBA game frame
            egui::Area::new(egui::Id::new("blueorb_gba_scrim"))
                .order(egui::Order::Background)
                .fixed_pos(screen.min)
                .interactable(false)
                .show(ctx, |ui| {
                    ui.painter().rect_filled(screen, CornerRadius::ZERO, SCRIM);
                });

            let win_w = (screen.width() - 32.0).clamp(380.0, 900.0);
            let win_h = (screen.height() - 32.0).clamp(320.0, 620.0);
            let modal_pos = Pos2::new(
                screen.left() + ((screen.width() - win_w) * 0.5).max(8.0),
                screen.top() + ((screen.height() - win_h) * 0.5).max(8.0),
            );

            egui::Area::new(egui::Id::new("blueorb_gba_pause_modal"))
                .order(egui::Order::Foreground)
                .fixed_pos(modal_pos)
                .constrain(true)
                .show(ctx, |ui| {
                    let rect = Rect::from_min_size(modal_pos, Vec2::new(win_w, win_h));
                    ui.set_clip_rect(rect);
                    let _ = ui.allocate_rect(rect, Sense::hover());

                    // Exact BlueOrb Apple Dark Glass Sheet + 56px Header Bar
                    paint_sapphire_backdrop(ui.painter(), rect, 14);

                    // Top 56px Header Bar
                    let header_rect = Rect::from_min_size(
                        Pos2::new(rect.left() + 18.0, rect.top()),
                        Vec2::new(rect.width() - 36.0, 56.0),
                    );
                    ui.scope_builder(egui::UiBuilder::new().max_rect(header_rect), |ui| {
                        ui.horizontal_centered(|ui| {
                            ui.label(
                                RichText::new("BlueOrb")
                                    .size(16.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.add_space(6.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&self.game_title)
                                        .size(12.5)
                                        .color(TEXT_SECONDARY),
                                )
                                .truncate(),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if primary_button(ui, 86.0, 28.0, "Resume") {
                                    actions.push(UiAction::Resume);
                                }
                            });
                        });
                    });

                    // Body below the 56px header
                    let body_rect = Rect::from_min_max(
                        Pos2::new(rect.left() + 18.0, rect.top() + 68.0),
                        Pos2::new(rect.right() - 18.0, rect.bottom() - 16.0),
                    );
                    ui.scope_builder(egui::UiBuilder::new().max_rect(body_rect), |ui| {
                        let avail_w = body_rect.width();

                        // Segmented Navigation Tabs (exact same `segmented_pill` as 3DS!)
                        let tabs: [(u8, &str); 4] = [
                            (0, "Game"),
                            (1, "Video"),
                            (2, "Audio"),
                            (3, "Controllers"),
                        ];
                        if let Some(next_tab) = segmented_pill(
                            ui,
                            avail_w,
                            32.0,
                            self.tab as u8,
                            &tabs,
                            "gba_pause_tabs",
                        ) {
                            self.tab = match next_tab {
                                1 => Tab::Video,
                                2 => Tab::Audio,
                                3 => Tab::Controls,
                                _ => Tab::Game,
                            };
                            self.rebind_armed = None;
                            self.hovered_btn = None;
                        }

                        ui.add_space(12.0);

                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let content_w = (avail_w - 6.0).max(240.0);
                                match self.tab {
                                    Tab::Game => {
                                        self.draw_game_tab(ui, content_w, is_fullscreen, &mut actions);
                                    }
                                    Tab::Video => {
                                        self.draw_video_tab(
                                            ui,
                                            content_w,
                                            av,
                                            has_border,
                                            border_enabled,
                                            border_thickness_pct,
                                            border_inner_fit_pct,
                                            &mut actions,
                                        );
                                    }
                                    Tab::Audio => {
                                        self.draw_audio_tab(ui, content_w, av, &mut actions);
                                    }
                                    Tab::Controls => {
                                        self.draw_controls_tab(
                                            ui,
                                            ctx,
                                            content_w,
                                            icfg,
                                            connected_pad_name,
                                            live_gba_pressed_mask,
                                            &mut actions,
                                        );
                                    }
                                }
                            });
                    });
                });

            if self.border_gallery_open {
                self.draw_border_gallery_modal(ctx, &mut actions);
            }
        });

        self.winit_state
            .handle_platform_output(window, full_output.platform_output);

        let screen_descriptor = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [phys_size.0.max(1), phys_size.1.max(1)],
            pixels_per_point: full_output.pixels_per_point,
        };
        let clipped_primitives = egui_ctx.tessellate(
            full_output.shapes,
            full_output.pixels_per_point,
        );

        for (id, delta) in &full_output.textures_delta.set {
            self.renderer.update_texture(device, queue, *id, delta);
        }
        self.renderer.update_buffers(
            device,
            queue,
            encoder,
            &clipped_primitives,
            &screen_descriptor,
        );
        {
            let rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("blueorb_gba_egui_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            let mut rpass = rpass.forget_lifetime();
            self.renderer
                .render(&mut rpass, &clipped_primitives, &screen_descriptor);
        }
        for id in &full_output.textures_delta.free {
            self.renderer.free_texture(id);
        }

        actions
    }

    fn draw_game_tab(
        &self,
        ui: &mut Ui,
        width: f32,
        is_fullscreen: bool,
        actions: &mut Vec<UiAction>,
    ) {
        frosted_card(ui, width, |ui, cw| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Session").size(14.5).strong().color(TEXT_PRIMARY));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new("GBA Native Recomp · BETA")
                            .size(11.5)
                            .monospace()
                            .color(TEXT_SECONDARY),
                    );
                });
            });
            ui.add_space(10.0);
            let cols = if self.has_launcher { 4.0 } else { 3.0 };
            let q_w = ((cw - 8.0 * (cols - 1.0)) / cols).floor();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if primary_button(ui, q_w, 34.0, "Resume (Esc)") {
                    actions.push(UiAction::Resume);
                }
                let fs_lbl = if is_fullscreen { "Windowed" } else { "Fullscreen" };
                if secondary_button(ui, q_w, 34.0, fs_lbl, true) {
                    actions.push(UiAction::ToggleFullscreen);
                }
                if self.has_launcher && secondary_button(ui, q_w, 34.0, "Launcher", true) {
                    actions.push(UiAction::ReturnToLauncher);
                }
                if danger_button(ui, q_w, 34.0, "Quit BlueOrb") {
                    actions.push(UiAction::Quit);
                }
            });
        });

        ui.add_space(12.0);

        frosted_card(ui, width, |ui, _cw| {
            section_title(ui, "Quick Info", None);
            ui.label(
                RichText::new("Press Esc or Guide/Home on your controller at any time to open or close this menu. Saves are written automatically to your BlueOrb GBA save folder (128 KB .sav, Pokémon Bank compatible).")
                    .size(12.0)
                    .color(TEXT_SECONDARY),
            );
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_video_tab(
        &mut self,
        ui: &mut Ui,
        width: f32,
        av: &mut AvConfig,
        has_border: bool,
        border_enabled: bool,
        border_thickness_pct: f32,
        border_inner_fit_pct: f32,
        actions: &mut Vec<UiAction>,
    ) {
        frosted_card(ui, width, |ui, cw| {
            section_title(
                ui,
                "Display",
                Some("Sharp integer-scaled pixels by default — LCD grid is optional."),
            );

            ui.label(RichText::new("Screen Color Profile").size(12.0).color(TEXT_SECONDARY));
            ui.add_space(4.0);
            let cur_screen: u8 = match av.screen.as_str() {
                "backlit" => 1,
                "raw" => 2,
                _ => 0,
            };
            let screen_opts = [(0u8, "Frontlit (SP)"), (1, "Backlit (AGS-101)"), (2, "Raw RGB")];
            if let Some(next) = segmented_pill(ui, cw, 28.0, cur_screen, &screen_opts, "gba_screen") {
                av.screen = match next {
                    1 => "backlit",
                    2 => "raw",
                    _ => "frontlit",
                }
                .to_owned();
                actions.push(UiAction::AvChanged(menu::Changed::Video));
            }

            ui.add_space(12.0);

            ui.label(RichText::new("LCD Motion Blur").size(12.0).color(TEXT_SECONDARY));
            ui.add_space(4.0);
            let cur_resp: u8 = match av.response.as_str() {
                "off" => 1,
                "on" => 2,
                _ => 0,
            };
            let resp_opts = [(0u8, "Smart"), (1, "Off (Crisp)"), (2, "On (Classic)")];
            if let Some(next) = segmented_pill(ui, cw, 28.0, cur_resp, &resp_opts, "gba_resp") {
                av.response = match next {
                    1 => "off",
                    2 => "on",
                    _ => "smart",
                }
                .to_owned();
                actions.push(UiAction::AvChanged(menu::Changed::Video));
            }

            ui.add_space(10.0);

            let mut grid_on = av.grid != "0" && av.grid != "0.0" && av.grid != "off";
            if toggle_row(
                ui,
                cw,
                "LCD Pixel Grid",
                "Optional subtle subpixel dot matrix (OFF by default).",
                &mut grid_on,
            ) {
                av.grid = if grid_on { "auto".to_owned() } else { "0".to_owned() };
                actions.push(UiAction::AvChanged(menu::Changed::Video));
            }

            ui.add_space(4.0);

            let mut vsync = av.video_vsync;
            if toggle_row(
                ui,
                cw,
                "VSync",
                "Synchronize presentation with your display refresh rate.",
                &mut vsync,
            ) {
                av.video_vsync = vsync;
                actions.push(UiAction::AvChanged(menu::Changed::Vsync));
            }
        });

        ui.add_space(10.0);

        frosted_card(ui, width, |ui, cw| {
            section_title(
                ui,
                "Screen Border & Frame",
                Some("Enable, auto-download, or import a custom frame around the 240×160 GBA screen."),
            );

            let mut show_border = border_enabled;
            if toggle_row(
                ui,
                cw,
                "Show Screen Border",
                if has_border {
                    "Custom / downloaded border active."
                } else {
                    "No border installed yet — download or import one below."
                },
                &mut show_border,
            ) {
                actions.push(UiAction::SetBorderEnabled(show_border));
            }

            if has_border {
                ui.add_space(6.0);
                let mut thick = border_thickness_pct.round() as i32;
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Border Thickness")
                            .size(12.0)
                            .color(TEXT_SECONDARY),
                    );
                    let resp = ui.add(
                        egui::Slider::new(&mut thick, 25..=150)
                            .suffix("%")
                            .clamping(egui::SliderClamping::Always),
                    );
                    if resp.changed() {
                        actions.push(UiAction::SetBorderThickness(thick));
                    }
                    if resp.dragged() {
                        self.border_adjust_mode = true;
                    }
                    if secondary_button(ui, 72.0, 22.0, "Auto-Fit", true) {
                        actions.push(UiAction::BorderAutoFit);
                    }
                    if secondary_button(ui, 84.0, 22.0, "Adjust Live", true) {
                        self.border_adjust_mode = true;
                    }
                    if secondary_button(ui, 52.0, 22.0, "Reset", true) {
                        actions.push(UiAction::SetBorderThickness(100));
                        actions.push(UiAction::SetBorderInnerFit(0));
                    }
                });
                let mut fit = border_inner_fit_pct.round() as i32;
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Inner Screen Fit")
                            .size(12.0)
                            .color(TEXT_SECONDARY),
                    );
                    let resp = ui.add(
                        egui::Slider::new(&mut fit, -25..=60)
                            .suffix("%")
                            .clamping(egui::SliderClamping::Always),
                    );
                    if resp.changed() {
                        actions.push(UiAction::SetBorderInnerFit(fit));
                    }
                    if resp.dragged() {
                        self.border_adjust_mode = true;
                    }
                });
            }

            let can_manage = std::env::var_os("BLUEORB_LAUNCHER_EXE")
                .is_some_and(|v| !v.is_empty());
            let has_online = std::env::var("BLUEORB_BORDER_HAS_ONLINE")
                .is_ok_and(|v| v == "1");
            if can_manage {
                let lib_count = list_gba_border_library().len();
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if has_online && primary_button(ui, 126.0, 28.0, "Auto-Download") {
                        actions.push(UiAction::BorderAutoDownload);
                    }
                    if secondary_button(ui, 122.0, 28.0, "Import Image…", true) {
                        actions.push(UiAction::BorderImport);
                    }
                    let browse_lbl = format!("Browse Borders ({})", lib_count + 1);
                    if secondary_button(ui, 152.0, 28.0, &browse_lbl, true) {
                        self.border_gallery_open = true;
                    }
                    if has_border && danger_button(ui, 82.0, 28.0, "Remove") {
                        actions.push(UiAction::BorderRemove);
                    }
                });
            }
        });
    }

    fn get_or_load_border_thumb(
        &mut self,
        ctx: &egui::Context,
        path: &std::path::Path,
    ) -> Option<(egui::TextureId, [usize; 2])> {
        if let Some((tex, sz)) = self.border_thumbs.get(path) {
            return Some((tex.id(), *sz));
        }
        let (img, sz) = decode_bob1_thumbnail(path)?;
        let handle = ctx.load_texture(
            format!("bdr_thumb_{}", path.display()),
            img,
            TextureOptions::LINEAR,
        );
        let id = handle.id();
        self.border_thumbs.insert(path.to_path_buf(), (handle, sz));
        Some((id, sz))
    }

    fn draw_border_gallery_modal(&mut self, ctx: &egui::Context, actions: &mut Vec<UiAction>) {
        let screen = ctx.content_rect();
        let gal_w = (screen.width() - 48.0).clamp(360.0, 590.0);
        let gal_h = (screen.height() - 48.0).clamp(300.0, 460.0);
        let lib_items = list_gba_border_library();
        let has_online = std::env::var("BLUEORB_BORDER_HAS_ONLINE").is_ok_and(|v| v == "1");

        // Dimmed backdrop
        egui::Area::new(egui::Id::new("blueorb_gba_bdr_gal_scrim"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(rect, 0.0, rgba(0, 0, 0, 145));
                if resp.clicked() {
                    self.border_gallery_open = false;
                }
            });

        let panel_pos = Pos2::new(
            screen.center().x - gal_w * 0.5,
            screen.center().y - gal_h * 0.5,
        );
        egui::Area::new(egui::Id::new("blueorb_gba_bdr_gal_win"))
            .order(egui::Order::Foreground)
            .fixed_pos(panel_pos)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.5_f32, SAPPHIRE_BLUE))
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(egui::Margin::same(16))
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(gal_w - 32.0, gal_h - 32.0));
                        ui.set_max_size(Vec2::new(gal_w - 32.0, gal_h - 32.0));

                        // Header
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Border Gallery")
                                    .size(16.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new("— Click any square preview to apply")
                                    .size(12.0)
                                    .color(TEXT_SECONDARY),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if secondary_button(ui, 72.0, 26.0, "Close", true) {
                                    self.border_gallery_open = false;
                                }
                            });
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if has_online && primary_button(ui, 128.0, 26.0, "Auto-Download") {
                                actions.push(UiAction::BorderAutoDownload);
                            }
                            if secondary_button(ui, 124.0, 26.0, "Import Image…", true) {
                                actions.push(UiAction::BorderImport);
                            }
                        });
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(8.0);

                        let cols = 3usize;
                        let gap = 12.0_f32;
                        let avail_w = (gal_w - 40.0).max(260.0);
                        let tile_w = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
                        let img_sz = (tile_w - 16.0).max(64.0);
                        let tile_h = img_sz + 36.0;

                        egui::ScrollArea::vertical()
                            .id_salt("blueorb_gba_bdr_gal_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let total = 1 + lib_items.len();
                                let rows = total.div_ceil(cols);
                                for row in 0..rows {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = gap;
                                        for col in 0..cols {
                                            let idx = row * cols + col;
                                            if idx >= total {
                                                break;
                                            }
                                            let (rect, resp) = ui.allocate_exact_size(
                                                Vec2::new(tile_w, tile_h),
                                                Sense::click(),
                                            );
                                            let hovered = resp.hovered();
                                            let p = ui.painter();
                                            p.rect_filled(
                                                rect,
                                                10.0,
                                                if hovered {
                                                    rgba(48, 54, 68, 245)
                                                } else {
                                                    BG_CARD
                                                },
                                            );
                                            p.rect_stroke(
                                                rect,
                                                10.0,
                                                Stroke::new(
                                                    if hovered { 2.0_f32 } else { 1.0_f32 },
                                                    if hovered { SAPPHIRE_BLUE } else { BORDER_SUBTLE },
                                                ),
                                                StrokeKind::Inside,
                                            );
                                            let img_rect = Rect::from_min_size(
                                                Pos2::new(rect.min.x + 8.0, rect.min.y + 8.0),
                                                Vec2::splat(img_sz),
                                            );
                                            p.rect_filled(img_rect, 7.0, BG_WELL);

                                            if idx == 0 {
                                                let bw = img_sz * 0.70;
                                                let bh = bw * (2.0 / 3.0);
                                                let box_r = Rect::from_center_size(
                                                    img_rect.center(),
                                                    Vec2::new(bw, bh),
                                                );
                                                p.rect_filled(
                                                    box_r,
                                                    6.0,
                                                    Color32::from_rgb(38, 50, 68),
                                                );
                                                p.rect_stroke(
                                                    box_r,
                                                    6.0,
                                                    Stroke::new(1.5_f32, SAPPHIRE_LIGHT),
                                                    StrokeKind::Inside,
                                                );
                                                p.text(
                                                    img_rect.center(),
                                                    Align2::CENTER_CENTER,
                                                    "3:2",
                                                    FontId::proportional(16.0),
                                                    TEXT_PRIMARY,
                                                );
                                                p.text(
                                                    Pos2::new(rect.center().x, img_rect.max.y + 14.0),
                                                    Align2::CENTER_CENTER,
                                                    "Default (Full Screen)",
                                                    FontId::proportional(11.5),
                                                    TEXT_PRIMARY,
                                                );
                                                if resp.clicked() {
                                                    actions.push(UiAction::BorderRemove);
                                                    self.border_gallery_open = false;
                                                }
                                            } else {
                                                let (ref name, ref path) = lib_items[idx - 1];
                                                if let Some((tex_id, sz)) =
                                                    self.get_or_load_border_thumb(ctx, path)
                                                {
                                                    let s = (img_sz / sz[0].max(1) as f32)
                                                        .min(img_sz / sz[1].max(1) as f32);
                                                    let dst = Rect::from_center_size(
                                                        img_rect.center(),
                                                        Vec2::new(sz[0] as f32 * s, sz[1] as f32 * s),
                                                    );
                                                    ui.painter().image(
                                                        tex_id,
                                                        dst,
                                                        Rect::from_min_max(
                                                            Pos2::ZERO,
                                                            Pos2::new(1.0, 1.0),
                                                        ),
                                                        Color32::WHITE,
                                                    );
                                                }
                                                let short_lbl: String = if name.chars().count() > 20 {
                                                    format!("{}…", name.chars().take(19).collect::<String>())
                                                } else {
                                                    name.clone()
                                                };
                                                ui.painter().text(
                                                    Pos2::new(rect.center().x, img_rect.max.y + 14.0),
                                                    Align2::CENTER_CENTER,
                                                    short_lbl,
                                                    FontId::proportional(11.5),
                                                    TEXT_PRIMARY,
                                                );

                                                // Corner delete button
                                                let del_rect = Rect::from_min_size(
                                                    Pos2::new(rect.max.x - 26.0, rect.min.y + 6.0),
                                                    Vec2::splat(20.0),
                                                );
                                                let del_resp = ui.interact(
                                                    del_rect,
                                                    ui.id().with(("gba_bdr_del", idx)),
                                                    Sense::click(),
                                                );
                                                ui.painter().rect_filled(
                                                    del_rect,
                                                    5.0,
                                                    if del_resp.hovered() {
                                                        DANGER_HOVER
                                                    } else {
                                                        rgba(210, 48, 48, 210)
                                                    },
                                                );
                                                ui.painter().text(
                                                    del_rect.center(),
                                                    Align2::CENTER_CENTER,
                                                    "×",
                                                    FontId::proportional(13.0),
                                                    Color32::WHITE,
                                                );
                                                if del_resp.clicked() {
                                                    self.border_thumbs.remove(path);
                                                    actions.push(UiAction::BorderDeleteFromLibrary(
                                                        path.clone(),
                                                    ));
                                                } else if resp.clicked() && !del_resp.hovered() {
                                                    actions.push(UiAction::BorderApplyFromLibrary(
                                                        path.clone(),
                                                    ));
                                                    self.border_gallery_open = false;
                                                }
                                            }
                                        }
                                    });
                                    ui.add_space(gap);
                                }
                            });
                    });
            });
    }

    fn draw_audio_tab(&self, ui: &mut Ui, width: f32, av: &mut AvConfig, actions: &mut Vec<UiAction>) {
        frosted_card(ui, width, |ui, cw| {
            section_title(ui, "Audio Engine", None);
            let mut enh = av.audio_enhanced;
            if toggle_row(
                ui,
                cw,
                "Enhanced Audio (Sinc Resampling)",
                "Band-limited resampling and DC blocking for cleaner GBA sound.",
                &mut enh,
            ) {
                av.audio_enhanced = enh;
                actions.push(UiAction::AvChanged(menu::Changed::Audio));
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_controls_tab(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        width: f32,
        icfg: &mut InputConfig,
        connected_pad_name: Option<&str>,
        live_mask: u16,
        actions: &mut Vec<UiAction>,
    ) {
        // Exact same sub-tabs as BlueOrb 3DS: "Gamepad & Schematic" | "Keyboard & Shortcuts"
        let sub_tabs = [(0u8, "Gamepad & Schematic"), (1, "Keyboard & Shortcuts")];
        if let Some(st) = segmented_pill(
            ui,
            width.min(440.0),
            30.0,
            self.ctrl_sub_tab,
            &sub_tabs,
            "gba_ctrl_sub_tabs",
        ) {
            self.ctrl_sub_tab = st;
            self.rebind_armed = None;
            self.hovered_btn = None;
        }
        ui.add_space(10.0);

        if self.ctrl_sub_tab == 1 {
            // Keyboard & Shortcuts sub-tab (identical card + binding_row layout to 3DS!)
            frosted_card(ui, width, |ui, cw| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Keyboard & Shortcuts")
                            .size(14.5)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if reset_pill_button(ui, "Reset Keys") {
                            let def = InputConfig::default();
                            icfg.keys = def.keys;
                            self.rebind_armed = None;
                            actions.push(UiAction::InputChanged);
                        }
                    });
                });
                ui.add_space(8.0);
                ui.label(
                    RichText::new("Game Controls")
                        .size(12.0)
                        .strong()
                        .color(TEXT_SECONDARY),
                );
                ui.add_space(4.0);

                let order = [
                    GbaButton::A,
                    GbaButton::B,
                    GbaButton::L,
                    GbaButton::R,
                    GbaButton::Start,
                    GbaButton::Select,
                    GbaButton::Up,
                    GbaButton::Down,
                    GbaButton::Left,
                    GbaButton::Right,
                ];
                for btn in order {
                    let waiting = self.rebind_armed == Some(RebindTarget::Key(btn));
                    let badge = if waiting {
                        "Press key...".to_owned()
                    } else {
                        icfg.keys[btn.index()].clone()
                    };
                    let (clicked, _) = binding_row(
                        ui,
                        ("gba_kbd", btn.index()),
                        cw,
                        gba_action_label(btn),
                        &badge,
                        waiting,
                    );
                    if clicked {
                        self.rebind_armed = if waiting {
                            None
                        } else {
                            Some(RebindTarget::Key(btn))
                        };
                    }
                }
                ui.add_space(8.0);
                ui.label(
                    RichText::new("Click any row, then press a key. Esc cancels.")
                        .size(11.5)
                        .color(TEXT_SECONDARY),
                );
            });
            return;
        }

        // Gamepad & Schematic sub-tab (identical to draw_controllers_screen in 3DS!)
        let detected_kind = ControllerKind::detect(connected_pad_name);
        let glyph_choice = GlyphStyle::from_u8(self.glyph_style);
        let active_kind = glyph_choice.schematic_kind(detected_kind);
        let resolved_glyphs = glyph_choice.resolve(active_kind);
        let tex = self.controller_texture(ctx, active_kind);

        // Active Input Device Strip
        egui::Frame::NONE
            .fill(BG_CARD)
            .stroke(Stroke::new(1.2_f32, BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_min_width((width - 26.0).max(200.0));
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Active Input Device")
                                .size(12.0)
                                .strong()
                                .color(TEXT_SECONDARY),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let mode_lbl = match connected_pad_name {
                                Some(name) => format!("Connected: {name}"),
                                None => "Auto (Generic Fallback)".to_owned(),
                            };
                            ui.label(RichText::new(mode_lbl).size(11.5).color(SAPPHIRE_LIGHT));
                        });
                    });
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                        let _ = draw_device_chip(
                            ui,
                            "All Controllers",
                            if connected_pad_name.is_some() {
                                "Use any connected pad"
                            } else {
                                "Auto / Generic fallback"
                            },
                            connected_pad_name.is_some(),
                            true,
                        );
                        if let Some(name) = connected_pad_name {
                            let _ = draw_device_chip(
                                ui,
                                &format!("P1  {name}"),
                                detected_kind.label(),
                                true,
                                false,
                            );
                        }
                        if draw_device_chip(
                            ui,
                            "Keyboard Only",
                            "Switch to Keyboard mapping",
                            false,
                            false,
                        ) {
                            self.ctrl_sub_tab = 1;
                            self.rebind_armed = None;
                        }
                    });
                });
            });

        ui.add_space(12.0);

        let active_name = match connected_pad_name {
            Some(n) => format!("Auto ({n})"),
            None => "Generic Fallback".to_owned(),
        };
        let blueprint_tag = if connected_pad_name.is_none() {
            "Generic Fallback"
        } else if active_kind == ControllerKind::Generic {
            "Unknown -> Generic"
        } else {
            "Auto-Detected"
        };

        let mut next_hovered = None;
        let mut next_rebind = self.rebind_armed;
        let mut next_glyph = self.glyph_style;

        let render_left = |ui: &mut Ui,
                           card_w: f32,
                           icfg: &mut InputConfig,
                           glyph_style: &mut u8,
                           rebind_armed: &mut Option<RebindTarget>,
                           hovered: &mut Option<GbaButton>,
                           actions: &mut Vec<UiAction>| {
            frosted_card(ui, card_w, |ui, cw| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Controller Settings")
                            .size(14.5)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if reset_pill_button(ui, "Reset Defaults") {
                            *icfg = InputConfig::default();
                            *glyph_style = 0;
                            *rebind_armed = None;
                            actions.push(UiAction::InputChanged);
                        }
                    });
                });
                ui.add_space(10.0);

                setting_info_row(ui, "Using", &active_name);
                ui.add_space(10.0);

                ui.label(
                    RichText::new("Button Glyph Style")
                        .size(12.0)
                        .color(TEXT_SECONDARY),
                );
                ui.add_space(4.0);
                if let Some(gs) =
                    segmented_pill(ui, cw, 26.0, *glyph_style, &GlyphStyle::ALL, "gba_glyph")
                {
                    *glyph_style = gs;
                }
                ui.add_space(10.0);

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Stick Deadzone")
                            .size(12.5)
                            .color(TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{:.0}%", icfg.stick_deadzone * 100.0))
                                .size(12.0)
                                .monospace()
                                .color(ACCENT_CYAN),
                        );
                    });
                });
                ui.spacing_mut().slider_width = cw;
                if ui
                    .add(
                        egui::Slider::new(&mut icfg.stick_deadzone, 0.05..=0.60)
                            .show_value(false),
                    )
                    .changed()
                {
                    actions.push(UiAction::InputChanged);
                }

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(8.0);
                ui.label(
                    RichText::new("Button Mapping")
                        .size(12.5)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.add_space(6.0);

                let order = [
                    GbaButton::A,
                    GbaButton::B,
                    GbaButton::L,
                    GbaButton::R,
                    GbaButton::Start,
                    GbaButton::Select,
                    GbaButton::Up,
                    GbaButton::Down,
                    GbaButton::Left,
                    GbaButton::Right,
                ];
                for btn in order {
                    let waiting = *rebind_armed == Some(RebindTarget::Pad(btn));
                    let glyph = if waiting {
                        "Press button...".to_owned()
                    } else {
                        format_pad_glyph(&icfg.pads[btn.index()], resolved_glyphs)
                    };
                    let (clicked, is_hov) = binding_row(
                        ui,
                        ("gba_pad", btn.index()),
                        cw,
                        gba_action_label(btn),
                        &glyph,
                        waiting,
                    );
                    if is_hov {
                        *hovered = Some(btn);
                    }
                    if clicked {
                        *rebind_armed = if waiting {
                            None
                        } else {
                            Some(RebindTarget::Pad(btn))
                        };
                    }
                }
            });
        };

        let render_right = |ui: &mut Ui,
                            card_w: f32,
                            icfg: &InputConfig,
                            hovered: Option<GbaButton>,
                            rebind_armed: &mut Option<RebindTarget>| {
            frosted_card(ui, card_w, |ui, cw| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(active_kind.label())
                            .size(14.5)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(blueprint_tag).size(11.5).color(TEXT_MUTED));
                    });
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Click any callout label or row on the left to remap.")
                        .size(11.3)
                        .color(TEXT_SECONDARY),
                );
                ui.add_space(8.0);
                let diagram_h = (cw * 0.72).clamp(260.0, 380.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(cw, diagram_h), Sense::empty());
                if let Some(btn) = draw_controller_schematic(
                    ui,
                    rect,
                    active_kind,
                    tex.as_ref(),
                    resolved_glyphs,
                    icfg,
                    hovered,
                    *rebind_armed,
                    live_mask,
                ) {
                    let tgt = RebindTarget::Pad(btn);
                    *rebind_armed = if *rebind_armed == Some(tgt) {
                        None
                    } else {
                        Some(tgt)
                    };
                }
            });
        };

        if width >= 620.0 {
            let left_w = (width * 0.42).floor().clamp(250.0, 350.0);
            let right_w = (width - left_w - 14.0).floor().max(260.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                ui.vertical(|ui| {
                    ui.set_min_width(left_w);
                    ui.set_max_width(left_w);
                    render_left(
                        ui,
                        left_w,
                        icfg,
                        &mut next_glyph,
                        &mut next_rebind,
                        &mut next_hovered,
                        actions,
                    );
                });
                ui.vertical(|ui| {
                    ui.set_min_width(right_w);
                    ui.set_max_width(right_w);
                    render_right(ui, right_w, icfg, self.hovered_btn, &mut next_rebind);
                });
            });
        } else {
            render_right(ui, width, icfg, self.hovered_btn, &mut next_rebind);
            ui.add_space(10.0);
            render_left(
                ui,
                width,
                icfg,
                &mut next_glyph,
                &mut next_rebind,
                &mut next_hovered,
                actions,
            );
        }

        self.hovered_btn = next_hovered;
        self.rebind_armed = next_rebind;
        self.glyph_style = next_glyph;
    }
}

// ── Exact BlueOrb Apple Dark Glass Primitives (ported 1:1 from blueorb_controller_ui.rs) ──

fn paint_sapphire_backdrop(painter: &egui::Painter, rect: Rect, rounding: u8) {
    let r = rounding.max(14);
    painter.rect_filled(
        rect.expand(4.0).translate(Vec2::new(0.0, 8.0)),
        CornerRadius::same(r.saturating_add(4)),
        rgba(0, 0, 0, 84),
    );
    painter.rect_filled(rect, CornerRadius::same(r), BG_PANEL);
    let header_h = 56.0f32.min(rect.height());
    let header_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), header_h));
    painter.rect_filled(
        header_rect,
        CornerRadius {
            nw: r,
            ne: r,
            sw: 0,
            se: 0,
        },
        BG_HEADER,
    );
    painter.line_segment(
        [
            Pos2::new(rect.left() + 1.0, rect.top() + header_h),
            Pos2::new(rect.right() - 1.0, rect.top() + header_h),
        ],
        Stroke::new(1.0_f32, BG_HEADER_LINE),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(r),
        Stroke::new(1.0_f32, BORDER_STRONG),
        StrokeKind::Inside,
    );
}

fn frosted_card(ui: &mut Ui, width: f32, body: impl FnOnce(&mut Ui, f32)) {
    let inner_w = (width - 32.0).max(140.0);
    egui::Frame::NONE
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_min_width(inner_w);
                ui.set_max_width(inner_w);
                body(ui, inner_w);
            });
        });
}

fn section_title(ui: &mut Ui, title: &str, subtitle: Option<&str>) {
    ui.label(RichText::new(title).size(14.5).strong().color(TEXT_PRIMARY));
    if let Some(sub) = subtitle {
        ui.add_space(2.0);
        ui.label(RichText::new(sub).size(11.5).color(TEXT_SECONDARY));
    }
    ui.add_space(10.0);
}

fn segmented_pill<T: Copy + PartialEq>(
    ui: &mut Ui,
    width: f32,
    height: f32,
    current: T,
    options: &[(T, &str)],
    id_salt: &str,
) -> Option<T> {
    let mut next = None;
    let count = options.len().max(1) as f32;
    let (outer, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    if ui.is_rect_visible(outer) {
        ui.painter()
            .rect_filled(outer, CornerRadius::same(9), BG_WELL);
        ui.painter().rect_stroke(
            outer,
            CornerRadius::same(9),
            Stroke::new(1.0_f32, BORDER_SUBTLE),
            StrokeKind::Inside,
        );
    }

    let cell_w = (outer.width() - 6.0) / count;
    for (idx, (val, label)) in options.iter().enumerate() {
        let r = Rect::from_min_max(
            Pos2::new(outer.left() + 3.0 + idx as f32 * cell_w, outer.top() + 3.0),
            Pos2::new(
                outer.left() + 3.0 + (idx + 1) as f32 * cell_w,
                outer.bottom() - 3.0,
            ),
        );
        let resp = ui.interact(r, ui.make_persistent_id((id_salt, idx)), Sense::click());
        let active = *val == current;
        if ui.is_rect_visible(r) {
            if active {
                ui.painter()
                    .rect_filled(r, CornerRadius::same(6), SAPPHIRE_BLUE);
                ui.painter().rect_stroke(
                    r,
                    CornerRadius::same(6),
                    Stroke::new(1.0_f32, rgba(255, 255, 255, 52)),
                    StrokeKind::Inside,
                );
            } else if resp.hovered() {
                ui.painter().rect_filled(r, CornerRadius::same(6), SEC_FILL);
            }
            let col = if active {
                Color32::WHITE
            } else if resp.hovered() {
                TEXT_PRIMARY
            } else {
                TEXT_SECONDARY
            };
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                *label,
                FontId::proportional(12.2),
                col,
            );
        }
        if resp.clicked() && !active {
            next = Some(*val);
        }
    }
    next
}

fn toggle_row(ui: &mut Ui, width: f32, title: &str, subtitle: &str, value: &mut bool) -> bool {
    let row_h = if subtitle.is_empty() { 34.0 } else { 46.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, row_h), Sense::click());
    let mut changed = false;
    if resp.clicked() {
        *value = !*value;
        changed = true;
    }
    if ui.is_rect_visible(rect) {
        if resp.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(8), rgba(255, 255, 255, 14));
        }
        let sw = 44.0;
        let sh = 24.0;
        let switch_rect = Rect::from_min_size(
            Pos2::new(rect.right() - sw - 4.0, rect.center().y - sh * 0.5),
            Vec2::new(sw, sh),
        );
        let track_col = if *value {
            APPLE_GREEN
        } else {
            rgba(255, 255, 255, 34)
        };
        ui.painter()
            .rect_filled(switch_rect, CornerRadius::same(12), track_col);
        ui.painter().rect_stroke(
            switch_rect,
            CornerRadius::same(12),
            Stroke::new(1.0_f32, rgba(255, 255, 255, 28)),
            StrokeKind::Inside,
        );
        let knob_r = 9.0;
        let knob_x = if *value {
            switch_rect.right() - 12.0
        } else {
            switch_rect.left() + 12.0
        };
        let knob_center = Pos2::new(knob_x, switch_rect.center().y);
        ui.painter()
            .circle_filled(knob_center + Vec2::new(0.0, 1.0), knob_r, rgba(0, 0, 0, 56));
        ui.painter().circle_filled(knob_center, knob_r, Color32::WHITE);

        let clip = Rect::from_min_max(
            Pos2::new(rect.left() + 6.0, rect.top()),
            Pos2::new(switch_rect.left() - 12.0, rect.bottom()),
        );
        let tp = ui.painter().with_clip_rect(clip);
        if subtitle.is_empty() {
            tp.text(
                Pos2::new(rect.left() + 6.0, rect.center().y),
                Align2::LEFT_CENTER,
                title,
                FontId::proportional(13.0),
                TEXT_PRIMARY,
            );
        } else {
            tp.text(
                Pos2::new(rect.left() + 6.0, rect.top() + 14.0),
                Align2::LEFT_CENTER,
                title,
                FontId::proportional(13.0),
                TEXT_PRIMARY,
            );
            tp.text(
                Pos2::new(rect.left() + 6.0, rect.top() + 31.0),
                Align2::LEFT_CENTER,
                subtitle,
                FontId::proportional(11.3),
                TEXT_SECONDARY,
            );
        }
    }
    changed
}

fn draw_apple_button(
    ui: &mut Ui,
    width: f32,
    height: f32,
    label: &str,
    fill: Color32,
    hover: Color32,
    down: Color32,
    border: Color32,
    text_col: Color32,
    enabled: bool,
) -> bool {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), sense);
    let resp = if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    };
    if ui.is_rect_visible(rect) {
        let bg = if !enabled {
            rgba(255, 255, 255, 10)
        } else if resp.is_pointer_button_down_on() {
            down
        } else if resp.hovered() {
            hover
        } else {
            fill
        };
        ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0_f32, if enabled { border } else { BORDER_SUBTLE }),
            StrokeKind::Inside,
        );
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(12.5),
            if enabled { text_col } else { TEXT_MUTED },
        );
    }
    enabled && resp.clicked()
}

fn primary_button(ui: &mut Ui, width: f32, height: f32, label: &str) -> bool {
    draw_apple_button(
        ui,
        width,
        height,
        label,
        SAPPHIRE_BLUE,
        SAPPHIRE_BLUE_HOVER,
        SAPPHIRE_BLUE_DOWN,
        rgba(255, 255, 255, 42),
        Color32::WHITE,
        true,
    )
}

fn secondary_button(ui: &mut Ui, width: f32, height: f32, label: &str, enabled: bool) -> bool {
    draw_apple_button(
        ui,
        width,
        height,
        label,
        SEC_FILL,
        SEC_HOVER,
        SEC_DOWN,
        BORDER_SUBTLE,
        TEXT_PRIMARY,
        enabled,
    )
}

fn danger_button(ui: &mut Ui, width: f32, height: f32, label: &str) -> bool {
    draw_apple_button(
        ui,
        width,
        height,
        label,
        DANGER_FILL,
        DANGER_HOVER,
        DANGER_FILL,
        DANGER_BORDER,
        Color32::WHITE,
        true,
    )
}

fn reset_pill_button(ui: &mut Ui, label: &str) -> bool {
    secondary_button(ui, 108.0, 26.0, label, true)
}

fn setting_info_row(ui: &mut Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(12.0).color(TEXT_SECONDARY));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(value).size(12.0).color(TEXT_PRIMARY));
        });
    });
}

fn binding_row(
    ui: &mut Ui,
    id_salt: (&str, usize),
    width: f32,
    label: &str,
    badge: &str,
    waiting: bool,
) -> (bool, bool) {
    let (rect, resp) = ui
        .push_id(id_salt, |ui| {
            let (r, resp) = ui.allocate_exact_size(Vec2::new(width, 29.0), Sense::click());
            (r, resp.on_hover_cursor(egui::CursorIcon::PointingHand))
        })
        .inner;
    if ui.is_rect_visible(rect) {
        if waiting {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(6), Color32::from_rgb(24, 62, 108));
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(6),
                Stroke::new(1.2_f32, SAPPHIRE_LIGHT),
                StrokeKind::Inside,
            );
        } else if resp.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(6), Color32::from_rgb(28, 52, 82));
        }
        ui.painter().text(
            Pos2::new(rect.left() + 8.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.3),
            TEXT_PRIMARY,
        );
        let badge_w = 104.0f32.min(width * 0.42);
        let badge_rect = Rect::from_min_max(
            Pos2::new(rect.right() - badge_w - 4.0, rect.top() + 3.0),
            Pos2::new(rect.right() - 4.0, rect.bottom() - 3.0),
        );
        ui.painter().rect_filled(
            badge_rect,
            CornerRadius::same(5),
            if waiting { SAPPHIRE_BLUE } else { BG_WELL },
        );
        ui.painter().rect_stroke(
            badge_rect,
            CornerRadius::same(5),
            Stroke::new(1.0_f32, if waiting { SAPPHIRE_LIGHT } else { BORDER_SUBTLE }),
            StrokeKind::Inside,
        );
        ui.painter().text(
            badge_rect.center(),
            Align2::CENTER_CENTER,
            badge,
            FontId::monospace(11.0),
            if waiting { Color32::WHITE } else { TEXT_PRIMARY },
        );
    }
    (resp.clicked(), resp.hovered())
}

fn truncate_label(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_owned()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn draw_device_chip(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    active_dot: bool,
    selected: bool,
) -> bool {
    let est_w = (title.chars().count().max(subtitle.chars().count()) as f32 * 6.8 + 56.0)
        .clamp(160.0, 260.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(est_w, 42.0), Sense::click());

    if ui.is_rect_visible(rect) {
        let fill = if selected {
            Color32::from_rgb(24, 62, 108)
        } else if resp.hovered() {
            SEC_FILL
        } else {
            BG_WELL
        };
        let stroke = if selected { SAPPHIRE_LIGHT } else { BORDER_SUBTLE };
        ui.painter().rect_filled(rect, CornerRadius::same(7), fill);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(if selected { 1.4_f32 } else { 1.0_f32 }, stroke),
            StrokeKind::Inside,
        );

        let icon_c = Pos2::new(rect.left() + 20.0, rect.center().y);
        let icon_col = if selected { ACCENT_CYAN } else { TEXT_SECONDARY };
        ui.painter().rect_stroke(
            Rect::from_center_size(icon_c, Vec2::new(17.0, 10.5)),
            CornerRadius::same(4),
            Stroke::new(1.2_f32, icon_col),
            StrokeKind::Middle,
        );
        ui.painter()
            .circle_filled(Pos2::new(icon_c.x - 4.0, icon_c.y), 1.3, icon_col);
        ui.painter()
            .circle_filled(Pos2::new(icon_c.x + 4.0, icon_c.y), 1.3, icon_col);

        let dot_col = if active_dot { ACCENT_CYAN } else { TEXT_MUTED };
        ui.painter()
            .circle_filled(Pos2::new(rect.right() - 12.0, rect.center().y), 3.2, dot_col);

        let clip = Rect::from_min_max(
            Pos2::new(rect.left() + 36.0, rect.top() + 3.0),
            Pos2::new(rect.right() - 20.0, rect.bottom() - 3.0),
        );
        let tp = ui.painter().with_clip_rect(clip);
        tp.text(
            Pos2::new(rect.left() + 36.0, rect.center().y - 7.0),
            Align2::LEFT_CENTER,
            truncate_label(title, 24),
            FontId::proportional(12.2),
            if selected { TEXT_PRIMARY } else { TEXT_SECONDARY },
        );
        tp.text(
            Pos2::new(rect.left() + 36.0, rect.center().y + 8.0),
            Align2::LEFT_CENTER,
            truncate_label(subtitle, 26),
            FontId::proportional(10.5),
            TEXT_MUTED,
        );
    }

    resp.clicked()
}

#[allow(clippy::too_many_arguments)]
fn draw_callout(
    ui: &mut Ui,
    id_salt: &str,
    anchor: Pos2,
    elbow: Pos2,
    line_end: Pos2,
    text_pos: Pos2,
    align: Align2,
    action_text: &str,
    glyph_text: &str,
    highlighted: bool,
    pressed: bool,
    waiting: bool,
    clickable: bool,
) -> bool {
    let full = if waiting {
        format!("{action_text} [Press...]")
    } else {
        format!("{action_text} [{glyph_text}]")
    };
    let hit_w = 112.0f32;
    let hit_rect = match align {
        Align2::RIGHT_CENTER => Rect::from_min_max(
            Pos2::new(text_pos.x - hit_w, text_pos.y - 11.0),
            Pos2::new(text_pos.x + 3.0, text_pos.y + 11.0),
        ),
        Align2::LEFT_CENTER => Rect::from_min_max(
            Pos2::new(text_pos.x - 3.0, text_pos.y - 11.0),
            Pos2::new(text_pos.x + hit_w, text_pos.y + 11.0),
        ),
        _ => Rect::from_center_size(text_pos, Vec2::new(hit_w, 22.0)),
    };
    let resp = if clickable {
        Some(
            ui.interact(
                hit_rect,
                ui.make_persistent_id(("gba_callout", id_salt)),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand),
        )
    } else {
        None
    };
    let active = waiting || pressed || highlighted || resp.as_ref().is_some_and(|r| r.hovered());
    let painter = ui.painter();
    let line_col = if pressed {
        APPLE_GREEN
    } else if active {
        ACCENT_CYAN
    } else {
        WIRE_CALLOUT
    };
    let stroke = Stroke::new(if active { 1.6_f32 } else { 1.1_f32 }, line_col);
    painter.circle_filled(anchor, if active { 4.8 } else { 3.6 }, BG_WELL);
    painter.circle_filled(
        anchor,
        if active { 3.2 } else { 2.2 },
        if pressed {
            APPLE_GREEN
        } else if active {
            ACCENT_CYAN
        } else {
            WIRE_PRIMARY
        },
    );
    painter.line_segment([anchor, elbow], stroke);
    painter.line_segment([elbow, line_end], stroke);
    if waiting {
        painter.rect_filled(hit_rect, CornerRadius::same(4), SAPPHIRE_BLUE);
        painter.rect_stroke(
            hit_rect,
            CornerRadius::same(4),
            Stroke::new(1.2_f32, SAPPHIRE_LIGHT),
            StrokeKind::Inside,
        );
    } else if pressed {
        painter.rect_filled(hit_rect, CornerRadius::same(4), rgba(48, 209, 88, 60));
        painter.rect_stroke(
            hit_rect,
            CornerRadius::same(4),
            Stroke::new(1.2_f32, APPLE_GREEN),
            StrokeKind::Inside,
        );
    } else if active && clickable {
        painter.rect_filled(hit_rect, CornerRadius::same(4), Color32::from_rgb(24, 62, 108));
        painter.rect_stroke(
            hit_rect,
            CornerRadius::same(4),
            Stroke::new(1.0_f32, BORDER_STRONG),
            StrokeKind::Inside,
        );
    }
    painter.text(
        text_pos,
        align,
        full,
        FontId::proportional(10.6),
        if active { Color32::WHITE } else { TEXT_PRIMARY },
    );
    resp.is_some_and(|r| r.clicked())
}

#[allow(clippy::too_many_arguments)]
fn draw_controller_schematic(
    ui: &mut Ui,
    rect: Rect,
    kind: ControllerKind,
    texture: Option<&TextureHandle>,
    glyphs: GlyphStyle,
    icfg: &InputConfig,
    hovered_btn: Option<GbaButton>,
    rebind_armed: Option<RebindTarget>,
    live_mask: u16,
) -> Option<GbaButton> {
    if !rect.is_positive() {
        return None;
    }
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), BG_WELL);

    // Subtle technical blueprint grid (exact match to 3DS!)
    let step = 24.0;
    let mut gx = rect.left() + step;
    while gx < rect.right() {
        painter.line_segment(
            [Pos2::new(gx, rect.top() + 1.0), Pos2::new(gx, rect.bottom() - 1.0)],
            Stroke::new(1.0_f32, GRID_LINE),
        );
        gx += step;
    }
    let mut gy = rect.top() + step;
    while gy < rect.bottom() {
        painter.line_segment(
            [Pos2::new(rect.left() + 1.0, gy), Pos2::new(rect.right() - 1.0, gy)],
            Stroke::new(1.0_f32, GRID_LINE),
        );
        gy += step;
    }
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.2_f32, BORDER_SUBTLE),
        StrokeKind::Inside,
    );

    let c = rect.center();
    let col_w = (rect.width() * 0.27).clamp(96.0, 126.0);
    let inner_w = (rect.width() - 2.0 * col_w - 32.0).max(110.0);
    let inner_h = (rect.height() - 64.0).max(100.0);

    let aspect = texture
        .map(|t| {
            let [tw, th] = t.size();
            tw.max(1) as f32 / th.max(1) as f32
        })
        .unwrap_or(1.5);
    let (draw_w, draw_h) = if inner_w / inner_h > aspect {
        (inner_h * aspect, inner_h)
    } else {
        (inner_w, inner_w / aspect)
    };
    let img_rect = Rect::from_center_size(c, Vec2::new(draw_w, draw_h));
    if let Some(tex) = texture {
        painter.image(
            tex.id(),
            img_rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }

    let uv = |u: f32, v: f32| {
        Pos2::new(
            img_rect.left() + img_rect.width() * u,
            img_rect.top() + img_rect.height() * v,
        )
    };

    // Normalized (u, v) anchor coordinates calibrated to each MIT controller PNG (exact match to 3DS!)
    let (
        l_anchor,
        stick_anchor,
        dpad_anchor,
        select_anchor,
        r_anchor,
        a_anchor,
        b_anchor,
        start_anchor,
    ) = match kind {
        ControllerKind::SteamDeck => (
            uv(0.09, 0.04),
            uv(0.16, 0.24),
            uv(0.06, 0.19),
            uv(0.115, 0.10),
            uv(0.91, 0.04),
            uv(0.97, 0.20),
            uv(0.94, 0.27),
            uv(0.885, 0.10),
        ),
        ControllerKind::SteamController => (
            uv(0.21, 0.08),
            uv(0.36, 0.35),
            uv(0.18, 0.26),
            uv(0.33, 0.15),
            uv(0.79, 0.08),
            uv(0.88, 0.26),
            uv(0.82, 0.34),
            uv(0.67, 0.15),
        ),
        ControllerKind::PlayStation => (
            uv(0.18, 0.15),
            uv(0.335, 0.77),
            uv(0.175, 0.525),
            uv(0.255, 0.35),
            uv(0.82, 0.15),
            uv(0.895, 0.525),
            uv(0.82, 0.64),
            uv(0.745, 0.35),
        ),
        ControllerKind::Xbox => (
            uv(0.23, 0.11),
            uv(0.23, 0.44),
            uv(0.36, 0.68),
            uv(0.42, 0.44),
            uv(0.77, 0.11),
            uv(0.84, 0.43),
            uv(0.77, 0.54),
            uv(0.58, 0.44),
        ),
        ControllerKind::NintendoSwitch => (
            uv(0.23, 0.06),
            uv(0.225, 0.32),
            uv(0.35, 0.51),
            uv(0.375, 0.215),
            uv(0.77, 0.06),
            uv(0.84, 0.32),
            uv(0.76, 0.415),
            uv(0.625, 0.215),
        ),
        ControllerKind::Generic => (
            uv(0.25, 0.12),
            uv(0.355, 0.65),
            uv(0.225, 0.44),
            uv(0.42, 0.435),
            uv(0.75, 0.12),
            uv(0.84, 0.44),
            uv(0.78, 0.525),
            uv(0.58, 0.435),
        ),
    };

    let g_a = format_pad_glyph(&icfg.pads[GbaButton::A.index()], glyphs);
    let g_b = format_pad_glyph(&icfg.pads[GbaButton::B.index()], glyphs);
    let g_l = format_pad_glyph(&icfg.pads[GbaButton::L.index()], glyphs);
    let g_r = format_pad_glyph(&icfg.pads[GbaButton::R.index()], glyphs);
    let g_start = format_pad_glyph(&icfg.pads[GbaButton::Start.index()], glyphs);
    let g_select = format_pad_glyph(&icfg.pads[GbaButton::Select.index()], glyphs);

    let left_text_x = rect.left() + col_w;
    let left_line_x = left_text_x + 5.0;
    let left_elbow = left_line_x + 10.0;

    let right_text_x = rect.right() - col_w;
    let right_line_x = right_text_x - 5.0;
    let right_elbow = right_line_x - 10.0;

    let top_y = rect.top() + 26.0;
    let bot_y = rect.bottom() - 24.0;
    let span = ((bot_y - top_y) * 0.5).max(40.0);

    let is_wait = |b: GbaButton| rebind_armed == Some(RebindTarget::Pad(b));
    let is_hi = |b: GbaButton| hovered_btn == Some(b) || is_wait(b);
    let is_pr = |b: GbaButton| (live_mask & b.bit()) != 0;
    let dpad_pressed = (live_mask
        & (GbaButton::Up.bit()
            | GbaButton::Down.bit()
            | GbaButton::Left.bit()
            | GbaButton::Right.bit()))
        != 0;
    let dpad_hi = matches!(
        hovered_btn,
        Some(GbaButton::Up | GbaButton::Down | GbaButton::Left | GbaButton::Right)
    );

    let mut clicked = None;
    if draw_callout(
        ui,
        "l",
        l_anchor,
        Pos2::new(left_elbow, top_y),
        Pos2::new(left_line_x, top_y),
        Pos2::new(left_text_x, top_y),
        Align2::RIGHT_CENTER,
        "L-Button",
        &g_l,
        is_hi(GbaButton::L),
        is_pr(GbaButton::L),
        is_wait(GbaButton::L),
        true,
    ) {
        clicked = Some(GbaButton::L);
    }
    if draw_callout(
        ui,
        "dpad",
        dpad_anchor,
        Pos2::new(left_elbow, c.y - span * 0.28),
        Pos2::new(left_line_x, c.y - span * 0.28),
        Pos2::new(left_text_x, c.y - span * 0.28),
        Align2::RIGHT_CENTER,
        "D-Pad",
        "D-Pad",
        dpad_hi,
        dpad_pressed,
        is_wait(GbaButton::Up),
        true,
    ) {
        clicked = Some(GbaButton::Up);
    }
    draw_callout(
        ui,
        "stick",
        stick_anchor,
        Pos2::new(left_elbow, c.y + span * 0.28),
        Pos2::new(left_line_x, c.y + span * 0.28),
        Pos2::new(left_text_x, c.y + span * 0.28),
        Align2::RIGHT_CENTER,
        "Move",
        "L-Stick",
        false,
        dpad_pressed,
        false,
        false,
    );
    if draw_callout(
        ui,
        "select",
        select_anchor,
        Pos2::new(left_elbow + 12.0, bot_y),
        Pos2::new(left_line_x, bot_y),
        Pos2::new(left_text_x, bot_y),
        Align2::RIGHT_CENTER,
        "Select",
        &g_select,
        is_hi(GbaButton::Select),
        is_pr(GbaButton::Select),
        is_wait(GbaButton::Select),
        true,
    ) {
        clicked = Some(GbaButton::Select);
    }

    if draw_callout(
        ui,
        "r",
        r_anchor,
        Pos2::new(right_elbow, top_y),
        Pos2::new(right_line_x, top_y),
        Pos2::new(right_text_x, top_y),
        Align2::LEFT_CENTER,
        "R-Button",
        &g_r,
        is_hi(GbaButton::R),
        is_pr(GbaButton::R),
        is_wait(GbaButton::R),
        true,
    ) {
        clicked = Some(GbaButton::R);
    }
    if draw_callout(
        ui,
        "a",
        a_anchor,
        Pos2::new(right_elbow, c.y - span * 0.18),
        Pos2::new(right_line_x, c.y - span * 0.18),
        Pos2::new(right_text_x, c.y - span * 0.18),
        Align2::LEFT_CENTER,
        "Confirm",
        &g_a,
        is_hi(GbaButton::A),
        is_pr(GbaButton::A),
        is_wait(GbaButton::A),
        true,
    ) {
        clicked = Some(GbaButton::A);
    }
    if draw_callout(
        ui,
        "b",
        b_anchor,
        Pos2::new(right_elbow, c.y + span * 0.24),
        Pos2::new(right_line_x, c.y + span * 0.24),
        Pos2::new(right_text_x, c.y + span * 0.24),
        Align2::LEFT_CENTER,
        "Cancel",
        &g_b,
        is_hi(GbaButton::B),
        is_pr(GbaButton::B),
        is_wait(GbaButton::B),
        true,
    ) {
        clicked = Some(GbaButton::B);
    }
    if draw_callout(
        ui,
        "start",
        start_anchor,
        Pos2::new(right_elbow - 12.0, bot_y),
        Pos2::new(right_line_x, bot_y),
        Pos2::new(right_text_x, bot_y),
        Align2::LEFT_CENTER,
        "Start",
        &g_start,
        is_hi(GbaButton::Start),
        is_pr(GbaButton::Start),
        is_wait(GbaButton::Start),
        true,
    ) {
        clicked = Some(GbaButton::Start);
    }

    clicked
}

fn list_gba_border_library() -> Vec<(String, std::path::PathBuf)> {
    let mut items = Vec::new();
    if let Some(bdr_env) = std::env::var_os("BLUEORB_BORDER_FILE") {
        if let Some(parent) = std::path::Path::new(&bdr_env).parent() {
            let lib_dir = parent.join("library");
            if let Ok(rd) = std::fs::read_dir(&lib_dir) {
                for entry in rd.flatten() {
                    let p = entry.path();
                    if p.is_file()
                        && p.extension()
                            .is_some_and(|e| e.eq_ignore_ascii_case("bdr"))
                    {
                        if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                            items.push((stem.replace('_', " "), p));
                        }
                    }
                }
            }
            items.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
        }
    }
    items
}

fn decode_bob1_thumbnail(path: &std::path::Path) -> Option<(ColorImage, [usize; 2])> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 28 || &bytes[0..4] != b"BOB1" {
        return None;
    }
    let w = u32::from_le_bytes(bytes[4..8].try_into().ok()?) as usize;
    let h = u32::from_le_bytes(bytes[8..12].try_into().ok()?) as usize;
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        return None;
    }
    let expected = 28usize.checked_add(w.checked_mul(h)?.checked_mul(4)?)?;
    if bytes.len() < expected {
        return None;
    }
    let rgba = &bytes[28..expected];
    let (tw, th) = if w > 160 || h > 160 {
        if w >= h {
            (160usize, (h * 160 / w).max(1))
        } else {
            ((w * 160 / h).max(1), 160usize)
        }
    } else {
        (w, h)
    };
    let mut small = Vec::with_capacity(tw * th * 4);
    for y in 0..th {
        let sy = y * h / th;
        for x in 0..tw {
            let sx = x * w / tw;
            let off = (sy * w + sx) * 4;
            small.extend_from_slice(&rgba[off..off + 4]);
        }
    }
    let img = ColorImage::from_rgba_unmultiplied([tw, th], &small);
    Some((img, [tw, th]))
}
