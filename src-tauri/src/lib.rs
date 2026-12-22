mod thumbbar;
mod audio;
mod config;
mod discord;
mod links;
mod media;
mod oauth;
mod overlay;
mod rest;

use audio::AudioState;
use config::{AppConfig, WaveConfig};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State, WindowEvent};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CommandError {
    message: String,
}

impl From<String> for CommandError {
    fn from(message: String) -> Self {
        Self { message }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct AuthSession {
    token: String,
    #[serde(default)]
    user: serde_json::Value,
    #[serde(default)]
    expires_at: Option<String>,
}

fn auth_session_path() -> Option<std::path::PathBuf> {
    let base = directories::BaseDirs::new()?;
    let dir = base.config_dir().join("Vira");
    let _ = std::fs::create_dir_all(&dir);
    Some(dir.join("auth-session.json"))
}

#[tauri::command(async)]
fn get_auth_session() -> Option<AuthSession> {
    let path = auth_session_path()?;
    let data = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&data).ok()
}

#[tauri::command(async)]
fn set_auth_session(session: AuthSession) -> Result<(), CommandError> {
    let path = auth_session_path().ok_or_else(|| CommandError::from("No config dir".to_string()))?;
    let data = serde_json::to_string_pretty(&session).map_err(|e| CommandError::from(e.to_string()))?;
    std::fs::write(path, data).map_err(|e| CommandError::from(e.to_string()))?;
    Ok(())
}

#[tauri::command(async)]
fn clear_auth_session() -> Result<(), CommandError> {
    let path = auth_session_path().ok_or_else(|| CommandError::from("No config dir".to_string()))?;
    if path.exists() {
        std::fs::remove_file(path).map_err(|e| CommandError::from(e.to_string()))?;
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LocalMusicEntry {
    id: String,
    title: String,
    artist: String,
    album: String,
    duration: u32,
    #[serde(default)]
    cover: Option<String>,
    source_path: String,
    file_name: String,
    added_at: String,
}

fn local_music_dir() -> Result<std::path::PathBuf, CommandError> {
    let user = directories::UserDirs::new().ok_or_else(|| CommandError::from("No home dir".to_string()))?;
    // Store in user's Music/Vira (visible, user-friendly). Fallback to config dir.
    let base = user.audio_dir().map(|p| p.to_path_buf()).unwrap_or_else(|| user.home_dir().join("Music"));
    let dir = base.join("Vira");
    std::fs::create_dir_all(&dir).map_err(|e| CommandError::from(e.to_string()))?;
    Ok(dir)
}

fn local_music_manifest_path() -> Result<std::path::PathBuf, CommandError> {
    let base = directories::BaseDirs::new().ok_or_else(|| CommandError::from("No home dir".to_string()))?;
    let dir = base.config_dir().join("Vira");
    std::fs::create_dir_all(&dir).map_err(|e| CommandError::from(e.to_string()))?;
    Ok(dir.join("local-music.json"))
}

fn load_local_music_manifest() -> Vec<LocalMusicEntry> {
    let Ok(path) = local_music_manifest_path() else { return vec![]; };
    let Ok(data) = std::fs::read_to_string(path) else { return vec![]; };
    serde_json::from_str(&data).unwrap_or_default()
}

fn save_local_music_manifest(entries: &[LocalMusicEntry]) -> Result<(), CommandError> {
    let path = local_music_manifest_path()?;
    let data = serde_json::to_string_pretty(entries).map_err(|e| CommandError::from(e.to_string()))?;
    std::fs::write(path, data).map_err(|e| CommandError::from(e.to_string()))?;
    Ok(())
}

fn sanitize_file_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        let ok = ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_' | ' ' | '(' | ')' | '[' | ']');
        out.push(if ok { ch } else { '_' });
    }
    let trimmed = out.trim().trim_matches('.').to_string();
    if trimmed.is_empty() { "track".to_string() } else { trimmed.chars().take(120).collect() }
}

#[tauri::command(async)]
fn list_local_music() -> Vec<LocalMusicEntry> {
    let mut entries = load_local_music_manifest();
    // Drop entries whose files no longer exist.
    entries.retain(|e| std::path::Path::new(&e.source_path).exists());
    let _ = save_local_music_manifest(&entries);
    entries
}

#[tauri::command(async)]
fn import_local_music_file(request: tauri::ipc::Request<'_>) -> Result<LocalMusicEntry, CommandError> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err(CommandError::from("Expected the file itself".to_string()));
    };
    let header = |name: &str| request.headers().get(name).and_then(|v| v.to_str().ok()).unwrap_or_default();
    // Names arrive percent-encoded, because headers are plain ASCII.
    let file_name = tauri::Url::parse(&format!("vira:?n={}", header("x-name")))
        .ok()
        .and_then(|u| u.query_pairs().next().map(|(_, v)| v.into_owned()))
        .unwrap_or_else(|| "track.mp3".to_string());
    let duration = header("x-duration").parse::<u32>().ok();
    if bytes.is_empty() {
        return Err(CommandError::from("Empty file".to_string()));
    }
    let dir = local_music_dir()?;
    let safe = sanitize_file_name(&file_name);
    let stem = std::path::Path::new(&safe).file_stem().and_then(|s| s.to_str()).unwrap_or("track").to_string();
    let ext = std::path::Path::new(&safe).extension().and_then(|s| s.to_str()).unwrap_or("mp3").to_string();
    // Deterministic-ish unique name by hash of bytes length+name+time.
    let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let final_name = format!("{}_{}.{}", stem, ts, ext);
    let dest = dir.join(&final_name);
    std::fs::write(&dest, bytes).map_err(|e| CommandError::from(e.to_string()))?;

    let base = std::path::Path::new(&file_name).file_stem().and_then(|s| s.to_str()).unwrap_or(&file_name).to_string();
    let mut artist = "Local File".to_string();
    let mut title = base.clone();
    let parts: Vec<&str> = base.splitn(2, " - ").collect();
    if parts.len() == 2 {
        artist = parts[0].trim().to_string();
        title = parts[1].trim().to_string();
    }
    let entry = LocalMusicEntry {
        id: format!("local_{}_{}", ts, final_name.len()),
        title: if title.is_empty() { base.clone() } else { title },
        artist,
        album: "Local Files".to_string(),
        duration: duration.unwrap_or(0),
        cover: None,
        source_path: dest.to_string_lossy().to_string(),
        file_name: final_name,
        added_at: chrono_like_now(),
    };

    let mut manifest = load_local_music_manifest();
    // Avoid duplicates by source path / filename.
    manifest.retain(|e| e.source_path != entry.source_path);
    manifest.insert(0, entry.clone());
    let _ = save_local_music_manifest(&manifest);
    Ok(entry)
}

fn chrono_like_now() -> String {
    // Avoid adding chrono dep; RFC3339-ish from system time is enough for metadata.
    let now = std::time::SystemTime::now();
    let secs = now.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    format!("{}", secs)
}

#[tauri::command(async)]
fn get_config() -> AppConfig {
    config::load_config()
}

#[tauri::command(async)]
fn save_config(config: AppConfig) -> Result<AppConfig, CommandError> {
    config::save_config_to_disk(&config).map_err(CommandError::from)
}

#[tauri::command(async)]
fn apply_wave_config(config: WaveConfig) -> Result<WaveConfig, CommandError> {
    // Persist the wave config as part of the full config for consistency.
    let mut next = config::load_config();
    next.wave = config.clone();
    config::save_config_to_disk(&next).map_err(CommandError::from)?;
    Ok(config)
}

#[tauri::command(async)]
fn set_mini_player(app: AppHandle, visible: bool) -> Result<(), CommandError> {
    overlay::set_mini_player(&app, visible).map_err(CommandError::from)
}

#[tauri::command]
fn show_main_window(app: AppHandle) -> Result<(), CommandError> {
    overlay::show_main(&app).map_err(CommandError::from)
}

// --- Audio commands (backend foundation; frontend can use these for local file playback) ---

#[tauri::command]
fn audio_load(state: State<'_, AudioState>, source: String) -> Result<(), CommandError> {
    state.load(source).map_err(CommandError::from)
}

#[tauri::command]
fn audio_play(state: State<'_, AudioState>) -> Result<(), CommandError> {
    state.play().map_err(CommandError::from)
}

#[tauri::command]
fn audio_pause(state: State<'_, AudioState>) -> Result<(), CommandError> {
    state.pause().map_err(CommandError::from)
}

#[tauri::command]
fn audio_stop(state: State<'_, AudioState>) -> Result<(), CommandError> {
    state.stop().map_err(CommandError::from)
}

#[tauri::command]
fn audio_seek(state: State<'_, AudioState>, seconds: f32) -> Result<(), CommandError> {
    state.seek(seconds).map_err(CommandError::from)
}

#[tauri::command]
fn audio_set_volume(state: State<'_, AudioState>, volume: f32) -> Result<(), CommandError> {
    state.set_volume(volume).map_err(CommandError::from)
}

#[tauri::command]
fn audio_status(state: State<'_, AudioState>) -> Result<audio::AudioStatus, CommandError> {
    state.status().map_err(CommandError::from)
}

fn load_env() {
    // Try CWD first (project root in dev, install dir in packaged builds).
    if dotenvy::dotenv().is_ok() {
        return;
    }
    // When running from src-tauri during `tauri dev`, the project-root .env is one level up.
    if dotenvy::from_filename("../.env").is_ok() {
        return;
    }
    // Try next to the executable.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let _ = dotenvy::from_path(dir.join(".env"));
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Load .env if present (for DISCORD_CLIENT_ID etc.). No-op if missing.
    load_env();
    tauri::Builder::default()
        // First, so a second launch (such as from a link) goes to the copy that's already open.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            let _ = overlay::show_main(app);
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            links::setup(app);
            thumbbar::setup(app.handle());
            Ok(())
        })
        .manage(AudioState::new())
        .on_window_event(|window, event| match event {
            WindowEvent::Moved(position) if window.label() == overlay::MINI && window.is_visible().unwrap_or(false) => {
                overlay::remember_position(position.x, position.y);
            }
            WindowEvent::Resized(_) if window.label() == "main" => {
                rest::set_resting(window, window.is_minimized().unwrap_or(false));
            }
            // The music plays in the main window, so closing it closes Vira, mini player included.
            WindowEvent::Destroyed if window.label() == "main" => {
                overlay::save_position();
                window.app_handle().exit(0);
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            open_credit_link,
            thumbbar::set_thumb_playing,
            get_auth_session,
            set_auth_session,
            clear_auth_session,
            links::take_link,
            media::media_server,
            media::stop_media_server,
            oauth::oauth_listen,
            oauth::oauth_wait,
            oauth::oauth_cancel,
            list_local_music,
            import_local_music_file,
            get_config,
            save_config,
            apply_wave_config,
            set_mini_player,
            show_main_window,
            discord::set_discord_rpc,
            audio_load,
            audio_play,
            audio_pause,
            audio_stop,
            audio_seek,
            audio_set_volume,
            audio_status,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

/// Opens one of the lyric credit sites in the browser. Only these sites, so the page can't open anything else.
#[tauri::command]
fn open_credit_link(url: String) -> Result<(), String> {
    const ALLOWED: [&str; 2] = ["https://lrc.red", "https://lrclib.net"];
    if !ALLOWED.contains(&url.as_str()) {
        return Err("Not an allowed link".into());
    }
    open::that_detached(&url).map_err(|e| e.to_string())
}
