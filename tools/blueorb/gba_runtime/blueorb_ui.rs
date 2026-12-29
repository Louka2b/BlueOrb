//! BlueOrb Apple Dark Glass Pause Menu for GBA (`gba-recomp`), rendered at full native
//! window resolution via `egui` + `egui-wgpu` on top of the live GBA framebuffer.
//!
//! Matches the exact BlueOrb GB/GBC & 3DS pause menu aesthetic:
//! - Rounded frosted sapphire glass panel with header + BETA badge + live game title
//! - Segmented tabs: Game | Video | Audio | Controls
//! - Optional LCD Pixel Grid (OFF by default — zero dots on screen unless enabled!)
//! - Full mouse + keyboard support with Return to Launcher & Quit Game (saves)

use std::sync::Arc;

use egui::{
    Align, Align2, Color32, CornerRadius, Layout, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};
use input_config::AvConfig;
use winit::window::Window;

const BG_PANEL: Color32 = Color32::from_rgba_premultiplied(12, 17, 30, 242);
const BG_CARD: Color32 = Color32::from_rgba_premultiplied(20, 28, 46, 224);
const BG_WELL: Color32 = Color32::from_rgba_premultiplied(11, 15, 26, 230);
const ACCENT_SAPPHIRE: Color32 = Color32::from_rgb(30, 144, 255);
const ACCENT_CYAN: Color32 = Color32::from_rgb(90, 200, 250);
const ACCENT_GREEN: Color32 = Color32::from_rgb(48, 209, 88);
const ACCENT_DANGER: Color32 = Color32::from_rgb(220, 58, 66);
const ACCENT_DANGER_HV: Color32 = Color32::from_rgb(240, 74, 82);
const BORDER_SUBTLE: Color32 = Color32::from_rgba_premultiplied(255, 255, 255, 26);
const BORDER_STRONG: Color32 = Color32::from_rgba_premultiplied(90, 175, 255, 110);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(240, 245, 255);
const TEXT_SECONDARY: Color32 = Color32::from_rgb(154, 170, 198);
const TEXT_MUTED: Color32 = Color32::from_rgb(110, 126, 154);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Game,
    Video,
    Audio,
    Controls,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UiAction {
    Resume,
    ToggleFullscreen,
    ReturnToLauncher,
    Quit,
    AvChanged(menu::Changed),
}

pub struct BlueOrbGbaUi {
    ctx: egui::Context,
    winit_state: egui_winit::State,
    renderer: egui_wgpu::Renderer,
    tab: Tab,
    game_title: String,
    has_launcher: bool,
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
            game_title,
            has_launcher,
        }
    }

    pub fn on_window_event(&mut self, window: &Window, event: &winit::event::WindowEvent) -> bool {
        self.winit_state.on_window_event(window, event).consumed
    }

    pub fn reset(&mut self) {
        self.tab = Tab::Game;
    }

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
    ) -> Vec<UiAction> {
        let mut actions = Vec::new();
        let raw_input = self.winit_state.take_egui_input(window);
        let egui_ctx = self.ctx.clone();
        let full_output = egui_ctx.run(raw_input, |ctx| {
            let screen = ctx.content_rect();

            // Dimmed frosted scrim over frozen GBA game frame
            egui::Area::new(egui::Id::new("blueorb_gba_scrim"))
                .order(egui::Order::Background)
                .fixed_pos(screen.min)
                .interactable(false)
                .show(ctx, |ui| {
                    ui.painter().rect_filled(
                        screen,
                        CornerRadius::ZERO,
                        Color32::from_rgba_unmultiplied(6, 10, 18, 178),
                    );
                });

            let win_w = (screen.width() - 36.0).clamp(360.0, 620.0);
            let win_h = (screen.height() - 36.0).clamp(320.0, 480.0);

            egui::Area::new(egui::Id::new("blueorb_gba_pause_modal"))
                .order(egui::Order::Foreground)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_min_size(Vec2::new(win_w, win_h));
                    ui.set_max_size(Vec2::new(win_w, win_h));
                    let rect = Rect::from_min_size(ui.max_rect().min, Vec2::new(win_w, win_h));

                    // Apple Dark Glass Panel + Sapphire Rim
                    ui.painter().rect_filled(rect, CornerRadius::same(16), BG_PANEL);
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same(16),
                        Stroke::new(1.2_f32, BORDER_STRONG),
                        StrokeKind::Inside,
                    );

                    ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink(18.0)), |ui| {
                        // Top Header Bar
                        ui.horizontal(|ui| {
                            // Sapphire orb dot
                            let (orb_r, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                            ui.painter().circle_filled(orb_r.center(), 10.0, ACCENT_SAPPHIRE);
                            ui.painter().circle_filled(
                                Pos2::new(orb_r.center().x - 3.0, orb_r.center().y - 3.0),
                                3.0,
                                Color32::from_rgba_unmultiplied(255, 255, 255, 190),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("BlueOrb")
                                    .size(17.5)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                            egui::Frame::NONE
                                .fill(Color32::from_rgb(235, 138, 18))
                                .corner_radius(CornerRadius::same(5))
                                .inner_margin(egui::Margin::symmetric(6, 1))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new("GBA · BETA")
                                            .size(9.5)
                                            .strong()
                                            .monospace()
                                            .color(Color32::from_rgb(18, 12, 6)),
                                    );
                                });
                            ui.add_space(4.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&self.game_title)
                                        .size(12.5)
                                        .color(TEXT_SECONDARY),
                                )
                                .truncate(),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pill_button(ui, 78.0, 26.0, "Resume", ACCENT_SAPPHIRE, Color32::WHITE) {
                                    actions.push(UiAction::Resume);
                                }
                            });
                        });

                        ui.add_space(12.0);

                        // Apple Segmented Tab Bar
                        let avail_w = ui.available_width();
                        egui::Frame::NONE
                            .fill(BG_WELL)
                            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(egui::Margin::same(3))
                            .show(ui, |ui| {
                                ui.set_width(avail_w);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    let tabs = [
                                        (Tab::Game, "Game"),
                                        (Tab::Video, "Video"),
                                        (Tab::Audio, "Audio"),
                                        (Tab::Controls, "Controls"),
                                    ];
                                    let tw = ((avail_w - 18.0) / tabs.len() as f32).floor();
                                    for (t, lbl) in tabs {
                                        let active = self.tab == t;
                                        let fill = if active {
                                            ACCENT_SAPPHIRE
                                        } else {
                                            Color32::TRANSPARENT
                                        };
                                        let txt_col = if active { Color32::WHITE } else { TEXT_SECONDARY };
                                        let btn = egui::Button::new(
                                            RichText::new(lbl).size(12.2).strong().color(txt_col),
                                        )
                                        .fill(fill)
                                        .stroke(Stroke::NONE)
                                        .corner_radius(CornerRadius::same(7));
                                        if ui.add_sized(Vec2::new(tw, 26.0), btn).clicked() {
                                            self.tab = t;
                                        }
                                    }
                                });
                            });

                        ui.add_space(12.0);

                        // Scrollable Tab Content
                        let body_h = (ui.available_height() - 26.0).max(120.0);
                        egui::ScrollArea::vertical()
                            .id_salt("blueorb_gba_menu_scroll")
                            .max_height(body_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                match self.tab {
                                    Tab::Game => self.draw_game_tab(ui, is_fullscreen, &mut actions),
                                    Tab::Video => self.draw_video_tab(ui, av, &mut actions),
                                    Tab::Audio => self.draw_audio_tab(ui, av, &mut actions),
                                    Tab::Controls => self.draw_controls_tab(ui),
                                }
                            });

                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Esc / F1: Resume  ·  Saves flush automatically every 5s & on exit")
                                    .size(10.5)
                                    .color(TEXT_MUTED),
                            );
                        });
                    });
                });
        });

        self.winit_state
            .handle_platform_output(window, full_output.platform_output);

        let screen_desc = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [phys_size.0.max(1), phys_size.1.max(1)],
            pixels_per_point: window.scale_factor() as f32,
        };
        let tris = self
            .ctx
            .tessellate(full_output.shapes, full_output.pixels_per_point);

        for (id, delta) in &full_output.textures_delta.set {
            self.renderer.update_texture(device, queue, *id, delta);
        }
        self.renderer
            .update_buffers(device, queue, encoder, &tris, &screen_desc);

        {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("blueorb-gba-egui-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            let mut pass = pass.forget_lifetime();
            self.renderer.render(&mut pass, &tris, &screen_desc);
        }

        for id in &full_output.textures_delta.free {
            self.renderer.free_texture(id);
        }

        actions
    }

    fn draw_game_tab(&self, ui: &mut Ui, is_fullscreen: bool, actions: &mut Vec<UiAction>) {
        frosted_card(ui, "SESSION", |ui| {
            let w = ui.available_width();
            if pill_button(ui, w, 36.0, "Resume Game", ACCENT_SAPPHIRE, Color32::WHITE) {
                actions.push(UiAction::Resume);
            }
            ui.add_space(8.0);
            let fs_lbl = if is_fullscreen {
                "Exit Fullscreen"
            } else {
                "Enter Fullscreen"
            };
            if secondary_button(ui, w, 34.0, fs_lbl) {
                actions.push(UiAction::ToggleFullscreen);
            }
            ui.add_space(10.0);

            if self.has_launcher {
                let half = ((w - 8.0) * 0.5).floor();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if pill_button(
                        ui,
                        half,
                        36.0,
                        "Return to Launcher",
                        Color32::from_rgb(28, 128, 78),
                        Color32::WHITE,
                    ) {
                        actions.push(UiAction::ReturnToLauncher);
                    }
                    if danger_button(ui, half, 36.0, "Quit Game (Saves)") {
                        actions.push(UiAction::Quit);
                    }
                });
            } else if danger_button(ui, w, 36.0, "Quit Game (Saves)") {
                actions.push(UiAction::Quit);
            }
        });
    }

    fn draw_video_tab(&self, ui: &mut Ui, av: &mut AvConfig, actions: &mut Vec<UiAction>) {
        frosted_card(ui, "LCD PIXEL GRID (OPTIONAL)", |ui| {
            ui.label(
                RichText::new("Clean sharp pixels by default (no dots). Turn on an optional GBA LCD grid anytime.")
                    .size(11.2)
                    .color(TEXT_SECONDARY),
            );
            ui.add_space(8.0);
            let presets: [(&str, &str); 5] = [
                ("0.0", "Off (Clean)"),
                ("0.2", "Subtle"),
                ("0.5", "Medium"),
                ("0.8", "Strong"),
                ("auto", "Auto"),
            ];
            let w = ui.available_width();
            let bw = ((w - 24.0) / presets.len() as f32).floor();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (val, lbl) in presets {
                    let selected = av.grid.eq_ignore_ascii_case(val);
                    let fill = if selected {
                        ACCENT_SAPPHIRE
                    } else {
                        BG_WELL
                    };
                    let btn = egui::Button::new(
                        RichText::new(lbl)
                            .size(11.5)
                            .strong()
                            .color(if selected { Color32::WHITE } else { TEXT_PRIMARY }),
                    )
                    .fill(fill)
                    .stroke(Stroke::new(1.0_f32, if selected { ACCENT_CYAN } else { BORDER_SUBTLE }))
                    .corner_radius(CornerRadius::same(8));
                    if ui.add_sized(Vec2::new(bw, 30.0), btn).clicked() && !selected {
                        av.grid = val.to_owned();
                        actions.push(UiAction::AvChanged(menu::Changed::Video));
                    }
                }
            });
        });

        ui.add_space(10.0);

        frosted_card(ui, "SCREEN COLOR & DISPLAY", |ui| {
            let models: [(&str, &str); 5] = [
                ("raw", "Raw"),
                ("backlit", "Backlit SP"),
                ("frontlit", "Frontlit"),
                ("unlit", "Unlit"),
                ("classic", "Classic"),
            ];
            ui.label(RichText::new("Color Model").size(11.5).color(TEXT_SECONDARY));
            ui.add_space(4.0);
            let w = ui.available_width();
            let bw = ((w - 24.0) / models.len() as f32).floor();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (val, lbl) in models {
                    let selected = av.screen.eq_ignore_ascii_case(val);
                    let btn = egui::Button::new(
                        RichText::new(lbl)
                            .size(11.3)
                            .color(if selected { Color32::WHITE } else { TEXT_PRIMARY }),
                    )
                    .fill(if selected { ACCENT_SAPPHIRE } else { BG_WELL })
                    .stroke(Stroke::new(1.0_f32, if selected { ACCENT_CYAN } else { BORDER_SUBTLE }))
                    .corner_radius(CornerRadius::same(8));
                    if ui.add_sized(Vec2::new(bw, 28.0), btn).clicked() && !selected {
                        av.screen = val.to_owned();
                        actions.push(UiAction::AvChanged(menu::Changed::Video));
                    }
                }
            });

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("VSync").size(12.2).color(TEXT_PRIMARY));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let lbl = if av.video_vsync { "ON" } else { "OFF" };
                    let fill = if av.video_vsync { ACCENT_GREEN } else { BG_WELL };
                    let tc = if av.video_vsync { Color32::from_rgb(10, 22, 14) } else { TEXT_SECONDARY };
                    if pill_button(ui, 68.0, 26.0, lbl, fill, tc) {
                        av.video_vsync = !av.video_vsync;
                        actions.push(UiAction::AvChanged(menu::Changed::Vsync));
                    }
                });
            });
        });
    }

    fn draw_audio_tab(&self, ui: &mut Ui, av: &mut AvConfig, actions: &mut Vec<UiAction>) {
        frosted_card(ui, "AUDIO OUTPUT", |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Enhanced Audio (Sinc Resampling)")
                            .size(12.8)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new("Band-limited resampling and DC blocking for cleaner GBA sound.")
                            .size(11.2)
                            .color(TEXT_SECONDARY),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let lbl = if av.audio_enhanced { "ON" } else { "OFF" };
                    let fill = if av.audio_enhanced { ACCENT_GREEN } else { BG_WELL };
                    let tc = if av.audio_enhanced { Color32::from_rgb(10, 22, 14) } else { TEXT_SECONDARY };
                    if pill_button(ui, 68.0, 28.0, lbl, fill, tc) {
                        av.audio_enhanced = !av.audio_enhanced;
                        actions.push(UiAction::AvChanged(menu::Changed::Audio));
                    }
                });
            });
        });
    }

    fn draw_controls_tab(&self, ui: &mut Ui) {
        frosted_card(ui, "DEFAULT KEYBOARD & CONTROLLER", |ui| {
            let rows = [
                ("D-Pad", "Arrow Keys / Controller D-Pad or Left Stick"),
                ("A / B", "Z / X  ·  South / East (Controller)"),
                ("L / R", "A / S  ·  LB / RB (Controller)"),
                ("Start / Select", "Enter / Right Shift  ·  Start / Back"),
                ("Pause Menu", "Esc / F1  ·  Guide Button"),
            ];
            for (k, v) in rows {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(k).size(12.0).strong().color(ACCENT_CYAN));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(v).size(11.5).color(TEXT_PRIMARY));
                    });
                });
                ui.add_space(4.0);
            }
        });
    }
}

fn frosted_card(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    let w = ui.available_width();
    egui::Frame::NONE
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_min_width((w - 26.0).max(160.0));
            ui.label(
                RichText::new(title)
                    .size(10.5)
                    .strong()
                    .monospace()
                    .color(ACCENT_CYAN),
            );
            ui.add_space(8.0);
            body(ui);
        });
}

fn pill_button(ui: &mut Ui, w: f32, h: f32, label: &str, fill: Color32, text: Color32) -> bool {
    let btn = egui::Button::new(RichText::new(label).size(12.5).strong().color(text))
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 48)))
        .corner_radius(CornerRadius::same(9));
    ui.add_sized(Vec2::new(w, h), btn).clicked()
}

fn secondary_button(ui: &mut Ui, w: f32, h: f32, label: &str) -> bool {
    let btn = egui::Button::new(RichText::new(label).size(12.5).strong().color(TEXT_PRIMARY))
        .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 16))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 36)))
        .corner_radius(CornerRadius::same(9));
    ui.add_sized(Vec2::new(w, h), btn).clicked()
}

fn danger_button(ui: &mut Ui, w: f32, h: f32, label: &str) -> bool {
    let btn = egui::Button::new(RichText::new(label).size(12.5).strong().color(Color32::WHITE))
        .fill(ACCENT_DANGER)
        .stroke(Stroke::new(1.0_f32, ACCENT_DANGER_HV))
        .corner_radius(CornerRadius::same(9));
    ui.add_sized(Vec2::new(w, h), btn).clicked()
}
