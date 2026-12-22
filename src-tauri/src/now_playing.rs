//! The song in Windows' own media controls, and the keyboard's media keys. The browser engine does this by itself
//! when it plays the music, so this is only for the player written in Rust.

use serde::Deserialize;

#[derive(Deserialize)]
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Song {
    title: String,
    artist: String,
    cover: String,
    duration: f64,
    position: f64,
    playing: bool,
}

#[tauri::command]
pub fn set_now_playing(app: tauri::AppHandle, song: Option<Song>) -> Result<(), String> {
    #[cfg(windows)]
    imp::set(&app, song).map_err(|e| e.to_string())?;
    #[cfg(not(windows))]
    let _ = (app, song);
    Ok(())
}

#[cfg(windows)]
mod imp {
    use super::Song;
    use std::sync::Mutex;
    use tauri::{AppHandle, Emitter, Manager};
    use windows::core::{factory, Result, HSTRING};
    use windows::Foundation::{TimeSpan, TypedEventHandler, Uri};
    use windows::Media::{
        MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls as Controls, SystemMediaTransportControlsButton as Button,
        SystemMediaTransportControlsTimelineProperties as Timeline,
    };
    use windows::Storage::Streams::RandomAccessStreamReference;
    use windows::Win32::Foundation::{E_FAIL, HWND};
    use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;

    /// The controls, and the song they show.
    static SHOWN: Mutex<Option<(Controls, String)>> = Mutex::new(None);

    fn span(seconds: f64) -> TimeSpan {
        TimeSpan { Duration: (seconds.max(0.0) * 10_000_000.0) as i64 }
    }

    fn controls(app: &AppHandle) -> Result<Controls> {
        let window = app.get_webview_window("main").and_then(|w| w.hwnd().ok()).ok_or(E_FAIL)?;
        let interop = factory::<Controls, ISystemMediaTransportControlsInterop>()?;
        let controls: Controls = unsafe { interop.GetForWindow(HWND(window.0 as _))? };
        controls.SetIsPlayEnabled(true)?;
        controls.SetIsPauseEnabled(true)?;
        controls.SetIsNextEnabled(true)?;
        controls.SetIsPreviousEnabled(true)?;
        let to = app.clone();
        controls.ButtonPressed(&TypedEventHandler::new(move |_, event: windows::core::Ref<windows::Media::SystemMediaTransportControlsButtonPressedEventArgs>| {
            let button = match event.ok()?.Button()? {
                Button::Play => "play",
                Button::Pause => "pause",
                Button::Next => "next",
                Button::Previous => "prev",
                _ => return Ok(()),
            };
            let _ = to.emit_to("main", "thumb-button", button);
            Ok(())
        }))?;
        let to = app.clone();
        controls.PlaybackPositionChangeRequested(&TypedEventHandler::new(move |_, event: windows::core::Ref<windows::Media::PlaybackPositionChangeRequestedEventArgs>| {
            let at = event.ok()?.RequestedPlaybackPosition()?.Duration as f64 / 10_000_000.0;
            let _ = to.emit_to("main", "thumb-button", format!("seek:{at}"));
            Ok(())
        }))?;
        Ok(controls)
    }

    pub fn set(app: &AppHandle, song: Option<Song>) -> Result<()> {
        let mut shown = SHOWN.lock().unwrap();
        let Some(song) = song else {
            if let Some((controls, name)) = shown.as_mut() {
                name.clear();
                controls.SetIsEnabled(false)?;
            }
            return Ok(());
        };
        if shown.is_none() {
            *shown = Some((controls(app)?, String::new()));
        }
        let (controls, name) = shown.as_mut().ok_or(E_FAIL)?;
        controls.SetIsEnabled(true)?;
        controls.SetPlaybackStatus(if song.playing { MediaPlaybackStatus::Playing } else { MediaPlaybackStatus::Paused })?;
        let new = format!("{}\n{}\n{}", song.title, song.artist, song.cover);
        if *name != new {
            let display = controls.DisplayUpdater()?;
            display.ClearAll()?;
            display.SetType(MediaPlaybackType::Music)?;
            let about = display.MusicProperties()?;
            about.SetTitle(&HSTRING::from(&song.title))?;
            about.SetArtist(&HSTRING::from(&song.artist))?;
            // A cover that can't be used is no reason to show nothing.
            if let Ok(cover) = Uri::CreateUri(&HSTRING::from(&song.cover)).and_then(|uri| RandomAccessStreamReference::CreateFromUri(&uri)) {
                display.SetThumbnail(&cover)?;
            }
            display.Update()?;
            *name = new;
        }
        let timeline = Timeline::new()?;
        timeline.SetStartTime(span(0.0))?;
        timeline.SetMinSeekTime(span(0.0))?;
        timeline.SetPosition(span(song.position.min(song.duration)))?;
        timeline.SetMaxSeekTime(span(song.duration))?;
        timeline.SetEndTime(span(song.duration))?;
        controls.UpdateTimelineProperties(&timeline)
    }
}
