//! Hand things to macOS: `open` for files and addresses.

use std::ffi::OsStr;
use std::path::Path;
use std::process::{Command, Stdio};

use ep_os::{OsError, Result, ShellOpen, is_safe_url};

/// Finder and the apps files open with.
#[derive(Clone, Copy, Debug, Default)]
pub struct MacShell;

/// `open` with these arguments; an error when it says no (it answers at once).
fn open(args: &[&OsStr]) -> Result<()> {
    let done = Command::new("/usr/bin/open")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if done.success() {
        Ok(())
    } else {
        Err(OsError::Io(std::io::Error::other(
            "macOS has no app to open this with",
        )))
    }
}

fn exists(path: &Path) -> Result<()> {
    if path.exists() {
        Ok(())
    } else {
        Err(OsError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("{} does not exist", path.display()),
        )))
    }
}

impl ShellOpen for MacShell {
    fn open_path(&self, path: &Path) -> Result<()> {
        exists(path)?;
        open(&[path.as_os_str()])
    }

    fn reveal(&self, path: &Path) -> Result<()> {
        exists(path)?;
        open(&[OsStr::new("-R"), path.as_os_str()])
    }

    fn open_url(&self, url: &str) -> Result<()> {
        if !is_safe_url(url) {
            return Err(OsError::Unsupported("only http, https and mailto links"));
        }
        open(&[OsStr::new(url.trim())])
    }
}
