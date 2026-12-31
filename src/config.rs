use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// Persistent application settings stored in `%LOCALAPPDATA%\AeroIsland\settings.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    /// Whether the Glass Dock at the bottom of the screen is visible (off by default).
    pub dock_enabled: bool,
    /// Whether to hide the native Windows taskbar while the Glass Dock is active (off by default).
    pub replace_taskbar: bool,
    /// Automatically hide the Dynamic Island when a fullscreen game or video is active.
    pub hide_in_fullscreen: bool,
    /// Show the closed pill as a thin OLED-safe line when idle.
    pub oled_stealth_mode: bool,
    /// Glass opacity multiplier (0.5 ..= 1.0).
    pub glass_opacity: f32,
    /// Enable spring overshoot bounce animations.
    pub bouncy_animations: bool,
    /// Accent color RGB (default: electric cyan-violet).
    pub accent_rgb: [u8; 3],
    /// Show synced lyrics in the music module when available.
    pub show_lyrics: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            dock_enabled: false,
            replace_taskbar: false,
            hide_in_fullscreen: true,
            oled_stealth_mode: false,
            glass_opacity: 0.88,
            bouncy_animations: true,
            accent_rgb: [99, 179, 255],
            show_lyrics: true,
        }
    }
}

impl AppConfig {
    pub fn data_dir() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let dir = base.join("AeroIsland");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    pub fn config_path() -> PathBuf {
        Self::data_dir().join("settings.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }
}
