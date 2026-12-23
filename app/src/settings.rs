//! Rusted's own interface settings (`ui.json` next to the backend's files).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColorScheme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Theme id: "adwaita" (built in) or a theme file's id.
    pub theme: String,
    pub color_scheme: ColorScheme,
    /// Accent color: `None` the theme's own (the desktop's for themes
    /// without one), "system" the desktop's, or a color (#rrggbb).
    pub accent: Option<String>,
    /// Account signed in last; signed in again at start.
    pub auto_login: Option<String>,
    /// Ask which account at start instead of signing in by itself.
    pub ask_account: bool,
    /// Library capsule width in pixels.
    pub capsule_width: i32,
    /// Show only installed games in the library.
    pub installed_only: bool,
    /// Steam language name for store text and downloads ("english").
    pub language: String,
    /// Download speed limit in KB/s (0 = none) and parallel chunk downloads.
    pub download_limit_kbps: u64,
    pub download_concurrency: u32,
    /// Sync saves with Steam Cloud.
    pub cloud: bool,
    /// Look tweaks by name (see `theme::TWEAKS`); missing means default.
    pub tweaks: std::collections::BTreeMap<String, String>,
    /// Millennium's theme and tweaks were copied over once already.
    pub millennium_imported: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "adwaita".into(),
            color_scheme: ColorScheme::System,
            accent: None,
            auto_login: None,
            ask_account: false,
            capsule_width: 150,
            installed_only: false,
            language: "english".into(),
            download_limit_kbps: 0,
            download_concurrency: 8,
            cloud: true,
            tweaks: Default::default(),
            millennium_imported: false,
        }
    }
}

fn path() -> PathBuf {
    client::store::config_dir().join("ui.json")
}

impl Settings {
    pub fn load() -> Self {
        std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        let p = path();
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match serde_json::to_string_pretty(self) {
            Ok(json) => {
                if let Err(e) = std::fs::write(&p, json) {
                    tracing::warn!("couldn't save settings: {e}");
                }
            }
            Err(e) => tracing::warn!("couldn't save settings: {e}"),
        }
    }
}
