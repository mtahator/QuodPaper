//! Hand things to the desktop: `xdg-open` for files and addresses, `lp` to print.

use std::ffi::OsStr;
use std::path::Path;
use std::process::{Command, Stdio};

use ep_os::{OsError, Result, ShellOpen, is_safe_url};

/// The desktop's opener.
#[derive(Clone, Copy, Debug, Default)]
pub struct XdgShell;

fn run(program: &str, arg: &OsStr) -> Result<()> {
    Command::new(program)
        .arg(arg)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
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

const OPENER: &str = "xdg-open";

impl ShellOpen for XdgShell {
    fn open_path(&self, path: &Path) -> Result<()> {
        exists(path)?;
        run(OPENER, path.as_os_str())
    }
    /// Freedesktop has no standard "select this file"; its folder is opened.
    fn reveal(&self, path: &Path) -> Result<()> {
        exists(path)?;
        run(OPENER, path.parent().unwrap_or(path).as_os_str())
    }
    fn open_url(&self, url: &str) -> Result<()> {
        if !is_safe_url(url) {
            return Err(OsError::Unsupported("only http, https and mailto links"));
        }
        run(OPENER, OsStr::new(url.trim()))
    }
    fn print(&self, path: &Path) -> Result<()> {
        exists(path)?;
        run("lp", path.as_os_str())
    }
}
