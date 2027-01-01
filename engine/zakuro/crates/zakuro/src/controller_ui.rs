// BLUEORB_CONTROLLER_UI_V2
use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use gilrs::Button;

use crate::discord::RpcConnectionState;
use crate::gamepad::button_name;
use crate::menus::Action;
use crate::recompile::Job;
use crate::settings::{
    CameraSource, Filter, Keys, Language, MicrophoneSource, PadButtons, Renderer, Screens, Settings,
    Stereo3d, TopShape,
};
use crate::updater::UpdateStatus;

const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    let alpha = a as u16;
    Color32::from_rgba_premultiplied(
        ((r as u16 * alpha + 127) / 255) as u8,
        ((g as u16 * alpha + 127) / 255) as u8,
        ((b as u16 * alpha + 127) / 255) as u8,
        a,
    )
}

// Apple macOS Sequoia / visionOS Dark Glass Design System
pub const BG_PANEL: Color32 = rgba(22, 24, 30, 244);
pub const BG_HEADER: Color32 = rgba(30, 33, 42, 242);
pub const BG_HEADER_LINE: Color32 = rgba(255, 255, 255, 22);
pub const BG_CARD: Color32 = rgba(36, 39, 48, 228);
pub const BG_WELL: Color32 = rgba(14, 16, 22, 215);
pub const SCRIM: Color32 = rgba(4, 6, 12, 168);
pub const BORDER_SUBTLE: Color32 = rgba(255, 255, 255, 24);
pub const BORDER_STRONG: Color32 = rgba(255, 255, 255, 48);
pub const SAPPHIRE_BLUE: Color32 = Color32::from_rgb(10, 132, 255);
pub const SAPPHIRE_BLUE_HOVER: Color32 = Color32::from_rgb(42, 150, 255);
pub const SAPPHIRE_BLUE_DOWN: Color32 = Color32::from_rgb(0, 113, 227);
pub const SAPPHIRE_BEVEL: Color32 = rgba(10, 132, 255, 64);
pub const SAPPHIRE_LIGHT: Color32 = Color32::from_rgb(100, 181, 255);
pub const APPLE_GREEN: Color32 = Color32::from_rgb(48, 209, 88);
pub const SEC_FILL: Color32 = rgba(255, 255, 255, 22);
pub const SEC_HOVER: Color32 = rgba(255, 255, 255, 36);
pub const SEC_DOWN: Color32 = rgba(255, 255, 255, 16);
pub const SEC_BEVEL: Color32 = rgba(0, 0, 0, 48);
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(245, 245, 247);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(156, 160, 172);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(104, 108, 120);
pub const WIRE_PRIMARY: Color32 = Color32::from_rgb(235, 238, 245);
pub const WIRE_SECONDARY: Color32 = Color32::from_rgb(142, 148, 162);
pub const WIRE_CALLOUT: Color32 = Color32::from_rgb(156, 164, 180);
pub const GRID_LINE: Color32 = rgba(255, 255, 255, 12);
pub const DANGER_FILL: Color32 = Color32::from_rgb(255, 69, 58);
pub const DANGER_HOVER: Color32 = Color32::from_rgb(255, 96, 86);
pub const DANGER_BEVEL: Color32 = rgba(255, 69, 58, 64);
pub const DANGER_BORDER: Color32 = rgba(255, 138, 130, 140);
pub const DANGER_TEXT: Color32 = Color32::WHITE;
pub const ACCENT_CYAN: Color32 = SAPPHIRE_LIGHT;
pub const GLASS_FILL: Color32 = rgba(28, 30, 38, 224);
pub const GLASS_BORDER: Color32 = rgba(255, 255, 255, 30);
pub const FEEDBACK_DISCORD: &str = "louka2b";
/// 3DS recompilation ABI version. ONLY bump when 3DS recompiler output, ROM mods,
/// or core runtime ABI changes require recompiling existing 3DS games (never on UI/launcher/GB updates).
pub const BLUEORB_RECOMP_VERSION: u32 = 10;

const PNG_STEAM_DECK: &[u8] = include_bytes!("controllers/steam_deck.png");
const PNG_STEAM_CONTROLLER: &[u8] = include_bytes!("controllers/steam_controller.png");
const PNG_PLAYSTATION: &[u8] = include_bytes!("controllers/playstation.png");
const PNG_XBOX: &[u8] = include_bytes!("controllers/xbox.png");
const PNG_SWITCH_PRO: &[u8] = include_bytes!("controllers/switch_pro.png");
const PNG_GENERIC: &[u8] = include_bytes!("controllers/generic.png");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControllerKind {
    SteamDeck,
    SteamController,
    PlayStation,
    Xbox,
    NintendoSwitch,
    Generic,
}

impl ControllerKind {
    pub fn detect(vendor: Option<u16>, product: Option<u16>, name: &str) -> Self {
        let lower = name.to_ascii_lowercase();
        if (vendor == Some(0x28DE) && product == Some(0x1205))
            || lower.contains("steam deck")
            || lower.contains("steamdeck")
            || lower.contains("neptune")
        {
            return Self::SteamDeck;
        }
        if (vendor == Some(0x28DE)
            && matches!(product, Some(0x1102 | 0x1106 | 0x1142 | 0x1300 | 0x1302 | 0x1303 | 0x1304 | 0x1305)))
            || lower.contains("steam controller")
            || lower.contains("steamcontroller")
            || lower.contains("steam virtual")
            || lower.contains("triton")
            || lower.contains("ibex")
            || (vendor == Some(0x28DE) && !lower.contains("deck"))
        {
            return Self::SteamController;
        }
        if vendor == Some(0x054C)
            || lower.contains("dualsense")
            || lower.contains("dual sense")
            || lower.contains("dualshock")
            || lower.contains("dual shock")
            || lower.contains("playstation")
            || lower.contains("sony")
            || lower.contains("ps4")
            || lower.contains("ps5")
            || lower == "wireless controller"
        {
            return Self::PlayStation;
        }
        if vendor == Some(0x045E)
            || lower.contains("xbox")
            || lower.contains("x-box")
            || lower.contains("xinput")
            || lower.contains("microsoft")
            || lower.contains("series x")
            || lower.contains("360 controller")
        {
            return Self::Xbox;
        }
        if vendor == Some(0x057E)
            || lower.contains("pro controller")
            || lower.contains("joy-con")
            || lower.contains("joycon")
            || lower.contains("switch")
            || lower.contains("nintendo")
        {
            return Self::NintendoSwitch;
        }
        Self::Generic
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::SteamDeck => "Steam Deck",
            Self::SteamController => "Steam Controller",
            Self::PlayStation => "PlayStation",
            Self::Xbox => "Xbox",
            Self::NintendoSwitch => "Nintendo Switch",
            Self::Generic => "Generic Controller",
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::SteamDeck => 0,
            Self::SteamController => 1,
            Self::PlayStation => 2,
            Self::Xbox => 3,
            Self::NintendoSwitch => 4,
            Self::Generic => 5,
        }
    }

    pub fn png_bytes(self) -> &'static [u8] {
        match self {
            Self::SteamDeck => PNG_STEAM_DECK,
            Self::SteamController => PNG_STEAM_CONTROLLER,
            Self::PlayStation => PNG_PLAYSTATION,
            Self::Xbox => PNG_XBOX,
            Self::NintendoSwitch => PNG_SWITCH_PRO,
            Self::Generic => PNG_GENERIC,
        }
    }

    pub fn default_glyph_style(self) -> GlyphStyle {
        match self {
            Self::SteamDeck | Self::SteamController => GlyphStyle::Steam,
            Self::PlayStation => GlyphStyle::PlayStation,
            Self::NintendoSwitch => GlyphStyle::Switch,
            Self::Xbox | Self::Generic => GlyphStyle::Xbox,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlyphStyle {
    Auto = 0,
    Xbox = 1,
    PlayStation = 2,
    Switch = 3,
    Steam = 4,
}

impl GlyphStyle {
    pub const ALL: [(u8, &'static str); 5] = [
        (0, "Auto"),
        (1, "Xbox"),
        (2, "PS"),
        (3, "Switch"),
        (4, "Steam"),
    ];

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Xbox,
            2 => Self::PlayStation,
            3 => Self::Switch,
            4 => Self::Steam,
            _ => Self::Auto,
        }
    }

    pub fn resolve(self, kind: ControllerKind) -> Self {
        match self {
            Self::Auto => kind.default_glyph_style(),
            other => other,
        }
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControllerProfile {
    Default = 0,
    AlphaSapphireOptimal = 1,
    Classic3ds = 2,
}

impl ControllerProfile {
    pub const ALL: [(u8, &'static str); 3] = [
        (0, "Default"),
        (1, "Alpha Sapphire"),
        (2, "Classic 3DS"),
    ];

    pub fn pad_buttons(profile: u8) -> PadButtons {
        match profile {
            1 => PadButtons {
                a: Button::East,
                b: Button::South,
                x: Button::North,
                y: Button::West,
                ..PadButtons::default()
            },
            2 => PadButtons {
                a: Button::East,
                b: Button::South,
                x: Button::North,
                y: Button::West,
                l: Button::LeftTrigger,
                r: Button::RightTrigger,
                zl: Button::LeftTrigger2,
                zr: Button::RightTrigger2,
                ..PadButtons::default()
            },
            _ => PadButtons::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectedController {
    pub id: String,
    pub name: String,
    pub kind: ControllerKind,
    pub player_index: usize,
    pub active: bool,
}

#[derive(Default, Clone)]
pub struct ControllerUiState {
    pub selected_device_id: Option<String>,
    pub hovered_action: Option<usize>,
    pub sub_tab: u8,
    textures: [Option<egui::TextureHandle>; 6],
}

impl ControllerUiState {
    fn controller_texture(&mut self, ctx: &egui::Context, kind: ControllerKind) -> Option<egui::TextureHandle> {
        let idx = kind.index();
        if let Some(tex) = &self.textures[idx] {
            return Some(tex.clone());
        }
        let img = image::load_from_memory(kind.png_bytes()).ok()?.to_rgba8();
        let size = [img.width() as usize, img.height() as usize];
        let color_img = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
        let tex = ctx.load_texture(format!("blueorb_ctrl_{idx}"), color_img, egui::TextureOptions::LINEAR);
        self.textures[idx] = Some(tex.clone());
        Some(tex)
    }
}

pub fn format_glyph(button: Button, style: GlyphStyle) -> &'static str {
    match (style, button) {
        (GlyphStyle::PlayStation, Button::South) => "Cross",
        (GlyphStyle::PlayStation, Button::East) => "Circle",
        (GlyphStyle::PlayStation, Button::West) => "Square",
        (GlyphStyle::PlayStation, Button::North) => "Triangle",
        (GlyphStyle::PlayStation, Button::LeftTrigger) => "L1",
        (GlyphStyle::PlayStation, Button::RightTrigger) => "R1",
        (GlyphStyle::PlayStation, Button::LeftTrigger2) => "L2",
        (GlyphStyle::PlayStation, Button::RightTrigger2) => "R2",
        (GlyphStyle::PlayStation, Button::Select) => "Share",
        (GlyphStyle::PlayStation, Button::Start) => "Options",
        (GlyphStyle::PlayStation, Button::LeftThumb) => "L3",
        (GlyphStyle::PlayStation, Button::RightThumb) => "R3",

        (GlyphStyle::Switch, Button::South) => "B",
        (GlyphStyle::Switch, Button::East) => "A",
        (GlyphStyle::Switch, Button::West) => "Y",
        (GlyphStyle::Switch, Button::North) => "X",
        (GlyphStyle::Switch, Button::LeftTrigger) => "L",
        (GlyphStyle::Switch, Button::RightTrigger) => "R",
        (GlyphStyle::Switch, Button::LeftTrigger2) => "ZL",
        (GlyphStyle::Switch, Button::RightTrigger2) => "ZR",
        (GlyphStyle::Switch, Button::Select) => "Minus",
        (GlyphStyle::Switch, Button::Start) => "Plus",

        (GlyphStyle::Steam, Button::South) => "A",
        (GlyphStyle::Steam, Button::East) => "B",
        (GlyphStyle::Steam, Button::West) => "X",
        (GlyphStyle::Steam, Button::North) => "Y",
        (GlyphStyle::Steam, Button::LeftTrigger) => "LB",
        (GlyphStyle::Steam, Button::RightTrigger) => "RB",
        (GlyphStyle::Steam, Button::LeftTrigger2) => "LT",
        (GlyphStyle::Steam, Button::RightTrigger2) => "RT",
        (GlyphStyle::Steam, Button::Select) => "View",
        (GlyphStyle::Steam, Button::Start) => "Menu",
        (GlyphStyle::Steam, Button::C) => "L Grip",
        (GlyphStyle::Steam, Button::Z) => "R Grip",

        (_, Button::South) => "A",
        (_, Button::East) => "B",
        (_, Button::West) => "X",
        (_, Button::North) => "Y",
        (_, Button::LeftTrigger) => "LB",
        (_, Button::RightTrigger) => "RB",
        (_, Button::LeftTrigger2) => "LT",
        (_, Button::RightTrigger2) => "RT",
        (_, Button::Select) => "View",
        (_, Button::Start) => "Menu",
        (_, Button::LeftThumb) => "LS",
        (_, Button::RightThumb) => "RS",
        (_, Button::DPadUp) => "D-Up",
        (_, Button::DPadDown) => "D-Down",
        (_, Button::DPadLeft) => "D-Left",
        (_, Button::DPadRight) => "D-Right",
        _ => button_name(button),
    }
}

pub fn game_action_label(raw_name: &str) -> &'static str {
    match raw_name {
        "A" => "Validate / Interact",
        "B" => "Cancel / Run",
        "X" => "Menu",
        "Y" => "Registered Item",
        "L" => "Touch / L-Button",
        "R" => "Target / R-Button",
        "ZL" => "ZL Trigger",
        "ZR" => "ZR Trigger",
        "Start" => "Start / Save",
        "Select" => "Select / PSS",
        "Up" | "D-pad up" => "D-Pad Up",
        "Down" | "D-pad down" => "D-Pad Down",
        "Left" | "D-pad left" => "D-Pad Left",
        "Right" | "D-pad right" => "D-Pad Right",
        _ => "Action",
    }
}

pub fn friendly_key_label(raw: &str) -> &str {
    match raw {
        "Up" | "D-pad up" => "D-Pad Up",
        "Down" | "D-pad down" => "D-Pad Down",
        "Left" | "D-pad left" => "D-Pad Left",
        "Right" | "D-pad right" => "D-Pad Right",
        "Circle up" | "Circle pad up" => "Move Up (Circle Pad)",
        "Circle down" | "Circle pad down" => "Move Down (Circle Pad)",
        "Circle left" | "Circle pad left" => "Move Left (Circle Pad)",
        "Circle right" | "Circle pad right" => "Move Right (Circle Pad)",
        "A" => "A (Validate)",
        "B" => "B (Cancel / Run)",
        "X" => "X (Menu)",
        "Y" => "Y (Registered Item)",
        other => other,
    }
}

pub fn paint_sapphire_backdrop(painter: &egui::Painter, rect: Rect, rounding: u8) {
    let r = rounding.max(14);
    // Soft macOS sheet ambient drop shadow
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
        CornerRadius { nw: r, ne: r, sw: 0, se: 0 },
        BG_HEADER,
    );
    painter.line_segment(
        [Pos2::new(rect.left() + 1.0, rect.top() + header_h), Pos2::new(rect.right() - 1.0, rect.top() + header_h)],
        Stroke::new(1.0, BG_HEADER_LINE),
    );
    // Crisp 1px Apple glass outer specular stroke
    painter.rect_stroke(rect, CornerRadius::same(r), Stroke::new(1.0, BORDER_STRONG), StrokeKind::Inside);
}

pub fn frosted_card(ui: &mut Ui, width: f32, body: impl FnOnce(&mut Ui, f32)) {
    let inner_w = (width - 32.0).max(140.0);
    egui::Frame::NONE
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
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

pub fn section_title(ui: &mut Ui, title: &str, subtitle: Option<&str>) {
    ui.label(RichText::new(title).size(14.5).strong().color(TEXT_PRIMARY));
    if let Some(sub) = subtitle {
        ui.add_space(2.0);
        ui.label(RichText::new(sub).size(11.5).color(TEXT_SECONDARY));
    }
    ui.add_space(10.0);
}

pub fn segmented_pill<T: Copy + PartialEq>(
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
        ui.painter().rect_filled(outer, CornerRadius::same(9), BG_WELL);
        ui.painter().rect_stroke(outer, CornerRadius::same(9), Stroke::new(1.0, BORDER_SUBTLE), StrokeKind::Inside);
    }

    let cell_w = (outer.width() - 6.0) / count;
    for (idx, (val, label)) in options.iter().enumerate() {
        let r = Rect::from_min_max(
            Pos2::new(outer.left() + 3.0 + idx as f32 * cell_w, outer.top() + 3.0),
            Pos2::new(outer.left() + 3.0 + (idx + 1) as f32 * cell_w, outer.bottom() - 3.0),
        );
        let resp = ui.interact(r, ui.make_persistent_id((id_salt, idx)), Sense::click());
        let active = *val == current;
        if ui.is_rect_visible(r) {
            if active {
                ui.painter().rect_filled(r, CornerRadius::same(6), SAPPHIRE_BLUE);
                ui.painter().rect_stroke(r, CornerRadius::same(6), Stroke::new(1.0, rgba(255, 255, 255, 52)), StrokeKind::Inside);
            } else if resp.hovered() {
                ui.painter().rect_filled(r, CornerRadius::same(6), SEC_FILL);
            }
            let col = if active { Color32::WHITE } else if resp.hovered() { TEXT_PRIMARY } else { TEXT_SECONDARY };
            ui.painter().text(r.center(), Align2::CENTER_CENTER, *label, FontId::proportional(12.2), col);
        }
        if resp.clicked() && !active {
            next = Some(*val);
        }
    }
    next
}

pub fn toggle_row(ui: &mut Ui, width: f32, title: &str, subtitle: &str, value: &mut bool) -> bool {
    let row_h = if subtitle.is_empty() { 34.0 } else { 46.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, row_h), Sense::click());
    let mut changed = false;
    if resp.clicked() {
        *value = !*value;
        changed = true;
    }
    if ui.is_rect_visible(rect) {
        if resp.hovered() {
            ui.painter().rect_filled(rect, CornerRadius::same(8), rgba(255, 255, 255, 14));
        }
        // Authentic macOS / iOS pill toggle switch
        let sw = 44.0;
        let sh = 24.0;
        let switch_rect = Rect::from_min_size(
            Pos2::new(rect.right() - sw - 4.0, rect.center().y - sh * 0.5),
            Vec2::new(sw, sh),
        );
        let track_col = if *value { APPLE_GREEN } else { rgba(255, 255, 255, 34) };
        ui.painter().rect_filled(switch_rect, CornerRadius::same(12), track_col);
        ui.painter().rect_stroke(switch_rect, CornerRadius::same(12), Stroke::new(1.0, rgba(255, 255, 255, 28)), StrokeKind::Inside);
        let knob_r = 9.0;
        let knob_x = if *value { switch_rect.right() - 12.0 } else { switch_rect.left() + 12.0 };
        let knob_center = Pos2::new(knob_x, switch_rect.center().y);
        ui.painter().circle_filled(knob_center + Vec2::new(0.0, 1.0), knob_r, rgba(0, 0, 0, 56));
        ui.painter().circle_filled(knob_center, knob_r, Color32::WHITE);

        let clip = Rect::from_min_max(Pos2::new(rect.left() + 6.0, rect.top()), Pos2::new(switch_rect.left() - 12.0, rect.bottom()));
        let tp = ui.painter().with_clip_rect(clip);
        if subtitle.is_empty() {
            tp.text(Pos2::new(rect.left() + 6.0, rect.center().y), Align2::LEFT_CENTER, title, FontId::proportional(13.0), TEXT_PRIMARY);
        } else {
            tp.text(Pos2::new(rect.left() + 6.0, rect.top() + 14.0), Align2::LEFT_CENTER, title, FontId::proportional(13.0), TEXT_PRIMARY);
            tp.text(Pos2::new(rect.left() + 6.0, rect.top() + 31.0), Align2::LEFT_CENTER, subtitle, FontId::proportional(11.3), TEXT_SECONDARY);
        }
    }
    changed
}

#[allow(dead_code)]
pub fn launcher_mod_pill(ui: &mut Ui, label: &str, value: &mut bool) -> bool {
    let est_w = (label.chars().count() as f32 * 6.9 + 52.0).clamp(160.0, 280.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(est_w, 28.0), Sense::click());
    let mut changed = false;
    if resp.clicked() {
        *value = !*value;
        changed = true;
    }
    if ui.is_rect_visible(rect) {
        let down = resp.is_pointer_button_down_on();
        let face_rect = if down {
            Rect::from_min_max(Pos2::new(rect.left(), rect.top() + 2.0), rect.max)
        } else {
            Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.bottom() - 2.0))
        };
        let (fill, bevel, border) = if *value {
            (
                if resp.hovered() { SAPPHIRE_BLUE_HOVER } else { SAPPHIRE_BLUE },
                SAPPHIRE_BEVEL,
                SAPPHIRE_LIGHT,
            )
        } else {
            (
                if resp.hovered() { SEC_HOVER } else { BG_CARD },
                SEC_BEVEL,
                BORDER_SUBTLE,
            )
        };
        if !down {
            ui.painter().rect_filled(rect, CornerRadius::same(7), bevel);
        }
        ui.painter().rect_filled(face_rect, CornerRadius::same(7), fill);
        ui.painter().rect_stroke(face_rect, CornerRadius::same(7), Stroke::new(1.0, border), StrokeKind::Inside);

        let box_c = Pos2::new(face_rect.left() + 14.0, face_rect.center().y);
        let box_r = Rect::from_center_size(box_c, Vec2::splat(10.0));
        if *value {
            ui.painter().rect_filled(box_r, CornerRadius::same(2), Color32::WHITE);
        } else {
            ui.painter().rect_stroke(box_r, CornerRadius::same(2), Stroke::new(1.2, TEXT_SECONDARY), StrokeKind::Inside);
        }
        ui.painter().text(
            Pos2::new(face_rect.left() + 26.0, face_rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.0),
            if *value { Color32::WHITE } else { TEXT_PRIMARY },
        );
    }
    changed
}

fn draw_oras_button(
    ui: &mut Ui,
    width: f32,
    height: f32,
    label: &str,
    fill: Color32,
    hover: Color32,
    down_col: Color32,
    _bevel: Color32,
    border: Color32,
    text_col: Color32,
    enabled: bool,
) -> bool {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), sense);
    if ui.is_rect_visible(rect) {
        let down = enabled && resp.is_pointer_button_down_on();
        let active_fill = if !enabled {
            rgba(255, 255, 255, 10)
        } else if down {
            down_col
        } else if resp.hovered() {
            hover
        } else {
            fill
        };
        let active_border = if enabled { border } else { BORDER_SUBTLE };
        ui.painter().rect_filled(rect, CornerRadius::same(8), active_fill);
        ui.painter().rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.0, active_border), StrokeKind::Inside);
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

pub fn primary_button(ui: &mut Ui, width: f32, height: f32, label: &str) -> bool {
    draw_oras_button(
        ui,
        width,
        height,
        label,
        SAPPHIRE_BLUE,
        SAPPHIRE_BLUE_HOVER,
        SAPPHIRE_BLUE_DOWN,
        SAPPHIRE_BEVEL,
        SAPPHIRE_LIGHT,
        Color32::WHITE,
        true,
    )
}

pub fn secondary_button(ui: &mut Ui, width: f32, height: f32, label: &str, enabled: bool) -> bool {
    draw_oras_button(
        ui,
        width,
        height,
        label,
        SEC_FILL,
        SEC_HOVER,
        SEC_DOWN,
        SEC_BEVEL,
        BORDER_STRONG,
        TEXT_PRIMARY,
        enabled,
    )
}

pub fn danger_button(ui: &mut Ui, width: f32, height: f32, label: &str) -> bool {
    draw_oras_button(
        ui,
        width,
        height,
        label,
        DANGER_FILL,
        DANGER_HOVER,
        DANGER_BEVEL,
        DANGER_BEVEL,
        DANGER_BORDER,
        DANGER_TEXT,
        true,
    )
}

pub fn binding_row(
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
            ui.painter().rect_filled(rect, CornerRadius::same(6), Color32::from_rgb(24, 62, 108));
            ui.painter().rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.2, SAPPHIRE_LIGHT), StrokeKind::Inside);
        } else if resp.hovered() {
            ui.painter().rect_filled(rect, CornerRadius::same(6), Color32::from_rgb(28, 52, 82));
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
        ui.painter().rect_filled(badge_rect, CornerRadius::same(5), if waiting { SAPPHIRE_BLUE } else { BG_WELL });
        ui.painter().rect_stroke(
            badge_rect,
            CornerRadius::same(5),
            Stroke::new(1.0, if waiting { SAPPHIRE_LIGHT } else { BORDER_SUBTLE }),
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

pub fn screen_layout_card(ui: &mut Ui, size: Vec2, title: &str, subtitle: &str, kind: u8, selected: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if selected {
            Color32::from_rgb(24, 62, 108)
        } else if resp.hovered() {
            SEC_FILL
        } else {
            BG_WELL
        };
        let border = if selected { SAPPHIRE_LIGHT } else { BORDER_SUBTLE };
        ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
        ui.painter().rect_stroke(rect, CornerRadius::same(8), Stroke::new(if selected { 1.5 } else { 1.0 }, border), StrokeKind::Inside);

        let cx = rect.left() + 30.0;
        let cy = rect.center().y;
        let top_c = if selected { SAPPHIRE_LIGHT } else { WIRE_PRIMARY };
        let bot_c = if selected { Color32::from_rgb(140, 194, 248) } else { WIRE_SECONDARY };
        match kind {
            0 => {
                ui.painter().rect_stroke(Rect::from_center_size(Pos2::new(cx, cy - 8.5), Vec2::new(28.0, 14.0)), CornerRadius::same(2), Stroke::new(1.3, top_c), StrokeKind::Middle);
                ui.painter().rect_stroke(Rect::from_center_size(Pos2::new(cx, cy + 8.5), Vec2::new(22.0, 12.0)), CornerRadius::same(2), Stroke::new(1.2, bot_c), StrokeKind::Middle);
            }
            1 => {
                ui.painter().rect_stroke(Rect::from_center_size(Pos2::new(cx - 7.0, cy), Vec2::new(26.0, 18.0)), CornerRadius::same(2), Stroke::new(1.3, top_c), StrokeKind::Middle);
                ui.painter().rect_stroke(Rect::from_center_size(Pos2::new(cx + 13.0, cy + 3.5), Vec2::new(12.0, 10.0)), CornerRadius::same(2), Stroke::new(1.2, bot_c), StrokeKind::Middle);
            }
            2 => {
                ui.painter().rect_stroke(Rect::from_center_size(Pos2::new(cx - 10.5, cy), Vec2::new(20.0, 14.0)), CornerRadius::same(2), Stroke::new(1.3, top_c), StrokeKind::Middle);
                ui.painter().rect_stroke(Rect::from_center_size(Pos2::new(cx + 10.5, cy), Vec2::new(17.0, 14.0)), CornerRadius::same(2), Stroke::new(1.2, bot_c), StrokeKind::Middle);
            }
            _ => {
                ui.painter().rect_stroke(Rect::from_center_size(Pos2::new(cx - 6.0, cy - 4.0), Vec2::new(25.0, 16.0)), CornerRadius::same(2), Stroke::new(1.3, top_c), StrokeKind::Middle);
                ui.painter().rect_stroke(Rect::from_center_size(Pos2::new(cx + 8.0, cy + 5.0), Vec2::new(20.0, 13.0)), CornerRadius::same(2), Stroke::new(1.2, bot_c), StrokeKind::Middle);
            }
        }

        let clip = Rect::from_min_max(Pos2::new(rect.left() + 58.0, rect.top() + 4.0), Pos2::new(rect.right() - 8.0, rect.bottom() - 4.0));
        let tp = ui.painter().with_clip_rect(clip);
        tp.text(Pos2::new(rect.left() + 58.0, rect.center().y - 8.0), Align2::LEFT_CENTER, title, FontId::proportional(12.8), TEXT_PRIMARY);
        tp.text(Pos2::new(rect.left() + 58.0, rect.center().y + 9.0), Align2::LEFT_CENTER, subtitle, FontId::proportional(11.0), TEXT_SECONDARY);
    }
    resp.clicked()
}

/// Draws the Launcher-only App Settings tab (App language, Artwork/Covers, Install Location, Updates, Discord).
/// In-game Video, Audio, Cheats, and Game Language settings are strictly per-game inside the Pause menu / Right-click menu.
pub fn draw_app_settings_tab(
    ui: &mut Ui,
    width: f32,
    settings: &mut Settings,
    update_status: &UpdateStatus,
    discord_state: RpcConnectionState,
    actions: &mut Vec<Action>,
) {
    let fr = settings.app_language == 1;

    // 1. App Language & Appearance
    frosted_card(ui, width, |ui, cw| {
        section_title(
            ui,
            if fr { "Langue de l'application & Jaquettes" } else { "App Language & Artwork" },
            Some(if fr {
                "Réglages du launcher BlueOrb (indépendants des réglages en jeu)."
            } else {
                "BlueOrb launcher preferences (separate from per-game in-game settings)."
            }),
        );
        ui.label(
            RichText::new(if fr { "Langue de l'interface BlueOrb" } else { "Launcher Interface Language" })
                .size(12.2)
                .color(TEXT_SECONDARY),
        );
        ui.add_space(5.0);
        let ui_langs = [(0u8, "English"), (1u8, "Français")];
        if let Some(lang) = segmented_pill(ui, cw, 30.0, settings.app_language, &ui_langs, "app_ui_lang") {
            settings.app_language = lang;
        }
        ui.add_space(10.0);
        toggle_row(
            ui,
            cw,
            if fr { "Télécharger les jaquettes 3DS automatiquement" } else { "Auto-Download 3DS Boxart Covers" },
            if fr {
                "Récupère les jaquettes 3DS côté utilisateur depuis GameTDB (sinon affiche les covers originales ou custom)."
            } else {
                "Fetches 3DS boxart locally from GameTDB (turn off to use original artwork or custom covers)."
            },
            &mut settings.fetch_boxart_covers,
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let covers_dir = crate::storage::active_data_dir()
                .unwrap_or_else(|| std::path::PathBuf::from("BlueOrbData"))
                .join("covers");
            if secondary_button(
                ui,
                158.0,
                28.0,
                if fr { "Ouvrir dossier Covers" } else { "Open Covers Folder" },
                true,
            ) {
                let _ = std::fs::create_dir_all(&covers_dir);
                open_folder(&covers_dir);
            }
            ui.add_space(8.0);
            if secondary_button(
                ui,
                148.0,
                28.0,
                if fr { "Actualiser jaquettes" } else { "Refresh Covers" },
                true,
            ) {
                crate::launcher_ui::clear_cover_cache();
            }
        });
    });

    ui.add_space(12.0);
    // 2. Installation & Storage
    if !crate::prepare::managed_by_launcher() {
        let storage = crate::storage::current_state();
        frosted_card(ui, width, |ui, cw| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(if fr { "Installation & Stockage" } else { "Installation & Storage" })
                        .size(14.5)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("Mode: {}", storage.mode.label()))
                            .size(11.5)
                            .strong()
                            .monospace()
                            .color(ACCENT_CYAN),
                    );
                });
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(if fr {
                    "Emplacement des sauvegardes, mods, jaquettes et fichiers compilés BlueOrb."
                } else {
                    "Where BlueOrb stores settings, saves, mods, covers, and compiled files."
                })
                .size(11.5)
                .color(TEXT_SECONDARY),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(if fr { "Dossier" } else { "Location" }).size(12.0).color(TEXT_SECONDARY));
                ui.add_space(6.0);
                ui.label(
                    RichText::new(truncate_label(&storage.root_dir.display().to_string(), 54))
                        .size(11.5)
                        .monospace()
                        .color(TEXT_PRIMARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if secondary_button(ui, 108.0, 26.0, if fr { "Ouvrir dossier" } else { "Open Folder" }, true) {
                        actions.push(Action::OpenDataDir);
                    }
                });
            });
            ui.add_space(8.0);
            let mode_idx: u8 = match storage.mode {
                crate::storage::InstallMode::Portable => 0,
                crate::storage::InstallMode::Default => 1,
                crate::storage::InstallMode::Custom(_) => 2,
            };
            let mode_opts = [
                (0u8, if fr { "Portable (à côté de l'app)" } else { "Portable (Next to App)" }),
                (1u8, if fr { "Défaut système" } else { "Default System" }),
                (2u8, if fr { "Dossier personnalisé..." } else { "Custom Folder..." }),
            ];
            if let Some(choice) = segmented_pill(ui, cw, 30.0, mode_idx, &mode_opts, "app_install_mode") {
                match choice {
                    0 => actions.push(Action::SetInstallMode(crate::storage::InstallMode::Portable)),
                    1 => actions.push(Action::SetInstallMode(crate::storage::InstallMode::Default)),
                    _ => {
                        if let Some(dir) = rfd::FileDialog::new()
                            .set_title("Choose BlueOrb Installation Folder")
                            .pick_folder()
                        {
                            actions.push(Action::SetInstallMode(crate::storage::InstallMode::Custom(dir)));
                        }
                    }
                }
            }
            if mode_idx == 2 {
                ui.add_space(6.0);
                if secondary_button(
                    ui,
                    190.0,
                    26.0,
                    if fr { "Changer de dossier personnalisé..." } else { "Change Custom Folder..." },
                    true,
                ) {
                    if let Some(dir) = rfd::FileDialog::new()
                        .set_title("Choose BlueOrb Installation Folder")
                        .pick_folder()
                    {
                        actions.push(Action::SetInstallMode(crate::storage::InstallMode::Custom(dir)));
                    }
                }
            }
        });
        ui.add_space(12.0);
    }

    // 3. Updates
    frosted_card(ui, width, |ui, _| {
        actions.extend(crate::updater::draw_pause_update_section(ui, update_status, &mut settings.auto_update));
    });

    ui.add_space(12.0);
    // 4. Discord RPC
    frosted_card(ui, width, |ui, _| {
        crate::discord::draw_discord_rpc_section(ui, &mut settings.discord_rpc, &mut settings.discord_client_id, discord_state);
    });

    ui.add_space(12.0);
    // 5. Maintenance
    frosted_card(ui, width, |ui, cw| {
        section_title(
            ui,
            if fr { "Maintenance" } else { "Maintenance" },
            Some(if fr {
                "Nettoie le cache de compilation sans jamais toucher à tes sauvegardes."
            } else {
                "Clears native build cache and compiler without deleting save files."
            }),
        );
        if secondary_button(
            ui,
            cw,
            32.0,
            if fr { "Nettoyer les fichiers temporaires de build..." } else { "Clean Residual Build Files..." },
            true,
        ) {
            actions.push(Action::CleanResiduals);
        }
    });
}

pub fn draw_general_tab(
    ui: &mut Ui,
    width: f32,
    settings: &mut Settings,
    update_status: &UpdateStatus,
    discord_state: RpcConnectionState,
    actions: &mut Vec<Action>,
) {
    if !crate::prepare::managed_by_launcher() {
        let storage = crate::storage::current_state();
        frosted_card(ui, width, |ui, cw| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Installation & Storage").size(14.5).strong().color(TEXT_PRIMARY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("Mode: {}", storage.mode.label()))
                            .size(11.5)
                            .strong()
                            .monospace()
                            .color(ACCENT_CYAN),
                    );
                });
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new("Where BlueOrb stores settings, saves, mods, and compiled files.")
                    .size(11.5)
                    .color(TEXT_SECONDARY),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Location").size(12.0).color(TEXT_SECONDARY));
                ui.add_space(6.0);
                ui.label(
                    RichText::new(truncate_label(&storage.root_dir.display().to_string(), 54))
                        .size(11.5)
                        .monospace()
                        .color(TEXT_PRIMARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if secondary_button(ui, 98.0, 26.0, "Open Folder", true) {
                        actions.push(Action::OpenDataDir);
                    }
                });
            });
            ui.add_space(8.0);
            let mode_idx: u8 = match storage.mode {
                crate::storage::InstallMode::Portable => 0,
                crate::storage::InstallMode::Default => 1,
                crate::storage::InstallMode::Custom(_) => 2,
            };
            let mode_opts = [
                (0u8, "Portable (Next to App)"),
                (1u8, "Default System"),
                (2u8, "Custom Folder..."),
            ];
            if let Some(choice) = segmented_pill(ui, cw, 30.0, mode_idx, &mode_opts, "gen_install_mode") {
                match choice {
                    0 => actions.push(Action::SetInstallMode(crate::storage::InstallMode::Portable)),
                    1 => actions.push(Action::SetInstallMode(crate::storage::InstallMode::Default)),
                    _ => {
                        if let Some(dir) = rfd::FileDialog::new()
                            .set_title("Choose BlueOrb Installation Folder")
                            .pick_folder()
                        {
                            actions.push(Action::SetInstallMode(crate::storage::InstallMode::Custom(dir)));
                        }
                    }
                }
            }
            if matches!(storage.mode, crate::storage::InstallMode::Custom(_)) {
                ui.add_space(6.0);
                if secondary_button(ui, 160.0, 26.0, "Change Custom Folder...", true) {
                    if let Some(dir) = rfd::FileDialog::new()
                        .set_title("Choose BlueOrb Installation Folder")
                        .pick_folder()
                    {
                        actions.push(Action::SetInstallMode(crate::storage::InstallMode::Custom(dir)));
                    }
                }
            }
        });
        ui.add_space(12.0);
    }

    frosted_card(ui, width, |ui, cw| {
        section_title(ui, "System & Library", None);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Games Folder").size(12.5).color(TEXT_SECONDARY));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if secondary_button(ui, 92.0, 26.0, "Choose...", true) {
                    actions.push(Action::ChooseFolder);
                }
                ui.add_space(8.0);
                let path_txt = settings
                    .games
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "None".to_owned());
                ui.label(RichText::new(truncate_label(&path_txt, 42)).size(12.0).color(TEXT_PRIMARY));
            });
        });

        ui.add_space(10.0);
        ui.label(RichText::new("Game & System Language (applies on restart / reset)").size(12.5).color(TEXT_SECONDARY));
        ui.add_space(5.0);
        let lang_opts = [
            (Language::English, "English"),
            (Language::French, "Français"),
            (Language::Japanese, "Japanese"),
            (Language::German, "Deutsch"),
            (Language::Spanish, "Español"),
            (Language::Italian, "Italiano"),
        ];
        if let Some(l) = segmented_pill(ui, cw, 30.0, settings.language, &lang_opts, "gen_lang") {
            settings.language = l;
        }

        ui.add_space(10.0);
        toggle_row(ui, cw, "Recompiled Native Code", "Run native AOT recompiled code instead of interpreter.", &mut settings.recompiled);
        ui.add_space(4.0);
        toggle_row(ui, cw, "Show FPS Counter", "Displays a minimal frame rate overlay in-game.", &mut settings.show_fps);

        ui.add_space(10.0);
        ui.label(RichText::new("Camera Input").size(12.5).color(TEXT_SECONDARY));
        ui.add_space(5.0);
        let cam_opts = [
            (CameraSource::Webcam, "Webcam"),
            (CameraSource::Picture, "Image / QR"),
            (CameraSource::Nothing, "Disabled"),
        ];
        if let Some(c) = segmented_pill(ui, cw, 28.0, settings.camera, &cam_opts, "gen_cam") {
            settings.camera = c;
        }
        if settings.camera == CameraSource::Picture {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let pic = settings
                    .camera_picture
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "No image selected".to_owned());
                ui.label(RichText::new(pic).size(12.0).color(TEXT_SECONDARY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if secondary_button(ui, 110.0, 26.0, "Select Image...", true) {
                        actions.push(Action::ChooseCameraPicture);
                    }
                });
            });
        }

        ui.add_space(10.0);
        ui.label(RichText::new("Microphone Input").size(12.5).color(TEXT_SECONDARY));
        ui.add_space(5.0);
        let mic_opts = [
            (MicrophoneSource::Computer, "System Mic"),
            (MicrophoneSource::Nothing, "Disabled (Hold M to blow)"),
        ];
        if let Some(m) = segmented_pill(ui, cw, 28.0, settings.microphone, &mic_opts, "gen_mic") {
            settings.microphone = m;
        }
    });

    ui.add_space(12.0);
    frosted_card(ui, width, |ui, cw| {
        section_title(ui, "Recompilation Mods (ORAS)", Some("Applied automatically at recompilation and launch; saves are always kept."));
        toggle_row(
            ui,
            cw,
            "Include Version Exclusives (AS + OR)",
            "Mixes Omega Ruby & Alpha Sapphire version exclusives into wild encounters.",
            &mut settings.oras_include_omega_ruby,
        );
        ui.add_space(4.0);
        toggle_row(
            ui,
            cw,
            "Trade Evolutions -> Level Up",
            "Replaces trade evolutions (Alakazam, Gengar, Scizor, etc.) with Level Up (Lv. 36 / Lv. 30).",
            &mut settings.oras_level_trade_evos,
        );
    });

    ui.add_space(12.0);
    frosted_card(ui, width, |ui, _| {
        actions.extend(crate::updater::draw_pause_update_section(ui, update_status, &mut settings.auto_update));
    });

    ui.add_space(12.0);
    frosted_card(ui, width, |ui, _| {
        crate::discord::draw_discord_rpc_section(ui, &mut settings.discord_rpc, &mut settings.discord_client_id, discord_state);
    });

    ui.add_space(12.0);
    frosted_card(ui, width, |ui, cw| {
        section_title(ui, "Feedback & Support", Some("Bug report, suggestion, or question? Reach out on Discord."));
        ui.horizontal(|ui| {
            ui.label(RichText::new("Discord Username").size(12.5).color(TEXT_SECONDARY));
            ui.add_space(8.0);
            ui.label(RichText::new(format!("@{FEEDBACK_DISCORD}")).size(13.0).strong().monospace().color(ACCENT_CYAN));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if secondary_button(ui, 108.0, 28.0, "Open Discord", true) {
                    ui.ctx().open_url(egui::OpenUrl::new_tab("https://discord.com/app"));
                }
                ui.add_space(8.0);
                if primary_button(ui, 128.0, 28.0, "Copy Username") {
                    ui.ctx().copy_text(FEEDBACK_DISCORD.to_owned());
                }
            });
        });
        let _ = cw;
    });

    ui.add_space(12.0);
    frosted_card(ui, width, |ui, cw| {
        section_title(
            ui,
            "Diagnostics & Logs",
            Some("Open blue_orb.log or the logs folder to troubleshoot issues or share with support."),
        );
        let half = ((cw - 10.0) * 0.5).floor();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if primary_button(ui, half, 32.0, "Open blue_orb.log") {
                open_blueorb_log_file();
            }
            if secondary_button(ui, half, 32.0, "Open Logs Folder", true) {
                open_blueorb_logs_folder();
            }
        });
    });

    ui.add_space(12.0);
    frosted_card(ui, width, |ui, cw| {
        section_title(ui, "Maintenance", Some("Clears native build cache and compiler without deleting save files."));
        if secondary_button(ui, cw, 32.0, "Clean Residual Build Files...", true) {
            actions.push(Action::CleanResiduals);
        }
    });
}

pub fn draw_feedback_modal(
    ctx: &egui::Context,
    open: &mut bool,
    copied_at: &mut Option<std::time::Instant>,
) {
    if !*open {
        return;
    }
    let screen = ctx.content_rect();
    let mut close = false;
    egui::Area::new(egui::Id::new("feedback_scrim"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .interactable(true)
        .show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(r, CornerRadius::ZERO, SCRIM);
            if resp.clicked() {
                close = true;
            }
        });

    let win_w = 430.0f32.min((screen.width() - 32.0).max(300.0));
    let win_h = 268.0f32;
    let recently_copied = copied_at.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(3));
    if recently_copied {
        ctx.request_repaint();
    }

    egui::Area::new(egui::Id::new("blueorb_feedback_modal"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_min_size(Vec2::new(win_w, win_h));
            ui.set_max_size(Vec2::new(win_w, win_h));
            let rect = Rect::from_min_size(ui.max_rect().min, Vec2::new(win_w, win_h));
            paint_sapphire_backdrop(ui.painter(), rect, 10);

            egui::Frame::NONE.inner_margin(egui::Margin { left: 20, right: 20, top: 14, bottom: 16 }).show(ui, |ui| {
                let cw = (win_w - 40.0).max(240.0);
                ui.set_min_width(cw);
                ui.set_max_width(cw);

                ui.horizontal(|ui| {
                    ui.label(RichText::new("Feedback & Support").size(17.0).strong().color(Color32::WHITE));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if secondary_button(ui, 64.0, 26.0, "Done", true) {
                            close = true;
                        }
                    });
                });
                ui.add_space(20.0);
                ui.label(
                    RichText::new("Have a bug report, feature request, or question? Reach out directly on Discord:")
                        .size(12.5)
                        .color(TEXT_SECONDARY),
                );
                ui.add_space(14.0);

                egui::Frame::NONE
                    .fill(BG_WELL)
                    .stroke(Stroke::new(1.2, SAPPHIRE_LIGHT))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(14, 11))
                    .show(ui, |ui| {
                        ui.set_min_width((cw - 28.0).max(200.0));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Discord").size(12.5).color(TEXT_SECONDARY));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("@{FEEDBACK_DISCORD}"))
                                        .size(15.0)
                                        .strong()
                                        .monospace()
                                        .color(ACCENT_CYAN),
                                );
                            });
                        });
                    });

                ui.add_space(16.0);
                let half = ((cw - 10.0) * 0.5).floor();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let copy_lbl = if recently_copied { "Copied!" } else { "Copy Username" };
                    if primary_button(ui, half, 34.0, copy_lbl) {
                        ctx.copy_text(FEEDBACK_DISCORD.to_owned());
                        *copied_at = Some(std::time::Instant::now());
                    }
                    if secondary_button(ui, half, 34.0, "Open Discord", true) {
                        ctx.open_url(egui::OpenUrl::new_tab("https://discord.com/app"));
                    }
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    if secondary_button(ui, half, 32.0, "Open blue_orb.log", true) {
                        open_blueorb_log_file();
                    }
                    if secondary_button(ui, half, 32.0, "Open Logs Folder", true) {
                        open_blueorb_logs_folder();
                    }
                });
            });
        });

    if close {
        *open = false;
    }
}

pub fn draw_recompile_prompt_modal(
    ctx: &egui::Context,
    prompt: &mut Option<(u64, std::path::PathBuf)>,
    settings: &mut Settings,
) -> Option<Action> {
    let (_, rom_path) = prompt.clone()?;
    let screen = ctx.content_rect();
    let mut close = false;
    let mut action = None;

    egui::Area::new(egui::Id::new("recomp_prompt_scrim"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .interactable(true)
        .show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(r, CornerRadius::ZERO, SCRIM);
            if resp.clicked() {
                close = true;
            }
        });

    let win_w = 500.0f32.min((screen.width() - 32.0).max(320.0));
    let win_h = 318.0f32;

    egui::Area::new(egui::Id::new("blueorb_recomp_prompt"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_min_size(Vec2::new(win_w, win_h));
            ui.set_max_size(Vec2::new(win_w, win_h));
            let rect = Rect::from_min_size(ui.max_rect().min, Vec2::new(win_w, win_h));
            paint_sapphire_backdrop(ui.painter(), rect, 10);

            egui::Frame::NONE
                .inner_margin(egui::Margin { left: 20, right: 20, top: 14, bottom: 16 })
                .show(ui, |ui| {
                    let cw = (win_w - 40.0).max(260.0);
                    ui.set_min_width(cw);
                    ui.set_max_width(cw);

                    ui.horizontal(|ui| {
                        ui.label(RichText::new("BlueOrb Updated — Recompile Game").size(16.5).strong().color(Color32::WHITE));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if secondary_button(ui, 64.0, 26.0, "Close", true) {
                                close = true;
                            }
                        });
                    });
                    ui.add_space(20.0);

                    ui.label(
                        RichText::new("A newer version of BlueOrb is installed. Recompile your ROM to apply the latest native updates and ORAS mods. Your save files are never touched.")
                            .size(12.5)
                            .color(TEXT_SECONDARY),
                    );
                    ui.add_space(12.0);

                    frosted_card(ui, cw, |ui, icw| {
                        toggle_row(
                            ui,
                            icw,
                            "Include Version Exclusives (AS + OR)",
                            "Mixes Omega Ruby & Alpha Sapphire exclusives into wild encounters.",
                            &mut settings.oras_include_omega_ruby,
                        );
                        ui.add_space(4.0);
                        toggle_row(
                            ui,
                            icw,
                            "Trade Evolutions -> Level Up",
                            "Replaces trade evolutions with Level Up (Lv. 36 / Lv. 30).",
                            &mut settings.oras_level_trade_evos,
                        );
                    });

                    ui.add_space(14.0);
                    let primary_w = (cw * 0.62).floor();
                    let secondary_w = (cw - primary_w - 10.0).floor();
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        if primary_button(ui, primary_w, 36.0, "Recompile Now (Keep Saves)") {
                            action = Some(Action::ForceRecompileRom(rom_path.clone()));
                            close = true;
                        }
                        if secondary_button(ui, secondary_w, 36.0, "Launch Anyway", true) {
                            action = Some(Action::LaunchWithoutRecompile(rom_path.clone()));
                            close = true;
                        }
                    });
                });
        });

    if close {
        *prompt = None;
    }
    action
}

#[allow(clippy::too_many_arguments)]
pub fn draw_video_tab(
    ui: &mut Ui,
    width: f32,
    settings: &mut Settings,
    active_layout: Screens,
    active_top_shape: TopShape,
    in_game: bool,
    cheats: Option<&[(String, bool, String, bool)]>,
    actions: &mut Vec<Action>,
) {
    frosted_card(ui, width, |ui, cw| {
        section_title(ui, "Screen Layout & Aspect", None);
        let card_w = ((cw - 10.0) * 0.5).floor();
        let rows = [
            [
                (Screens::Stacked, "Stacked", "Top screen above touch screen", 0u8),
                (Screens::SeparateWindows, "Dual Window", "Detach touch screen to second window", 3),
            ],
            [
                (Screens::LargeTop, "Large Top", "Primary display with compact touch", 1u8),
                (Screens::SideBySide, "Side by Side", "Horizontal dual-screen layout", 2),
            ],
        ];
        for row in rows {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                for (lay, title, sub, icon) in row {
                    let selected = active_layout == lay;
                    if screen_layout_card(ui, Vec2::new(card_w, 58.0), title, sub, icon, selected) && !selected {
                        if in_game {
                            if lay == Screens::SeparateWindows {
                                actions.push(Action::ToggleDualWindows);
                            } else {
                                actions.push(Action::SetLayout(lay));
                            }
                        } else {
                            settings.layout = lay;
                        }
                    }
                }
            });
            ui.add_space(8.0);
        }

        ui.add_space(4.0);
        ui.label(RichText::new("Top Screen Aspect (Ultrawide)").size(12.5).color(TEXT_SECONDARY));
        ui.add_space(5.0);
        let uw_opts = [
            (TopShape::Console, "5:3 Native"),
            (TopShape::Wide16x9, "16:9 Wide"),
            (TopShape::Wide21x9, "21:9 Ultra"),
            (TopShape::Wide32x9, "32:9 Super"),
        ];
        if let Some(s) = segmented_pill(ui, cw, 30.0, active_top_shape, &uw_opts, "vid_uw") {
            if in_game {
                actions.push(Action::SetTopShape(s));
            } else {
                settings.top_shape = s;
            }
        }

        ui.add_space(10.0);
        ui.label(RichText::new("Window Scale").size(12.5).color(TEXT_SECONDARY));
        ui.add_space(5.0);
        let scales = [(1u32, "1x"), (2, "2x"), (3, "3x"), (4, "4x")];
        if let Some(sc) = segmented_pill(ui, cw, 28.0, settings.scale.clamp(1, 4), &scales, "vid_scale") {
            settings.scale = sc;
        }

        ui.add_space(10.0);
        ui.label(RichText::new("Scaling Filter").size(12.5).color(TEXT_SECONDARY));
        ui.add_space(5.0);
        let filters = [
            (Filter::Sharp, "Sharp"),
            (Filter::Smooth, "Bilinear"),
            (Filter::Pixels, "Nearest"),
        ];
        if let Some(f) = segmented_pill(ui, cw, 28.0, settings.filter, &filters, "vid_filter") {
            settings.filter = f;
        }

        ui.add_space(8.0);
        toggle_row(ui, cw, "Integer Scaling", "Keeps exact integer pixel multiples.", &mut settings.integer_scale);
    });

    ui.add_space(12.0);
    frosted_card(ui, width, |ui, cw| {
        section_title(ui, "3D Rendering & Performance", None);
        ui.label(RichText::new("Graphics Presenter (applies on restart)").size(12.5).color(TEXT_SECONDARY));
        ui.add_space(5.0);
        let rend_opts = [(Renderer::Vulkan, "Vulkan / Metal"), (Renderer::OpenGl, "OpenGL")];
        if let Some(r) = segmented_pill(ui, cw, 28.0, settings.renderer, &rend_opts, "vid_rend") {
            settings.renderer = r;
        }

        ui.add_space(8.0);
        toggle_row(ui, cw, "Hardware Rasterizer", "Accelerates 3D rendering on the GPU.", &mut settings.hardware_rasterizer);

        ui.add_space(8.0);
        ui.label(RichText::new("Internal 3D Resolution (applies on restart)").size(12.5).color(TEXT_SECONDARY));
        ui.add_space(5.0);
        let res_opts = [
            (1u32, "1x (240p)"),
            (3, "3x (720p)"),
            (4, "4x (1080p)"),
            (5, "5x (1440p)"),
            (8, "8x (4K)"),
        ];
        let cur_res = match settings.resolution {
            0..=2 => 1,
            3 => 3,
            4 => 4,
            5..=6 => 5,
            _ => 8,
        };
        if let Some(r) = segmented_pill(ui, cw, 30.0, cur_res, &res_opts, "vid_res") {
            settings.resolution = r;
        }

        if let Some(cheat_list) = cheats {
            for (idx, (cname, enabled, notes, builtin)) in cheat_list.iter().enumerate() {
                if !*builtin {
                    continue;
                }
                ui.add_space(6.0);
                let mut cur = *enabled;
                let title = if cname.contains("No Outlines") {
                    "No Outlines (HD)"
                } else if cname == "60 FPS" {
                    "60 FPS Speedup (2x)"
                } else {
                    cname.as_str()
                };
                if toggle_row(ui, cw, title, notes.as_str(), &mut cur) {
                    actions.push(Action::Cheat(idx, cur));
                }
            }
        }

        ui.add_space(6.0);
        toggle_row(ui, cw, "Frame Interpolation (60 Hz)", "Smooths slow camera motion between 30 FPS frames.", &mut settings.frame_interpolation);
        ui.add_space(4.0);
        toggle_row(ui, cw, "Custom Texture Packs", "Loads replacement PNG textures from the Mods folder.", &mut settings.texture_packs);

        ui.add_space(10.0);
        ui.label(RichText::new("Fast Forward Max Speed (Tab — Toggle)").size(12.5).color(TEXT_SECONDARY));
        ui.add_space(5.0);
        let ff_opts = [(2u32, "2x"), (3, "3x Default"), (4, "4x"), (6, "6x")];
        if let Some(ff) = segmented_pill(ui, cw, 28.0, settings.fast_forward_speed.clamp(2, 6), &ff_opts, "vid_ff") {
            settings.fast_forward_speed = ff;
        }

        ui.add_space(10.0);
        ui.label(RichText::new("Stereoscopic 3D").size(12.5).color(TEXT_SECONDARY));
        ui.add_space(5.0);
        let s3d_opts = [
            (Stereo3d::Off, "Off"),
            (Stereo3d::SideBySide, "Side by Side"),
            (Stereo3d::Anaglyph, "Anaglyph"),
        ];
        if let Some(s) = segmented_pill(ui, cw, 28.0, settings.stereo, &s3d_opts, "vid_s3d") {
            settings.stereo = s;
        }
        if settings.stereo != Stereo3d::Off {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("3D Depth").size(12.5).color(TEXT_PRIMARY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(format!("{}%", settings.depth_3d)).size(12.0).monospace().color(ACCENT_CYAN));
                });
            });
            ui.spacing_mut().slider_width = cw;
            ui.add(egui::Slider::new(&mut settings.depth_3d, 0..=100).show_value(false));
            ui.add_space(4.0);
            toggle_row(ui, cw, "Swap Eyes", "Inverts left and right eye perspectives.", &mut settings.swap_eyes);
        }
    });
}

pub fn draw_audio_tab(ui: &mut Ui, width: f32, settings: &mut Settings) {
    frosted_card(ui, width, |ui, cw| {
        section_title(ui, "Audio Output", Some("Controls live audio volume and muting."));
        ui.horizontal(|ui| {
            ui.label(RichText::new("Master Volume").size(13.0).color(TEXT_PRIMARY));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{:.0}%", settings.volume * 100.0))
                        .size(12.5)
                        .monospace()
                        .color(ACCENT_CYAN),
                );
            });
        });
        ui.add_space(6.0);
        ui.spacing_mut().slider_width = cw;
        ui.add(egui::Slider::new(&mut settings.volume, 0.0..=1.0).show_value(false));
        ui.add_space(10.0);
        toggle_row(ui, cw, "Mute Audio", "Silences all game sound immediately.", &mut settings.mute);
    });
}

#[allow(clippy::too_many_arguments)]
pub fn draw_game_pause_tab(
    ui: &mut Ui,
    width: f32,
    program_id: Option<u64>,
    jobs: &[Job],
    waiting: usize,
    saved: Option<&str>,
    slot: &mut u8,
    cheats: Option<&[(String, bool, String, bool)]>,
    active_layout: Screens,
    active_top_shape: TopShape,
    actions: &mut Vec<Action>,
) {
    let layout_desc = match active_layout {
        Screens::Stacked => "Stacked",
        Screens::LargeTop => "Large Top",
        Screens::SideBySide => "Side by Side",
        Screens::SeparateWindows => "Dual Window",
        Screens::Floating => "Floating touch screen",
        Screens::TopOnly => "Top Only",
        Screens::BottomOnly => "Bottom Only",
    };
    let ratio_desc = match active_top_shape {
        TopShape::Console => "5:3 Native",
        TopShape::Wide16x9 => "16:9 Wide",
        TopShape::Wide21x9 => "21:9 Ultra",
        TopShape::Wide32x9 => "32:9 Super",
    };

    frosted_card(ui, width, |ui, cw| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Session").size(14.5).strong().color(TEXT_PRIMARY));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("{ratio_desc}  |  {layout_desc}")).size(11.5).monospace().color(TEXT_SECONDARY));
            });
        });
        ui.add_space(10.0);
        let q_w = ((cw - 24.0) / 4.0).floor();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if primary_button(ui, q_w, 34.0, "Resume (Esc)") {
                actions.push(Action::Resume);
            }
            if secondary_button(ui, q_w, 34.0, "Fullscreen", true) {
                actions.push(Action::Fullscreen);
            }
            if secondary_button(ui, q_w, 34.0, "Reset Game", true) {
                actions.push(Action::Reset);
            }
            if secondary_button(ui, q_w, 34.0, "Launcher", true) {
                actions.push(Action::Library);
            }
        });
    });

    ui.add_space(12.0);
    frosted_card(ui, width, |ui, cw| {
        let state_info = saved.unwrap_or("Empty");
        ui.horizontal(|ui| {
            ui.label(RichText::new("Save States").size(14.5).strong().color(TEXT_PRIMARY));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("Slot {} ({state_info})", *slot)).size(12.0).color(ACCENT_CYAN));
            });
        });
        ui.add_space(8.0);
        let slot_opts: [(u8, &str); 9] = [
            (1, "1"), (2, "2"), (3, "3"), (4, "4"), (5, "5"), (6, "6"), (7, "7"), (8, "8"), (9, "9"),
        ];
        if let Some(s) = segmented_pill(ui, cw, 30.0, *slot, &slot_opts, "pause_slots") {
            *slot = s;
        }
        ui.add_space(10.0);
        let half = ((cw - 8.0) * 0.5).floor();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if secondary_button(ui, half, 32.0, "Save State (F5)", true) {
                actions.push(Action::SaveState);
            }
            if secondary_button(ui, half, 32.0, "Load State (F8)", saved.is_some()) {
                actions.push(Action::LoadState);
            }
        });
    });

    if let Some(cheat_list) = cheats {
        if !cheat_list.is_empty() {
            ui.add_space(12.0);
            frosted_card(ui, width, |ui, cw| {
                section_title(ui, "Enhancements & Cheats", None);
                for (idx, (cname, enabled, notes, _)) in cheat_list.iter().enumerate() {
                    let mut cur = *enabled;
                    let title = if cname.contains("No Outlines") {
                        "No Outlines (HD)"
                    } else if cname == "60 FPS" {
                        "60 FPS Speedup (2x)"
                    } else {
                        cname.as_str()
                    };
                    if toggle_row(ui, cw, title, notes.as_str(), &mut cur) {
                        actions.push(Action::Cheat(idx, cur));
                    }
                    ui.add_space(2.0);
                }
            });
        }
    }

    ui.add_space(12.0);
    frosted_card(ui, width, |ui, cw| {
        section_title(ui, "Folders & ROM", None);
        let q_w = ((cw - 24.0) / 4.0).floor();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if secondary_button(ui, q_w, 32.0, "Change ROM...", true) {
                actions.push(Action::PickRomFile);
            }
            if let Some(pid) = program_id {
                if secondary_button(ui, q_w, 32.0, "Mods Folder", true) {
                    actions.push(Action::Mods(pid));
                }
            } else {
                let _ = secondary_button(ui, q_w, 32.0, "Mods Folder", false);
            }
            if secondary_button(ui, q_w, 32.0, "Cheats Folder", true) {
                actions.push(Action::CheatsFolder);
            }
            if danger_button(ui, q_w, 32.0, "Quit BlueOrb") {
                actions.push(Action::Quit);
            }
        });
        for job in jobs.iter().filter(|job| !job.stage().finished()) {
            ui.add_space(8.0);
            ui.label(RichText::new(format!("Recompiling {}...", job.name)).size(12.0).color(ACCENT_CYAN));
        }
        if waiting > 0 {
            ui.add_space(4.0);
            ui.label(RichText::new(format!("{waiting} build(s) queued")).size(11.5).color(TEXT_SECONDARY));
        }
    });
}

/// Dedicated Cheats tab inside the in-game Pause menu (built-in enhancements + inline Action Replay editor).
pub fn draw_cheats_tab(
    ui: &mut Ui,
    width: f32,
    cheats: Option<&[(String, bool, String, bool)]>,
    cheat_name: &mut String,
    cheat_code: &mut String,
    actions: &mut Vec<Action>,
) {
    frosted_card(ui, width, |ui, cw| {
        section_title(
            ui,
            "Add Action Replay Cheat",
            Some("Enter a name and 3DS Gateway / Action Replay code (e.g. 00000000 00000000), or drop .txt files in the Cheats Folder."),
        );
        ui.add_sized(
            Vec2::new(cw, 28.0),
            egui::TextEdit::singleline(cheat_name).hint_text("Cheat name (e.g. Infinite Money)"),
        );
        ui.add_space(6.0);
        ui.add_sized(
            Vec2::new(cw, 78.0),
            egui::TextEdit::multiline(cheat_code)
                .hint_text("00000000 00000000")
                .desired_rows(4)
                .font(egui::TextStyle::Monospace),
        );
        ui.add_space(10.0);
        let third = ((cw - 16.0) / 3.0).floor();
        let can_add = !cheat_code.trim().is_empty();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if can_add {
                if primary_button(ui, third, 32.0, "Add Cheat") {
                    actions.push(Action::AddCheat(
                        std::mem::take(cheat_name),
                        std::mem::take(cheat_code),
                    ));
                }
            } else {
                let _ = secondary_button(ui, third, 32.0, "Add Cheat", false);
            }
            if secondary_button(ui, third, 32.0, "Reload Cheats", true) {
                actions.push(Action::ReloadCheats);
            }
            if secondary_button(ui, third, 32.0, "Open Cheats Folder", true) {
                actions.push(Action::CheatsFolder);
            }
        });
    });

    if let Some(cheat_list) = cheats {
        let builtins: Vec<(usize, &(String, bool, String, bool))> =
            cheat_list.iter().enumerate().filter(|(_, (_, _, _, b))| *b).collect();
        let customs: Vec<(usize, &(String, bool, String, bool))> =
            cheat_list.iter().enumerate().filter(|(_, (_, _, _, b))| !*b).collect();

        if !builtins.is_empty() {
            ui.add_space(12.0);
            frosted_card(ui, width, |ui, cw| {
                section_title(ui, "Built-in Enhancements", None);
                for (idx, (cname, enabled, notes, _)) in builtins {
                    let mut cur = *enabled;
                    let title = if cname.contains("No Outlines") {
                        "No Outlines (HD)"
                    } else if cname == "60 FPS" {
                        "60 FPS Speedup (2x)"
                    } else {
                        cname.as_str()
                    };
                    if toggle_row(ui, cw, title, notes.as_str(), &mut cur) {
                        actions.push(Action::Cheat(idx, cur));
                    }
                    ui.add_space(2.0);
                }
            });
        }

        ui.add_space(12.0);
        frosted_card(ui, width, |ui, cw| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Custom Cheats").size(14.5).strong().color(TEXT_PRIMARY));
                if !customs.is_empty() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if secondary_button(ui, 68.0, 24.0, "All OFF", true) {
                            for (idx, (_, enabled, _, _)) in &customs {
                                if *enabled {
                                    actions.push(Action::Cheat(*idx, false));
                                }
                            }
                        }
                        if secondary_button(ui, 64.0, 24.0, "All ON", true) {
                            for (idx, (_, enabled, _, _)) in &customs {
                                if !*enabled {
                                    actions.push(Action::Cheat(*idx, true));
                                }
                            }
                        }
                    });
                }
            });
            ui.add_space(8.0);
            if customs.is_empty() {
                ui.label(
                    RichText::new("No custom cheats loaded yet. Add one above or place Citra/Azahar .txt cheat files in the Cheats Folder.")
                        .size(12.0)
                        .color(TEXT_SECONDARY),
                );
            } else {
                let del_w = 64.0;
                let row_w = (cw - del_w - 8.0).max(140.0);
                for (idx, (cname, enabled, notes, _)) in customs {
                    let mut cur = *enabled;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if toggle_row(ui, row_w, cname.as_str(), notes.as_str(), &mut cur) {
                            actions.push(Action::Cheat(idx, cur));
                        }
                        if danger_button(ui, del_w, 26.0, "Delete") {
                            actions.push(Action::DeleteCheat(idx));
                        }
                    });
                    ui.add_space(2.0);
                }
            }
        });
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_controllers_tab(
    ui: &mut Ui,
    width: f32,
    devices: &[ConnectedController],
    state: &mut ControllerUiState,
    settings: &mut Settings,
    rebinding: &mut Option<usize>,
    rebinding_pad: &mut Option<usize>,
    rebinding_hotkey: &mut Option<usize>,
    key_formatter: fn(winit::keyboard::KeyCode) -> String,
) {
    let sub_tabs = [(0u8, "Gamepad & Schematic"), (1, "Keyboard & Shortcuts")];
    if let Some(st) = segmented_pill(ui, width.min(440.0), 30.0, state.sub_tab, &sub_tabs, "ctrl_sub_tabs") {
        state.sub_tab = st;
        *rebinding = None;
        *rebinding_pad = None;
        *rebinding_hotkey = None;
    }
    ui.add_space(10.0);

    if state.sub_tab == 0 {
        draw_controllers_screen(
            ui,
            width,
            devices,
            state,
            settings,
            rebinding,
            rebinding_pad,
            rebinding_hotkey,
        );
        return;
    }

    frosted_card(ui, width, |ui, cw| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Keyboard & Shortcuts").size(14.5).strong().color(TEXT_PRIMARY));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if reset_pill_button(ui, "Reset Keys") {
                    settings.keys = Keys::default();
                    settings.hotkeys = crate::settings::Hotkeys::default();
                    *rebinding = None;
                    *rebinding_hotkey = None;
                }
            });
        });
        ui.add_space(8.0);

        if cw >= 620.0 {
            let col_w = ((cw - 16.0) * 0.5).floor();
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                ui.vertical(|ui| {
                    ui.set_width(col_w);
                    ui.label(RichText::new("Game Controls").size(12.0).strong().color(TEXT_SECONDARY));
                    ui.add_space(4.0);
                    for (i, (name, key)) in settings.keys.all_mut().into_iter().enumerate() {
                        let waiting = *rebinding == Some(i);
                        let badge = if waiting { "Press key...".to_owned() } else { key_formatter(*key) };
                        let (clicked, _) = binding_row(ui, ("kbd_key", i), col_w, friendly_key_label(name), &badge, waiting);
                        if clicked {
                            *rebinding = if waiting { None } else { Some(i) };
                            *rebinding_pad = None;
                            *rebinding_hotkey = None;
                        }
                    }
                });
                ui.vertical(|ui| {
                    ui.set_width(col_w);
                    ui.label(RichText::new("App Shortcuts").size(12.0).strong().color(TEXT_SECONDARY));
                    ui.add_space(4.0);
                    for (i, (hname, key)) in settings.hotkeys.all_mut().into_iter().enumerate() {
                        let waiting = *rebinding_hotkey == Some(i);
                        let badge = if waiting { "Press key...".to_owned() } else { key_formatter(*key) };
                        let (clicked, _) = binding_row(ui, ("kbd_hk", i), col_w, hname, &badge, waiting);
                        if clicked {
                            *rebinding_hotkey = if waiting { None } else { Some(i) };
                            *rebinding = None;
                            *rebinding_pad = None;
                        }
                    }
                    ui.add_space(8.0);
                    ui.label(RichText::new("Click any row, then press a key. Esc cancels.").size(11.5).color(TEXT_SECONDARY));
                });
            });
        } else {
            ui.label(RichText::new("Game Controls").size(12.0).strong().color(TEXT_SECONDARY));
            ui.add_space(4.0);
            for (i, (name, key)) in settings.keys.all_mut().into_iter().enumerate() {
                let waiting = *rebinding == Some(i);
                let badge = if waiting { "Press key...".to_owned() } else { key_formatter(*key) };
                let (clicked, _) = binding_row(ui, ("kbd_key_m", i), cw, friendly_key_label(name), &badge, waiting);
                if clicked {
                    *rebinding = if waiting { None } else { Some(i) };
                    *rebinding_pad = None;
                    *rebinding_hotkey = None;
                }
            }
            ui.add_space(8.0);
            ui.label(RichText::new("App Shortcuts").size(12.0).strong().color(TEXT_SECONDARY));
            ui.add_space(4.0);
            for (i, (hname, key)) in settings.hotkeys.all_mut().into_iter().enumerate() {
                let waiting = *rebinding_hotkey == Some(i);
                let badge = if waiting { "Press key...".to_owned() } else { key_formatter(*key) };
                let (clicked, _) = binding_row(ui, ("kbd_hk_m", i), cw, hname, &badge, waiting);
                if clicked {
                    *rebinding_hotkey = if waiting { None } else { Some(i) };
                    *rebinding = None;
                    *rebinding_pad = None;
                }
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
pub fn draw_controllers_screen(
    ui: &mut Ui,
    width: f32,
    devices: &[ConnectedController],
    state: &mut ControllerUiState,
    settings: &mut Settings,
    rebinding: &mut Option<usize>,
    rebinding_pad: &mut Option<usize>,
    rebinding_hotkey: &mut Option<usize>,
) {
    let fallback = ConnectedController {
        id: "generic-fallback".to_owned(),
        name: "Generic Controller".to_owned(),
        kind: ControllerKind::Generic,
        player_index: 1,
        active: false,
    };

    // Sync selected device with settings.active_controller_id
    let active_device: &ConnectedController = if devices.is_empty() || settings.active_controller_id == "none" {
        state.selected_device_id = None;
        &fallback
    } else if !settings.active_controller_id.is_empty() {
        match devices.iter().find(|d| d.id == settings.active_controller_id) {
            Some(d) => {
                state.selected_device_id = Some(d.id.clone());
                d
            }
            None => {
                state.selected_device_id = Some(devices[0].id.clone());
                &devices[0]
            }
        }
    } else {
        let found = state
            .selected_device_id
            .as_deref()
            .and_then(|id| devices.iter().find(|d| d.id == id));
        match found {
            Some(d) => d,
            None => {
                state.selected_device_id = Some(devices[0].id.clone());
                &devices[0]
            }
        }
    };

    // Connected Devices Strip (click any chip to pick which controller is used!)
    egui::Frame::NONE
        .fill(BG_CARD)
        .stroke(Stroke::new(1.2, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_min_width((width - 26.0).max(200.0));
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Active Input Device").size(12.0).strong().color(TEXT_SECONDARY));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mode_lbl = if settings.active_controller_id == "none" {
                            "Keyboard Only".to_owned()
                        } else if settings.active_controller_id.is_empty() {
                            if devices.is_empty() { "Auto (Generic Fallback)".to_owned() } else { format!("All Connected ({})", devices.len()) }
                        } else {
                            format!("Locked: {}", active_device.name)
                        };
                        ui.label(RichText::new(mode_lbl).size(11.5).color(SAPPHIRE_LIGHT));
                    });
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                    // "All Connected" option chip
                    let all_chip = ConnectedController {
                        id: String::new(),
                        name: "All Controllers".to_owned(),
                        kind: active_device.kind,
                        player_index: 0,
                        active: !devices.is_empty(),
                    };
                    if draw_device_chip(
                        ui,
                        &all_chip,
                        if devices.is_empty() { "Auto / Generic fallback" } else { "Use any connected pad" },
                        settings.active_controller_id.is_empty(),
                        true,
                    ) {
                        settings.active_controller_id.clear();
                    }

                    for dev in devices {
                        let selected = settings.active_controller_id == dev.id;
                        let sub = if dev.kind == ControllerKind::Generic {
                            "Generic fallback"
                        } else {
                            dev.kind.label()
                        };
                        if draw_device_chip(ui, dev, sub, selected, true) {
                            settings.active_controller_id = dev.id.clone();
                            state.selected_device_id = Some(dev.id.clone());
                        }
                    }

                    let kbd_chip = ConnectedController {
                        id: "none".to_owned(),
                        name: "Keyboard Only".to_owned(),
                        kind: ControllerKind::Generic,
                        player_index: 0,
                        active: false,
                    };
                    if draw_device_chip(ui, &kbd_chip, "Switch to Keyboard mapping", settings.active_controller_id == "none", true) {
                        settings.active_controller_id = "none".to_owned();
                        state.sub_tab = 1;
                    }
                });
            });
        });

    ui.add_space(12.0);

    let active_kind = active_device.kind;
    let controller_tex = state.controller_texture(ui.ctx(), active_kind);
    let resolved_glyphs = GlyphStyle::from_u8(settings.glyph_style).resolve(active_kind);
    let active_name = if settings.active_controller_id == "none" {
        "Keyboard Only".to_owned()
    } else if devices.is_empty() {
        "Generic Fallback".to_owned()
    } else if settings.active_controller_id.is_empty() {
        format!("Auto ({})", active_device.name)
    } else {
        format!("{} (P{})", active_device.name, active_device.player_index)
    };
    let blueprint_tag = if devices.is_empty() {
        "Generic Fallback"
    } else if active_kind == ControllerKind::Generic {
        "Unknown -> Generic"
    } else {
        "Auto-Detected"
    };
    let render_left = |ui: &mut Ui,
                       card_w: f32,
                       settings: &mut Settings,
                       rebinding: &mut Option<usize>,
                       rebinding_pad: &mut Option<usize>,
                       rebinding_hotkey: &mut Option<usize>,
                       hovered_action: &mut Option<usize>| {
        frosted_card(ui, card_w, |ui, cw| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Controller Settings").size(14.5).strong().color(TEXT_PRIMARY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if reset_pill_button(ui, "Reset Defaults") {
                        settings.pad = PadButtons::default();
                        settings.stick_deadzone = 0.15;
                        settings.vibration_enabled = true;
                        settings.vibration_intensity = 0.8;
                        settings.glyph_style = 0;
                        settings.controller_profile = 0;
                        settings.controller_model_override = 0;
                        settings.active_controller_id.clear();
                        *rebinding_pad = None;
                    }
                });
            });
            ui.add_space(10.0);

            setting_info_row(ui, "Using", &active_name);
            ui.add_space(10.0);

            ui.label(RichText::new("Button Glyph Style").size(12.0).color(TEXT_SECONDARY));
            ui.add_space(4.0);
            if let Some(gs) = segmented_pill(ui, cw, 26.0, settings.glyph_style, &GlyphStyle::ALL, "glyph_style") {
                settings.glyph_style = gs;
            }
            ui.add_space(10.0);

            ui.label(RichText::new("Profile").size(12.0).color(TEXT_SECONDARY));
            ui.add_space(4.0);
            if let Some(prof) = segmented_pill(ui, cw, 26.0, settings.controller_profile, &ControllerProfile::ALL, "ctrl_profile") {
                settings.controller_profile = prof;
                settings.pad = ControllerProfile::pad_buttons(prof);
                *rebinding_pad = None;
            }
            ui.add_space(10.0);

            ui.horizontal(|ui| {
                ui.label(RichText::new("Stick Deadzone").size(12.5).color(TEXT_PRIMARY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{:.0}%", settings.stick_deadzone * 100.0))
                            .size(12.0)
                            .monospace()
                            .color(ACCENT_CYAN),
                    );
                });
            });
            ui.spacing_mut().slider_width = cw;
            ui.add(egui::Slider::new(&mut settings.stick_deadzone, 0.05..=0.40).show_value(false));
            ui.add_space(8.0);

            toggle_row(ui, cw, "Vibration", "", &mut settings.vibration_enabled);
            if settings.vibration_enabled {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Intensity").size(12.0).color(TEXT_SECONDARY));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{:.0}%", settings.vibration_intensity * 100.0))
                                .size(12.0)
                                .monospace()
                                .color(ACCENT_CYAN),
                        );
                    });
                });
                ui.spacing_mut().slider_width = cw;
                ui.add(egui::Slider::new(&mut settings.vibration_intensity, 0.1..=1.0).show_value(false));
            }

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Button Mapping").size(12.5).strong().color(TEXT_PRIMARY));
            });
            ui.add_space(6.0);

            *hovered_action = None;
            for (i, (raw_name, button)) in settings.pad.all_mut().into_iter().enumerate() {
                let waiting = *rebinding_pad == Some(i);
                let glyph = if waiting { "Press button..." } else { format_glyph(*button, resolved_glyphs) };
                let (clicked, hovered) = binding_row(ui, ("pad_btn", i), cw, game_action_label(raw_name), glyph, waiting);
                if hovered {
                    *hovered_action = Some(i);
                }
                if clicked {
                    *rebinding_pad = if waiting { None } else { Some(i) };
                    *rebinding = None;
                    *rebinding_hotkey = None;
                }
            }
        });
    };

    let render_right = |ui: &mut Ui,
                        card_w: f32,
                        pad: &PadButtons,
                        hovered_action: Option<usize>,
                        rebinding: &mut Option<usize>,
                        rebinding_pad: &mut Option<usize>,
                        rebinding_hotkey: &mut Option<usize>| {
        frosted_card(ui, card_w, |ui, cw| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(active_kind.label()).size(14.5).strong().color(TEXT_PRIMARY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(blueprint_tag).size(11.5).color(TEXT_MUTED));
                });
            });
            ui.add_space(4.0);
            ui.label(RichText::new("Click any callout label or row on the left to remap.").size(11.3).color(TEXT_SECONDARY));
            ui.add_space(8.0);
            let diagram_h = (cw * 0.72).clamp(290.0, 400.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(cw, diagram_h), Sense::empty());
            if let Some(action_idx) = draw_controller_schematic(
                ui,
                rect,
                active_kind,
                controller_tex.as_ref(),
                resolved_glyphs,
                pad,
                hovered_action,
                *rebinding_pad,
            ) {
                *rebinding_pad = if *rebinding_pad == Some(action_idx) { None } else { Some(action_idx) };
                *rebinding = None;
                *rebinding_hotkey = None;
            }
        });
    };

    if width >= 660.0 {
        let left_w = (width * 0.42).floor().clamp(270.0, 360.0);
        let right_w = (width - left_w - 14.0).floor().max(260.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            ui.vertical(|ui| {
                ui.set_min_width(left_w);
                ui.set_max_width(left_w);
                render_left(ui, left_w, settings, rebinding, rebinding_pad, rebinding_hotkey, &mut state.hovered_action);
            });
            ui.vertical(|ui| {
                ui.set_min_width(right_w);
                ui.set_max_width(right_w);
                render_right(ui, right_w, &settings.pad, state.hovered_action, rebinding, rebinding_pad, rebinding_hotkey);
            });
        });
    } else {
        render_right(ui, width, &settings.pad, state.hovered_action, rebinding, rebinding_pad, rebinding_hotkey);
        ui.add_space(10.0);
        render_left(ui, width, settings, rebinding, rebinding_pad, rebinding_hotkey, &mut state.hovered_action);
    }
}

fn draw_device_chip(
    ui: &mut Ui,
    dev: &ConnectedController,
    subtitle: &str,
    selected: bool,
    interactive: bool,
) -> bool {
    let sense = if interactive { Sense::click() } else { Sense::hover() };
    let title = if dev.active && dev.player_index > 0 {
        format!("P{}  {}", dev.player_index, dev.name)
    } else {
        dev.name.clone()
    };
    let est_w = (title.chars().count().max(subtitle.chars().count()) as f32 * 6.8 + 56.0).clamp(168.0, 270.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(est_w, 42.0), sense);

    if ui.is_rect_visible(rect) {
        let fill = if selected {
            Color32::from_rgb(24, 62, 108)
        } else if resp.hovered() && interactive {
            SEC_FILL
        } else {
            BG_WELL
        };
        let stroke = if selected { SAPPHIRE_LIGHT } else { BORDER_SUBTLE };
        ui.painter().rect_filled(rect, CornerRadius::same(7), fill);
        ui.painter().rect_stroke(rect, CornerRadius::same(7), Stroke::new(if selected { 1.4 } else { 1.0 }, stroke), StrokeKind::Inside);

        let icon_c = Pos2::new(rect.left() + 20.0, rect.center().y);
        let icon_col = if selected { ACCENT_CYAN } else { TEXT_SECONDARY };
        ui.painter().rect_stroke(
            Rect::from_center_size(icon_c, Vec2::new(17.0, 10.5)),
            CornerRadius::same(4),
            Stroke::new(1.2, icon_col),
            StrokeKind::Middle,
        );
        ui.painter().circle_filled(Pos2::new(icon_c.x - 4.0, icon_c.y), 1.3, icon_col);
        ui.painter().circle_filled(Pos2::new(icon_c.x + 4.0, icon_c.y), 1.3, icon_col);

        let dot_col = if dev.active { ACCENT_CYAN } else { TEXT_MUTED };
        ui.painter().circle_filled(Pos2::new(rect.right() - 12.0, rect.center().y), 3.2, dot_col);

        let clip = Rect::from_min_max(Pos2::new(rect.left() + 36.0, rect.top() + 3.0), Pos2::new(rect.right() - 20.0, rect.bottom() - 3.0));
        let tp = ui.painter().with_clip_rect(clip);
        tp.text(
            Pos2::new(rect.left() + 36.0, rect.center().y - 7.0),
            Align2::LEFT_CENTER,
            truncate_label(&title, 24),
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

    interactive && resp.clicked()
}

pub fn truncate_label(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_owned()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(3)).collect();
        out.push_str("...");
        out
    }
}

fn setting_info_row(ui: &mut Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(12.5).color(TEXT_SECONDARY));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(truncate_label(value, 28)).size(12.0).color(TEXT_PRIMARY));
        });
    });
}

fn reset_pill_button(ui: &mut Ui, label: &str) -> bool {
    secondary_button(ui, 106.0, 26.0, label, true)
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
            ui.interact(hit_rect, ui.make_persistent_id(("callout", id_salt)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand),
        )
    } else {
        None
    };
    let active = waiting || highlighted || resp.as_ref().is_some_and(|r| r.hovered());
    let painter = ui.painter();
    let line_col = if active { ACCENT_CYAN } else { WIRE_CALLOUT };
    let stroke = Stroke::new(if active { 1.6 } else { 1.1 }, line_col);
    // Outlined anchor dot for high contrast against both light (DualSense) and dark (Xbox/Steam) artwork
    painter.circle_filled(anchor, if active { 4.8 } else { 3.6 }, BG_WELL);
    painter.circle_filled(anchor, if active { 3.2 } else { 2.2 }, if active { ACCENT_CYAN } else { WIRE_PRIMARY });
    painter.line_segment([anchor, elbow], stroke);
    painter.line_segment([elbow, line_end], stroke);
    if waiting {
        painter.rect_filled(hit_rect, CornerRadius::same(4), SAPPHIRE_BLUE);
        painter.rect_stroke(hit_rect, CornerRadius::same(4), Stroke::new(1.2, SAPPHIRE_LIGHT), StrokeKind::Inside);
    } else if active && clickable {
        painter.rect_filled(hit_rect, CornerRadius::same(4), Color32::from_rgb(24, 62, 108));
        painter.rect_stroke(hit_rect, CornerRadius::same(4), Stroke::new(1.0, BORDER_STRONG), StrokeKind::Inside);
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
    texture: Option<&egui::TextureHandle>,
    glyphs: GlyphStyle,
    pad: &PadButtons,
    hovered_action: Option<usize>,
    rebinding_pad: Option<usize>,
) -> Option<usize> {
    if !rect.is_positive() {
        return None;
    }
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), BG_WELL);
    // Subtle PokeNav / DexNav technical blueprint grid
    let step = 24.0;
    let mut gx = rect.left() + step;
    while gx < rect.right() {
        painter.line_segment([Pos2::new(gx, rect.top() + 1.0), Pos2::new(gx, rect.bottom() - 1.0)], Stroke::new(1.0, GRID_LINE));
        gx += step;
    }
    let mut gy = rect.top() + step;
    while gy < rect.bottom() {
        painter.line_segment([Pos2::new(rect.left() + 1.0, gy), Pos2::new(rect.right() - 1.0, gy)], Stroke::new(1.0, GRID_LINE));
        gy += step;
    }
    painter.rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.2, BORDER_SUBTLE), StrokeKind::Inside);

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
            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }

    let uv = |u: f32, v: f32| {
        Pos2::new(
            img_rect.left() + img_rect.width() * u,
            img_rect.top() + img_rect.height() * v,
        )
    };

    // Normalized (u, v) anchor coordinates calibrated to each MIT open-source controller PNG
    let (l_anchor, stick_anchor, dpad_anchor, select_anchor, r_anchor, x_anchor, a_anchor, b_anchor, y_anchor, start_anchor) = match kind {
        ControllerKind::SteamDeck => (
            uv(0.09, 0.04),  // L1
            uv(0.16, 0.24),  // Left Stick
            uv(0.06, 0.19),  // D-Pad
            uv(0.115, 0.10), // View
            uv(0.91, 0.04),  // R1
            uv(0.94, 0.13),  // Top face (Y)
            uv(0.97, 0.20),  // Right face (B)
            uv(0.94, 0.27),  // Bottom face (A)
            uv(0.91, 0.20),  // Left face (X)
            uv(0.885, 0.10), // Menu
        ),
        ControllerKind::SteamController => (
            uv(0.21, 0.08),  // L1 bumper
            uv(0.36, 0.35),  // Left TMR Stick
            uv(0.18, 0.26),  // D-Pad
            uv(0.33, 0.15),  // View
            uv(0.79, 0.08),  // R1 bumper
            uv(0.82, 0.18),  // Top face (Y)
            uv(0.88, 0.26),  // Right face (B)
            uv(0.82, 0.34),  // Bottom face (A)
            uv(0.75, 0.26),  // Left face (X)
            uv(0.67, 0.15),  // Menu
        ),
        ControllerKind::PlayStation => (
            uv(0.18, 0.15),  // L1
            uv(0.335, 0.77), // Left Stick
            uv(0.175, 0.525),// D-Pad
            uv(0.255, 0.35), // Create
            uv(0.82, 0.15),  // R1
            uv(0.825, 0.41), // Triangle
            uv(0.895, 0.525),// Circle
            uv(0.82, 0.64),  // Cross
            uv(0.745, 0.525),// Square
            uv(0.745, 0.35), // Options
        ),
        ControllerKind::Xbox => (
            uv(0.23, 0.11),  // LB
            uv(0.23, 0.44),  // Left Stick
            uv(0.36, 0.68),  // Hybrid D-Pad
            uv(0.42, 0.44),  // View
            uv(0.77, 0.11),  // RB
            uv(0.77, 0.33),  // Y
            uv(0.84, 0.43),  // B
            uv(0.77, 0.54),  // A
            uv(0.695, 0.43), // X
            uv(0.58, 0.44),  // Menu
        ),
        ControllerKind::NintendoSwitch => (
            uv(0.23, 0.06),  // L
            uv(0.225, 0.32), // Left Stick
            uv(0.35, 0.51),  // D-Pad
            uv(0.375, 0.215),// Minus
            uv(0.77, 0.06),  // R
            uv(0.76, 0.225), // X
            uv(0.84, 0.32),  // A
            uv(0.76, 0.415), // B
            uv(0.685, 0.32), // Y
            uv(0.625, 0.215),// Plus
        ),
        ControllerKind::Generic => (
            uv(0.25, 0.12),  // L1
            uv(0.355, 0.65), // Left Stick
            uv(0.225, 0.44), // D-Pad
            uv(0.42, 0.435), // Select
            uv(0.75, 0.12),  // R1
            uv(0.78, 0.36),  // Top face
            uv(0.84, 0.44),  // Right face
            uv(0.78, 0.525), // Bottom face
            uv(0.72, 0.44),  // Left face
            uv(0.58, 0.435), // Start
        ),
    };

    let g_a = format_glyph(pad.a, glyphs);
    let g_b = format_glyph(pad.b, glyphs);
    let g_x = format_glyph(pad.x, glyphs);
    let g_y = format_glyph(pad.y, glyphs);
    let g_l = format_glyph(pad.l, glyphs);
    let g_r = format_glyph(pad.r, glyphs);
    let g_start = format_glyph(pad.start, glyphs);
    let g_select = format_glyph(pad.select, glyphs);

    let left_text_x = rect.left() + col_w;
    let left_line_x = left_text_x + 5.0;
    let left_elbow = left_line_x + 10.0;

    let right_text_x = rect.right() - col_w;
    let right_line_x = right_text_x - 5.0;
    let right_elbow = right_line_x - 10.0;

    let top_y = rect.top() + 26.0;
    let bot_y = rect.bottom() - 24.0;
    let span = ((bot_y - top_y) * 0.5).max(40.0);
    let is_hi = |idx: usize| hovered_action == Some(idx) || rebinding_pad == Some(idx);

    let mut clicked_action = None;
    if draw_callout(ui, "l", l_anchor, Pos2::new(left_elbow, top_y), Pos2::new(left_line_x, top_y), Pos2::new(left_text_x, top_y), Align2::RIGHT_CENTER, "Touch / L", g_l, is_hi(4), rebinding_pad == Some(4), true) {
        clicked_action = Some(4);
    }
    if draw_callout(ui, "dpad", dpad_anchor, Pos2::new(left_elbow, c.y - span * 0.28), Pos2::new(left_line_x, c.y - span * 0.28), Pos2::new(left_text_x, c.y - span * 0.28), Align2::RIGHT_CENTER, "D-Pad", "D-Pad", matches!(hovered_action.or(rebinding_pad), Some(8..=11)), matches!(rebinding_pad, Some(8..=11)), true) {
        clicked_action = Some(8);
    }
    draw_callout(ui, "stick", stick_anchor, Pos2::new(left_elbow, c.y + span * 0.28), Pos2::new(left_line_x, c.y + span * 0.28), Pos2::new(left_text_x, c.y + span * 0.28), Align2::RIGHT_CENTER, "Circle Pad", "L-Stick", false, false, false);
    if draw_callout(ui, "select", select_anchor, Pos2::new(left_elbow + 12.0, bot_y), Pos2::new(left_line_x, bot_y), Pos2::new(left_text_x, bot_y), Align2::RIGHT_CENTER, "Select", g_select, is_hi(7), rebinding_pad == Some(7), true) {
        clicked_action = Some(7);
    }

    if draw_callout(ui, "r", r_anchor, Pos2::new(right_elbow, top_y), Pos2::new(right_line_x, top_y), Pos2::new(right_text_x, top_y), Align2::LEFT_CENTER, "Target / R", g_r, is_hi(5), rebinding_pad == Some(5), true) {
        clicked_action = Some(5);
    }
    if draw_callout(ui, "x", x_anchor, Pos2::new(right_elbow, c.y - span * 0.45), Pos2::new(right_line_x, c.y - span * 0.45), Pos2::new(right_text_x, c.y - span * 0.45), Align2::LEFT_CENTER, "Menu", g_x, is_hi(2), rebinding_pad == Some(2), true) {
        clicked_action = Some(2);
    }
    if draw_callout(ui, "a", a_anchor, Pos2::new(right_elbow, c.y - span * 0.14), Pos2::new(right_line_x, c.y - span * 0.14), Pos2::new(right_text_x, c.y - span * 0.14), Align2::LEFT_CENTER, "Validate", g_a, is_hi(0), rebinding_pad == Some(0), true) {
        clicked_action = Some(0);
    }
    if draw_callout(ui, "b", b_anchor, Pos2::new(right_elbow, c.y + span * 0.17), Pos2::new(right_line_x, c.y + span * 0.17), Pos2::new(right_text_x, c.y + span * 0.17), Align2::LEFT_CENTER, "Cancel", g_b, is_hi(1), rebinding_pad == Some(1), true) {
        clicked_action = Some(1);
    }
    if draw_callout(ui, "y", y_anchor, Pos2::new(right_elbow, c.y + span * 0.48), Pos2::new(right_line_x, c.y + span * 0.48), Pos2::new(right_text_x, c.y + span * 0.48), Align2::LEFT_CENTER, "Reg. Item", g_y, is_hi(3), rebinding_pad == Some(3), true) {
        clicked_action = Some(3);
    }
    if draw_callout(ui, "start", start_anchor, Pos2::new(right_elbow - 12.0, bot_y), Pos2::new(right_line_x, bot_y), Pos2::new(right_text_x, bot_y), Align2::LEFT_CENTER, "Start", g_start, is_hi(6), rebinding_pad == Some(6), true) {
        clicked_action = Some(6);
    }
    clicked_action
}

/// First-launch modal letting the user choose Portable, Default, or Custom installation folder.
pub fn draw_install_location_modal(
    ctx: &egui::Context,
    open: &mut bool,
    selected_mode: &mut u8,
    custom_path: &mut Option<std::path::PathBuf>,
) -> Option<Action> {
    if !*open {
        return None;
    }
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::new("install_loc_scrim"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .interactable(true)
        .show(ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(r, CornerRadius::ZERO, SCRIM);
        });

    let mut result_action = None;
    let win_w = 540.0f32.min((screen.width() - 32.0).max(340.0));
    let win_h = 370.0f32.min((screen.height() - 32.0).max(300.0));

    let portable_preview = crate::storage::portable_data_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "./BlueOrb".to_owned());
    let default_preview = crate::storage::system_default_data_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "System AppData".to_owned());

    egui::Area::new(egui::Id::new("blueorb_install_loc_modal"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_min_size(Vec2::new(win_w, win_h));
            ui.set_max_size(Vec2::new(win_w, win_h));
            let rect = Rect::from_min_size(ui.max_rect().min, Vec2::new(win_w, win_h));
            paint_sapphire_backdrop(ui.painter(), rect, 10);

            egui::Frame::NONE
                .inner_margin(egui::Margin { left: 22, right: 22, top: 14, bottom: 18 })
                .show(ui, |ui| {
                    let cw = (win_w - 44.0).max(280.0);
                    ui.set_min_width(cw);
                    ui.set_max_width(cw);

                    ui.label(RichText::new("Welcome to BlueOrb").size(17.5).strong().color(Color32::WHITE));
                    ui.add_space(16.0);
                    ui.label(
                        RichText::new("Choose where BlueOrb should install compiled game files, saves, mods, and settings. You can change this anytime in Settings.")
                            .size(12.2)
                            .color(TEXT_SECONDARY),
                    );
                    ui.add_space(12.0);

                    let options = [
                        (
                            0u8,
                            "Portable Mode (Next to App)",
                            format!("Installs in {}", truncate_label(&portable_preview, 48)),
                        ),
                        (
                            1u8,
                            "Default System Folder",
                            format!("Installs in {}", truncate_label(&default_preview, 48)),
                        ),
                        (
                            2u8,
                            "Custom Folder",
                            custom_path
                                .as_ref()
                                .map(|p| truncate_label(&p.display().to_string(), 52))
                                .unwrap_or_else(|| "Click Browse to pick any folder on your computer".to_owned()),
                        ),
                    ];

                    for (idx, title, subtitle) in options {
                        let is_sel = *selected_mode == idx;
                        let fill = if is_sel { Color32::from_rgb(24, 62, 108) } else { BG_CARD };
                        let border = if is_sel { SAPPHIRE_LIGHT } else { BORDER_SUBTLE };
                        let (row_rect, resp) = ui.allocate_exact_size(Vec2::new(cw, 52.0), Sense::click());
                        if resp.clicked() {
                            *selected_mode = idx;
                            if idx == 2 && custom_path.is_none() {
                                if let Some(dir) = rfd::FileDialog::new()
                                    .set_title("Choose BlueOrb Installation Folder")
                                    .pick_folder()
                                {
                                    *custom_path = Some(dir);
                                }
                            }
                        }
                        if ui.is_rect_visible(row_rect) {
                            ui.painter().rect_filled(row_rect, CornerRadius::same(8), fill);
                            ui.painter().rect_stroke(
                                row_rect,
                                CornerRadius::same(8),
                                Stroke::new(if is_sel { 1.5 } else { 1.0 }, border),
                                StrokeKind::Inside,
                            );
                            let dot_center = Pos2::new(row_rect.left() + 18.0, row_rect.center().y);
                            ui.painter().circle_stroke(dot_center, 6.5, Stroke::new(1.5, if is_sel { ACCENT_CYAN } else { TEXT_MUTED }));
                            if is_sel {
                                ui.painter().circle_filled(dot_center, 3.5, ACCENT_CYAN);
                            }
                            let text_x = row_rect.left() + 34.0;
                            ui.painter().text(
                                Pos2::new(text_x, row_rect.top() + 17.0),
                                Align2::LEFT_CENTER,
                                title,
                                FontId::proportional(13.2),
                                Color32::WHITE,
                            );
                            ui.painter().text(
                                Pos2::new(text_x, row_rect.top() + 35.0),
                                Align2::LEFT_CENTER,
                                &subtitle,
                                FontId::proportional(11.0),
                                TEXT_SECONDARY,
                            );
                        }
                        ui.add_space(8.0);
                    }

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if *selected_mode == 2 {
                            if secondary_button(ui, 130.0, 32.0, "Browse Folder...", true) {
                                if let Some(dir) = rfd::FileDialog::new()
                                    .set_title("Choose BlueOrb Installation Folder")
                                    .pick_folder()
                                {
                                    *custom_path = Some(dir);
                                }
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let can_confirm = *selected_mode != 2 || custom_path.is_some();
                            if can_confirm && primary_button(ui, 140.0, 32.0, "Continue") {
                                let mode = match *selected_mode {
                                    0 => crate::storage::InstallMode::Portable,
                                    1 => crate::storage::InstallMode::Default,
                                    _ => crate::storage::InstallMode::Custom(custom_path.clone().unwrap()),
                                };
                                *open = false;
                                result_action = Some(Action::SetInstallMode(mode));
                            } else if !can_confirm {
                                let _ = secondary_button(ui, 140.0, 32.0, "Pick a Folder First", false);
                            }
                            if secondary_button(ui, 88.0, 32.0, "Cancel", true) {
                                *open = false;
                            }
                        });
                    });
                    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                        *open = false;
                    }
                });
        });

    result_action
}

/// Draws the Mods modal window (Installed Mods + GameBanana Online Browser) with an in-modal
/// selector for all 8 Nintendo 3DS Pokémon games.
pub fn draw_mods_modal(
    ctx: &egui::Context,
    open: &mut bool,
    runtime: &mut crate::mods::ModsRuntime,
    data_dir: &std::path::Path,
    initial_title_id: u64,
    _initial_game_name: &str,
    initial_gamebanana_id: u64,
) {
    if !*open {
        return;
    }
    runtime.sync_external_game(initial_title_id, initial_gamebanana_id);
    let active_spec = crate::launcher_ui::spec_for_title(runtime.active_title_id);
    let title_id = active_spec.title_id;
    let game_name = active_spec.full_name;
    runtime.ensure_loaded(data_dir, title_id);

    let screen = ctx.content_rect();
    let mut close = false;
    egui::Area::new(egui::Id::new("mods_scrim"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .interactable(true)
        .show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(r, CornerRadius::ZERO, SCRIM);
            if resp.clicked() {
                close = true;
            }
        });
    if close {
        *open = false;
        return;
    }

    let win_w = (screen.width() - 32.0).clamp(380.0, 740.0);
    let win_h = (screen.height() - 32.0).clamp(320.0, 560.0);
    let active_mods_dir = crate::mods::active_mods_dir(data_dir, title_id);

    let install_state = runtime.install_state();
    if matches!(install_state, crate::mods::InstallJobState::Working { .. })
        || matches!(runtime.catalog_state(), crate::mods::CatalogState::Loading)
    {
        ctx.request_repaint();
    }

    egui::Area::new(egui::Id::new("blueorb_mods_modal"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_min_size(Vec2::new(win_w, win_h));
            ui.set_max_size(Vec2::new(win_w, win_h));
            let rect = Rect::from_min_size(ui.max_rect().min, Vec2::new(win_w, win_h));
            paint_sapphire_backdrop(ui.painter(), rect, 10);

            egui::Frame::NONE
                .inner_margin(egui::Margin { left: 20, right: 20, top: 13, bottom: 16 })
                .show(ui, |ui| {
                    let cw = (win_w - 40.0).max(300.0);
                    ui.set_min_width(cw);
                    ui.set_max_width(cw);

                    // Top bar
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("Mods · {game_name}"))
                                .size(16.0)
                                .strong()
                                .color(Color32::WHITE),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if secondary_button(ui, 72.0, 28.0, "Close", true) {
                                *open = false;
                            }
                            ui.add_space(10.0);
                            let tabs = [(0u8, "Installed"), (1u8, "Browse GameBanana")];
                            let pill_w = 246.0f32.min((cw - 240.0).max(170.0));
                            if let Some(t) = segmented_pill(ui, pill_w, 28.0, runtime.active_tab, &tabs, "mods_tabs") {
                                runtime.active_tab = t;
                                if t == 1 && matches!(runtime.catalog_state(), crate::mods::CatalogState::Idle) {
                                    runtime.fetch_catalog(runtime.search_query.clone(), 1);
                                }
                            }
                        });
                    });
                    ui.add_space(10.0);

                    // Per-game selector bar (all 8 Nintendo 3DS Pokémon titles)
                    egui::ScrollArea::horizontal()
                        .id_salt("blueorb_mods_game_picker")
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                for spec in &crate::launcher_ui::POKEMON_3DS_GAMES {
                                    let selected = runtime.active_title_id == spec.title_id;
                                    let fill = if selected {
                                        spec.accent
                                    } else {
                                        BG_WELL
                                    };
                                    let stroke = if selected {
                                        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 80))
                                    } else {
                                        Stroke::new(1.0, BORDER_SUBTLE)
                                    };
                                    let lum = 0.299 * spec.accent.r() as f32
                                        + 0.587 * spec.accent.g() as f32
                                        + 0.114 * spec.accent.b() as f32;
                                    let txt_col = if selected {
                                        if lum > 185.0 { Color32::from_rgb(16, 18, 24) } else { Color32::WHITE }
                                    } else {
                                        TEXT_SECONDARY
                                    };
                                    let btn = egui::Button::new(
                                        RichText::new(spec.short_name).size(11.5).color(txt_col),
                                    )
                                    .fill(fill)
                                    .stroke(stroke)
                                    .corner_radius(CornerRadius::same(8));
                                    if ui.add(btn.min_size(Vec2::new(0.0, 25.0))).clicked() && !selected {
                                        runtime.set_active_game(spec.title_id, spec.gamebanana_id);
                                        runtime.ensure_loaded(data_dir, spec.title_id);
                                        if runtime.active_tab == 1 {
                                            runtime.fetch_catalog(runtime.search_query.clone(), 1);
                                        }
                                    }
                                }
                            });
                        });
                    ui.add_space(10.0);

                    // Install job status banner (if active/done/error)
                    match &install_state {
                        crate::mods::InstallJobState::Working { label, percent, .. } => {
                            egui::Frame::NONE
                                .fill(BG_CARD)
                                .stroke(Stroke::new(1.0, BORDER_STRONG))
                                .corner_radius(CornerRadius::same(7))
                                .inner_margin(egui::Margin::symmetric(10, 7))
                                .show(ui, |ui| {
                                    ui.set_width((cw - 22.0).max(200.0));
                                    ui.label(RichText::new(label).size(12.0).color(ACCENT_CYAN));
                                    if let Some(pct) = percent {
                                        ui.add_space(4.0);
                                        ui.add(egui::ProgressBar::new(*pct as f32 / 100.0).show_percentage());
                                    }
                                });
                            ui.add_space(8.0);
                        }
                        crate::mods::InstallJobState::Done(msg) => {
                            egui::Frame::NONE
                                .fill(Color32::from_rgb(16, 48, 36))
                                .stroke(Stroke::new(1.0, Color32::from_rgb(54, 170, 118)))
                                .corner_radius(CornerRadius::same(7))
                                .inner_margin(egui::Margin::symmetric(10, 6))
                                .show(ui, |ui| {
                                    ui.set_width((cw - 22.0).max(200.0));
                                    ui.label(RichText::new(msg).size(12.0).color(Color32::from_rgb(162, 246, 198)));
                                });
                            ui.add_space(8.0);
                        }
                        crate::mods::InstallJobState::Error(err) => {
                            egui::Frame::NONE
                                .fill(Color32::from_rgb(66, 20, 28))
                                .stroke(Stroke::new(1.0, Color32::from_rgb(206, 78, 90)))
                                .corner_radius(CornerRadius::same(7))
                                .inner_margin(egui::Margin::symmetric(10, 6))
                                .show(ui, |ui| {
                                    ui.set_width((cw - 22.0).max(200.0));
                                    ui.label(RichText::new(err).size(12.0).color(Color32::from_rgb(255, 192, 198)));
                                });
                            ui.add_space(8.0);
                        }
                        crate::mods::InstallJobState::Idle => {}
                    }

                    let banner_h = if matches!(install_state, crate::mods::InstallJobState::Idle) { 0.0 } else { 44.0 };
                    let list_h = (win_h - 190.0 - banner_h).max(120.0);

                    if runtime.active_tab == 0 {
                        // TAB 0: INSTALLED MODS
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Active Mods Folder:").size(11.5).color(TEXT_SECONDARY));
                            ui.label(
                                RichText::new(truncate_label(&active_mods_dir.display().to_string(), 52))
                                    .size(11.0)
                                    .monospace()
                                    .color(ACCENT_CYAN),
                            );
                        });
                        ui.add_space(8.0);

                        egui::ScrollArea::vertical()
                            .id_salt("blueorb_installed_mods_scroll")
                            .max_height(list_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let inner_w = (ui.available_width() - 6.0).max(260.0);
                                if runtime.installed.is_empty() {
                                    frosted_card(ui, inner_w, |ui, _| {
                                        ui.vertical_centered(|ui| {
                                            ui.add_space(24.0);
                                            ui.label(RichText::new("No community mods installed yet").size(14.0).strong().color(TEXT_PRIMARY));
                                            ui.add_space(6.0);
                                            ui.label(
                                                RichText::new(format!("Switch to 'Browse GameBanana' to download {game_name} mods directly, or import a local .zip archive."))
                                                    .size(12.0)
                                                    .color(TEXT_SECONDARY),
                                            );
                                            ui.add_space(14.0);
                                            if primary_button(ui, 196.0, 32.0, "Browse GameBanana Mods") {
                                                runtime.active_tab = 1;
                                                if matches!(runtime.catalog_state(), crate::mods::CatalogState::Idle) {
                                                    runtime.fetch_catalog(runtime.search_query.clone(), 1);
                                                }
                                            }
                                            ui.add_space(18.0);
                                        });
                                    });
                                } else {
                                    let mut toggle_idx: Option<(usize, bool)> = None;
                                    let mut remove_idx: Option<usize> = None;
                                    let installed_icons: Vec<Option<egui::TextureId>> = runtime
                                        .installed
                                        .clone()
                                        .iter()
                                        .map(|m| {
                                            runtime.mod_icon_id(
                                                ctx,
                                                &m.id,
                                                Some(&m.install_path),
                                                Some(&m.thumbnail_url),
                                            )
                                        })
                                        .collect();
                                    for (idx, m) in runtime.installed.iter().enumerate() {
                                        let icon_id = installed_icons.get(idx).copied().flatten();
                                        frosted_card(ui, inner_w, |ui, _| {
                                            ui.horizontal(|ui| {
                                                draw_mod_icon_tile(ui, icon_id, &m.name);
                                                ui.add_space(6.0);
                                                ui.vertical(|ui| {
                                                    ui.set_max_width((inner_w - 270.0).max(120.0));
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(&m.name).size(13.5).strong().color(TEXT_PRIMARY),
                                                        )
                                                        .truncate(),
                                                    );
                                                    ui.label(
                                                        RichText::new(format!("v{}  ·  by {}", m.version, m.author))
                                                            .size(11.0)
                                                            .color(TEXT_SECONDARY),
                                                    );
                                                });
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    if danger_button(ui, 72.0, 26.0, "Remove") {
                                                        remove_idx = Some(idx);
                                                    }
                                                    ui.add_space(6.0);
                                                    let status_lbl = if m.enabled { "Enabled" } else { "Disabled" };
                                                    let clicked = if m.enabled {
                                                        primary_button(ui, 78.0, 26.0, status_lbl)
                                                    } else {
                                                        secondary_button(ui, 78.0, 26.0, status_lbl, true)
                                                    };
                                                    if clicked {
                                                        toggle_idx = Some((idx, !m.enabled));
                                                    }
                                                    if !m.source_url.is_empty() {
                                                        ui.add_space(6.0);
                                                        if secondary_button(ui, 54.0, 26.0, "Page", true) {
                                                            ui.ctx().open_url(egui::OpenUrl::new_tab(&m.source_url));
                                                        }
                                                    }
                                                });
                                            });
                                        });
                                        ui.add_space(8.0);
                                    }
                                    if let Some((idx, enabled)) = toggle_idx {
                                        if let Some(m) = runtime.installed.get_mut(idx) {
                                            if let Err(err) = crate::mods::set_mod_enabled(data_dir, title_id, m, enabled) {
                                                if let Ok(mut st) = runtime.install_state.lock() {
                                                    *st = crate::mods::InstallJobState::Error(err);
                                                }
                                            }
                                        }
                                    }
                                    if let Some(idx) = remove_idx {
                                        let removed = runtime.installed.remove(idx);
                                        if let Err(err) = crate::mods::remove_installed_mod(data_dir, title_id, &removed) {
                                            if let Ok(mut st) = runtime.install_state.lock() {
                                                *st = crate::mods::InstallJobState::Error(err);
                                            }
                                        }
                                    }
                                }
                            });

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if primary_button(ui, 134.0, 30.0, "Import .zip Mod") {
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_title("Select Mod Archive (.zip)")
                                    .add_filter("ZIP Mod Archive", &["zip"])
                                    .pick_file()
                                {
                                    runtime.import_local_archive(path, data_dir.to_path_buf(), title_id);
                                }
                            }
                            ui.add_space(6.0);
                            if secondary_button(ui, 128.0, 30.0, "Open Mods Folder", true) {
                                let _ = std::fs::create_dir_all(&active_mods_dir);
                                open_folder(&active_mods_dir);
                            }
                            ui.add_space(6.0);
                            if secondary_button(ui, 136.0, 30.0, "Open Install Folder", true) {
                                let _ = std::fs::create_dir_all(data_dir);
                                open_folder(data_dir);
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if secondary_button(ui, 82.0, 30.0, "Refresh", true) {
                                    runtime.reload(data_dir, title_id);
                                }
                            });
                        });
                    } else {
                        // TAB 1: BROWSE GAMEBANANA (ORAS API v11)
                        let mut trigger_search = false;
                        ui.horizontal(|ui| {
                            let input_w = (cw - 196.0).max(160.0);
                            let resp = ui.add_sized(
                                Vec2::new(input_w, 28.0),
                                egui::TextEdit::singleline(&mut runtime.search_query)
                                    .hint_text(format!("Search GameBanana {game_name} mods (e.g. Shiny, Texture, Music)...")),
                            );
                            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                trigger_search = true;
                            }
                            ui.add_space(6.0);
                            if primary_button(ui, 86.0, 28.0, "Search") {
                                trigger_search = true;
                            }
                            ui.add_space(4.0);
                            if secondary_button(ui, 80.0, 28.0, "Reset", true) {
                                runtime.search_query.clear();
                                runtime.fetch_catalog(String::new(), 1);
                            }
                        });
                        if trigger_search {
                            runtime.fetch_catalog(runtime.search_query.clone(), 1);
                        }
                        ui.add_space(8.0);

                        let cat_state = runtime.catalog_state();
                        let page_data = runtime.catalog_snapshot();
                        let busy = runtime.is_busy_installing();

                        egui::ScrollArea::vertical()
                            .id_salt("blueorb_gb_mods_scroll")
                            .max_height(list_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let inner_w = (ui.available_width() - 6.0).max(260.0);
                                match cat_state {
                                    crate::mods::CatalogState::Idle | crate::mods::CatalogState::Loading => {
                                        frosted_card(ui, inner_w, |ui, _| {
                                            ui.vertical_centered(|ui| {
                                                ui.add_space(36.0);
                                                ui.label(RichText::new("Loading mods from GameBanana...").size(13.5).color(ACCENT_CYAN));
                                                ui.add_space(36.0);
                                            });
                                        });
                                    }
                                    crate::mods::CatalogState::Error(ref err) => {
                                        frosted_card(ui, inner_w, |ui, _| {
                                            ui.vertical_centered(|ui| {
                                                ui.add_space(20.0);
                                                ui.label(RichText::new("Could not load GameBanana catalog").size(13.5).strong().color(Color32::from_rgb(255, 162, 168)));
                                                ui.add_space(6.0);
                                                ui.label(RichText::new(err).size(11.5).color(TEXT_SECONDARY));
                                                ui.add_space(12.0);
                                                if secondary_button(ui, 110.0, 28.0, "Retry", true) {
                                                    runtime.fetch_catalog(runtime.active_query.clone(), runtime.page);
                                                }
                                                ui.add_space(16.0);
                                            });
                                        });
                                    }
                                    crate::mods::CatalogState::Loaded => {
                                        if page_data.mods.is_empty() {
                                            frosted_card(ui, inner_w, |ui, _| {
                                                ui.vertical_centered(|ui| {
                                                    ui.add_space(32.0);
                                                    ui.label(RichText::new("No matching mods found on GameBanana.").size(13.5).color(TEXT_SECONDARY));
                                                    ui.add_space(32.0);
                                                });
                                            });
                                        } else {
                                            let mut to_install: Option<crate::mods::OnlineMod> = None;
                                            for item in &page_data.mods {
                                                let already = runtime.is_online_mod_installed(item.id);
                                                let icon_id = runtime.mod_icon_id(
                                                    ctx,
                                                    &format!("gb_{}", item.id),
                                                    None,
                                                    Some(&item.thumbnail_url),
                                                );
                                                frosted_card(ui, inner_w, |ui, _| {
                                                    ui.horizontal(|ui| {
                                                        draw_mod_icon_tile(ui, icon_id, &item.name);
                                                        ui.add_space(6.0);
                                                        ui.vertical(|ui| {
                                                            ui.set_max_width((inner_w - 242.0).max(120.0));
                                                            ui.add(
                                                                egui::Label::new(
                                                                    RichText::new(&item.name).size(13.2).strong().color(TEXT_PRIMARY),
                                                                )
                                                                .truncate(),
                                                            );
                                                            ui.label(
                                                                RichText::new(format!(
                                                                    "{}  ·  by {}  ·  {} likes  ·  {} views",
                                                                    item.category, item.author, item.likes, item.views
                                                                ))
                                                                .size(11.0)
                                                                .color(TEXT_SECONDARY),
                                                            );
                                                        });
                                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                            if already {
                                                                let _ = secondary_button(ui, 84.0, 26.0, "Installed", false);
                                                            } else if !item.has_files {
                                                                let _ = secondary_button(ui, 84.0, 26.0, "No Files", false);
                                                            } else if busy {
                                                                let _ = secondary_button(ui, 84.0, 26.0, "Wait...", false);
                                                            } else if primary_button(ui, 84.0, 26.0, "Install") {
                                                                to_install = Some(item.clone());
                                                            }
                                                            ui.add_space(6.0);
                                                            if secondary_button(ui, 60.0, 26.0, "Web", true) {
                                                                ui.ctx().open_url(egui::OpenUrl::new_tab(&item.profile_url));
                                                            }
                                                        });
                                                    });
                                                });
                                                ui.add_space(7.0);
                                            }
                                            if let Some(item) = to_install {
                                                runtime.start_install_gamebanana(item, data_dir.to_path_buf(), title_id);
                                            }
                                        }
                                    }
                                }
                            });

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "GameBanana · {game_name}  ·  {} mods total",
                                    page_data.total_count
                                ))
                                .size(11.5)
                                .color(TEXT_SECONDARY),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let can_next = !page_data.is_complete && !page_data.mods.is_empty();
                                if secondary_button(ui, 72.0, 28.0, "Next", can_next) {
                                    runtime.fetch_catalog(runtime.active_query.clone(), runtime.page + 1);
                                }
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new(format!("Page {}", runtime.page))
                                        .size(12.0)
                                        .monospace()
                                        .color(TEXT_PRIMARY),
                                );
                                ui.add_space(8.0);
                                if secondary_button(ui, 72.0, 28.0, "Prev", runtime.page > 1) {
                                    runtime.fetch_catalog(runtime.active_query.clone(), runtime.page.saturating_sub(1).max(1));
                                }
                            });
                        });
                    }
                });
        });
}

/// Draws a crisp Apple-style 42x42 rounded mod icon tile (with monogram fallback).
fn draw_mod_icon_tile(ui: &mut Ui, tex_id: Option<egui::TextureId>, mod_name: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    ui.painter().rect_filled(rect, CornerRadius::same(9), BG_WELL);
    if let Some(id) = tex_id {
        let uv = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0));
        let mut mesh = egui::Mesh::with_texture(id);
        mesh.add_rect_with_uv(rect.shrink(1.0), uv, Color32::WHITE);
        ui.painter().add(egui::Shape::mesh(mesh));
    } else {
        let initial = mod_name
            .chars()
            .find(|c| c.is_alphanumeric())
            .map(|c| c.to_ascii_uppercase().to_string())
            .unwrap_or_else(|| "M".to_owned());
        ui.painter().rect_filled(rect.shrink(1.0), CornerRadius::same(8), rgba(10, 132, 255, 34));
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            initial,
            FontId::proportional(16.0),
            SAPPHIRE_LIGHT,
        );
    }
    ui.painter().rect_stroke(rect, CornerRadius::same(9), Stroke::new(1.0, BORDER_STRONG), StrokeKind::Inside);
}

/// Opens a folder or file in the system file manager / default viewer
fn open_folder(path: &std::path::Path) {
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(path).spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer").arg(path).spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}

fn blueorb_logs_dir() -> std::path::PathBuf {
    crate::storage::current_state().root_dir
}

pub fn open_blueorb_logs_folder() {
    let dir = blueorb_logs_dir();
    let _ = std::fs::create_dir_all(&dir);
    open_folder(&dir);
}

pub fn open_blueorb_log_file() {
    let dir = blueorb_logs_dir();
    let log = dir.join("blue_orb.log");
    if log.is_file() {
        open_folder(&log);
    } else {
        let _ = std::fs::create_dir_all(&dir);
        open_folder(&dir);
    }
}

/// Reveals `blue_orb.log` directly selected in Finder / Explorer (or opens the logs folder on Linux)
/// so players can drag-and-drop it straight into Discord or a GitHub issue.
pub fn reveal_blueorb_log_file() {
    let dir = blueorb_logs_dir();
    let _ = std::fs::create_dir_all(&dir);
    let log = dir.join("blue_orb.log");
    if log.is_file() {
        #[cfg(target_os = "macos")]
        {
            let _ = std::process::Command::new("open").arg("-R").arg(&log).spawn();
            return;
        }
        #[cfg(target_os = "windows")]
        {
            let _ = std::process::Command::new("explorer")
                .arg(format!("/select,{}", log.display()))
                .spawn();
            return;
        }
    }
    open_folder(&dir);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_all_supported_hardware_and_fallback() {
        assert_eq!(ControllerKind::detect(Some(0x28DE), Some(0x1205), "Steam Deck"), ControllerKind::SteamDeck);
        assert_eq!(ControllerKind::detect(Some(0x28DE), Some(0x1302), "Steam Controller"), ControllerKind::SteamController);
        assert_eq!(ControllerKind::detect(Some(0x28DE), Some(0x1304), "Steam Controller Puck"), ControllerKind::SteamController);
        assert_eq!(ControllerKind::detect(Some(0x28DE), Some(0x1142), "Steam Controller"), ControllerKind::SteamController);
        assert_eq!(ControllerKind::detect(None, None, "SteamController"), ControllerKind::SteamController);
        assert_eq!(ControllerKind::detect(Some(0x054C), Some(0x0CE6), "DualSense Wireless Controller"), ControllerKind::PlayStation);
        assert_eq!(ControllerKind::detect(None, None, "Wireless Controller"), ControllerKind::PlayStation);
        assert_eq!(ControllerKind::detect(Some(0x045E), Some(0x0B12), "Xbox Series X Controller"), ControllerKind::Xbox);
        assert_eq!(ControllerKind::detect(Some(0x057E), Some(0x2009), "Pro Controller"), ControllerKind::NintendoSwitch);
        assert_eq!(ControllerKind::detect(Some(0x1234), Some(0x5678), "Unknown USB Gamepad"), ControllerKind::Generic);
    }

    #[test]
    fn swaps_button_glyphs_dynamically_by_style() {
        assert_eq!(format_glyph(Button::South, GlyphStyle::PlayStation), "Cross");
        assert_eq!(format_glyph(Button::South, GlyphStyle::Xbox), "A");
        assert_eq!(format_glyph(Button::South, GlyphStyle::Switch), "B");
        assert_eq!(format_glyph(Button::C, GlyphStyle::Steam), "L Grip");
    }

    #[test]
    fn renders_generic_fallback_for_empty_and_unknown_devices() {
        let ctx = egui::Context::default();
        let mut state = ControllerUiState::default();
        let mut settings = Settings::default();
        let mut rebind_kbd = None;
        let mut rebind_pad = None;
        let mut rebind_hk = None;
        let unknown = vec![ConnectedController {
            id: "unknown-0".to_owned(),
            name: "Generic Arcade Stick".to_owned(),
            kind: ControllerKind::Generic,
            player_index: 1,
            active: true,
        }];
        for devices in [&[][..], &unknown[..]] {
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(920.0, 620.0));
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            let mut used_rect = Rect::NOTHING;
            ctx.run_ui(input, |ui| {
                let resp = ui.vertical(|ui| {
                    ui.set_max_width(880.0);
                    draw_controllers_screen(ui, 880.0, devices, &mut state, &mut settings, &mut rebind_kbd, &mut rebind_pad, &mut rebind_hk);
                });
                used_rect = resp.response.rect;
            })
            .drop_without_applying_deltas();
            assert!(
                used_rect.width() <= 890.0,
                "controllers screen overflowed horizontally: {used_rect:?}"
            );
            assert!(
                used_rect.height() >= 300.0,
                "controllers screen collapsed vertically: {used_rect:?}"
            );
        }
        assert_eq!(state.selected_device_id.as_deref(), Some("unknown-0"));
    }

    #[test]
    fn clicking_binding_row_toggles_rebinding() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 120.0));
        let click_at = Pos2::new(40.0, 20.0);
        let mut armed = None;
        for step in 0..3 {
            let events = if step == 1 {
                vec![
                    egui::Event::PointerMoved(click_at),
                    egui::Event::PointerButton { pos: click_at, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE },
                    egui::Event::PointerButton { pos: click_at, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE },
                ]
            } else {
                vec![egui::Event::PointerMoved(click_at)]
            };
            let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
            ctx.run_ui(input, |ui| {
                let (clicked, _) = binding_row(ui, ("test_bind", 0), 300.0, "Validate / Interact", "A", armed == Some(0));
                if clicked {
                    armed = Some(0);
                }
            })
            .drop_without_applying_deltas();
        }
        assert_eq!(armed, Some(0));
    }

    #[test]
    fn all_six_embedded_controller_pngs_decode_cleanly() {
        for kind in [
            ControllerKind::SteamDeck,
            ControllerKind::SteamController,
            ControllerKind::PlayStation,
            ControllerKind::Xbox,
            ControllerKind::NintendoSwitch,
            ControllerKind::Generic,
        ] {
            let img = image::load_from_memory(kind.png_bytes())
                .expect("controller PNG must decode")
                .to_rgba8();
            assert!(img.width() >= 400 && img.height() >= 200, "unexpected size for {kind:?}: {}x{}", img.width(), img.height());
            assert_eq!(img.get_pixel(0, 0).0[3], 0, "corner pixel must be transparent for {kind:?}");
        }
    }

    #[test]
    fn prelaunch_settings_arms_keyboard_and_gamepad_remapping() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1024.0, 680.0));
        let mut menus = crate::menus::Menus::default();
        menus.settings_open = true;
        menus.settings_tab = 3;
        menus.controller_ui.sub_tab = 1; // Keyboard & Shortcuts
        let mut settings = Settings::default();

        // First layout pass to establish area/scroll geometry
        ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
            menus.settings(ui.ctx(), &mut settings, false);
        })
        .drop_without_applying_deltas();
        assert!(menus.settings_open);

        // Scan and click inside the first Game Controls row in the Keyboard & Shortcuts card
        let click_at = Pos2::new(220.0, 212.0);
        for step in 0..3 {
            let events = if step == 1 {
                vec![
                    egui::Event::PointerMoved(click_at),
                    egui::Event::PointerButton {
                        pos: click_at,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::PointerButton {
                        pos: click_at,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]
            } else {
                vec![egui::Event::PointerMoved(click_at)]
            };
            ctx.run_ui(egui::RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ui| {
                menus.settings(ui.ctx(), &mut settings, false);
            })
            .drop_without_applying_deltas();
        }
        assert!(menus.settings_open, "clicking inside pre-launch Settings must not close Settings");
        assert!(menus.rebinding.is_some(), "clicking a Keyboard control row in pre-launch Settings must arm rebinding");

        // Now verify clicking a callout on the open-source controller PNG schematic arms rebinding_pad!
        menus.rebinding = None;
        menus.controller_ui.sub_tab = 0;
        ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
            menus.settings(ui.ctx(), &mut settings, false);
        })
        .drop_without_applying_deltas();
        let mut armed_callout = false;
        'scan: for y in (260..520).step_by(24) {
            for x in [480.0f32, 860.0f32] {
                let p = Pos2::new(x, y as f32);
                for step in 0..2 {
                    let events = if step == 0 {
                        vec![
                            egui::Event::PointerMoved(p),
                            egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE },
                            egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE },
                        ]
                    } else {
                        vec![egui::Event::PointerMoved(p)]
                    };
                    ctx.run_ui(egui::RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ui| {
                        menus.settings(ui.ctx(), &mut settings, false);
                    })
                    .drop_without_applying_deltas();
                }
                if menus.rebinding_pad.is_some() {
                    armed_callout = true;
                    break 'scan;
                }
            }
        }
        assert!(menus.settings_open, "clicking schematic callout must keep Settings open");
        assert!(armed_callout, "clicking a schematic callout in pre-launch Settings must arm gamepad rebinding");
    }
}
