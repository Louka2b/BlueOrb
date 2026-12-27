//! BlueOrb GB/GBC Viewport Stub (replaced by `arcanite24/gb-recompiled` native SDL2 executables in `gb_recomp.rs`).

use std::path::Path;

pub fn is_gb3d_open() -> bool {
    false
}

pub fn open_gb3d(title_id: u64, game_name: &str, _rom_path: &Path, data_dir: &Path) -> Result<(), String> {
    crate::gb_recomp::launch_compiled(title_id, game_name, data_dir, data_dir)
}

pub fn handle_gamepad_button(_button: gilrs::Button) -> bool {
    false
}

pub fn draw_gb3d_viewport(_ctx: &egui::Context, _settings: &mut crate::settings::Settings) -> bool {
    false
}
