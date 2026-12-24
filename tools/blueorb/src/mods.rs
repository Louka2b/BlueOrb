// BlueOrb Mods System
// Support for importing and managing game mods

use std::path::{Path, PathBuf};
use std::fs;

/// Mod metadata (simplified - no serde dependency)
#[derive(Debug, Clone)]
pub struct ModInfo {
    pub id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub description: String,
    pub game_id: u64,
    pub enabled: bool,
    pub install_path: PathBuf,
}

impl ModInfo {
    /// Create a new ModInfo with default values
    pub fn new(id: &str, name: &str) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
            author: "Unknown".to_string(),
            version: "1.0.0".to_string(),
            description: String::new(),
            game_id: 0,
            enabled: false,
            install_path: PathBuf::new(),
        }
    }
}

/// Mod manager (simplified)
pub struct ModManager {
    mods_dir: PathBuf,
    installed_mods: Vec<ModInfo>,
}

impl ModManager {
    pub fn new() -> Self {
        let mods_dir = PathBuf::from("mods");
        
        // Create mods directory if it doesn't exist
        let _ = fs::create_dir_all(&mods_dir);
        
        Self {
            mods_dir,
            installed_mods: Vec::new(),
        }
    }

    /// Get all installed mods
    pub fn installed_mods(&self) -> &[ModInfo] {
        &self.installed_mods
    }

    /// Get the mods directory
    pub fn mods_dir(&self) -> &Path {
        &self.mods_dir
    }
}
