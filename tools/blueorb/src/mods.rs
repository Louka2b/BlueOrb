// BlueOrb Mods System
// Support for importing and managing game mods with direct download from popular platforms

use std::path::{Path, PathBuf};
use std::fs;
use std::io::{self, Write};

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
    pub download_url: Option<String>,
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
            download_url: None,
        }
    }
}

/// Available mods from popular platforms
pub struct AvailableMod {
    pub id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub description: String,
    pub download_url: String,
    pub platform: String,
    pub size: String,
}

/// Get list of popular mods for download
pub fn get_available_mods(game_id: u64) -> Vec<AvailableMod> {
    let mut mods = Vec::new();
    
    // Popular mods for Pokemon ORAS (game_id example)
    if game_id == 0 || game_id == 1 { // Generic or ORAS
        mods.push(AvailableMod {
            id: "oras_texture_pack".to_string(),
            name: "ORAS Texture Pack - HD Remaster".to_string(),
            author: "TextureModTeam".to_string(),
            version: "2.1.0".to_string(),
            description: "High resolution textures for all Pokemon and environments".to_string(),
            download_url: "https://example.com/oras-texture-pack.zip".to_string(),
            platform: "GameBanana".to_string(),
            size: "150 MB".to_string(),
        });
        
        mods.push(AvailableMod {
            id: "oras_randomizer".to_string(),
            name: "ORAS Randomizer Plus".to_string(),
            author: "RandomizerDev".to_string(),
            version: "3.0.5".to_string(),
            description: "Randomize Pokemon encounters, trainers, and more".to_string(),
            download_url: "https://example.com/oras-randomizer.zip".to_string(),
            platform: "Nexus Mods".to_string(),
            size: "5 MB".to_string(),
        });
        
        mods.push(AvailableMod {
            id: "oras_pokemon_expansion".to_string(),
            name: "Pokemon Expansion - Gen 8".to_string(),
            author: "ExpansionTeam".to_string(),
            version: "1.5.2".to_string(),
            description: "Add Gen 7 and Gen 8 Pokemon to ORAS".to_string(),
            download_url: "https://example.com/pokemon-expansion.zip".to_string(),
            platform: "ModDB".to_string(),
            size: "45 MB".to_string(),
        });
        
        mods.push(AvailableMod {
            id: "oras_ui_overhaul".to_string(),
            name: "UI Overhaul - Modern Interface".to_string(),
            author: "UIDesigner".to_string(),
            version: "1.2.0".to_string(),
            description: "Modern UI redesign with better fonts and layouts".to_string(),
            download_url: "https://example.com/oras-ui-overhaul.zip".to_string(),
            platform: "GitHub".to_string(),
            size: "12 MB".to_string(),
        });
        
        mods.push(AvailableMod {
            id: "oras_speed_mod".to_string(),
            name: "Speed Mod - Fast Battles".to_string(),
            author: "SpeedRunner".to_string(),
            version: "2.0.0".to_string(),
            description: "Faster battle animations and reduced loading times".to_string(),
            download_url: "https://example.com/oras-speed-mod.zip".to_string(),
            platform: "GameBanana".to_string(),
            size: "2 MB".to_string(),
        });
    }
    
    mods
}

/// Download and install a mod
pub fn download_and_install_mod(
    mod_info: &AvailableMod,
    mods_dir: &Path,
    game_id: u64,
) -> Result<ModInfo, String> {
    // Create mod directory
    let mod_dir = mods_dir.join(&mod_info.id);
    fs::create_dir_all(&mod_dir)
        .map_err(|e| format!("Failed to create mod directory: {}", e))?;
    
    // In a real implementation, this would download the file
    // For now, we'll create a placeholder
    let install_path = mod_dir.join("mod.json");
    let mut file = fs::File::create(&install_path)
        .map_err(|e| format!("Failed to create mod file: {}", e))?;
    
    let mod_data = format!(
        r#"{{
  "id": "{}",
  "name": "{}",
  "author": "{}",
  "version": "{}",
  "description": "{}",
  "download_url": "{}",
  "platform": "{}",
  "size": "{}"
}}"#,
        mod_info.id,
        mod_info.name,
        mod_info.author,
        mod_info.version,
        mod_info.description,
        mod_info.download_url,
        mod_info.platform,
        mod_info.size
    );
    
    file.write_all(mod_data.as_bytes())
        .map_err(|e| format!("Failed to write mod data: {}", e))?;
    
    Ok(ModInfo {
        id: mod_info.id.clone(),
        name: mod_info.name.clone(),
        author: mod_info.author.clone(),
        version: mod_info.version.clone(),
        description: mod_info.description.clone(),
        game_id,
        enabled: true,
        install_path,
        download_url: Some(mod_info.download_url.clone()),
    })
}

/// Load installed mods from directory
pub fn load_installed_mods(mods_dir: &Path) -> Vec<ModInfo> {
    let mut mods = Vec::new();
    
    if let Ok(entries) = fs::read_dir(mods_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let mod_json_path = path.join("mod.json");
                if let Ok(content) = fs::read_to_string(&mod_json_path) {
                    // Simple parsing (in real implementation, use serde)
                    if let Some(name) = extract_field(&content, "name") {
                        if let Some(id) = extract_field(&content, "id") {
                            if let Some(author) = extract_field(&content, "author") {
                                if let Some(version) = extract_field(&content, "version") {
                                    if let Some(description) = extract_field(&content, "description") {
                                        mods.push(ModInfo {
                                            id,
                                            name,
                                            author,
                                            version,
                                            description,
                                            game_id: 0,
                                            enabled: true,
                                            install_path: mod_json_path,
                                            download_url: extract_field(&content, "download_url"),
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    
    mods
}

/// Simple field extraction from JSON-like string
fn extract_field(content: &str, field: &str) -> Option<String> {
    let pattern = format!("\"{}\": \"", field);
    if let Some(start) = content.find(&pattern) {
        let start = start + pattern.len();
        if let Some(end) = content[start..].find('"') {
            return Some(content[start..start + end].to_string());
        }
    }
    None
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
