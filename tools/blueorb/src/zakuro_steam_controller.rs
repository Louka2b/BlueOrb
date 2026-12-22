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

/// Returns `true` when the HID/gamepad device is a Valve Steam Controller (2026 v2 or v1).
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
        || lower.contains("triton")
        || lower.contains("ibex")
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_controller_ids_are_detected() {
        assert!(is_steam_controller(Some(0x28DE), Some(0x1302), ""));
        assert!(is_steam_controller(Some(0x28DE), Some(0x1303), ""));
        assert!(is_steam_controller(Some(0x28DE), Some(0x1304), ""));
        assert!(is_steam_controller(Some(0x28DE), Some(0x1102), ""));
        assert!(is_steam_controller(Some(0x28DE), Some(0x1142), ""));
        assert!(is_steam_controller(Some(0x28DE), Some(0x1106), ""));
        assert!(is_steam_controller(None, None, "Steam Controller"));
        assert!(!is_steam_controller(Some(0x057E), Some(0x2009), "Pro Controller"));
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
