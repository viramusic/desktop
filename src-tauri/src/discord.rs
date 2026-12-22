//! Shows the current song on Discord.
//!
//! One background thread talks to Discord, because it can be closed, starting up or slow.
//! The app only says what should be shown; the thread keeps trying until it is.

use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Condvar, Mutex, Once};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

/// Vira's public app id. Not a secret.
const APP_ID: &str = "1583998717831159910";
/// How often to check that Discord still shows the song, or try again if it wasn't reachable.
const CHECK: Duration = Duration::from_secs(15);
/// Discord drops updates after five in 20 seconds, so let quick skipping settle first.
const SETTLE: Duration = Duration::from_millis(800);

#[derive(Clone, PartialEq)]
struct Song {
    title: String,
    artist: String,
    cover: Option<String>,
    link: Option<String>,
    started: i64,
}

#[derive(Default)]
struct Wanted {
    song: Option<Song>,
    changed: bool,
}

static WANTED: Mutex<Wanted> = Mutex::new(Wanted { song: None, changed: false });
static CHANGED: Condvar = Condvar::new();
static START: Once = Once::new();

#[tauri::command]
pub fn set_discord_rpc(
    app: AppHandle,
    enabled: bool,
    track_title: Option<String>,
    artist: Option<String>,
    cover_url: Option<String>,
    link: Option<String>,
    position: Option<f64>,
) {
    let song = enabled.then(|| {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
        Song {
            title: fit(track_title.as_deref().unwrap_or("Listening on Vira")),
            artist: fit(artist.as_deref().unwrap_or("My Wave")),
            cover: cover_url.filter(|u| u.starts_with("https://") && u.len() <= 256),
            link: link.filter(|u| u.starts_with("https://") && u.len() <= 512),
            started: now - position.unwrap_or(0.0).max(0.0) as i64,
        }
    });
    // Nothing to do until it's first turned on.
    if song.is_none() && !START.is_completed() {
        return;
    }
    START.call_once(|| {
        let log = app.path().app_local_data_dir().ok().map(|dir| {
            let _ = std::fs::create_dir_all(&dir);
            dir.join("discord.log")
        });
        std::thread::spawn(move || run(log));
    });
    if let Ok(mut wanted) = WANTED.lock() {
        wanted.song = song;
        wanted.changed = true;
        CHANGED.notify_one();
    }
}

/// Discord refuses text shorter than 2 or longer than 128 characters.
fn fit(text: &str) -> String {
    let text = text.trim();
    let mut out: String = text.chars().take(128).collect();
    if text.chars().count() > 128 {
        out = text.chars().take(127).collect::<String>() + "…";
    }
    while out.chars().count() < 2 {
        out.push('\u{200b}'); // invisible
    }
    out
}

fn run(log: Option<PathBuf>) {
    let mut client: Option<DiscordIpcClient> = None;
    let mut status = String::new();
    if let Some(path) = &log {
        let _ = std::fs::File::create(path);
    }
    loop {
        let song = {
            let Ok(mut wanted) = WANTED.lock() else { return };
            if !wanted.changed {
                let Ok((next, _)) = CHANGED.wait_timeout(wanted, CHECK) else { return };
                wanted = next;
            }
            if wanted.changed {
                drop(wanted);
                std::thread::sleep(SETTLE);
                let Ok(next) = WANTED.lock() else { return };
                wanted = next;
            }
            wanted.changed = false;
            wanted.song.clone()
        };
        if song.is_none() && client.is_none() {
            continue;
        }
        // A connection from before Discord restarted fails once, so try again with a new one.
        let mut result = show(&mut client, song.as_ref());
        if matches!(result, Err(Failure::Connection(_))) {
            client = None;
            if song.is_some() {
                result = show(&mut client, song.as_ref());
            }
        }
        let now = match (&result, &song) {
            (Ok(()), Some(_)) => "Showing songs".to_string(),
            (Ok(()), None) => "Cleared".to_string(),
            (Err(Failure::Refused(why)), _) => format!("Discord refused the song: {why}"),
            (Err(Failure::Connection(why)), _) => {
                client = None;
                format!("Not connected, trying again every {} seconds: {why}", CHECK.as_secs())
            }
        };
        if now != status {
            if let Some(mut file) = log.as_ref().and_then(|p| std::fs::OpenOptions::new().append(true).open(p).ok()) {
                let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
                let _ = writeln!(file, "{time} {now}");
            }
            status = now;
        }
    }
}

enum Failure {
    Connection(String),
    Refused(String),
}

fn show(client: &mut Option<DiscordIpcClient>, song: Option<&Song>) -> Result<(), Failure> {
    let lost = |e: Box<dyn std::error::Error>| Failure::Connection(e.to_string());
    if client.is_none() {
        let id = std::env::var("DISCORD_CLIENT_ID").ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        let mut new = DiscordIpcClient::new(id.as_deref().unwrap_or(APP_ID)).map_err(lost)?;
        new.connect_ipc().map_err(lost)?;
        new.send(serde_json::json!({ "v": 1, "client_id": new.get_client_id() }), 0).map_err(lost)?;
        let (_, hello) = new.recv().map_err(lost)?;
        if hello["evt"] != "READY" {
            return Err(Failure::Connection(hello["message"].as_str().unwrap_or("Discord isn't ready").to_string()));
        }
        *client = Some(new);
    }
    let connection = client.as_mut().expect("connected above");
    match song {
        None => connection.clear_activity(),
        Some(song) => {
            // The song's title replaces the Discord app's own name as the heading. The library
            // has no field for that, so the message is written out here.
            let mut activity = serde_json::json!({
                "name": song.title,
                "type": 2, // Listening
                "status_display_type": 0,
                "details": song.artist,
                "assets": { "large_text": "Vira Music" },
                "timestamps": { "start": song.started },
            });
            if let Some(cover) = &song.cover {
                activity["assets"]["large_image"] = cover.as_str().into();
            }
            if let Some(link) = &song.link {
                activity["buttons"] = serde_json::json!([{ "label": "Play Song", "url": link }]);
            }
            let message = serde_json::json!({
                "cmd": "SET_ACTIVITY",
                "args": { "pid": std::process::id(), "activity": activity },
                "nonce": song.started.to_string(),
            });
            connection.send(message, 1)
        }
    }
    .map_err(lost)?;
    let (kind, reply) = connection.recv().map_err(lost)?;
    if kind == 2 {
        return Err(Failure::Connection(reply["message"].as_str().unwrap_or("Discord closed the connection").to_string()));
    }
    if reply["evt"] == "ERROR" {
        return Err(Failure::Refused(reply["data"]["message"].as_str().unwrap_or("no reason given").to_string()));
    }
    Ok(())
}
