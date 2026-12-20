//! Runs the player engine (media.py) and tells the page where it is.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

struct Engine {
    child: Child,
    /// The engine stops when this closes, which also happens if Vira crashes.
    _alive: ChildStdin,
    address: String,
}

static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);

/// The address of the engine, starting it if it isn't running.
#[tauri::command(async)]
pub fn media_server(app: AppHandle) -> Result<String, String> {
    let mut engine = ENGINE.lock().map_err(|e| e.to_string())?;
    if let Some(running) = engine.as_mut() {
        if matches!(running.child.try_wait(), Ok(None)) {
            return Ok(running.address.clone());
        }
    }
    *engine = None;
    let started = start(&app)?;
    let address = started.address.clone();
    *engine = Some(started);
    Ok(address)
}

/// Stops the engine before an update replaces its files.
#[tauri::command(async)]
pub fn stop_media_server() {
    if let Some(mut engine) = ENGINE.lock().ok().and_then(|mut e| e.take()) {
        let _ = engine.child.kill();
        let _ = engine.child.wait();
    }
}

fn start(app: &AppHandle) -> Result<Engine, String> {
    let folder = plain(app.path().resource_dir().map_err(|e| e.to_string())?.join("engine"));
    let data = app.path().app_local_data_dir().map_err(|e| e.to_string())?.join("engine");
    // Replaced at every start. Says which songs failed and why.
    let _ = std::fs::create_dir_all(&data);
    let log = std::fs::File::create(data.join("engine.log")).map(Stdio::from).unwrap_or_else(|_| Stdio::null());
    let python = if cfg!(windows) { folder.join("python.exe") } else { PathBuf::from("python3") };

    let mut command = Command::new(python);
    command
        .args(["-I", "-u"])
        .arg(folder.join("media.py"))
        .arg(data)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(log);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // no console window
    }
    let mut child = command.spawn().map_err(|e| format!("Couldn't start the player engine: {e}"))?;
    let alive = child.stdin.take().ok_or("No input for the player engine")?;
    let output = child.stdout.take().ok_or("No output from the player engine")?;
    let mut line = String::new();
    BufReader::new(output).read_line(&mut line).map_err(|e| e.to_string())?;
    let address = line.trim().to_string();
    if !address.starts_with("http://127.0.0.1:") {
        let _ = child.kill();
        return Err("The player engine didn't start".into());
    }
    Ok(Engine { child, _alive: alive, address })
}

/// Windows paths can come as `\\?\C:\…`, which Python doesn't handle well.
fn plain(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|p| p.strip_prefix(r"\\?\")) {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => path,
    }
}
