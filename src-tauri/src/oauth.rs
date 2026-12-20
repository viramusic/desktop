//! Google and Discord sign-in through the user's own browser.
//!
//! The app listens on a random local port. When the user has signed in, the API
//! sends the browser there with a one-time code, which the app trades for a session.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{Manager, Url};

const TIMEOUT: Duration = Duration::from_secs(10 * 60);
const ALLOWED_HOSTS: [&str; 2] = ["accounts.google.com", "discord.com"];

static PENDING: Mutex<Option<(TcpListener, String)>> = Mutex::new(None);
/// Goes up whenever a sign-in starts or is cancelled, which stops the one before it.
static ATTEMPT: AtomicU64 = AtomicU64::new(0);

/// Start listening. `nonce` is a secret path, so other pages can't answer in the API's place.
#[tauri::command]
pub fn oauth_listen(nonce: String) -> Result<String, String> {
    if nonce.len() < 32 || nonce.len() > 64 || !nonce.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err("Invalid sign-in request".into());
    }
    let fail = |e: std::io::Error| format!("Could not start the sign-in: {e}");
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(fail)?;
    listener.set_nonblocking(true).map_err(fail)?;
    let port = listener.local_addr().map_err(fail)?.port();
    ATTEMPT.fetch_add(1, Ordering::SeqCst);
    *PENDING.lock().map_err(|e| e.to_string())? = Some((listener, nonce.clone()));
    Ok(format!("http://127.0.0.1:{port}/{nonce}"))
}

/// Open the sign-in page in the default browser and wait for the one-time code.
#[tauri::command]
pub async fn oauth_wait(app: tauri::AppHandle, url: String) -> Result<String, String> {
    let parsed = Url::parse(&url).map_err(|_| "Invalid sign-in address".to_string())?;
    if parsed.scheme() != "https" || !parsed.host_str().is_some_and(|h| ALLOWED_HOSTS.contains(&h)) {
        return Err("Invalid sign-in address".into());
    }
    let (listener, nonce) = PENDING
        .lock()
        .map_err(|e| e.to_string())?
        .take()
        .ok_or("Sign-in was not started")?;
    let attempt = ATTEMPT.load(Ordering::SeqCst);
    open::that_detached(parsed.as_str()).map_err(|e| format!("Could not open your browser: {e}"))?;

    let result = tauri::async_runtime::spawn_blocking(move || wait_for_code(&listener, &nonce, attempt))
        .await
        .map_err(|e| e.to_string())?;
    if result.is_ok() {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    }
    result
}

#[tauri::command]
pub fn oauth_cancel() {
    ATTEMPT.fetch_add(1, Ordering::SeqCst);
    if let Ok(mut pending) = PENDING.lock() {
        *pending = None;
    }
}

fn wait_for_code(listener: &TcpListener, nonce: &str, attempt: u64) -> Result<String, String> {
    let started = Instant::now();
    loop {
        if ATTEMPT.load(Ordering::SeqCst) != attempt {
            return Err("cancelled".into());
        }
        if started.elapsed() > TIMEOUT {
            return Err("Sign-in took too long. Try again.".into());
        }
        match listener.accept() {
            Ok((stream, _)) => {
                if let Some(result) = answer(stream, nonce) {
                    return result;
                }
            }
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

/// Reply to one browser request. `None` means it wasn't the sign-in result.
fn answer(mut stream: TcpStream, nonce: &str) -> Option<Result<String, String>> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut request = Vec::new();
    let mut chunk = [0u8; 2048];
    while request.len() < 16 * 1024 && !request.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut chunk) {
            Ok(n) if n > 0 => request.extend_from_slice(&chunk[..n]),
            _ => break,
        }
    }
    let request = String::from_utf8_lossy(&request);
    let path = request.strip_prefix("GET ")?.split_whitespace().next()?;
    let url = Url::parse(&format!("http://127.0.0.1{path}")).ok()?;
    let param = |name: &str| url.query_pairs().find(|(k, _)| k == name).map(|(_, v)| v.into_owned());
    let result = if url.path().trim_start_matches('/') != nonce {
        None
    } else if let Some(code) = param("code") {
        Some(Ok(code))
    } else {
        param("error").map(Err)
    };

    let (status, title, text) = match &result {
        Some(Ok(_)) => ("200 OK", "You're all set", "You can close this tab and go back to Vira."),
        Some(Err(_)) => ("200 OK", "Sign-in didn't finish", "Close this tab and try again in Vira."),
        None => ("404 Not Found", "Nothing here", "You can close this tab."),
    };
    let body = format!(
        "<!doctype html><html lang=en><meta charset=utf-8><meta name=viewport content=\"width=device-width\"><title>Vira</title>\
         <style>body{{margin:0;min-height:100vh;display:grid;place-content:center;text-align:center;background:#e4e4e6;color:#17171a;font:16px system-ui,sans-serif}}\
         h1{{margin:0 0 8px;font-size:28px}}p{{margin:0;color:#6c6c75}}</style><h1>{title}</h1><p>{text}</p></html>"
    );
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(address: &str, path: &str) -> String {
        let mut s = TcpStream::connect(address).unwrap();
        write!(s, "GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    // One test, because the attempts share state.
    #[test]
    fn receives_code_error_and_cancel() {
        let nonce = "a".repeat(32);
        let start = || {
            let redirect = oauth_listen(nonce.clone()).unwrap();
            let address = Url::parse(&redirect).unwrap().port().map(|p| format!("127.0.0.1:{p}")).unwrap();
            let (listener, n) = PENDING.lock().unwrap().take().unwrap();
            let attempt = ATTEMPT.load(Ordering::SeqCst);
            (address, std::thread::spawn(move || wait_for_code(&listener, &n, attempt)))
        };

        let (address, waiting) = start();
        assert!(get(&address, "/favicon.ico").starts_with("HTTP/1.1 404"));
        assert!(get(&address, "/wrong?code=stolen").starts_with("HTTP/1.1 404"));
        assert!(get(&address, &format!("/{nonce}?code=abc123")).contains("You're all set"));
        assert_eq!(waiting.join().unwrap(), Ok("abc123".to_string()));

        let (address, waiting) = start();
        get(&address, &format!("/{nonce}?error=access%20denied"));
        assert_eq!(waiting.join().unwrap(), Err("access denied".to_string()));

        let (_, waiting) = start();
        oauth_cancel();
        assert_eq!(waiting.join().unwrap(), Err("cancelled".to_string()));

        assert!(oauth_listen("short".into()).is_err());
    }
}
