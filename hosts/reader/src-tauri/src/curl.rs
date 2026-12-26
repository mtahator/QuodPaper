//! The system's `curl`, the one tool the app downloads with (model files, a PDF from an address).
//!
//! It ships with Windows 10 and later; the `.deb` declares it; an `AppImage` cannot, so a system
//! without it is told how to get it (docs/design/install-2026-12-22.md §1).

use std::io::{Error, ErrorKind, Read};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::Arc;
use std::time::Instant;

use ep_bus::Bus;
use ep_inference::{RequestPurpose, report_request};
use parking_lot::Mutex;

/// What the tool is called on this system.
const PROGRAM: &str = if cfg!(windows) { "curl.exe" } else { "curl" };

/// `curl` with what every download asks of it, allowed to use `protocols` (`=https`), with no
/// window and nothing to read from. Only [`start`] uses it, so every download is in the network log.
fn command(protocols: &str) -> Command {
    let mut cmd = Command::new(PROGRAM);
    cmd.args([
        "--location",
        "--fail",
        "--silent",
        "--show-error",
        "--proto",
        protocols,
        "--max-redirs",
        "10",
        "--user-agent",
        "QuodPaper",
        "--write-out",
        "\n%{http_code}",
    ])
    .stdin(Stdio::null());
    crate::system::without_console(&mut cmd);
    cmd
}

/// Lets a download be ended from elsewhere.
#[derive(Clone)]
pub struct Handle(Arc<Mutex<Child>>);

impl Handle {
    /// End it now; what it wrote stays.
    pub fn kill(&self) {
        let _ = self.0.lock().kill();
    }
}

/// A download under way.
pub struct Started {
    child: Arc<Mutex<Child>>,
    bus: Arc<Bus>,
    purpose: RequestPurpose,
    url: String,
    at: Instant,
}

/// Ask for `url` with `curl` for this `purpose`, over `protocols` (`=https`) and with what `with` adds. Its last line
/// of output is the HTTP status.
pub fn start(
    bus: Arc<Bus>,
    purpose: RequestPurpose,
    protocols: &str,
    url: &str,
    with: impl FnOnce(&mut Command),
) -> Result<Started, String> {
    let mut cmd = command(protocols);
    with(&mut cmd);
    let child = cmd
        .arg(url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| not_started(&e))?;
    Ok(Started {
        child: Arc::new(Mutex::new(child)),
        bus,
        purpose,
        url: url.to_string(),
        at: Instant::now(),
    })
}

impl Started {
    /// Whether it has ended.
    pub fn ended(&mut self) -> Result<bool, String> {
        let ended = self.child.lock().try_wait();
        Ok(ended.map_err(|e| e.to_string())?.is_some())
    }

    /// To end it from elsewhere.
    pub fn handle(&self) -> Handle {
        Handle(self.child.clone())
    }

    /// Wait for its end and tell the network log.
    pub fn finish(self) -> Result<Output, String> {
        // Its pipes are read without holding the child, so that it can still be ended meanwhile.
        let (stdout, stderr) = {
            let mut c = self.child.lock();
            (c.stdout.take(), c.stderr.take())
        };
        let mut out = Output {
            status: ExitStatus::default(),
            stdout: Vec::new(),
            stderr: Vec::new(),
        };
        if let Some(mut p) = stdout {
            p.read_to_end(&mut out.stdout).map_err(|e| e.to_string())?;
        }
        if let Some(mut p) = stderr {
            p.read_to_end(&mut out.stderr).map_err(|e| e.to_string())?;
        }
        out.status = self.child.lock().wait().map_err(|e| e.to_string())?;
        report_request(
            &self.bus,
            self.purpose,
            &self.url,
            status(&out.stdout),
            u32::try_from(self.at.elapsed().as_millis()).unwrap_or(u32::MAX),
        );
        Ok(out)
    }
}

/// The HTTP status `curl` ends its output with (0: no answer).
pub fn status(stdout: &[u8]) -> u16 {
    String::from_utf8_lossy(stdout)
        .lines()
        .next_back()
        .and_then(|l| l.trim().parse().ok())
        .unwrap_or(0)
}

/// Why it failed, in its own words.
pub fn why(out: &Output) -> String {
    let msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if msg.is_empty() {
        "the download failed".into()
    } else {
        msg
    }
}

/// Why it did not start, in words a person can act on.
fn not_started(e: &Error) -> String {
    if e.kind() == ErrorKind::NotFound {
        "curl is needed for downloads and is not installed. Install it (on Debian or Ubuntu: \
         sudo apt install curl) and try again."
            .into()
    } else {
        format!("the download tool could not start: {e}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downloads_use_this_system_s_curl() {
        let c = command("=https");
        let program = std::path::Path::new(c.get_program());
        assert_eq!(program.extension().is_some(), cfg!(windows), "{program:?}");
        assert!(c.get_args().any(|a| a == "=https"));
    }

    #[test]
    fn the_status_is_the_last_line() {
        assert_eq!(
            status(b"HTTP/2 200\r\ncontent-length: 12\r\n\r\n\n200"),
            200
        );
        assert_eq!(status(b"\n404"), 404);
        assert_eq!(status(b"\n000"), 0);
        assert_eq!(status(b""), 0);
    }

    #[test]
    fn a_download_that_fails_is_reported_too() {
        let bus = Arc::new(Bus::default());
        let mut sub = bus.events().subscribe("network.request");
        // Nothing listens at this address of this computer.
        let url = "http://127.0.0.1:9/a.pdf?key=secret";
        let Ok(d) = start(bus.clone(), RequestPurpose::Download, "=http", url, |_| {}) else {
            return; // no curl here
        };
        let out = d.finish().unwrap();
        assert!(!out.status.success() && !why(&out).is_empty());
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let ep_bus::Recv::Event(e) = rt.block_on(sub.recv()) else {
            panic!("no event")
        };
        assert_eq!(e.data["url"], "http://127.0.0.1:9/a.pdf");
        assert_eq!(
            (&e.data["purpose"], &e.data["status"]),
            (&"download".into(), &0.into())
        );
    }

    #[test]
    fn a_download_can_be_ended_from_elsewhere() {
        // An address that accepts and never answers.
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/m.gguf", silent.local_addr().unwrap());
        let Ok(mut d) = start(
            Arc::new(Bus::default()),
            RequestPurpose::Download,
            "=http",
            &url,
            |_| {},
        ) else {
            return; // no curl here
        };
        assert!(!d.ended().unwrap());
        d.handle().kill();
        assert!(!d.finish().unwrap().status.success());
    }

    #[test]
    fn a_missing_curl_says_how_to_get_it() {
        let e = Command::new("no-such-program-quodpaper")
            .spawn()
            .map(|_| ())
            .unwrap_err();
        assert!(not_started(&e).contains("apt install curl"));
        let other = Error::from(ErrorKind::PermissionDenied);
        assert!(not_started(&other).contains("could not start"));
    }
}
