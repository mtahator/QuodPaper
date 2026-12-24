//! What the end-to-end suites talk to where the web view has no `DevTools` protocol (macOS, `WebKit`).
//! Only in a build with the feature `test-port`, and there only with `EP_TEST_PORT`; a released app
//! has none of this.
//!
//! One JSON object for each request to `http://127.0.0.1:<port>/`: `{"eval": "<script>"}` answers its
//! value as JSON, `{"mouse": …}` and `{"key": …}` go to the window (`ep_app::system::test_input`),
//! `{"size": [width, height]}` gives the page that size, also on a smaller screen.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::time::Duration;

use serde_json::Value;
use tauri::Manager;

/// Listen when the run asks for it.
pub fn start(app: &tauri::AppHandle) -> anyhow::Result<()> {
    let Ok(port) = std::env::var("EP_TEST_PORT") else {
        return Ok(());
    };
    let listener = TcpListener::bind(("127.0.0.1", port.parse()?))?;
    let app = app.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let app = app.clone();
            std::thread::spawn(move || answer(&app, stream));
        }
    });
    Ok(())
}

fn answer(app: &tauri::AppHandle, mut stream: TcpStream) -> Option<()> {
    let body = body(&stream)?;
    let (status, said) = match serde_json::from_slice(&body)
        .map_err(anyhow::Error::from)
        .and_then(|asked| handle(app, asked))
    {
        Ok(said) => ("200 OK", said),
        Err(e) => ("500 Internal Server Error", e.to_string()),
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{said}",
        said.len()
    )
    .ok()
}

fn body(stream: &TcpStream) -> Option<Vec<u8>> {
    let mut reader = BufReader::new(stream);
    let mut length = 0;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        let line = line.trim().to_ascii_lowercase();
        if line.is_empty() {
            break;
        }
        if let Some(n) = line.strip_prefix("content-length:") {
            length = n.trim().parse().ok()?;
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    Some(body)
}

fn handle(app: &tauri::AppHandle, asked: Value) -> anyhow::Result<String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| anyhow::anyhow!("no window"))?;
    if let (Some(w), Some(h)) = (asked["size"][0].as_f64(), asked["size"][1].as_f64()) {
        window.set_size(tauri::LogicalSize::new(w, h))?;
        return Ok("null".into());
    }
    if let Some(script) = asked["eval"].as_str() {
        let (tell, told) = mpsc::channel();
        window.eval_with_callback(script, move |said| {
            let _ = tell.send(said);
        })?;
        return Ok(told.recv_timeout(Duration::from_secs(20))?);
    }
    let (tell, told) = mpsc::channel();
    app.run_on_main_thread(move || {
        let _ = tell.send(ep_app::system::test_input(&asked));
    })?;
    told.recv_timeout(Duration::from_secs(20))??;
    Ok("null".into())
}
