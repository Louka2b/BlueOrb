//! egui, fed the window's events and turned into an overlay the presenters draw over the screens

use egui::epaint::Primitive;
use egui::{TextureId, ViewportId};
use winit::event::WindowEvent;
use winit::window::Window;

use zakuro_gpu::{Overlay, OverlayMesh, OverlayTexture, OverlayVertex};

pub struct Gui {
    pub ctx: egui::Context,
    state: egui_winit::State,
}

impl Gui {
    pub fn new(window: &Window) -> Gui {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts(system_fonts()));
        apply_blueorb_console_theme(&ctx);
        let state = egui_winit::State::new(
            ctx.clone(),
            ViewportId::ROOT,
            window,
            Some(window.scale_factor() as f32),
            None,
            Some(8192),
        );
        Gui { ctx, state }
    }

    /// hands egui an event, true when it wants it for itself
    pub fn event(&mut self, window: &Window, event: &WindowEvent) -> bool {
        self.state.on_window_event(window, event).consumed
    }

    /// is egui using the keyboard or the pointer, then the game shouldn't see them
    pub fn wants_keyboard(&self) -> bool {
        self.ctx.egui_wants_keyboard_input()
    }

    pub fn wants_pointer(&self) -> bool {
        self.ctx.egui_wants_pointer_input()
    }

    /// runs the interface for a frame and returns what to draw
    pub fn frame(&mut self, window: &Window, ui: impl FnMut(&mut egui::Ui)) -> Overlay {
        // BLUEORB_OVERLAY_DPI_SYNC
        let mut input = self.state.take_egui_input(window);
        let scale = window.scale_factor() as f32;
        let size = window.inner_size();
        if scale > 0.0 && size.width > 0 && size.height > 0 {
            if let Some(vp) = input.viewports.get_mut(&ViewportId::ROOT) {
                vp.native_pixels_per_point = Some(scale);
            }
            input.screen_rect = Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(size.width as f32 / scale, size.height as f32 / scale),
            ));
        }
        let mut output = self.ctx.run_ui(input, ui);
        self.state.handle_platform_output(window, output.platform_output);
        let pixels_per_point = output.pixels_per_point;

        let textures = std::mem::take(&mut output.textures_delta.set)
            .into_iter()
            .flat_map(|(id, deltas)| {
                deltas.into_iter().map(move |delta| {
                    let egui::ImageData::Color(image) = &delta.image;
                    OverlayTexture {
                        id: texture(id),
                        offset: delta.pos.map(|[x, y]| [x as u32, y as u32]),
                        size: [image.width() as u32, image.height() as u32],
                        pixels: image.pixels.iter().flat_map(|color| color.to_array()).collect(),
                        linear: delta.options.magnification == egui::TextureFilter::Linear,
                    }
                })
            })
            .collect();
        let meshes = self
            .ctx
            .tessellate(output.shapes, pixels_per_point)
            .into_iter()
            .filter_map(|clipped| {
                let Primitive::Mesh(mesh) = clipped.primitive else { return None };
                let rect = clipped.clip_rect;
                let pixel = |value: f32, most: u32| ((value * pixels_per_point).round().max(0.0) as u32).min(most);
                Some(OverlayMesh {
                    texture: texture(mesh.texture_id),
                    clip: [
                        pixel(rect.min.x, size.width),
                        pixel(rect.min.y, size.height),
                        pixel(rect.max.x, size.width),
                        pixel(rect.max.y, size.height),
                    ],
                    vertices: mesh
                        .vertices
                        .iter()
                        .map(|vertex| OverlayVertex {
                            position: [vertex.pos.x * pixels_per_point, vertex.pos.y * pixels_per_point],
                            uv: [vertex.uv.x, vertex.uv.y],
                            color: vertex.color.to_array(),
                        })
                        .collect(),
                    indices: mesh.indices,
                })
            })
            .collect();
        let free = std::mem::take(&mut output.textures_delta.free).into_iter().map(texture).collect();
        Overlay { textures, meshes, free, screen_size: [size.width, size.height] }
    }
}

/// egui's two kinds of texture in one space of ids
fn texture(id: TextureId) -> u64 {
    match id {
        TextureId::Managed(n) => n * 2,
        TextureId::User(n) => n * 2 + 1,
    }
}

/// egui's own fonts, then extra ones to fall back on for what they lack
/// game names come in Japanese, Korean and Chinese, egui's fonts have none of those chars and drew them as boxes (tofu)
fn fonts(extra: Vec<Vec<u8>>) -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    for (i, font) in extra.into_iter().enumerate() {
        let name = format!("system {i}");
        fonts.font_data.insert(name.clone(), std::sync::Arc::new(egui::FontData::from_owned(font)));
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts.families.entry(family).or_default().push(name.clone());
        }
    }
    fonts
}

/// the system's fonts for Japanese, Korean and Chinese, the first one there of each kind that has the kind's chars
fn system_fonts() -> Vec<Vec<u8>> {
    font_candidates()
        .into_iter()
        .filter_map(|(character, paths)| first_drawing(character, paths.iter().filter_map(|path| std::fs::read(path).ok())))
        .collect()
}

/// the first of fonts w/ a glyph for character, fontconfig names a font even when the system has none for the language asked for
fn first_drawing(character: char, fonts: impl IntoIterator<Item = Vec<u8>>) -> Option<Vec<u8>> {
    use ab_glyph::Font;
    fonts.into_iter().find(|font| ab_glyph::FontRef::try_from_slice_and_index(font, 0).is_ok_and(|font| font.glyph_id(character).0 != 0))
}

/// where Windows keeps fonts for Japanese, Korean and Chinese, each kind a char of its own and the fonts to try in turn
#[cfg(windows)]
fn font_candidates() -> Vec<(char, Vec<std::path::PathBuf>)> {
    let folder = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
    let kinds: [(char, &[&str]); 3] = [('あ', &["YuGothM.ttc", "meiryo.ttc", "msgothic.ttc"]), ('한', &["malgun.ttf"]), ('汉', &["msyh.ttc", "simsun.ttc"])];
    kinds.iter().map(|(character, names)| (*character, names.iter().map(|name| folder.join(name)).collect())).collect()
}

/// where macOS keeps fonts for Japanese, Korean and Chinese
#[cfg(target_os = "macos")]
fn font_candidates() -> Vec<(char, Vec<std::path::PathBuf>)> {
    let kinds: [(char, &[&str]); 3] = [
        ('あ', &["/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc", "/System/Library/Fonts/Hiragino Sans GB.ttc"]),
        ('한', &["/System/Library/Fonts/AppleSDGothicNeo.ttc"]),
        ('汉', &["/System/Library/Fonts/PingFang.ttc"]),
    ];
    kinds.iter().map(|(character, paths)| (*character, paths.iter().map(std::path::PathBuf::from).collect())).collect()
}

/// where Linux distros put Noto's collection, which has Japanese, Korean and Chinese all in one,
/// or else the font fontconfig picks for Japanese
#[cfg(all(unix, not(target_os = "macos")))]
fn font_candidates() -> Vec<(char, Vec<std::path::PathBuf>)> {
    let mut paths: Vec<std::path::PathBuf> = [
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
    ]
    .iter()
    .map(std::path::PathBuf::from)
    .collect();
    if !paths.iter().any(|path| path.exists()) {
        let matched = std::process::Command::new("fc-match").args(["--format=%{file}", ":lang=ja"]).output();
        if let Some(output) = matched.ok().filter(|output| output.status.success()) {
            paths.push(String::from_utf8_lossy(&output.stdout).into_owned().into());
        }
    }
    vec![('あ', paths)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::epaint::text::{Fonts, TextOptions};

    /// Japanese names have every char to draw w/ the system's fonts, where the system has them, and none w/ egui's alone
    /// only their Japanese chars get asked about,
    /// epaint says no for any char the font w/ its replacement glyph has, Hack's letters for monospace among them
    #[test]
    fn japanese_names_are_drawn_with_the_system_fonts() {
        let name = "イナズマイレブン・クロノストーン";
        let mut plain = Fonts::new(TextOptions::default(), fonts(Vec::new()));
        assert!(!plain.has_glyphs(&egui::FontId::proportional(14.0), name), "egui's own fonts have no Japanese");
        let found = system_fonts();
        if first_drawing('あ', found.clone()).is_none() {
            eprintln!("no font for Japanese on this system");
            return;
        }
        let mut with = Fonts::new(TextOptions::default(), fonts(found));
        for font in [egui::FontId::proportional(14.0), egui::FontId::monospace(14.0)] {
            assert!(with.has_glyphs(&font, name), "{font:?}");
        }
    }

    /// a font w/o the chars asked for gets passed over, like the one fontconfig names on a system w/ no font for Japanese
    #[test]
    fn fonts_without_japanese_are_passed_over() {
        let latin = egui::FontDefinitions::default().font_data["Ubuntu-Light"].font.to_vec();
        assert_eq!(first_drawing('あ', [latin.clone()]), None);
        assert_eq!(first_drawing('A', [latin.clone()]), Some(latin));
    }
}

// BLUEORB_CONSOLE_THEME
fn apply_blueorb_console_theme(ctx: &egui::Context) {
    use egui::{Color32, CornerRadius, CursorIcon, FontFamily, FontId, Shadow, Stroke, TextStyle, Theme};
    ctx.set_theme(Theme::Dark);
    ctx.all_styles_mut(|style| {
        // Apple-style typography: SF Pro-like, clean and modern
        style.text_styles.insert(TextStyle::Small, FontId::new(11.5, FontFamily::Proportional));
        style.text_styles.insert(TextStyle::Body, FontId::new(13.0, FontFamily::Proportional));
        style.text_styles.insert(TextStyle::Button, FontId::new(13.0, FontFamily::Proportional));
        style.text_styles.insert(TextStyle::Heading, FontId::new(18.0, FontFamily::Proportional));
        style.text_styles.insert(TextStyle::Monospace, FontId::new(12.0, FontFamily::Monospace));

        // Generous spacing for Apple's clean aesthetic
        style.spacing.item_spacing = egui::vec2(10.0, 8.0);
        style.spacing.button_padding = egui::vec2(16.0, 8.0);
        style.spacing.window_margin = egui::Margin::same(16);

        let v = &mut style.visuals;
        v.dark_mode = true;
        // Apple's dark mode: deep blacks with subtle warmth
        v.window_fill = Color32::from_rgb(28, 28, 30);
        v.panel_fill = Color32::from_rgb(28, 28, 30);
        v.faint_bg_color = Color32::from_rgb(36, 36, 38);
        v.extreme_bg_color = Color32::from_rgb(18, 18, 20);
        v.code_bg_color = Color32::from_rgb(18, 18, 20);
        // Larger corner radius for Apple's rounded aesthetic
        v.window_corner_radius = CornerRadius::same(12);
        v.menu_corner_radius = CornerRadius::same(10);
        // Subtle borders
        v.window_stroke = Stroke::new(0.5, Color32::from_rgb(60, 60, 64));
        // Soft, diffused shadows like macOS
        v.window_shadow = Shadow {
            offset: [0, 12],
            blur: 32,
            spread: 0,
            color: Color32::from_black_alpha(100),
        };
        v.popup_shadow = Shadow {
            offset: [0, 6],
            blur: 20,
            spread: 0,
            color: Color32::from_black_alpha(80),
        };
        v.slider_trailing_fill = true;
        v.interact_cursor = Some(CursorIcon::PointingHand);
        // Apple's system blue accent
        v.selection.bg_fill = Color32::from_rgb(10, 132, 255);
        v.selection.stroke = Stroke::new(1.0, Color32::WHITE);

        // Non-interactive elements: subtle, elevated
        v.widgets.noninteractive.bg_fill = Color32::from_rgb(36, 36, 38);
        v.widgets.noninteractive.weak_bg_fill = Color32::from_rgb(36, 36, 38);
        v.widgets.noninteractive.bg_stroke = Stroke::new(0.5, Color32::from_rgb(56, 56, 60));
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, Color32::from_rgb(235, 235, 240));
        v.widgets.noninteractive.corner_radius = CornerRadius::same(10);

        // Inactive buttons: clean, minimal
        v.widgets.inactive.bg_fill = Color32::from_rgb(44, 44, 46);
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(44, 44, 46);
        v.widgets.inactive.bg_stroke = Stroke::new(0.5, Color32::from_rgb(64, 64, 68));
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, Color32::from_rgb(235, 235, 240));
        v.widgets.inactive.corner_radius = CornerRadius::same(8);

        // Hovered: subtle lift with Apple's signature brightness
        v.widgets.hovered.bg_fill = Color32::from_rgb(54, 54, 58);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(54, 54, 58);
        v.widgets.hovered.bg_stroke = Stroke::new(0.5, Color32::from_rgb(74, 74, 80));
        v.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
        v.widgets.hovered.corner_radius = CornerRadius::same(8);

        // Active: Apple's system blue
        v.widgets.active.bg_fill = Color32::from_rgb(10, 132, 255);
        v.widgets.active.weak_bg_fill = Color32::from_rgb(10, 132, 255);
        v.widgets.active.bg_stroke = Stroke::new(0.5, Color32::from_rgb(64, 156, 255));
        v.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
        v.widgets.active.corner_radius = CornerRadius::same(8);

        v.widgets.open = v.widgets.hovered;
    });
}
