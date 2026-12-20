use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use crate::hotkey::parse_hotkey;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AppConfig {
    pub close_to_tray: bool,
    pub efficiency_mode: bool,
    pub block_telemetry: bool,
    pub start_minimized: bool,
    pub custom_css_enabled: bool,
    pub window_width: u32,
    pub window_height: u32,
    pub window_maximized: bool,
    pub hotkey_toggle_window: String,
    pub hotkey_toggle_mute: String,
    pub hotkey_toggle_deafen: String,
    pub custom_css_path: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            close_to_tray: true,
            efficiency_mode: true,
            block_telemetry: true,
            start_minimized: false,
            custom_css_enabled: true,
            window_width: 1280,
            window_height: 800,
            window_maximized: false,
            hotkey_toggle_window: "Ctrl+Shift+D".to_string(),
            hotkey_toggle_mute: "Ctrl+Shift+M".to_string(),
            hotkey_toggle_deafen: "Ctrl+Shift+U".to_string(),
            custom_css_path: String::new(),
        }
    }
}

impl AppConfig {
    pub fn to_toml_string(&self) -> Result<String, String> {
        toml::to_string(self).map_err(|e| format!("failed to serialize config: {e}"))
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.window_width < 400 || self.window_height < 300 {
            return Err("window dimensions must be at least 400x300".to_string());
        }
        if !self.hotkey_toggle_window.trim().is_empty() {
            parse_hotkey(&self.hotkey_toggle_window)?;
        }
        if !self.hotkey_toggle_mute.trim().is_empty() {
            parse_hotkey(&self.hotkey_toggle_mute)?;
        }
        if !self.hotkey_toggle_deafen.trim().is_empty() {
            parse_hotkey(&self.hotkey_toggle_deafen)?;
        }
        Ok(())
    }

    pub fn resolved_custom_css_path(&self) -> PathBuf {
        let custom = self.custom_css_path.trim();
        if custom.is_empty() {
            default_custom_css_path()
        } else {
            PathBuf::from(custom)
        }
    }
}

pub fn data_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA")
        && !local.trim().is_empty()
    {
        return PathBuf::from(local).join("DC Rust");
    }
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("dc-rust-data")
}

pub fn config_file_path() -> PathBuf {
    data_dir().join("config.toml")
}

pub fn default_custom_css_path() -> PathBuf {
    data_dir().join("custom.css")
}

pub fn webview_data_dir() -> PathBuf {
    data_dir().join("WebView2")
}

pub fn load_or_create() -> AppConfig {
    let dir = data_dir();
    let _ = fs::create_dir_all(&dir);
    let path = config_file_path();

    let cfg = if path.exists() {
        fs::read_to_string(&path)
            .ok()
            .and_then(|raw| toml::from_str::<AppConfig>(&raw).ok())
            .filter(|c| c.validate().is_ok())
            .unwrap_or_default()
    } else {
        let default_cfg = AppConfig::default();
        if let Ok(serialized) = default_cfg.to_toml_string() {
            let _ = fs::write(&path, serialized);
        }
        default_cfg
    };

    ensure_custom_css_template(&cfg.resolved_custom_css_path());
    cfg
}

pub fn save(cfg: &AppConfig) -> Result<(), String> {
    let dir = data_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("failed to create data directory: {e}"))?;
    let serialized = cfg.to_toml_string()?;
    fs::write(config_file_path(), serialized).map_err(|e| format!("failed to save config: {e}"))
}

pub fn validate_config_file(path: &Path) -> Result<AppConfig, String> {
    let raw = fs::read_to_string(path)
        .map_err(|_| format!("failed to read config file: {}", path.display()))?;
    let cfg: AppConfig =
        toml::from_str(&raw).map_err(|e| format!("invalid config toml: {}", e.message()))?;
    cfg.validate()?;
    Ok(cfg)
}

pub fn ensure_custom_css_template(path: &Path) {
    if path.exists() {
        return;
    }
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let template = r#"/* DC Rust Custom CSS
 * Edit file ini lalu klik kanan ikon DC Rust di System Tray -> "Reload Custom CSS".
 * Perubahan langsung diterapkan tanpa perlu restart!
 */

/* Contoh 1: Sembunyikan tombol hadiah (Nitro Gift) di kotak chat
button[aria-label*="Send a gift"],
button[aria-label*="Kirim hadiah"] {
    display: none !important;
}
*/

/* Contoh 2: Mode OLED lebih gelap (uncomment untuk mengaktifkan)
.theme-dark {
    --background-primary: #0b0c0e !important;
    --background-secondary: #070809 !important;
    --background-tertiary: #040405 !important;
}
*/
"#;
    let _ = fs::write(path, template);
}

pub fn read_custom_css(cfg: &AppConfig) -> String {
    if !cfg.custom_css_enabled {
        return String::new();
    }
    let path = cfg.resolved_custom_css_path();
    ensure_custom_css_template(&path);
    fs::read_to_string(path).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_roundtrip() {
        let cfg = AppConfig::default();
        let text = cfg.to_toml_string().expect("serialize default");
        let parsed: AppConfig = toml::from_str(&text).expect("parse default");
        assert_eq!(cfg, parsed);
        assert!(parsed.validate().is_ok());
    }

    #[test]
    fn rejects_invalid_window_size() {
        let cfg = AppConfig {
            window_width: 100,
            ..AppConfig::default()
        };
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn rejects_invalid_hotkey_in_config() {
        let cfg = AppConfig {
            hotkey_toggle_mute: "BadMod+K".to_string(),
            ..AppConfig::default()
        };
        assert!(cfg.validate().is_err());
    }
}
