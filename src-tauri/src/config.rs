use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaveConfig {
    pub style: String,
    pub discovery: String,
    pub autoplay_similar: bool,
    #[serde(default = "default_true")]
    pub smart_queue: bool,
}

fn default_true() -> bool {
    true
}

fn default_volume_step() -> f32 {
    0.05
}

fn default_audio_quality() -> String {
    "auto".to_string()
}

fn default_layout() -> String {
    "classic".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SidebarConfig {
    pub show_recent: bool,
    pub show_local: bool,
    pub pinned_only: bool,
}

impl Default for SidebarConfig {
    fn default() -> Self {
        Self {
            show_recent: true,
            show_local: true,
            pinned_only: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayConfig {
    #[serde(default)]
    pub mini_player: bool,
    pub opacity: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub theme: String,
    pub accent: String,
    pub reduced_motion: bool,
    pub double_click_action: String,
    pub discord_rpc: bool,
    pub volume: f32,
    pub wave: WaveConfig,
    pub overlays: OverlayConfig,
    #[serde(default)]
    pub recent_searches: Vec<String>,
    #[serde(default)]
    pub sidebar: SidebarConfig,
    #[serde(default)]
    pub pinned_playlists: Vec<String>,
    #[serde(default = "default_volume_step")]
    pub volume_step: f32,
    #[serde(default = "default_true")]
    pub volume_hold: bool,
    #[serde(default = "default_audio_quality")]
    pub audio_quality: String,
    #[serde(default = "default_layout")]
    pub layout: String,
    #[serde(default)]
    pub crossfade: f32,
    #[serde(default = "default_true")]
    pub holiday: bool,
    #[serde(default)]
    pub rust_player: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: "light".to_string(),
            accent: "ice".to_string(),
            reduced_motion: false,
            double_click_action: "play".to_string(),
            discord_rpc: false,
            volume: 0.72,
            wave: WaveConfig {
                style: "auto".to_string(),
                discovery: "balanced".to_string(),
                autoplay_similar: true,
                smart_queue: true,
            },
            overlays: OverlayConfig {
                mini_player: false,
                opacity: 1.0,
            },
            recent_searches: Vec::new(),
            sidebar: SidebarConfig::default(),
            pinned_playlists: Vec::new(),
            volume_step: default_volume_step(),
            volume_hold: true,
            audio_quality: default_audio_quality(),
            layout: default_layout(),
            crossfade: 0.0,
            holiday: true,
            rust_player: false,
        }
    }
}

fn config_path() -> Result<PathBuf, String> {
    let proj = ProjectDirs::from("com", "Vira", "Vira")
        .ok_or_else(|| "Could not resolve config directory".to_string())?;
    let dir = proj.config_dir();
    fs::create_dir_all(dir).map_err(|e| format!("Failed to create config dir: {e}"))?;
    Ok(dir.join("config.json"))
}

pub fn load_config() -> AppConfig {
    let path = match config_path() {
        Ok(p) => p,
        Err(_) => return AppConfig::default(),
    };
    match fs::read_to_string(&path) {
        Ok(raw) => serde_json::from_str::<AppConfig>(&raw).unwrap_or_default(),
        Err(_) => AppConfig::default(),
    }
}

pub fn save_config_to_disk(config: &AppConfig) -> Result<AppConfig, String> {
    let path = config_path()?;
    let json = serde_json::to_string_pretty(config)
        .map_err(|e| format!("Failed to serialize config: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("Failed to write config: {e}"))?;
    Ok(config.clone())
}
