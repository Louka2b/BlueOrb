//! game controllers, any the system knows, read thru gilrs,
//! plus the Switch's Pro Controller on macOS read from its reports, see pro_controller

use gilrs::{Axis, Button, EventType, Gamepad, Gilrs};
use zakuro_core::services::hid::{InputState, PadState};

// BLUEORB_STEAM_CONTROLLER_V1
// BLUEORB_CONTROLLER_UI_V1
// BLUEORB_DUALSENSE_HID_V1
use crate::pro_controller::{is_pro_controller, Controllers, Report};
use crate::steam_controller::{is_sony_hid_controller, is_steam_controller, SonyHidControllers, SonyHidEntry, SteamControllers};
use crate::settings::PadButtons;

/// how far a stick has to lean b4 it counts, some rest a bit off center
const DEADZONE: f32 = 0.15;

pub struct Gamepads {
    /// none when the system couldn't be asked for controllers
    gilrs: Option<Gilrs>,
    buttons: PadButtons,
    /// Pro Controllers read from their own reports, on macOS
    pro: Controllers,
    /// the buttons they held at the last poll, to tell which got pressed since
    pro_held: Vec<Button>,
    steam: SteamControllers,
    steam_held: Vec<Button>,
    sony: SonyHidControllers,
    sony_held: Vec<Button>,
    gc: crate::macos_gc::MacGameControllers,
    gc_held: Vec<Button>,
    deadzone: f32,
    active_device_id: String,
    axis_held: Vec<Button>,
    gilrs_held: Vec<Button>,
}

/// is gilrs's reading of a controller left out, a Pro Controller's while one is read from its reports
fn left_out(pad: &Gamepad, reports: &[Report], steam_reports: &[Report], sony_reports: &[SonyHidEntry]) -> bool {
    (!reports.is_empty() && is_pro_controller(pad.vendor_id(), pad.product_id(), pad.name()))
        || (!steam_reports.is_empty() && is_steam_controller(pad.vendor_id(), pad.product_id(), pad.name()))
        || (!sony_reports.is_empty() && is_sony_hid_controller(pad.vendor_id(), pad.product_id(), pad.name()))
}

impl Gamepads {
    pub fn new(buttons: PadButtons) -> Gamepads {
        let extra_mappings = "030000005e040000000b000017050000,Xbox Elite Series 2 Controller,a:b0,b:b1,back:b10,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,dpup:h0.1,guide:b12,leftshoulder:b6,leftstick:b13,lefttrigger:a5,leftx:a0,lefty:a1,rightshoulder:b7,rightstick:b14,righttrigger:a4,rightx:a2,righty:a3,start:b11,x:b3,y:b4,platform:Mac OS X,";
        let gilrs = gilrs::GilrsBuilder::new().add_mappings(extra_mappings).build()
            .inspect_err(|error| log::warn!("controllers are not available, {error}"))
            .ok();
        Gamepads { gilrs, buttons, pro: Controllers::new(), pro_held: Vec::new(), steam: SteamControllers::new(), steam_held: Vec::new(), sony: SonyHidControllers::new(), sony_held: Vec::new(), gc: crate::macos_gc::MacGameControllers::new(), gc_held: Vec::new(), deadzone: DEADZONE, active_device_id: String::new(), axis_held: Vec::new(), gilrs_held: Vec::new() }
    }

    pub fn set_buttons(&mut self, buttons: PadButtons) {
        self.buttons = buttons;
    }

    pub fn set_deadzone(&mut self, deadzone: f32) {
        self.deadzone = deadzone.clamp(0.05, 0.45);
    }

    pub fn set_active_device(&mut self, id: String) {
        self.active_device_id = id;
    }

    fn device_allowed(&self, id: &str) -> bool {
        if self.active_device_id == "none" {
            return false;
        }
        if self.active_device_id.is_empty() || self.active_device_id == id {
            return true;
        }
        // If saved active_device_id no longer matches any connected pad, fall back to allowing all
        !self.connected_devices().iter().any(|d| d.id == self.active_device_id)
    }

    pub fn connected_devices(&self) -> Vec<crate::controller_ui::ConnectedController> {
        let mut out = Vec::new();
        let gc_reports = self.gc.reports();
        let reports = self.pro.reports();
        let steam_reports = self.steam.reports();
        let sony_reports = self.sony.reports();
        let mut player = 1usize;
        for g in &gc_reports {
            let probe = format!("{} {}", g.name, g.category);
            let kind = crate::controller_ui::ControllerKind::detect(None, None, &probe);
            out.push(crate::controller_ui::ConnectedController {
                id: g.id.clone(),
                name: g.name.clone(),
                kind,
                player_index: player,
                active: true,
            });
            player += 1;
        }
        if let Some(gilrs) = &self.gilrs {
            for (gid, pad) in gilrs.gamepads() {
                if !pad.is_connected() || left_out(&pad, &reports, &steam_reports, &sony_reports) {
                    continue;
                }
                let name = pad.name().trim();
                let display = if name.is_empty() { "Controller".to_owned() } else { name.to_owned() };
                let kind = crate::controller_ui::ControllerKind::detect(pad.vendor_id(), pad.product_id(), &display);
                // Avoid duplicating macOS GameController devices already handled by GCController
                if !gc_reports.is_empty() && out.iter().any(|d| d.id.starts_with("gc-") && (d.kind == kind || display == "Controller")) {
                    continue;
                }
                out.push(crate::controller_ui::ConnectedController {
                    id: format!("gilrs-{gid:?}"),
                    name: display,
                    kind,
                    player_index: player,
                    active: true,
                });
                player += 1;
            }
        }
        for (i, _) in reports.iter().enumerate() {
            if !gc_reports.is_empty() && out.iter().any(|d| d.id.starts_with("gc-") && d.kind == crate::controller_ui::ControllerKind::NintendoSwitch) {
                continue;
            }
            out.push(crate::controller_ui::ConnectedController {
                id: format!("pro-{i}"),
                name: "Nintendo Switch Pro Controller".to_owned(),
                kind: crate::controller_ui::ControllerKind::NintendoSwitch,
                player_index: player,
                active: true,
            });
            player += 1;
        }
        let steam_count = self.steam.connected_count().max(steam_reports.len());
        for i in 0..steam_count {
            out.push(crate::controller_ui::ConnectedController {
                id: format!("steam-{i}"),
                name: "Valve Steam Controller".to_owned(),
                kind: crate::controller_ui::ControllerKind::SteamController,
                player_index: player,
                active: true,
            });
            player += 1;
        }
        for s in &sony_reports {
            let kind = crate::controller_ui::ControllerKind::detect(Some(0x054C), None, &s.name);
            out.push(crate::controller_ui::ConnectedController {
                id: s.id.clone(),
                name: s.name.clone(),
                kind,
                player_index: player,
                active: true,
            });
            player += 1;
        }
        out
    }

    /// takes in what the controllers did since the last call and returns the buttons pressed meanwhile
    #[allow(dead_code)]
    pub fn poll(&mut self) -> Vec<Button> {
        self.poll_with_rebind(false)
    }

    pub fn poll_with_rebind(&mut self, any_device: bool) -> Vec<Button> {
        let mut pressed = Vec::new();
        let reports = self.pro.reports();
        let steam_reports = self.steam.reports();
        let sony_reports = self.sony.reports();
        if let Some(gilrs) = &mut self.gilrs {
            while let Some(event) = gilrs.next_event() {
                match event.event {
                    EventType::ButtonPressed(button, _) if !left_out(&gilrs.gamepad(event.id), &reports, &steam_reports, &sony_reports) && (any_device || self.active_device_id.is_empty() || self.active_device_id == format!("gilrs-{:?}", event.id)) => {
                        if !pressed.contains(&button) { pressed.push(button); }
                    }
                    EventType::ButtonChanged(button, val, _) if val > 0.5 && !self.gilrs_held.contains(&button) && !left_out(&gilrs.gamepad(event.id), &reports, &steam_reports, &sony_reports) && (any_device || self.active_device_id.is_empty() || self.active_device_id == format!("gilrs-{:?}", event.id)) => {
                        if !pressed.contains(&button) { pressed.push(button); }
                    }
                    EventType::Connected => {
                        log::info!("controller connected, {}", gilrs.gamepad(event.id).name());
                    }
                    EventType::Disconnected => log::info!("controller disconnected"),
                    _ => {}
                }
            }
        }
        const ALL_BTNS: [Button; 19] = [
            Button::South, Button::East, Button::North, Button::West,
            Button::C, Button::Z,
            Button::LeftTrigger, Button::LeftTrigger2, Button::RightTrigger, Button::RightTrigger2,
            Button::Select, Button::Start, Button::Mode,
            Button::LeftThumb, Button::RightThumb,
            Button::DPadUp, Button::DPadDown, Button::DPadLeft, Button::DPadRight,
        ];
        let mut gilrs_now = Vec::new();
        let mut axis_now = Vec::new();
        if let Some(gilrs) = &self.gilrs {
            for (gid, pad) in gilrs.gamepads() {
                if !pad.is_connected() || left_out(&pad, &reports, &steam_reports, &sony_reports) || (!any_device && !self.device_allowed(&format!("gilrs-{gid:?}"))) {
                    continue;
                }
                for b in ALL_BTNS {
                    if pad.is_pressed(b) || pad.button_data(b).is_some_and(|d| d.value() > 0.5) {
                        if !gilrs_now.contains(&b) { gilrs_now.push(b); }
                    }
                }
                if pad.value(Axis::DPadX) > 0.5 { axis_now.push(Button::DPadRight); }
                if pad.value(Axis::DPadX) < -0.5 { axis_now.push(Button::DPadLeft); }
                if pad.value(Axis::DPadY) > 0.5 { axis_now.push(Button::DPadUp); }
                if pad.value(Axis::DPadY) < -0.5 { axis_now.push(Button::DPadDown); }
                if pad.value(Axis::LeftZ) > 0.5 { axis_now.push(Button::LeftTrigger2); }
                if pad.value(Axis::RightZ) > 0.5 { axis_now.push(Button::RightTrigger2); }
            }
        }
        for b in &gilrs_now {
            if !self.gilrs_held.contains(b) && !pressed.contains(b) {
                pressed.push(*b);
            }
        }
        self.gilrs_held = gilrs_now;
        for b in &axis_now {
            if !self.axis_held.contains(b) && !pressed.contains(b) {
                pressed.push(*b);
            }
        }
        self.axis_held = axis_now;
        let held: Vec<Button> = reports.iter().enumerate().filter(|(i, _)| any_device || self.device_allowed(&format!("pro-{i}"))).flat_map(|(_, report)| report.buttons.iter().copied()).collect();
        pressed.extend(held.iter().filter(|button| !self.pro_held.contains(button)));
        self.pro_held = held;
        let gc_reports = self.gc.reports();
        let gc_now: Vec<Button> = gc_reports.iter().filter(|g| any_device || self.device_allowed(&g.id)).flat_map(|g| g.report.buttons.iter().copied()).collect();
        for b in &gc_now {
            if !self.gc_held.contains(b) && !pressed.contains(b) {
                pressed.push(*b);
            }
        }
        self.gc_held = gc_now;
        let s_held: Vec<Button> = steam_reports.iter().enumerate().filter(|(i, _)| any_device || self.device_allowed(&format!("steam-{i}"))).flat_map(|(_, report)| report.buttons.iter().copied()).collect();
        pressed.extend(s_held.iter().filter(|button| !self.steam_held.contains(button)));
        self.steam_held = s_held;
        let sony_now: Vec<Button> = sony_reports.iter().filter(|s| any_device || self.device_allowed(&s.id)).flat_map(|s| s.report.buttons.iter().copied()).collect();
        for b in &sony_now {
            if !self.sony_held.contains(b) && !pressed.contains(b) {
                pressed.push(*b);
            }
        }
        self.sony_held = sony_now;
        pressed
    }

    /// does a controller hold button down
    pub fn holding(&self, button: Button) -> bool {
        let reports = self.pro.reports();
        let steam_reports = self.steam.reports();
        let sony_reports = self.sony.reports();
        self.gc.reports().iter().any(|g| self.device_allowed(&g.id) && g.report.buttons.contains(&button))
            || sony_reports.iter().any(|s| self.device_allowed(&s.id) && s.report.buttons.contains(&button))
            || reports.iter().chain(steam_reports.iter()).any(|report| report.buttons.contains(&button))
            || self.gilrs.as_ref().is_some_and(|gilrs| {
                gilrs.gamepads().any(|(_, pad)| !left_out(&pad, &reports, &steam_reports, &sony_reports) && pad.is_pressed(button))
            })
    }

    /// what the controllers hold down, over what the keyboard does
    pub fn apply(&self, mut state: InputState) -> InputState {
        let reports = self.pro.reports();
        let steam_reports = self.steam.reports();
        let sony_reports = self.sony.reports();
        for s in &sony_reports {
            if !self.device_allowed(&s.id) { continue; }
            for (button, bound) in self.buttons.map() {
                if s.report.buttons.contains(&bound) {
                    state.buttons.set(button, true);
                }
            }
            sticks(&mut state, s.report.left, s.report.right, self.deadzone);
        }
        for g in self.gc.reports() {
            if !self.device_allowed(&g.id) { continue; }
            for (button, bound) in self.buttons.map() {
                if g.report.buttons.contains(&bound) {
                    state.buttons.set(button, true);
                }
            }
            sticks(&mut state, g.report.left, g.report.right, self.deadzone);
        }
        for (i, report) in reports.iter().enumerate() {
            if !self.device_allowed(&format!("pro-{i}")) { continue; }
            for (button, bound) in self.buttons.map() {
                if report.buttons.contains(&bound) {
                    state.buttons.set(button, true);
                }
            }
            sticks(&mut state, report.left, report.right, self.deadzone);
        }
        for (i, report) in steam_reports.iter().enumerate() {
            if !self.device_allowed(&format!("steam-{i}")) { continue; }
            for (button, bound) in self.buttons.map() {
                if report.buttons.contains(&bound) {
                    state.buttons.set(button, true);
                }
            }
            sticks(&mut state, report.left, report.right, self.deadzone);
        }
        for report in std::iter::empty::<&Report>() {
            for (button, bound) in self.buttons.map() {
                if report.buttons.contains(&bound) {
                    state.buttons.set(button, true);
                }
            }
            sticks(&mut state, report.left, report.right, self.deadzone);
        }
        let Some(gilrs) = &self.gilrs else { return state };
        for (gid, pad) in gilrs.gamepads() {
            if left_out(&pad, &reports, &steam_reports, &sony_reports) || !self.device_allowed(&format!("gilrs-{gid:?}")) {
                continue;
            }
            for (button, bound) in self.buttons.map() {
                if pad.is_pressed(bound) {
                    state.buttons.set(button, true);
                }
            }
            // the d pad of some controllers is a pair of axes
            let dpad = [
                (PadState::RIGHT, pad.value(Axis::DPadX) > 0.5),
                (PadState::LEFT, pad.value(Axis::DPadX) < -0.5),
                (PadState::UP, pad.value(Axis::DPadY) > 0.5),
                (PadState::DOWN, pad.value(Axis::DPadY) < -0.5),
            ];
            for (button, held) in dpad {
                if held {
                    state.buttons.set(button, true);
                }
            }
            let left = [pad.value(Axis::LeftStickX), pad.value(Axis::LeftStickY)];
            let right = [pad.value(Axis::RightStickX), pad.value(Axis::RightStickY)];
            sticks(&mut state, left, right, self.deadzone);
        }
        state
    }
}

/// the left stick is the circle pad and the right one the C stick, up positive like the console has it,
/// each once it leans past the deadzone
fn sticks(state: &mut InputState, [x, y]: [f32; 2], [cx, cy]: [f32; 2], deadzone: f32) {
    if x.hypot(y) > deadzone {
        state.circle_x = x.clamp(-1.0, 1.0);
        state.circle_y = y.clamp(-1.0, 1.0);
    }
    if cx.hypot(cy) > deadzone {
        state.c_stick_x = cx.clamp(-1.0, 1.0);
        state.c_stick_y = cy.clamp(-1.0, 1.0);
    }
}

/// a controller button as a person would call it
pub fn button_name(button: Button) -> &'static str {
    match button {
        Button::South => "Bottom face",
        Button::East => "Right face",
        Button::North => "Top face",
        Button::West => "Left face",
        Button::LeftTrigger => "LB / L1",
        Button::RightTrigger => "RB / R1",
        Button::LeftTrigger2 => "LT / L2",
        Button::RightTrigger2 => "RT / R2",
        Button::Select => "Back / Select",
        Button::Start => "Start",
        Button::Mode => "Home",
        Button::LeftThumb => "Left stick",
        Button::RightThumb => "Right stick",
        Button::DPadUp => "D-pad up",
        Button::DPadDown => "D-pad down",
        Button::DPadLeft => "D-pad left",
        Button::DPadRight => "D-pad right",
        Button::C => "C",
        Button::Z => "Z",
        Button::Unknown => "unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// w/ no controller, or no way to ask for one, the keyboard's input goes thru as it was
    #[test]
    fn no_controller_leaves_the_keyboard_alone() {
        let gamepads = Gamepads::new(PadButtons::default());
        if gamepads.gilrs.as_ref().is_some_and(|gilrs| gilrs.gamepads().next().is_some()) {
            return;
        }
        let state = InputState { buttons: PadState::A, circle_x: 1.0, circle_y: 0.0, touch: Some((1, 2)), ..InputState::default() };
        let applied = gamepads.apply(state);
        assert_eq!(applied.buttons, PadState::A);
        assert_eq!((applied.circle_x, applied.circle_y, applied.touch), (1.0, 0.0, Some((1, 2))));
    }
}
