//! While Vira is minimized, stops drawing its page and gives memory back to Windows. The music plays on.

#[cfg(windows)]
pub fn set_resting(window: &tauri::Window, resting: bool) {
    use std::sync::atomic::{AtomicBool, Ordering};
    use tauri::Manager;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows_core::Interface;

    // Resizing asks many times a second; only a change matters.
    static RESTING: AtomicBool = AtomicBool::new(false);
    if RESTING.swap(resting, Ordering::Relaxed) == resting {
        return;
    }
    let Some(webview) = window.app_handle().get_webview_window(window.label()) else { return };
    let _ = webview.with_webview(move |view| unsafe {
        let controller = view.controller();
        let _ = controller.SetIsVisible(!resting);
        // Older WebView2 versions don't have this, and just keep their memory.
        if let Ok(page) = controller.CoreWebView2().and_then(|p| p.cast::<ICoreWebView2_19>()) {
            let _ = page.SetMemoryUsageTargetLevel(if resting {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
            } else {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
            });
        }
    });
}

#[cfg(not(windows))]
pub fn set_resting(_window: &tauri::Window, _resting: bool) {}
