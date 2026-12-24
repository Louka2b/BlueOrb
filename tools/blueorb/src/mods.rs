// BlueOrb Mods System
// Support for importing and managing game mods

use std::path::{Path, PathBuf};
use std::fs;
use serde::{Deserialize, Serialize};

/// Mod metadata
#[derive(Debug, Clone, Serialize, Deserialize)]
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

/// Mod source (API or manual)
#[derive(Debug, Clone)]
pub enum ModSource {
    /// Manual import from local file
    Local(PathBuf),
    /// From an API endpoint
    Api(String),
}

/// Mod manager
pub struct ModManager {
    mods_dir: PathBuf,
    installed_mods: Vec<ModInfo>,
}

impl ModManager {
    pub fn new() -> Self {
        let mods_dir = dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("BlueOrb")
            .join("mods");
        
        // Create mods directory if it doesn't exist
        let _ = fs::create_dir_all(&mods_dir);
        
        Self {
            mods_dir,
            installed_mods: Vec::new(),
        }
    }

    /// Load all installed mods
    pub fn load_installed(&mut self) -> Result<(), String> {
        self.installed_mods.clear();
        
        if !self.mods_dir.exists() {
            return Ok(());
        }

        let entries = fs::read_dir(&self.mods_dir)
            .map_err(|e| format!("Failed to read mods directory: {}", e))?;

        for entry in entries {
            let entry = entry.map_err(|e| format!("Failed to read entry: {}", e))?;
            let path = entry.path();
            
            if path.is_dir() {
                let manifest_path = path.join("mod.json");
                if manifest_path.exists() {
                    if let Ok(info) = self.load_mod_manifest(&manifest_path) {
                        self.installed_mods.push(info);
                    }
                }
            }
        }

        Ok(())
    }

    /// Load mod manifest from JSON
    fn load_mod_manifest(&self, path: &Path) -> Result<ModInfo, String> {
        let content = fs::read_to_string(path)
            .map_err(|e| format!("Failed to read manifest: {}", e))?;
        
        let info: ModInfo = serde_json::from_str(&content)
            .map_err(|e| format!("Failed to parse manifest: {}", e))?;
        
        Ok(info)
    }

    /// Install a mod from a local file
    pub fn install_local_mod(&mut self, zip_path: &Path) -> Result<ModInfo, String> {
        // Extract ZIP to mods directory
        let file_name = zip_path.file_stem()
            .and_then(|s| s.to_str())
            .ok_or("Invalid file name")?;
        
        let install_path = self.mods_dir.join(file_name);
        
        // Create directory
        fs::create_dir_all(&install_path)
            .map_err(|e| format!("Failed to create mod directory: {}", e))?;
        
        // Extract ZIP (simplified - you'd use a proper ZIP library)
        // For now, just copy the file
        fs::copy(zip_path, install_path.join("mod.zip"))
            .map_err(|e| format!("Failed to copy mod: {}", e))?;
        
        // Create default manifest
        let info = ModInfo {
            id: file_name.to_string(),
            name: file_name.to_string(),
            author: "Unknown".to_string(),
            version: "1.0.0".to_string(),
            description: "Imported mod".to_string(),
            game_id: 0,
            enabled: false,
            install_path: install_path.clone(),
        };
        
        // Save manifest
        let manifest_path = install_path.join("mod.json");
        let manifest_json = serde_json::to_string_pretty(&info)
            .map_err(|e| format!("Failed to serialize manifest: {}", e))?;
        
        fs::write(manifest_path, manifest_json)
            .map_err(|e| format!("Failed to write manifest: {}", e))?;
        
        self.installed_mods.push(info.clone());
        
        Ok(info)
    }

    /// Enable a mod
    pub fn enable_mod(&mut self, mod_id: &str) -> Result<(), String> {
        for info in &mut self.installed_mods {
            if info.id == mod_id {
                info.enabled = true;
                self.save_mod_manifest(info)?;
                return Ok(());
            }
        }
        Err("Mod not found".to_string())
    }

    /// Disable a mod
    pub fn disable_mod(&mut self, mod_id: &str) -> Result<(), String> {
        for info in &mut self.installed_mods {
            if info.id == mod_id {
                info.enabled = false;
                self.save_mod_manifest(info)?;
                return Ok(());
            }
        }
        Err("Mod not found".to_string())
    }

    /// Uninstall a mod
    pub fn uninstall_mod(&mut self, mod_id: &str) -> Result<(), String> {
        let mut to_remove = None;
        
        for (idx, info) in self.installed_mods.iter().enumerate() {
            if info.id == mod_id {
                to_remove = Some(idx);
                break;
            }
        }
        
        if let Some(idx) = to_remove {
            let info = self.installed_mods.remove(idx);
            
            // Remove directory
            if info.install_path.exists() {
                fs::remove_dir_all(&info.install_path)
                    .map_err(|e| format!("Failed to remove mod directory: {}", e))?;
            }
            
            return Ok(());
        }
        
        Err("Mod not found".to_string())
    }

    /// Save mod manifest
    fn save_mod_manifest(&self, info: &ModInfo) -> Result<(), String> {
        let manifest_path = info.install_path.join("mod.json");
        let manifest_json = serde_json::to_string_pretty(info)
            .map_err(|e| format!("Failed to serialize manifest: {}", e))?;
        
        fs::write(manifest_path, manifest_json)
            .map_err(|e| format!("Failed to write manifest: {}", e))?;
        
        Ok(())
    }

    /// Get all installed mods
    pub fn installed_mods(&self) -> &[ModInfo] {
        &self.installed_mods
    }

    /// Get enabled mods for a specific game
    pub fn enabled_mods_for_game(&self, game_id: u64) -> Vec<&ModInfo> {
        self.installed_mods
            .iter()
            .filter(|m| m.enabled && m.game_id == game_id)
            .collect()
    }
}
