//! Connects the page to the music player written in Rust (`rust-desktop/player`).

use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use tauri::{AppHandle, Emitter, State};
use vira_player::Player;

/// Starts when the page first asks, so it costs nothing while it's switched off.
#[derive(Default)]
pub struct MusicPlayer(OnceLock<Player>);

#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "camelCase")]
pub enum Command {
    Load { id: u64, from: String },
    Unload,
    Play,
    Pause,
    Seek { to: f64 },
    Volume { to: f32 },
    Speed { to: f64 },
    Equalizer { bands: [f32; 6], gain: f32 },
}

#[derive(Clone, Serialize)]
struct Status {
    deck: usize,
    id: u64,
    state: String,
    position: f64,
    length: Option<f64>,
    error: Option<String>,
}

#[tauri::command]
pub fn player(app: AppHandle, state: State<'_, MusicPlayer>, deck: usize, command: Command) {
    let player = state.0.get_or_init(|| {
        Player::new(move |s| {
            let state = format!("{:?}", s.state).to_lowercase();
            let _ = app.emit_to("main", "player", Status { deck: s.deck, id: s.id, state, position: s.position, length: s.length, error: s.error });
        })
    });
    match command {
        Command::Load { id, from } => player.load(deck, id, from),
        Command::Unload => player.unload(deck),
        Command::Play => player.play(deck),
        Command::Pause => player.pause(deck),
        Command::Seek { to } => player.seek(deck, to),
        Command::Volume { to } => player.set_volume(deck, to),
        Command::Speed { to } => player.set_speed(deck, to),
        Command::Equalizer { bands, gain } => player.set_equalizer(bands, gain),
    }
}
