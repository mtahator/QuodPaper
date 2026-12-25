//! The system's print dialog, through `PDFKit`: it shows the pages as they will be printed.

use std::path::Path;

use ep_os::{OsError, Result};
use objc2::{AllocAnyThread, MainThreadMarker};
use objc2_app_kit::{NSApplication, NSPrintInfo};
use objc2_foundation::{NSString, NSURL};
use objc2_pdf_kit::{PDFDocument, PDFPrintScalingMode};

/// Show the print dialog for the PDF at `path`, as a sheet of the window in front; it returns at
/// once, and the person prints or cancels. On the main thread, as everything of the interface.
///
/// # Errors
/// The file is no PDF, or there is no window.
#[allow(unsafe_code)]
pub fn print(path: &Path) -> Result<()> {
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
