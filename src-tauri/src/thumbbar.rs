//! Previous, play/pause and next buttons under Vira's preview when you hover its taskbar icon (Windows only).

#[cfg(windows)]
mod imp {
    use std::sync::OnceLock;
    use tauri::{AppHandle, Emitter, Manager};
    use windows::core::w;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::{
        DefSubclassProc, ITaskbarList3, SetWindowSubclass, TaskbarList, THBF_ENABLED, THBN_CLICKED, THB_FLAGS, THB_ICON,
        THB_TOOLTIP, THUMBBUTTON, THUMBBUTTONMASK,
    };
    use windows::Win32::UI::WindowsAndMessaging::{CreateIconFromResourceEx, RegisterWindowMessageW, HICON, LR_DEFAULTCOLOR, WM_COMMAND};

    const PREV: u32 = 1;
    const TOGGLE: u32 = 2;
    const NEXT: u32 = 3;

    struct State {
        app: AppHandle,
        hwnd: isize,
        created_msg: u32,
        icons: [isize; 4], // prev, play, pause, next
    }
    static STATE: OnceLock<State> = OnceLock::new();
    static PLAYING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    fn icon(png: &[u8]) -> isize {
        unsafe { CreateIconFromResourceEx(png, true, 0x0003_0000, 32, 32, LR_DEFAULTCOLOR).map(|h| h.0 as isize).unwrap_or(0) }
    }

    fn tip(text: &str) -> [u16; 260] {
        let mut out = [0u16; 260];
        for (i, c) in text.encode_utf16().take(259).enumerate() {
            out[i] = c;
        }
        out
    }

    fn buttons(s: &State, playing: bool) -> [THUMBBUTTON; 3] {
        let make = |id: u32, icon: isize, text: &str| THUMBBUTTON {
            dwMask: THUMBBUTTONMASK(THB_ICON.0 | THB_TOOLTIP.0 | THB_FLAGS.0),
            iId: id,
            iBitmap: 0,
            hIcon: HICON(icon as _),
            szTip: tip(text),
            dwFlags: THBF_ENABLED,
        };
        [
            make(PREV, s.icons[0], "Previous"),
            if playing { make(TOGGLE, s.icons[2], "Pause") } else { make(TOGGLE, s.icons[1], "Play") },
            make(NEXT, s.icons[3], "Next"),
        ]
    }

    fn taskbar() -> Option<ITaskbarList3> {
        unsafe {
            let list: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER).ok()?;
            list.HrInit().ok()?;
            Some(list)
        }
    }

    fn add_buttons() {
        let Some(s) = STATE.get() else { return };
        if let Some(list) = taskbar() {
            let b = buttons(s, PLAYING.load(std::sync::atomic::Ordering::Relaxed));
            unsafe {
                let _ = list.ThumbBarAddButtons(HWND(s.hwnd as _), &b);
            }
        }
    }

    pub fn set_playing(playing: bool) {
        PLAYING.store(playing, std::sync::atomic::Ordering::Relaxed);
        let Some(s) = STATE.get() else { return };
        // The taskbar is COM, which wants the window's own (main) thread.
        let _ = s.app.run_on_main_thread(move || {
            let Some(s) = STATE.get() else { return };
            if let Some(list) = taskbar() {
                let b = buttons(s, playing);
                unsafe {
                    let _ = list.ThumbBarUpdateButtons(HWND(s.hwnd as _), &b[1..2]);
                }
            }
        });
    }

    unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, _id: usize, _data: usize) -> LRESULT {
        if let Some(s) = STATE.get() {
            if msg == s.created_msg {
                // Explorer restarted, or the taskbar button was just made: the buttons go back on.
                add_buttons();
            } else if msg == WM_COMMAND && ((wparam.0 >> 16) & 0xffff) as u32 == THBN_CLICKED {
                let action = match (wparam.0 & 0xffff) as u32 {
                    PREV => "prev",
                    TOGGLE => "toggle",
                    NEXT => "next",
                    _ => "",
                };
                if !action.is_empty() {
                    let _ = s.app.emit_to("main", "thumb-button", action);
                    return LRESULT(0);
                }
            }
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }

    pub fn setup(app: &AppHandle) {
        let Some(win) = app.get_webview_window("main") else { return };
        let Ok(hwnd) = win.hwnd() else { return };
        let state = State {
            app: app.clone(),
            hwnd: hwnd.0 as isize,
            created_msg: unsafe { RegisterWindowMessageW(w!("TaskbarButtonCreated")) },
            icons: [
                icon(include_bytes!("../icons/thumb/prev.png")),
                icon(include_bytes!("../icons/thumb/play.png")),
                icon(include_bytes!("../icons/thumb/pause.png")),
                icon(include_bytes!("../icons/thumb/next.png")),
            ],
        };
        if STATE.set(state).is_err() {
            return;
        }
        unsafe {
            let _ = SetWindowSubclass(HWND(hwnd.0 as _), Some(proc), 0x56495241, 0);
        }
        // In case the taskbar button already exists.
        add_buttons();
    }
}

#[cfg(windows)]
pub use imp::setup;

#[cfg(not(windows))]
pub fn setup(_app: &tauri::AppHandle) {}

/// The app says whether it's playing, so the middle button shows play or pause.
#[tauri::command]
pub fn set_thumb_playing(playing: bool) {
    #[cfg(windows)]
    imp::set_playing(playing);
    #[cfg(not(windows))]
    let _ = playing;
}
