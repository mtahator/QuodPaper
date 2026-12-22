//! The system's `curl`, the one tool the app downloads with (model files, a PDF from an address).
//!
//! It ships with Windows 10 and later; the `.deb` declares it; an `AppImage` cannot, so a system
//! without it is told how to get it (docs/design/install-2026-12-22.md §1).

use std::io::{Error, ErrorKind};
use std::process::{Command, Stdio};

/// What the tool is called on this system.
const PROGRAM: &str = if cfg!(windows) { "curl.exe" } else { "curl" };

/// `curl` with what every download asks of it, allowed to use `protocols` (`=https`), with no
/// window and nothing to read from.
pub fn command(protocols: &str) -> Command {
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
    ])
    .stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

/// Why it did not start, in words a person can act on.
pub fn not_started(e: &Error) -> String {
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
