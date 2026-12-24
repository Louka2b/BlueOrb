// BlueOrb Mods System - Simplified version for GitHub Actions compatibility

use std::path::{Path, PathBuf};
use std::fs;

/// Mod metadata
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

/// Available mod for download
#[derive(Debug, Clone)]
pub struct AvailableMod {
    pub id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub description: String,
    pub platform: String,
    pub size: String,
}

/// Get list of popular mods for download
pub fn get_available_mods(_game_id: u64) -> Vec<AvailableMod> {
    vec![
        AvailableMod {
            id: "oras_texture_pack".to_string(),
            name: "ORAS Texture Pack - HD Remaster".to_string(),
            author: "TextureModTeam".to_string(),
            version: "2.1.0".to_string(),
            description: "High resolution textures for all Pokemon and environments".to_string(),
            platform: "GameBanana".to_string(),
            size: "150 MB".to_string(),
        },
        AvailableMod {
            id: "oras_randomizer".to_string(),
            name: "ORAS Randomizer Plus".to_string(),
            author: "RandomizerDev".to_string(),
            version: "3.0.5".to_string(),
            description: "Randomize Pokemon encounters, trainers, and more".to_string(),
            platform: "Nexus Mods".to_string(),
            size: "5 MB".to_string(),
        },
        AvailableMod {
            id: "oras_pokemon_expansion".to_string(),
            name: "Pokemon Expansion - Gen 8".to_string(),
            author: "ExpansionTeam".to_string(),
            version: "1.5.2".to_string(),
            description: "Add Gen 7 and Gen 8 Pokemon to ORAS".to_string(),
            platform: "ModDB".to_string(),
            size: "45 MB".to_string(),
        },
    ]
}

/// Install a mod (placeholder - creates directory structure)
pub fn install_mod(mod_info: &AvailableMod, mods_dir: &Path, game_id: u64) -> Result<ModInfo, String> {
    let mod_dir = mods_dir.join(&mod_info.id);
    fs::create_dir_all(&mod_dir)
        .map_err(|e| format!("Failed to create mod directory: {}", e))?;
    
    Ok(ModInfo {
        id: mod_info.id.clone(),
        name: mod_info.name.clone(),
        author: mod_info.author.clone(),
        version: mod_info.version.clone(),
        description: mod_info.description.clone(),
        game_id,
        enabled: true,
        install_path: mod_dir,
    })
}

/// Load installed mods from directory
pub fn load_installed_mods(mods_dir: &Path) -> Vec<ModInfo> {
    let mut mods = Vec::new();
    
    if let Ok(entries) = fs::read_dir(mods_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                // Create a simple ModInfo for each directory
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    mods.push(ModInfo {
                        id: name.to_string(),
                        name: name.to_string(),
                        author: "Unknown".to_string(),
                        version: "1.0.0".to_string(),
                        description: String::new(),
                        game_id: 0,
                        enabled: true,
                        install_path: path,
                    });
                }
            }
        }
    }
    
    mods
}

/// Toggle mod enabled status
pub fn toggle_mod(mods: &mut Vec<ModInfo>, mod_id: &str) {
    if let Some(m) = mods.iter_mut().find(|m| m.id == mod_id) {
        m.enabled = !m.enabled;
    }
}

/// Uninstall a mod
pub fn uninstall_mod(mods_dir: &Path, mod_id: &str) -> Result<(), String> {
    let mod_dir = mods_dir.join(mod_id);
    if mod_dir.exists() {
        fs::remove_dir_all(&mod_dir)
            .map_err(|e| format!("Failed to remove mod: {}", e))?;
    }
    Ok(())
}
