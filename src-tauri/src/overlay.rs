//! The mini player: a small window that stays on top of other apps.

use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, PhysicalPosition, WebviewWindow, WebviewWindowBuilder};

pub const MINI: &str = "mini";
const MARGIN: i32 = 16;

/// Where the mini player was last placed. `None` until it is first shown.
static POSITION: Mutex<Option<(i32, i32)>> = Mutex::new(None);

fn position_file() -> Option<PathBuf> {
    Some(directories::BaseDirs::new()?.config_dir().join("Vira").join("mini-player.json"))
}

pub fn set_mini_player(app: &AppHandle, visible: bool) -> Result<(), String> {
    // Only there while it's shown, because a hidden window still takes tens of megabytes.
    static CHANGING: Mutex<()> = Mutex::new(());
    let _one_at_a_time = CHANGING.lock().map_err(|e| e.to_string())?;
    let existing = app.get_webview_window(MINI);
    if !visible {
        let Some(window) = existing else { return Ok(()) };
        save_position();
        return window.destroy().map_err(|e| e.to_string());
    }
    if existing.is_some() {
        return Ok(());
    }
    let config = app.config().app.windows.iter().find(|w| w.label == MINI).ok_or("Mini player isn't configured")?;
    let window = WebviewWindowBuilder::from_config(app, config)
        .and_then(|builder| builder.build())
        .map_err(|e| e.to_string())?;
    place(&window);
    window.show().map_err(|e| e.to_string())?;
    window.set_always_on_top(true).map_err(|e| e.to_string())
}

/// Put it back where the user left it, or in the bottom right corner if that spot is off screen.
fn place(window: &WebviewWindow) {
    let saved = position_file()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str::<(i32, i32)>(&s).ok());
    let Ok(size) = window.outer_size() else { return };
    let (w, h) = (size.width as i32, size.height as i32);

    if let Some((x, y)) = saved {
        let on_screen = window.available_monitors().unwrap_or_default().iter().any(|m| {
            let (p, s) = (m.position(), m.size());
            x >= p.x && y >= p.y && x + w <= p.x + s.width as i32 && y + h <= p.y + s.height as i32
        });
        if on_screen {
            let _ = window.set_position(PhysicalPosition::new(x, y));
            return;
        }
    }
    if let Ok(Some(monitor)) = window.primary_monitor() {
        let area = monitor.work_area();
        let _ = window.set_position(PhysicalPosition::new(
            area.position.x + area.size.width as i32 - w - MARGIN,
            area.position.y + area.size.height as i32 - h - MARGIN,
        ));
    }
}

pub fn remember_position(x: i32, y: i32) {
    if let Ok(mut position) = POSITION.lock() {
        *position = Some((x, y));
    }
}

pub fn save_position() {
    let position = POSITION.lock().ok().and_then(|p| *p);
    if let (Some(position), Some(path)) = (position, position_file()) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string(&position) {
            let _ = std::fs::write(path, json);
        }
    }
}

pub fn show_main(app: &AppHandle) -> Result<(), String> {
    let window = app.get_webview_window("main").ok_or("Main window not found")?;
    let _ = window.unminimize();
    window.show().map_err(|e| e.to_string())?;
    window.set_focus().map_err(|e| e.to_string())
}
