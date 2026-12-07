//! User settings, stored as JSON in the app's config folder.

use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    pub toggle_view: String,
    pub click_through: String,
    pub reset: String,
    pub counting: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            toggle_view: "Ctrl+Shift+M".into(),
            click_through: "Ctrl+Shift+L".into(),
            reset: "Ctrl+Shift+R".into(),
            counting: "Ctrl+Shift+P".into(),
        }
    }
}

/// What the overlay shows per player.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OverlayMetric {
    #[default]
    Dps,
    /// Total damage dealt in the fight.
    Damage,
}

/// Which overlay column ranks the players.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OverlaySort {
    #[default]
    Damage,
    /// Effective healing.
    Heal,
    /// Damage taken.
    Taken,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub idle_timeout_s: i64,
    /// Save raw game traffic to `recordings/` (off by default: large, may hold session tokens).
    pub record: bool,
    pub device: Option<String>,
    pub overlay_opacity: f64,
    pub overlay_scale: f64,
    pub overlay_metric: OverlayMetric,
    pub overlay_sort: OverlaySort,
    /// Open the overlay instead of the main window at startup.
    pub start_in_overlay: bool,
    pub hotkeys: Hotkeys,
    /// Delete saved fights older than this many days; 0 keeps them forever.
    pub history_days: u32,
    /// Start with counting paused (e.g. to count only boss fights).
    pub start_paused: bool,
    /// Count only fights against bosses (hits on other NPCs are ignored).
    pub boss_only: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            idle_timeout_s: 10,
            record: false,
            device: None,
            overlay_opacity: 0.85,
            overlay_scale: 1.0,
            overlay_metric: OverlayMetric::Dps,
            overlay_sort: OverlaySort::Damage,
            start_in_overlay: false,
            hotkeys: Hotkeys::default(),
            history_days: 0,
            start_paused: false,
            boss_only: false,
        }
    }
}

impl Settings {
    /// Reads settings; missing or broken files give defaults.
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
            .unwrap_or_default()
            .sanitized()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(
            path,
            serde_json::to_string_pretty(self).expect("settings serialize"),
        )
    }

    /// Clamps values into sensible ranges.
    pub fn sanitized(mut self) -> Self {
        self.idle_timeout_s = self.idle_timeout_s.clamp(3, 120);
        self.overlay_opacity = self.overlay_opacity.clamp(0.3, 1.0);
        self.overlay_scale = self.overlay_scale.clamp(0.7, 1.6);
        self.history_days = self.history_days.min(3650);
        self.device = self
            .device
            .take()
            .map(|d| d.trim().to_owned())
            .filter(|d| !d.is_empty());
        self
    }

    /// Whether switching to `other` needs the capture restarted.
    pub fn capture_changed(&self, other: &Settings) -> bool {
        self.idle_timeout_s != other.idle_timeout_s
            || self.record != other.record
            || self.device != other.device
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_json_fills_defaults_and_clamps() {
        let s: Settings = serde_json::from_str(
            r#"{"idle_timeout_s": 500, "hotkeys": {"reset": "Alt+F9"}, "overlay_metric": "damage"}"#,
        )
        .unwrap();
        let s = s.sanitized();
        assert_eq!(s.overlay_metric, OverlayMetric::Damage);
        assert_eq!(s.overlay_sort, OverlaySort::Damage);
        assert_eq!(s.idle_timeout_s, 120);
        assert_eq!(s.hotkeys.reset, "Alt+F9");
        assert_eq!(s.hotkeys.toggle_view, "Ctrl+Shift+M");
        assert!(!s.record, "recording is opt-in");
    }

    #[test]
    fn roundtrip_and_capture_changes() {
        let dir = std::env::temp_dir().join(format!("a2meter-settings-{}", std::process::id()));
        let path = dir.join("settings.json");
        let s = Settings {
            device: Some("  Wi-Fi ".into()),
            ..Settings::default()
        }
        .sanitized();
        s.save(&path).unwrap();
        let loaded = Settings::load(&path);
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(loaded, s);
        assert_eq!(loaded.device.as_deref(), Some("Wi-Fi"));
        let mut other = loaded.clone();
        other.overlay_opacity = 0.5;
        assert!(!loaded.capture_changed(&other));
        other.record = true;
        assert!(loaded.capture_changed(&other));
    }

    #[test]
    fn missing_file_gives_defaults() {
        assert_eq!(
            Settings::load(Path::new("/nonexistent/a2meter.json")),
            Settings::default()
        );
    }
}
