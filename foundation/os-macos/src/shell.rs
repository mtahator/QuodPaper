//! Hand things to macOS: `open` for files and addresses, the system's print dialog for a paper.

use std::ffi::OsStr;
use std::path::Path;
use std::process::{Command, Stdio};

use ep_os::{OsError, Result, ShellOpen, is_safe_url};
use objc2::{AllocAnyThread, MainThreadMarker};
use objc2_app_kit::{NSApplication, NSPrintInfo};
use objc2_foundation::{NSString, NSURL};
use objc2_pdf_kit::{PDFDocument, PDFPrintScalingMode};

/// Finder and the system's print dialog.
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

    /// The print dialog, as a sheet of the window in front; it returns at once, and the person prints
    /// or cancels. Must be called on the main thread, as everything of the interface.
    #[allow(unsafe_code)]
    fn print(&self, path: &Path) -> Result<()> {
        exists(path)?;
        let main =
            MainThreadMarker::new().ok_or(OsError::Unsupported("printing from another thread"))?;
        let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
        // SAFETY: `url` is a valid file URL; a file that is no PDF gives none.
        let paper =
            unsafe { PDFDocument::initWithURL(PDFDocument::alloc(), &url) }.ok_or_else(|| {
                OsError::Io(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "the PDF cannot be printed",
                ))
            })?;
        let app = NSApplication::sharedApplication(main);
        let window = app
            .mainWindow()
            .or_else(|| app.windows().firstObject())
            .ok_or(OsError::Unsupported("printing without a window"))?;
        // SAFETY: on the main thread (`main`), with the shared print settings.
        let job = unsafe {
            paper.printOperationForPrintInfo_scalingMode_autoRotate(
                Some(&NSPrintInfo::sharedPrintInfo()),
                PDFPrintScalingMode::PageScaleDownToFit,
                true,
                main,
            )
        }
        .ok_or(OsError::Unsupported("printing this PDF"))?;
        // SAFETY: no delegate and no selector: nothing is called back. The dialog keeps the job, and
        // the job keeps the paper.
        unsafe {
            job.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
                &window,
                None,
                None,
                std::ptr::null_mut(),
            );
        }
        Ok(())
    }
}
