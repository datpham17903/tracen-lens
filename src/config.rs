//! Plugin configuration. Pure: no FFI, fully unit-tested.

use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{OnceLock, RwLock};

pub const MIN_FONT_SIZE: i32 = 12;
pub const MAX_FONT_SIZE: i32 = 64;
pub const MIN_OFFSET: f32 = -300.0;
pub const MAX_OFFSET: f32 = 300.0;

pub const DEFAULT_AFFINITY_FONT_SIZE: i32 = 32;
pub const DEFAULT_ENERGY_FONT_SIZE: i32 = 22;
pub const DEFAULT_SPARKS_SCALE: f32 = 1.0;
pub const MIN_SPARKS_SCALE: f32 = 0.7;
pub const MAX_SPARKS_SCALE: f32 = 1.5;

pub fn file_name() -> &'static str {
    "tracen_lens.json"
}

pub fn clamp_font_size(size: i32) -> i32 {
    size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE)
}

pub fn clamp_offset(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(MIN_OFFSET, MAX_OFFSET)
    } else {
        0.0
    }
}

pub fn clamp_sparks_scale(scale: f32) -> f32 {
    if scale.is_finite() {
        scale.clamp(MIN_SPARKS_SCALE, MAX_SPARKS_SCALE)
    } else {
        DEFAULT_SPARKS_SCALE
    }
}

fn default_true() -> bool {
    true
}

fn default_affinity_font_size() -> i32 {
    DEFAULT_AFFINITY_FONT_SIZE
}

fn default_energy_font_size() -> i32 {
    DEFAULT_ENERGY_FONT_SIZE
}

fn default_sparks_scale() -> f32 {
    DEFAULT_SPARKS_SCALE
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Master switch. Enabled by default since both overlays are passive UI QoL.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Show exact numeric affinity next to the △/○/◎ icon in Legacy/Parent selection.
    #[serde(default = "default_true")]
    pub show_affinity: bool,
    /// Append numeric affinity to Affinity-sorted parent cards.
    #[serde(default = "default_true")]
    pub show_card_affinity: bool,
    #[serde(default = "default_affinity_font_size")]
    pub affinity_font_size: i32,
    pub affinity_offset_x: f32,
    pub affinity_offset_y: f32,
    /// Show `current / max` energy centered inside the inner 7-color energy bar (with training `+/-` delta).
    #[serde(default = "default_true")]
    pub show_energy: bool,
    #[serde(default = "default_energy_font_size")]
    pub energy_font_size: i32,
    pub energy_offset_x: f32,
    pub energy_offset_y: f32,
    /// Render the 2-parent Sparks List in compact per-generation layout without scrolling.
    #[serde(default = "default_true")]
    pub compact_sparks_list: bool,
    /// Render the 1-parent Sparks tree / detail view in compact per-generation layout.
    #[serde(default = "default_true")]
    pub compact_sparks_detail: bool,
    #[serde(default = "default_sparks_scale")]
    pub sparks_font_scale: f32,
    pub debug_log: bool,
    /// Ask GitHub for the latest release at startup. Read-only, so it defaults on.
    #[serde(default = "default_true")]
    pub check_updates_on_startup: bool,
    /// Fetch a new build without being asked. Defaults OFF on purpose: the game loads
    /// this DLL with full privileges, so pulling new code is the user's call.
    pub auto_download_updates: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            show_affinity: true,
            show_card_affinity: true,
            affinity_font_size: DEFAULT_AFFINITY_FONT_SIZE,
            affinity_offset_x: 0.0,
            affinity_offset_y: 0.0,
            show_energy: true,
            energy_font_size: DEFAULT_ENERGY_FONT_SIZE,
            energy_offset_x: 0.0,
            energy_offset_y: 0.0,
            compact_sparks_list: true,
            compact_sparks_detail: true,
            sparks_font_scale: DEFAULT_SPARKS_SCALE,
            debug_log: false,
            check_updates_on_startup: true,
            auto_download_updates: false,
        }
    }
}

impl Config {
    /// Never fails: a missing, unreadable, or malformed file yields defaults.
    pub fn load(dir: &Path) -> Self {
        let mut cfg: Self = match std::fs::read_to_string(dir.join(file_name())) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
            Err(_) => Self::default(),
        };
        cfg.affinity_font_size = clamp_font_size(cfg.affinity_font_size);
        cfg.energy_font_size = clamp_font_size(cfg.energy_font_size);
        cfg.affinity_offset_x = clamp_offset(cfg.affinity_offset_x);
        cfg.affinity_offset_y = clamp_offset(cfg.affinity_offset_y);
        cfg.energy_offset_x = clamp_offset(cfg.energy_offset_x);
        cfg.energy_offset_y = clamp_offset(cfg.energy_offset_y);
        cfg.sparks_font_scale = clamp_sparks_scale(cfg.sparks_font_scale);
        cfg
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(dir.join(file_name()), json)
    }
}

static STATE: OnceLock<RwLock<Config>> = OnceLock::new();

pub fn state() -> &'static RwLock<Config> {
    STATE.get_or_init(|| RwLock::new(Config::default()))
}

/// True when the plugin is enabled. Never panics on a poisoned lock.
pub fn enabled() -> bool {
    state().read().map(|c| c.enabled).unwrap_or(false)
}

/// Snapshot of the config, or defaults if the lock is poisoned.
pub fn snapshot() -> Config {
    state().read().map(|c| c.clone()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("tracen_lens_cfg_test_{name}"));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn defaults_enable_affinity_and_energy() {
        let c = Config::default();
        assert!(c.enabled);
        assert!(c.show_affinity);
        assert!(c.show_card_affinity);
        assert!(c.show_energy);
        assert!(c.compact_sparks_list);
        assert!(c.compact_sparks_detail);
        assert_eq!(c.sparks_font_scale, DEFAULT_SPARKS_SCALE);
        assert_eq!(c.affinity_font_size, DEFAULT_AFFINITY_FONT_SIZE);
        assert_eq!(c.energy_font_size, DEFAULT_ENERGY_FONT_SIZE);
        assert!(!c.debug_log);
        assert!(c.check_updates_on_startup);
        assert!(!c.auto_download_updates);
    }

    #[test]
    fn missing_file_yields_defaults() {
        let d = tmp_dir("missing");
        assert_eq!(Config::load(&d), Config::default());
    }

    #[test]
    fn round_trips_through_disk() {
        let d = tmp_dir("roundtrip");
        let c = Config {
            enabled: false,
            show_affinity: true,
            show_card_affinity: false,
            affinity_font_size: 32,
            affinity_offset_x: 12.0,
            affinity_offset_y: -4.0,
            show_energy: true,
            energy_font_size: 20,
            energy_offset_x: -8.0,
            energy_offset_y: 6.0,
            compact_sparks_list: false,
            compact_sparks_detail: true,
            sparks_font_scale: 1.25,
            debug_log: true,
            check_updates_on_startup: false,
            auto_download_updates: true,
        };
        c.save(&d).unwrap();
        assert_eq!(Config::load(&d), c);
    }

    #[test]
    fn corrupt_file_falls_back_to_defaults() {
        let d = tmp_dir("corrupt");
        std::fs::write(d.join(file_name()), b"{ not json").unwrap();
        assert_eq!(Config::load(&d), Config::default());
    }

    #[test]
    fn partial_file_fills_missing_fields_with_defaults() {
        let d = tmp_dir("partial");
        std::fs::write(d.join(file_name()), br#"{"show_energy":false}"#).unwrap();
        let c = Config::load(&d);
        assert!(!c.show_energy);
        assert!(c.enabled, "unspecified fields must take their default");
        assert!(c.show_affinity);
        assert_eq!(c.affinity_font_size, DEFAULT_AFFINITY_FONT_SIZE);
    }

    #[test]
    fn legacy_event_predictor_fields_are_ignored() {
        let d = tmp_dir("legacy");
        std::fs::write(
            d.join(file_name()),
            br#"{"enabled":true,"mark_check":true,"mark_tint":false,"outline_width":4.0,"nope":123}"#,
        )
        .unwrap();
        let c = Config::load(&d);
        assert!(c.enabled);
        assert!(c.show_affinity);
        assert!(c.show_energy);
    }

    #[test]
    fn load_clamps_out_of_range_font_sizes_and_offsets() {
        let d = tmp_dir("clamp");
        std::fs::write(
            d.join(file_name()),
            br#"{"affinity_font_size":2,"energy_font_size":999,"affinity_offset_x":9999.0,"energy_offset_y":-9999.0,"sparks_font_scale":4.0}"#,
        )
        .unwrap();
        let c = Config::load(&d);
        assert_eq!(c.affinity_font_size, MIN_FONT_SIZE);
        assert_eq!(c.energy_font_size, MAX_FONT_SIZE);
        assert_eq!(c.affinity_offset_x, MAX_OFFSET);
        assert_eq!(c.energy_offset_y, MIN_OFFSET);
        assert_eq!(c.sparks_font_scale, MAX_SPARKS_SCALE);
    }

    #[test]
    fn clamp_offset_handles_non_finite_values() {
        assert_eq!(clamp_offset(f32::NAN), 0.0);
        assert_eq!(clamp_offset(f32::INFINITY), 0.0);
        assert_eq!(clamp_offset(f32::NEG_INFINITY), 0.0);
        assert_eq!(clamp_offset(42.5), 42.5);
    }

    #[test]
    fn clamp_sparks_scale_handles_bounds_and_non_finite() {
        assert_eq!(clamp_sparks_scale(f32::NAN), DEFAULT_SPARKS_SCALE);
        assert_eq!(clamp_sparks_scale(f32::INFINITY), DEFAULT_SPARKS_SCALE);
        assert_eq!(clamp_sparks_scale(0.1), MIN_SPARKS_SCALE);
        assert_eq!(clamp_sparks_scale(2.5), MAX_SPARKS_SCALE);
        assert_eq!(clamp_sparks_scale(1.15), 1.15);
    }
}
