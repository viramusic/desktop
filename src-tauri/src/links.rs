//! `vira://` links. The page checks the link itself; this only hands it over.

use std::sync::Mutex;
use tauri::{App, AppHandle, Emitter, Url};
use tauri_plugin_deep_link::DeepLinkExt;

/// Kept until the page asks, because a link can start the app or arrive before sign-in.
static PENDING: Mutex<Option<String>> = Mutex::new(None);

fn receive(app: &AppHandle, urls: Vec<Url>) {
    let Some(url) = urls.into_iter().find(|u| u.scheme() == "vira") else { return };
    if let Ok(mut pending) = PENDING.lock() {
        *pending = Some(url.to_string());
    }
    let _ = crate::overlay::show_main(app);
    let _ = app.emit_to("main", "open-link", ());
}

pub fn setup(app: &App) {
    // The installer registers vira:// for installed copies.
    #[cfg(debug_assertions)]
    let _ = app.deep_link().register_all();

    if let Ok(Some(urls)) = app.deep_link().get_current() {
        receive(app.handle(), urls);
    }
    let handle = app.handle().clone();
    app.deep_link().on_open_url(move |event| receive(&handle, event.urls()));
}

#[tauri::command]
pub fn take_link() -> Option<String> {
    PENDING.lock().ok()?.take()
}
