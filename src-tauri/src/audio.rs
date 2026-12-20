use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioStatus {
    pub loaded_source: Option<String>,
    pub is_playing: bool,
    pub volume: f32,
    pub position_seconds: f32,
}

#[derive(Debug)]
enum AudioCommand {
    Load(String),
    Play,
    Pause,
    Stop,
    SetVolume(f32),
    Seek(f32),
    Status(mpsc::Sender<AudioStatus>),
}

pub struct AudioState {
    tx: Mutex<Option<Sender<AudioCommand>>>,
}

impl AudioState {
    pub fn new() -> Self {
        Self {
            tx: Mutex::new(None),
        }
    }

    fn ensure_worker(&self) -> Result<Sender<AudioCommand>, String> {
        let mut guard = self.tx.lock().map_err(|_| "Audio state lock poisoned".to_string())?;
        if let Some(tx) = guard.as_ref() {
            return Ok(tx.clone());
        }
        let (tx, rx) = mpsc::channel::<AudioCommand>();
        let thread_tx = tx.clone();
        thread::Builder::new()
            .name("vira-audio".to_string())
            .spawn(move || audio_worker(rx, thread_tx))
            .map_err(|e| format!("Failed to spawn audio thread: {e}"))?;
        *guard = Some(tx.clone());
        Ok(tx)
    }

    fn send(&self, cmd: AudioCommand) -> Result<(), String> {
        let tx = self.ensure_worker()?;
        tx.send(cmd).map_err(|_| "Audio worker is not available".to_string())
    }

    pub fn load(&self, source: String) -> Result<(), String> {
        self.send(AudioCommand::Load(source))
    }

    pub fn play(&self) -> Result<(), String> {
        self.send(AudioCommand::Play)
    }

    pub fn pause(&self) -> Result<(), String> {
        self.send(AudioCommand::Pause)
    }

    pub fn stop(&self) -> Result<(), String> {
        self.send(AudioCommand::Stop)
    }

    pub fn set_volume(&self, volume: f32) -> Result<(), String> {
        self.send(AudioCommand::SetVolume(volume.clamp(0.0, 1.0)))
    }

    pub fn seek(&self, seconds: f32) -> Result<(), String> {
        self.send(AudioCommand::Seek(seconds.max(0.0)))
    }

    pub fn status(&self) -> Result<AudioStatus, String> {
        let tx = self.ensure_worker()?;
        let (reply_tx, reply_rx) = mpsc::channel();
        tx.send(AudioCommand::Status(reply_tx))
            .map_err(|_| "Audio worker is not available".to_string())?;
        reply_rx
            .recv_timeout(Duration::from_millis(500))
            .map_err(|_| "Audio worker did not respond".to_string())
    }
}

impl Default for AudioState {
    fn default() -> Self {
        Self::new()
    }
}

fn audio_worker(rx: mpsc::Receiver<AudioCommand>, _self_tx: Sender<AudioCommand>) {
    // Lazily initialize output stream. If no audio device is available, we keep running
    // and report status so the app remains usable.
    let mut output: Option<(rodio::OutputStream, rodio::OutputStreamHandle)> = None;
    let mut sink: Option<rodio::Sink> = None;
    let mut loaded_source: Option<String> = None;
    let mut volume: f32 = 0.72;

    loop {
        let cmd = match rx.recv() {
            Ok(c) => c,
            Err(_) => break, // channel closed
        };

        match cmd {
            AudioCommand::Load(source) => {
                // Stop existing sink.
                if let Some(s) = sink.take() {
                    s.stop();
                }

                if output.is_none() {
                    output = rodio::OutputStream::try_default().ok();
                }

                let Some((_stream, handle)) = output.as_ref() else {
                    loaded_source = Some(source);
                    continue;
                };

                match rodio::Sink::try_new(handle) {
                    Ok(new_sink) => {
                        new_sink.set_volume(volume);
                        let path = PathBuf::from(&source);
                        match File::open(&path).map(BufReader::new) {
                            Ok(file) => match rodio::Decoder::new(file) {
                                Ok(decoder) => {
                                    new_sink.append(decoder);
                                    new_sink.pause(); // load only; play explicitly
                                    sink = Some(new_sink);
                                    loaded_source = Some(source);
                                }
                                Err(e) => {
                                    eprintln!("[audio] decode error for {}: {e}", source);
                                    loaded_source = Some(source);
                                }
                            },
                            Err(e) => {
                                eprintln!("[audio] open error for {}: {e}", source);
                                loaded_source = Some(source);
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!("[audio] failed to create sink: {e}");
                        loaded_source = Some(source);
                    }
                }
            }
            AudioCommand::Play => {
                if let Some(s) = sink.as_ref() {
                    s.play();
                }
            }
            AudioCommand::Pause => {
                if let Some(s) = sink.as_ref() {
                    s.pause();
                }
            }
            AudioCommand::Stop => {
                if let Some(s) = sink.take() {
                    s.stop();
                }
            }
            AudioCommand::SetVolume(v) => {
                volume = v.clamp(0.0, 1.0);
                if let Some(s) = sink.as_ref() {
                    s.set_volume(volume);
                }
            }
            AudioCommand::Seek(seconds) => {
                if let Some(s) = sink.as_ref() {
                    // rodio supports try_seek
                    let _ = s.try_seek(Duration::from_secs_f32(seconds.max(0.0)));
                }
            }
            AudioCommand::Status(reply) => {
                let (is_playing, position_seconds) = if let Some(s) = sink.as_ref() {
                    (!s.is_paused() && !s.empty(), s.get_pos().as_secs_f32())
                } else {
                    (false, 0.0)
                };
                let _ = reply.send(AudioStatus {
                    loaded_source: loaded_source.clone(),
                    is_playing,
                    volume,
                    position_seconds,
                });
            }
        }
    }
}
