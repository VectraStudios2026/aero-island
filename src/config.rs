use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// Horizontal anchor for the top Dynamic Island.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IslandPosition {
    TopLeft,
    TopCenter,
    TopRight,
}

impl IslandPosition {
    pub fn label(self) -> &'static str {
        match self {
            Self::TopLeft => "Top Left",
            Self::TopCenter => "Top Center",
            Self::TopRight => "Top Right",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::TopLeft => Self::TopCenter,
            Self::TopCenter => Self::TopRight,
            Self::TopRight => Self::TopLeft,
        }
    }
}

/// Screen edge anchor for the Glass Dock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DockPosition {
    Bottom,
    Left,
    Right,
}

impl DockPosition {
    pub fn label(self) -> &'static str {
        match self {
            Self::Bottom => "Bottom",
            Self::Left => "Left",
            Self::Right => "Right",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Bottom => Self::Left,
            Self::Left => Self::Right,
            Self::Right => Self::Bottom,
        }
    }

    pub fn is_vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

/// Frosted glass base tint preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GlassTheme {
    Obsidian,
    Midnight,
    Slate,
    PitchOled,
}

impl GlassTheme {
    pub fn label(self) -> &'static str {
        match self {
            Self::Obsidian => "Obsidian",
            Self::Midnight => "Midnight",
            Self::Slate => "Slate",
            Self::PitchOled => "OLED",
        }
    }

    pub fn rgb(self) -> [u8; 3] {
        match self {
            Self::Obsidian => [14, 16, 22],
            Self::Midnight => [11, 20, 40],
            Self::Slate => [32, 38, 52],
            Self::PitchOled => [4, 5, 8],
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Obsidian => Self::Midnight,
            Self::Midnight => Self::Slate,
            Self::Slate => Self::PitchOled,
            Self::PitchOled => Self::Obsidian,
        }
    }
}

/// Spring animation physics feel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnimStyle {
    Snappy,
    Bouncy,
    Smooth,
}

impl AnimStyle {
    pub fn label(self) -> &'static str {
        match self {
            Self::Snappy => "Snappy",
            Self::Bouncy => "Bouncy",
            Self::Smooth => "Smooth",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Snappy => Self::Bouncy,
            Self::Bouncy => Self::Smooth,
            Self::Smooth => Self::Snappy,
        }
    }

    /// Returns `(stiffness, damping)` for the main Island morph springs.
    pub fn spring_params(self) -> (f32, f32) {
        match self {
            Self::Snappy => (420.0, 27.0),
            Self::Bouncy => (360.0, 17.5),
            Self::Smooth => (260.0, 32.0),
        }
    }
}

/// Curated accent color swatches shown in Settings > Appearance.
pub const ACCENT_PRESETS: [(&str, [u8; 3]); 6] = [
    ("Aero Blue", [99, 179, 255]),
    ("Neon Violet", [167, 139, 250]),
    ("Emerald", [52, 211, 153]),
    ("Sunset Coral", [251, 113, 133]),
    ("Amber Gold", [251, 191, 36]),
    ("Pure Snow", [241, 245, 249]),
];

/// Persistent application settings stored in `%LOCALAPPDATA%\AeroIsland\settings.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    /// Whether the Glass Dock is visible (off by default).
    pub dock_enabled: bool,
    /// Whether to hide the native Windows taskbar while the Glass Dock is active (off by default).
    pub replace_taskbar: bool,
    /// Anchor position of the Dynamic Island along the top edge.
    pub island_position: IslandPosition,
    /// Screen edge for the Glass Dock (Bottom, Left, or Right).
    pub dock_position: DockPosition,
    /// Follow the active mouse cursor across multiple monitors.
    pub follow_mouse_monitor: bool,
    /// Automatically hide the Dynamic Island when a fullscreen game or video is active.
    pub hide_in_fullscreen: bool,
    /// Show the closed pill as a thin OLED-safe line when idle.
    pub oled_stealth_mode: bool,
    /// Expand the Dynamic Island automatically on hover (if false, click or Alt+Space expands).
    pub hover_to_expand: bool,
    /// Display 24-hour clock (`14:30`) vs 12-hour (`2:30 PM`).
    pub use_24h_clock: bool,
    /// Launch AeroIsland automatically when signing in to Windows.
    pub start_with_windows: bool,
    /// Frosted glass tint preset.
    pub glass_theme: GlassTheme,
    /// Glass opacity multiplier (`0.45 ..= 1.0`).
    pub glass_opacity: f32,
    /// Spring physics feel (Snappy, Bouncy, Smooth).
    pub anim_style: AnimStyle,
    /// Accent color RGB.
    pub accent_rgb: [u8; 3],
    /// Show synced lyrics in the music module when available.
    pub show_lyrics: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            dock_enabled: false,
            replace_taskbar: false,
            island_position: IslandPosition::TopCenter,
            dock_position: DockPosition::Bottom,
            follow_mouse_monitor: false,
            hide_in_fullscreen: true,
            oled_stealth_mode: false,
            hover_to_expand: true,
            use_24h_clock: true,
            start_with_windows: false,
            glass_theme: GlassTheme::Obsidian,
            glass_opacity: 0.88,
            anim_style: AnimStyle::Snappy,
            accent_rgb: ACCENT_PRESETS[0].1,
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

    pub fn adjust_opacity(&mut self, delta: f32) {
        self.glass_opacity = ((self.glass_opacity + delta) * 20.0).round() / 20.0;
        self.glass_opacity = self.glass_opacity.clamp(0.45, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opacity_clamps_in_five_percent_steps() {
        let mut cfg = AppConfig::default();
        cfg.glass_opacity = 0.95;
        cfg.adjust_opacity(0.15);
        assert!((cfg.glass_opacity - 1.0).abs() < 0.001);
        cfg.adjust_opacity(-0.80);
        assert!((cfg.glass_opacity - 0.45).abs() < 0.001);
    }

    #[test]
    fn position_and_theme_cycles_wrap() {
        assert_eq!(IslandPosition::TopLeft.next().next().next(), IslandPosition::TopLeft);
        assert_eq!(DockPosition::Bottom.next().next().next(), DockPosition::Bottom);
        assert_eq!(GlassTheme::Obsidian.next().next().next().next(), GlassTheme::Obsidian);
    }
}
