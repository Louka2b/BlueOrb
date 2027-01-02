//! Valve Steam Controller direct HID support (Wired `0x1102`, Wireless Dongle `0x1142`, BLE `0x1106`).
//!
//! Outside of Steam, the Steam Controller stays in "Lizard Mode" (mouse/keyboard fallback)
//! and is not exposed as a standard gamepad to `gilrs`. This module opens the Steam
//! Controller HID interface via `hidapi`, disables Lizard Mode (`0x81`), parses the
//! 64-byte raw input reports (`0x01` / `ID_CONTROLLER_STATE`), and restores Lizard Mode
//! (`0x85`) when the device closes.

#![allow(dead_code)]

use gilrs::Button;

use crate::pro_controller::Report;

pub const VALVE_VID: u16 = 0x28DE;
// Steam Deck built-in controller (Neptune)
pub const STEAM_DECK_PID: u16 = 0x1205;
// Original Steam Controller (v1)
pub const STEAM_CONTROLLER_WIRED_PID: u16 = 0x1102;
pub const STEAM_CONTROLLER_BLE_PID: u16 = 0x1106;
pub const STEAM_CONTROLLER_DONGLE_PID: u16 = 0x1142;
// New Steam Controller (2026 / v2 Triton / Ibex)
pub const STEAM_CONTROLLER_V2_ALT_PID: u16 = 0x1300;
pub const STEAM_CONTROLLER_V2_WIRED_PID: u16 = 0x1302;
pub const STEAM_CONTROLLER_V2_BLE_PID: u16 = 0x1303;
pub const STEAM_CONTROLLER_V2_PUCK_PID: u16 = 0x1304;
pub const STEAM_CONTROLLER_V2_NEREID_PID: u16 = 0x1305;

const REPORT_INPUT_ID: u8 = 0x01;
const REPORT_TRITON_STATE_ID: u8 = 0x42;
const ID_CONTROLLER_STATE: u8 = 0x01;
const ID_CONTROLLER_WIRELESS: u8 = 0x03;

const CMD_CLEAR_DIGITAL_MAPPINGS: u8 = 0x81;
const CMD_SET_DEFAULT_DIGITAL_MAPPINGS: u8 = 0x85;

pub fn is_steam_controller_v2(vendor: Option<u16>, product: Option<u16>) -> bool {
    vendor == Some(VALVE_VID)
        && matches!(
            product,
            Some(
                STEAM_CONTROLLER_V2_ALT_PID
                    | STEAM_CONTROLLER_V2_WIRED_PID
                    | STEAM_CONTROLLER_V2_BLE_PID
                    | STEAM_CONTROLLER_V2_PUCK_PID
                    | STEAM_CONTROLLER_V2_NEREID_PID
            )
        )
}

/// Returns `true` when the HID/gamepad device is a Valve Steam Controller (2026 v2 or v1),
/// or a generic Steam Input virtual pad when direct HID SteamController reports are active.
pub fn is_steam_controller(vendor: Option<u16>, product: Option<u16>, name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    is_steam_controller_v2(vendor, product)
        || (vendor == Some(VALVE_VID)
            && matches!(
                product,
                Some(STEAM_CONTROLLER_WIRED_PID | STEAM_CONTROLLER_BLE_PID | STEAM_CONTROLLER_DONGLE_PID)
            ))
        || lower.contains("steam controller")
        || lower.contains("steamcontroller")
        || lower.contains("steam virtual")
        || lower.contains("triton")
        || lower.contains("ibex")
        || (vendor.is_none()
            && (lower.contains("x-box 360")
                || lower.contains("xbox 360")
                || lower.contains("xinput")))
}

/// Returns `true` for the Steam Deck's raw physical evdev/HID controller (`0x28DE:0x1205`),
/// which Linux/SteamOS exposes alongside Steam Input's virtual Xbox 360 gamepad — causing
/// every button press to fire twice if both pads are read simultaneously.
pub fn is_steam_deck_raw_pad(vendor: Option<u16>, product: Option<u16>, name: &str) -> bool {
    if vendor == Some(VALVE_VID) && product == Some(STEAM_DECK_PID) {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    lower.contains("steam deck")
        || lower.contains("steamdeck")
        || lower.contains("neptune")
        || (lower.contains("valve software") && !lower.contains("virtual"))
}

/// Returns `true` for Steam Input's virtual XInput / Xbox 360 gamepad on SteamOS / Linux.
pub fn is_steam_virtual_gamepad(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("steam virtual")
        || lower.contains("steam input")
        || lower.contains("microsoft x-box 360")
        || lower.contains("x-box 360")
        || lower.contains("xbox 360")
        || lower.contains("generic x-box")
        || lower.contains("xinput")
}

/// Returns `true` if a `gilrs` gamepad is a Steam Input virtual controller by name or
/// by Steam Input's Linux uinput Xbox 360 VID/PID (`0x045E:0x028E`).
pub fn is_steam_virtual_gamepad_dev(vendor: Option<u16>, product: Option<u16>, name: &str) -> bool {
    (vendor == Some(0x045E) && product == Some(0x028E)) || is_steam_virtual_gamepad(name)
}

/// Digital button bit-table from Linux `drivers/hid/hid-steam.c`.
const BUTTONS: [(usize, u8, Button); 20] = [
    (8, 0x01, Button::RightTrigger2),
    (8, 0x02, Button::LeftTrigger2),
    (8, 0x04, Button::RightTrigger),
    (8, 0x08, Button::LeftTrigger),
    (8, 0x10, Button::North),       // Y
    (8, 0x20, Button::East),        // B
    (8, 0x40, Button::West),        // X
    (8, 0x80, Button::South),       // A
    (9, 0x01, Button::DPadUp),
    (9, 0x02, Button::DPadRight),
    (9, 0x04, Button::DPadLeft),
    (9, 0x08, Button::DPadDown),
    (9, 0x10, Button::Select),      // Back (<)
    (9, 0x20, Button::Mode),        // Steam logo
    (9, 0x40, Button::Start),       // Forward (>)
    (9, 0x80, Button::C),           // Left grip
    (10, 0x01, Button::Z),          // Right grip
    (10, 0x04, Button::RightThumb), // Right pad click
    (10, 0x40, Button::LeftThumb),  // Left stick click
    (10, 0x02, Button::Unknown),    // Unused placeholder
];

/// Digital button bit-table for the 2026 Steam Controller (v2 / Triton) Report `0x42` (bytes 2..=5).
const TRITON_BUTTONS: [(usize, u8, Button); 18] = [
    (2, 0x01, Button::South),         // A
    (2, 0x02, Button::East),          // B
    (2, 0x04, Button::West),          // X
    (2, 0x08, Button::North),         // Y
    (2, 0x20, Button::RightThumb),    // R3
    (2, 0x40, Button::Start),         // Menu
    (2, 0x80, Button::Z),             // R4 grip
    (3, 0x02, Button::RightTrigger),  // R1
    (3, 0x04, Button::DPadDown),      // D-Pad Down
    (3, 0x08, Button::DPadRight),     // D-Pad Right
    (3, 0x10, Button::DPadLeft),      // D-Pad Left
    (3, 0x20, Button::DPadUp),        // D-Pad Up
    (3, 0x40, Button::Select),        // View
    (3, 0x80, Button::LeftThumb),     // L3
    (4, 0x01, Button::Mode),          // Steam
    (4, 0x02, Button::C),             // L4 grip
    (4, 0x08, Button::LeftTrigger),   // L1
    (4, 0x80, Button::RightTrigger2), // RT full-pull
];

/// Parses a Steam Controller HID input packet — supports both 2026 v2 Triton (`0x42`) and v1 (`0x01`).
/// Returns `Some(None)` on a wireless disconnect packet, `Some(Some(report))` on an input
/// packet, or `None` for unrelated reports.
pub fn parse_packet(data: &[u8]) -> Option<Option<Report>> {
    if data.len() >= 18 && data[0] == REPORT_TRITON_STATE_ID {
        let mut buttons: Vec<Button> = TRITON_BUTTONS
            .iter()
            .filter(|&&(byte_idx, bit, _)| (data[byte_idx] & bit) != 0)
            .map(|&(.., btn)| btn)
            .collect();
        if (data[5] & 0x08) != 0 && !buttons.contains(&Button::LeftTrigger2) {
            buttons.push(Button::LeftTrigger2);
        }
        let lt_analog = u16::from_le_bytes([data[6], data[7]]);
        let rt_analog = u16::from_le_bytes([data[8], data[9]]);
        if lt_analog > 16384 && !buttons.contains(&Button::LeftTrigger2) {
            buttons.push(Button::LeftTrigger2);
        }
        if rt_analog > 16384 && !buttons.contains(&Button::RightTrigger2) {
            buttons.push(Button::RightTrigger2);
        }
        let lx = i16::from_le_bytes([data[10], data[11]]);
        let ly = i16::from_le_bytes([data[12], data[13]]);
        let rx = i16::from_le_bytes([data[14], data[15]]);
        let ry = i16::from_le_bytes([data[16], data[17]]);
        let norm = |v: i16| (v as f32 / 32767.0).clamp(-1.0, 1.0);
        return Some(Some(Report {
            buttons,
            left: [norm(lx), norm(ly)],
            right: [norm(rx), norm(ry)],
        }));
    }
    if data.len() < 24 || data[0] != REPORT_INPUT_ID {
        return None;
    }
    match data[2] {
        ID_CONTROLLER_WIRELESS => {
            // data[4]: 0x01 = disconnected, 0x02 = connected
            if data.get(4) == Some(&0x01) {
                return Some(None);
            }
            None
        }
        ID_CONTROLLER_STATE => {
            let mut buttons: Vec<Button> = BUTTONS
                .iter()
                .filter(|&&(byte_idx, bit, btn)| btn != Button::Unknown && (data[byte_idx] & bit) != 0)
                .map(|&(.., btn)| btn)
                .collect();

            // Soft-pull analog triggers (0..=255) also actuate L2/R2 past half travel
            if data[11] > 128 && !buttons.contains(&Button::LeftTrigger2) {
                buttons.push(Button::LeftTrigger2);
            }
            if data[12] > 128 && !buttons.contains(&Button::RightTrigger2) {
                buttons.push(Button::RightTrigger2);
            }

            let lpad_touched = (data[10] & 0x08) != 0;
            let lpad_and_joy = (data[10] & 0x80) != 0;
            let rpad_touched = (data[10] & 0x10) != 0;

            let lx_raw = i16::from_le_bytes([data[16], data[17]]);
            let ly_raw = i16::from_le_bytes([data[18], data[19]]);
            let rx_raw = i16::from_le_bytes([data[20], data[21]]);
            let ry_raw = i16::from_le_bytes([data[22], data[23]]);

            let norm = |v: i16| (v as f32 / 32767.0).clamp(-1.0, 1.0);

            let left = if !lpad_touched || lpad_and_joy {
                [norm(lx_raw), norm(ly_raw)]
            } else {
                [0.0, 0.0]
            };

            let right = if rpad_touched {
                [norm(rx_raw), norm(ry_raw)]
            } else {
                [0.0, 0.0]
            };

            Some(Some(Report { buttons, left, right }))
        }
        _ => None,
    }
}

#[derive(Default)]
pub struct SteamControllers {
    latest: std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<String, (Report, std::time::Instant)>>>,
    connected: std::sync::Arc<std::sync::Mutex<std::collections::BTreeSet<String>>>,
}

impl SteamControllers {
    pub fn new() -> Self {
        let controllers = Self::default();
        controllers.watch();
        controllers
    }

    fn watch(&self) {
        let latest = self.latest.clone();
        let connected = self.connected.clone();
        if let Err(error) = std::thread::Builder::new()
            .name("steam controllers".into())
            .spawn(move || reader::watch(&latest, &connected))
        {
            log::warn!("could not start looking for Steam Controllers, {error}");
        }
    }

    pub fn connected_count(&self) -> usize {
        self.connected.lock().map(|c| c.len()).unwrap_or(0)
    }

    pub fn reports(&self) -> Vec<Report> {
        let fresh = std::time::Duration::from_millis(600);
        if let Ok(latest) = self.latest.lock() {
            return latest
                .values()
                .filter(|(_, at)| at.elapsed() < fresh)
                .map(|(report, _)| report.clone())
                .collect();
        }
        Vec::new()
    }
}

mod reader {
    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use super::{
        is_steam_controller, is_steam_controller_v2, parse_packet, CMD_CLEAR_DIGITAL_MAPPINGS,
        CMD_SET_DEFAULT_DIGITAL_MAPPINGS,
    };
    use crate::pro_controller::Report;

    type Latest = Arc<Mutex<BTreeMap<String, (Report, Instant)>>>;
    type Connected = Arc<Mutex<BTreeSet<String>>>;

    fn send_steam_cmd(device: &hidapi::HidDevice, cmd: u8, is_v2: bool) {
        let mut buf = [0u8; 65];
        buf[0] = if is_v2 { 0x01 } else { 0x00 }; // Feature report ID (0x01 for v2 Triton, 0x00 for v1)
        buf[1] = cmd;
        let _ = device.send_feature_report(&buf);
    }

    pub fn watch(latest: &Latest, connected: &Connected) {
        let mut api = match hidapi::HidApi::new() {
            Ok(api) => api,
            Err(error) => {
                log::debug!("Steam Controller HID init skipped, {error}");
                return;
            }
        };
        let mut reading: BTreeMap<String, Arc<AtomicBool>> = BTreeMap::new();
        loop {
            reading.retain(|_, alive| alive.load(Ordering::Relaxed));
            for info in api.device_list() {
                if !is_steam_controller(
                    Some(info.vendor_id()),
                    Some(info.product_id()),
                    info.product_string().unwrap_or(""),
                ) {
                    continue;
                }
                // Skip Lizard-Mode standard keyboard (0x01/0x06) and mouse (0x01/0x02) HID interfaces
                if info.usage_page() == 0x01 && matches!(info.usage(), 0x02 | 0x06) {
                    continue;
                }
                let path = info.path().to_string_lossy().into_owned();
                if reading.contains_key(&path) {
                    continue;
                }
                let logical_key = match info.serial_number().map(str::trim).filter(|s| !s.is_empty()) {
                    Some(serial) => format!("{:04x}:{:04x}:{serial}", info.vendor_id(), info.product_id()),
                    None => format!("{:04x}:{:04x}", info.vendor_id(), info.product_id()),
                };
                let is_v2 = is_steam_controller_v2(Some(info.vendor_id()), Some(info.product_id()));
                if let Ok(device) = api.open_path(info.path()) {
                    // Disable Lizard Mode so raw gamepad packets stream cleanly
                    send_steam_cmd(&device, CMD_CLEAR_DIGITAL_MAPPINGS, is_v2);
                    let alive = Arc::new(AtomicBool::new(true));
                    let (latest, connected_c, keep, key) = (latest.clone(), connected.clone(), alive.clone(), logical_key);
                    if let Ok(mut set) = connected.lock() {
                        set.insert(key.clone());
                    }
                    let started = std::thread::Builder::new()
                        .name("steam controller".into())
                        .spawn(move || read(device, &key, is_v2, &latest, &connected_c, &keep));
                    if started.is_ok() {
                        log::info!("Steam Controller connected via HID (v2={is_v2})");
                        reading.insert(path, alive);
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(2));
            let _ = api.refresh_devices();
        }
    }

    fn read(device: hidapi::HidDevice, path: &str, is_v2: bool, latest: &Latest, connected: &Connected, alive: &AtomicBool) {
        let mut buffer = [0u8; 64];
        let mut last_keepalive = Instant::now();
        loop {
            if last_keepalive.elapsed() >= Duration::from_secs(3) {
                send_steam_cmd(&device, CMD_CLEAR_DIGITAL_MAPPINGS, is_v2);
                last_keepalive = Instant::now();
            }
            match device.read_timeout(&mut buffer, 500) {
                Ok(0) => {}
                Ok(len) => {
                    if let Some(parsed) = parse_packet(&buffer[..len]) {
                        if let Ok(mut map) = latest.lock() {
                            match parsed {
                                Some(report) => {
                                    map.insert(path.to_owned(), (report, Instant::now()));
                                }
                                None => {
                                    map.remove(path);
                                }
                            }
                        }
                    }
                }
                Err(error) => {
                    log::info!("Steam Controller disconnected, {error}");
                    break;
                }
            }
        }
        send_steam_cmd(&device, CMD_SET_DEFAULT_DIGITAL_MAPPINGS, is_v2);
        if let Ok(mut map) = latest.lock() {
            map.remove(path);
        }
        if let Ok(mut set) = connected.lock() {
            set.remove(path);
        }
        alive.store(false, Ordering::Relaxed);
    }
}

// ============================================================================
// Sony DualSense (PS5), DualSense Edge & DualShock 4 (PS4) Native HID Support
// ============================================================================
// On Windows, `gilrs` defaults to XInput only, which cannot see PlayStation
// DualSense or DualShock 4 controllers without Steam Input or DS4Windows.
// Reading the standard Sony HID input reports directly via `hidapi` gives
// zero-setup plug-and-play USB & Bluetooth support with zero double inputs.

pub const SONY_VID: u16 = 0x054C;
pub const DUALSENSE_PID: u16 = 0x0CE6;
pub const DUALSENSE_EDGE_PID: u16 = 0x0DF2;
pub const DUALSHOCK4_V1_PID: u16 = 0x05C4;
pub const DUALSHOCK4_V2_PID: u16 = 0x09CC;
pub const DUALSHOCK4_DONGLE_PID: u16 = 0x0BA0;

pub fn is_dualsense_pid(product: u16) -> bool {
    matches!(product, DUALSENSE_PID | DUALSENSE_EDGE_PID)
}

pub fn is_sony_hid_controller(vendor: Option<u16>, product: Option<u16>, name: &str) -> bool {
    if vendor == Some(SONY_VID)
        && matches!(
            product,
            Some(
                DUALSENSE_PID
                    | DUALSENSE_EDGE_PID
                    | DUALSHOCK4_V1_PID
                    | DUALSHOCK4_V2_PID
                    | DUALSHOCK4_DONGLE_PID
            )
        )
    {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    if lower.contains("dualsense")
        || lower.contains("dualshock 4")
        || (lower.contains("wireless controller") && vendor == Some(SONY_VID))
    {
        return true;
    }
    // On Windows, `gilrs` exposes a connected DualSense / DS4 as a generic
    // "HID-compliant game controller" (with vendor_id = None, UUID 00000000-...),
    // and Steam Input creates a virtual XInput pad (vendor_id = None).
    // `sony_reader` always passes `Some(vid)` from hidapi, so this branch ONLY
    // filters `gilrs` duplicates in `left_out()` when a real Sony HID controller
    // is already actively connected.
    if vendor.is_none()
        && (lower.contains("hid-compliant")
            || lower.contains("wireless controller")
            || lower.contains("xinput")
            || lower.contains("xbox 360")
            || lower.contains("steam virtual"))
    {
        return true;
    }
    false
}

fn sony_display_name(product_id: u16, raw_name: &str) -> String {
    let trimmed = raw_name.trim();
    if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("wireless controller") {
        return trimmed.to_owned();
    }
    match product_id {
        DUALSENSE_PID => "DualSense Wireless Controller (PS5)".to_owned(),
        DUALSENSE_EDGE_PID => "DualSense Edge Wireless Controller (PS5)".to_owned(),
        DUALSHOCK4_V1_PID | DUALSHOCK4_V2_PID | DUALSHOCK4_DONGLE_PID => {
            "DualShock 4 Wireless Controller (PS4)".to_owned()
        }
        _ => "PlayStation Wireless Controller".to_owned(),
    }
}

fn push_hat_buttons(hat: u8, buttons: &mut Vec<Button>) {
    match hat & 0x0F {
        0 => buttons.push(Button::DPadUp),
        1 => {
            buttons.push(Button::DPadUp);
            buttons.push(Button::DPadRight);
        }
        2 => buttons.push(Button::DPadRight),
        3 => {
            buttons.push(Button::DPadRight);
            buttons.push(Button::DPadDown);
        }
        4 => buttons.push(Button::DPadDown),
        5 => {
            buttons.push(Button::DPadDown);
            buttons.push(Button::DPadLeft);
        }
        6 => buttons.push(Button::DPadLeft),
        7 => {
            buttons.push(Button::DPadLeft);
            buttons.push(Button::DPadUp);
        }
        _ => {}
    }
}

fn parse_sony_common(
    lx: u8,
    ly: u8,
    rx: u8,
    ry: u8,
    b_dpad_face: u8,
    b_shoulder_menu: u8,
    b_ps: u8,
    l2_analog: u8,
    r2_analog: u8,
) -> Report {
    let mut buttons = Vec::with_capacity(8);
    push_hat_buttons(b_dpad_face, &mut buttons);
    if (b_dpad_face & 0x10) != 0 { buttons.push(Button::West); }          // Square
    if (b_dpad_face & 0x20) != 0 { buttons.push(Button::South); }         // Cross
    if (b_dpad_face & 0x40) != 0 { buttons.push(Button::East); }          // Circle
    if (b_dpad_face & 0x80) != 0 { buttons.push(Button::North); }         // Triangle
    if (b_shoulder_menu & 0x01) != 0 { buttons.push(Button::LeftTrigger); }   // L1
    if (b_shoulder_menu & 0x02) != 0 { buttons.push(Button::RightTrigger); }  // R1
    if (b_shoulder_menu & 0x04) != 0 || l2_analog > 128 {
        buttons.push(Button::LeftTrigger2);
    }
    if (b_shoulder_menu & 0x08) != 0 || r2_analog > 128 {
        buttons.push(Button::RightTrigger2);
    }
    if (b_shoulder_menu & 0x10) != 0 { buttons.push(Button::Select); }        // Create / Share
    if (b_shoulder_menu & 0x20) != 0 { buttons.push(Button::Start); }         // Options
    if (b_shoulder_menu & 0x40) != 0 { buttons.push(Button::LeftThumb); }     // L3
    if (b_shoulder_menu & 0x80) != 0 { buttons.push(Button::RightThumb); }    // R3
    if (b_ps & 0x01) != 0 { buttons.push(Button::Mode); }                     // PS button

    let norm_x = |v: u8| ((v as f32 - 128.0) / 127.5).clamp(-1.0, 1.0);
    let norm_y = |v: u8| -((v as f32 - 128.0) / 127.5).clamp(-1.0, 1.0);
    Report {
        buttons,
        left: [norm_x(lx), norm_y(ly)],
        right: [norm_x(rx), norm_y(ry)],
    }
}

/// Parses a DualSense (PS5 / Edge) or DualShock 4 (PS4) HID input report (USB or Bluetooth).
pub fn parse_sony_packet(product_id: u16, data: &[u8]) -> Option<Report> {
    if data.is_empty() {
        return None;
    }
    if is_dualsense_pid(product_id) {
        match data[0] {
            // DualSense USB (64B) or BT simple (10B)
            0x01 if data.len() == 10 => Some(parse_sony_common(
                data[1], data[2], data[3], data[4],
                data[5], data[6], data[7], data[8], data[9],
            )),
            0x01 if data.len() >= 11 => Some(parse_sony_common(
                data[1], data[2], data[3], data[4],
                data[8], data[9], data[10], data[5], data[6],
            )),
            // DualSense Bluetooth full report (78B, shifted +1 vs USB)
            0x31 if data.len() >= 12 => Some(parse_sony_common(
                data[2], data[3], data[4], data[5],
                data[9], data[10], data[11], data[6], data[7],
            )),
            _ => None,
        }
    } else {
        // DualShock 4 (USB 0x01 or Bluetooth 0x11)
        match data[0] {
            0x01 if data.len() >= 10 => Some(parse_sony_common(
                data[1], data[2], data[3], data[4],
                data[5], data[6], data[7], data[8], data[9],
            )),
            0x11 if data.len() >= 12 => Some(parse_sony_common(
                data[3], data[4], data[5], data[6],
                data[7], data[8], data[9], data[10], data[11],
            )),
            _ => None,
        }
    }
}

#[derive(Clone)]
pub struct SonyHidEntry {
    pub id: String,
    pub name: String,
    pub report: Report,
}

#[derive(Default)]
pub struct SonyHidControllers {
    latest: std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<String, (String, Report, std::time::Instant)>>>,
}

impl SonyHidControllers {
    pub fn new() -> Self {
        let controllers = Self::default();
        // macOS already reads DualSense/DualShock 4 natively via GameController.framework (macos_gc).
        #[cfg(not(target_os = "macos"))]
        controllers.watch();
        controllers
    }

    #[cfg(not(target_os = "macos"))]
    fn watch(&self) {
        let latest = self.latest.clone();
        if let Err(error) = std::thread::Builder::new()
            .name("sony dualsense hid".into())
            .spawn(move || sony_reader::watch(&latest))
        {
            log::warn!("could not start Sony DualSense/DS4 HID watcher, {error}");
        }
    }

    pub fn reports(&self) -> Vec<SonyHidEntry> {
        let fresh = std::time::Duration::from_millis(1200);
        if let Ok(latest) = self.latest.lock() {
            return latest
                .iter()
                .filter(|(_, (_, _, at))| at.elapsed() < fresh)
                .map(|(id, (name, report, _))| SonyHidEntry {
                    id: format!("sony-{id}"),
                    name: name.clone(),
                    report: report.clone(),
                })
                .collect();
        }
        Vec::new()
    }
}

#[cfg(not(target_os = "macos"))]
mod sony_reader {
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use super::{is_dualsense_pid, is_sony_hid_controller, parse_sony_packet, sony_display_name};
    use crate::pro_controller::Report;

    type Latest = Arc<Mutex<BTreeMap<String, (String, Report, Instant)>>>;

    pub fn watch(latest: &Latest) {
        let mut api = match hidapi::HidApi::new() {
            Ok(api) => api,
            Err(error) => {
                log::debug!("Sony HID init skipped, {error}");
                return;
            }
        };
        let mut reading: BTreeMap<String, Arc<AtomicBool>> = BTreeMap::new();
        loop {
            reading.retain(|_, alive| alive.load(Ordering::Relaxed));
            for info in api.device_list() {
                let vid = info.vendor_id();
                let pid = info.product_id();
                let raw_name = info.product_string().unwrap_or("");
                if !is_sony_hid_controller(Some(vid), Some(pid), raw_name) {
                    continue;
                }
                // Only open the primary gamepad HID interface (Usage Page 0x01, Usage 0x05)
                if info.usage_page() != 0 && info.usage_page() != 0x01 {
                    continue;
                }
                if info.usage() != 0 && info.usage() != 0x05 {
                    continue;
                }
                let path = info.path().to_string_lossy().into_owned();
                if reading.contains_key(&path) {
                    continue;
                }
                let key = match info.serial_number().map(str::trim).filter(|s| !s.is_empty()) {
                    Some(serial) => format!("{vid:04x}:{pid:04x}:{serial}"),
                    None => format!("{vid:04x}:{pid:04x}"),
                };
                let display = sony_display_name(pid, raw_name);
                if let Ok(device) = api.open_path(info.path()) {
                    // Request calibration feature report 0x05 so Bluetooth DualSense switches to full 0x31 reports
                    if is_dualsense_pid(pid) {
                        let mut feat = [0u8; 41];
                        feat[0] = 0x05;
                        let _ = device.get_feature_report(&mut feat);
                    }
                    let alive = Arc::new(AtomicBool::new(true));
                    let (latest_c, keep) = (latest.clone(), alive.clone());
                    let started = std::thread::Builder::new()
                        .name("sony dualsense reader".into())
                        .spawn(move || read(device, pid, &key, &display, &latest_c, &keep));
                    if started.is_ok() {
                        log::info!("Sony HID controller connected: {vid:04x}:{pid:04x}");
                        reading.insert(path, alive);
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(2));
            let _ = api.refresh_devices();
        }
    }

    fn read(
        device: hidapi::HidDevice,
        pid: u16,
        key: &str,
        display: &str,
        latest: &Latest,
        alive: &AtomicBool,
    ) {
        let mut buffer = [0u8; 128];
        loop {
            match device.read_timeout(&mut buffer, 500) {
                Ok(0) => {}
                Ok(len) => {
                    if let Some(report) = parse_sony_packet(pid, &buffer[..len]) {
                        if let Ok(mut map) = latest.lock() {
                            map.insert(key.to_owned(), (display.to_owned(), report, Instant::now()));
                        }
                    }
                }
                Err(error) => {
                    log::info!("Sony HID controller disconnected, {error}");
                    break;
                }
            }
        }
        if let Ok(mut map) = latest.lock() {
            map.remove(key);
        }
        alive.store(false, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_controller_ids_are_detected() {
        assert!(is_steam_controller(Some(0x28DE), Some(0x1302), ""));
        assert!(is_steam_controller(None, None, "Steam Virtual Gamepad"));
        assert!(is_steam_deck_raw_pad(Some(VALVE_VID), Some(STEAM_DECK_PID), ""));
        assert!(is_steam_deck_raw_pad(None, None, "Valve Software Steam Deck Controller"));
        assert!(is_steam_virtual_gamepad("Microsoft X-Box 360 pad"));
        assert!(is_steam_virtual_gamepad("Steam Virtual Gamepad"));
        assert!(!is_steam_deck_raw_pad(Some(0x045E), Some(0x02EA), "Xbox One Controller"));
        assert!(is_steam_controller(Some(0x28DE), Some(0x1303), ""));
        assert!(is_steam_controller(Some(0x28DE), Some(0x1304), ""));
        assert!(is_steam_controller(Some(0x28DE), Some(0x1102), ""));
        assert!(is_steam_controller(Some(0x28DE), Some(0x1142), ""));
        assert!(is_steam_controller(Some(0x28DE), Some(0x1106), ""));
        assert!(is_steam_controller(None, None, "Steam Controller"));
        assert!(!is_steam_controller(Some(0x057E), Some(0x2009), "Pro Controller"));
    }

    #[test]
    fn parses_dualsense_usb_and_bt_reports() {
        assert!(is_sony_hid_controller(Some(SONY_VID), Some(DUALSENSE_PID), ""));
        assert!(is_sony_hid_controller(Some(SONY_VID), Some(DUALSENSE_EDGE_PID), ""));
        assert!(is_sony_hid_controller(Some(SONY_VID), Some(DUALSHOCK4_V2_PID), ""));
        // Windows gilrs generic / Steam Input virtual duplicates must be filtered when Sony HID is active
        assert!(is_sony_hid_controller(None, None, "HID-compliant game controller"));
        assert!(is_sony_hid_controller(None, None, "XInput Controller 1"));
        assert!(!is_sony_hid_controller(Some(0x045E), Some(0x02EA), "Xbox One Controller"));

        // DualSense USB (0x01, 64B)
        let mut usb = [0u8; 64];
        usb[0] = 0x01;
        usb[1] = 255; // LX right (+1.0)
        usb[2] = 0;   // LY up (+1.0)
        usb[3] = 128; // RX center
        usb[4] = 128; // RY center
        usb[5] = 220; // L2 analog
        usb[8] = 0x20 | 0x02; // Cross (South) + DPadRight
        usb[9] = 0x20 | 0x01; // Options (Start) + L1
        usb[10] = 0x01;       // PS (Mode)
        let r = parse_sony_packet(DUALSENSE_PID, &usb).unwrap();
        assert!(r.buttons.contains(&Button::South));
        assert!(r.buttons.contains(&Button::DPadRight));
        assert!(r.buttons.contains(&Button::Start));
        assert!(r.buttons.contains(&Button::LeftTrigger));
        assert!(r.buttons.contains(&Button::LeftTrigger2));
        assert!(r.buttons.contains(&Button::Mode));
        assert!(r.left[0] > 0.95);
        assert!(r.left[1] > 0.95);

        // DualSense Bluetooth full (0x31, 78B)
        let mut bt = [0u8; 78];
        bt[0] = 0x31;
        bt[2] = 128;
        bt[3] = 255; // LY down (-1.0)
        bt[4] = 128;
        bt[5] = 128;
        bt[9] = 0x40 | 0x04; // Circle (East) + DPadDown
        bt[10] = 0x02;       // R1
        let rb = parse_sony_packet(DUALSENSE_PID, &bt).unwrap();
        assert!(rb.buttons.contains(&Button::East));
        assert!(rb.buttons.contains(&Button::DPadDown));
        assert!(rb.buttons.contains(&Button::RightTrigger));
        assert!(rb.left[1] < -0.95);
    }

    #[test]
    fn parses_buttons_and_sticks_from_triton_v2_report() {
        let mut pkt = [0u8; 54];
        pkt[0] = 0x42;
        pkt[2] = 0x01 | 0x40; // A (South) + Menu (Start)
        pkt[3] = 0x20 | 0x02; // DPadUp + R1
        pkt[4] = 0x08;        // L1
        let lt = 24000u16.to_le_bytes();
        pkt[6..8].copy_from_slice(&lt);
        let lx = 16384i16.to_le_bytes();
        let ly = (-16384i16).to_le_bytes();
        pkt[10..12].copy_from_slice(&lx);
        pkt[12..14].copy_from_slice(&ly);

        let report = parse_packet(&pkt).unwrap().unwrap();
        assert!(report.buttons.contains(&Button::South));
        assert!(report.buttons.contains(&Button::Start));
        assert!(report.buttons.contains(&Button::DPadUp));
        assert!(report.buttons.contains(&Button::RightTrigger));
        assert!(report.buttons.contains(&Button::LeftTrigger));
        assert!(report.buttons.contains(&Button::LeftTrigger2));
        assert!((report.left[0] - 0.5).abs() < 0.01);
        assert!((report.left[1] + 0.5).abs() < 0.01);
    }

    #[test]
    fn parses_buttons_and_sticks_from_steam_report() {
        let mut pkt = [0u8; 64];
        pkt[0] = 0x01;
        pkt[2] = 0x01;
        pkt[8] = 0x80; // A (South)
        pkt[9] = 0x41; // DPadUp + Start
        pkt[11] = 200; // Left analog trigger -> LeftTrigger2
        let lx = 16384i16.to_le_bytes();
        let ly = (-16384i16).to_le_bytes();
        pkt[16..18].copy_from_slice(&lx);
        pkt[18..20].copy_from_slice(&ly);

        let report = parse_packet(&pkt).unwrap().unwrap();
        assert!(report.buttons.contains(&Button::South));
        assert!(report.buttons.contains(&Button::DPadUp));
        assert!(report.buttons.contains(&Button::Start));
        assert!(report.buttons.contains(&Button::LeftTrigger2));
        assert!((report.left[0] - 0.5).abs() < 0.01);
        assert!((report.left[1] + 0.5).abs() < 0.01);
        assert_eq!(report.right, [0.0, 0.0]);
    }
}
