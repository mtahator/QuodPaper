//! The desktop's print dialog (GTK), which hands the PDF itself to the printer: CUPS takes PDF, so
//! nothing is drawn as a picture. GTK has this dialog on Unix only and the `gtk` crate leaves it out,
//! so its few functions are declared here.

use std::ffi::{CString, c_char, c_int, c_uint, c_void};
use std::path::{Path, PathBuf};

use gtk::ffi::{GtkDialog, GtkPageSetup, GtkPrintSettings, GtkWidget, GtkWindow};
use gtk::glib;
use gtk::glib::translate::{ToGlibPtr, from_glib_full, from_glib_none};
use gtk::prelude::*;

use ep_os::ShellOpen;

use crate::XdgShell;

/// `GTK_PRINT_CAPABILITY_GENERATE_PDF` (printers that take no PDF are left out) and
/// `GTK_PRINT_CAPABILITY_PREVIEW` (the dialog has a Preview button).
const CAN: c_uint = 1 << 5 | 1 << 7;

#[allow(unsafe_code)]
#[link(name = "gtk-3")]
unsafe extern "C" {
    fn gtk_print_unix_dialog_new(title: *const c_char, parent: *mut GtkWindow) -> *mut GtkWidget;
    fn gtk_print_unix_dialog_set_manual_capabilities(dialog: *mut GtkWidget, can: c_uint);
    fn gtk_print_unix_dialog_get_selected_printer(dialog: *mut GtkWidget) -> *mut c_void;
    fn gtk_print_unix_dialog_get_settings(dialog: *mut GtkWidget) -> *mut GtkPrintSettings;
    fn gtk_print_unix_dialog_get_page_setup(dialog: *mut GtkWidget) -> *mut GtkPageSetup;
    fn gtk_print_job_new(
        title: *const c_char,
        printer: *mut c_void,
        settings: *mut GtkPrintSettings,
        setup: *mut GtkPageSetup,
    ) -> *mut glib::gobject_ffi::GObject;
    fn gtk_print_job_set_source_file(
        job: *mut glib::gobject_ffi::GObject,
        file: *const c_char,
        error: *mut *mut glib::ffi::GError,
    ) -> c_int;
    fn gtk_print_job_send(
        job: *mut glib::gobject_ffi::GObject,
        done: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *const glib::ffi::GError)>,
        data: *mut c_void,
        free: Option<unsafe extern "C" fn(*mut c_void)>,
    );
}

/// Show the print dialog over `parent` for the PDF at `path`; it returns at once, and the person
/// prints or cancels. The dialog shows no pages itself: its Preview button opens the PDF in the usual
/// PDF app. `choose` makes a PDF of the pages (from 1) the person picks in the dialog;
/// `failed` hears why nothing was printed. On the main thread, as everything of the interface.
///
/// # Errors
/// The path or the title cannot be given to GTK.
#[allow(unsafe_code)]
pub fn print(
    parent: &gtk::Window,
    path: &Path,
    title: &str,
    choose: impl Fn(&[u32]) -> Result<PathBuf, String> + 'static,
    failed: impl Fn(String) + 'static,
) -> Result<(), String> {
    let path = path.to_path_buf();
    let name = CString::new(title.replace('\0', "")).map_err(|e| e.to_string())?;
    let parent_ptr: *mut GtkWindow = parent.to_glib_none().0;
    // SAFETY: GTK runs (the app has a window), this is its thread, and both pointers are valid. The
    // toolkit owns the new window until it is destroyed below.
    let dialog: gtk::Dialog = unsafe {
        let raw = gtk_print_unix_dialog_new(name.as_ptr(), parent_ptr);
        gtk_print_unix_dialog_set_manual_capabilities(raw, CAN);
        from_glib_none(raw.cast::<GtkDialog>())
    };
    dialog.set_modal(true);
    dialog.connect_response(move |dialog, answer| {
        if answer == gtk::ResponseType::Apply {
            if let Err(e) = XdgShell.open_path(&path) {
                failed(e.to_string());
            }
            return;
        }
        if answer == gtk::ResponseType::Ok
            && let Err(e) = send(dialog, &name, &path, &choose)
        {
            failed(e);
        }
        // SAFETY: nothing keeps the dialog after its answer.
        unsafe { dialog.destroy() };
    });
    dialog.show();
    Ok(())
}

#[allow(unsafe_code)]
fn send(
    dialog: &gtk::Dialog,
    name: &CString,
    path: &Path,
    choose: &impl Fn(&[u32]) -> Result<PathBuf, String>,
) -> Result<(), String> {
    let raw: *mut GtkDialog = dialog.to_glib_none().0;
    let raw = raw.cast::<GtkWidget>();
    // SAFETY: `raw` is the living print dialog; its settings are given to us, the printer and the
    // page setup stay the dialog's.
    let (settings, printer, setup) = unsafe {
        let settings: gtk::PrintSettings = from_glib_full(gtk_print_unix_dialog_get_settings(raw));
        (
            settings,
            gtk_print_unix_dialog_get_selected_printer(raw),
            gtk_print_unix_dialog_get_page_setup(raw),
        )
    };
    if printer.is_null() {
        return Err("no printer is chosen".into());
    }
    // The dialog leaves picking the pages to the app.
    let path = if settings.print_pages() == gtk::PrintPages::Ranges {
        let ranges = settings.page_ranges();
        settings.set_print_pages(gtk::PrintPages::All);
        choose(&pages_of(ranges.iter().map(|r| (r.start(), r.end()))))?
    } else {
        path.to_path_buf()
    };
    let file = CString::new(path.to_string_lossy().into_owned()).map_err(|e| e.to_string())?;
    // SAFETY: every pointer is valid during the calls; the job keeps itself until it is sent, and our
    // own reference is dropped with `job`.
    unsafe {
        let settings: *mut GtkPrintSettings = settings.to_glib_none().0;
        let job = gtk_print_job_new(name.as_ptr(), printer, settings, setup);
        let owned: glib::Object = from_glib_full(job);
        let mut error = std::ptr::null_mut();
        if gtk_print_job_set_source_file(job, file.as_ptr(), &raw mut error) == 0 {
            return Err(if error.is_null() {
                "the PDF cannot be printed".into()
            } else {
                let e: glib::Error = from_glib_full(error);
                e.to_string()
            });
        }
        gtk_print_job_send(job, None, std::ptr::null_mut(), None);
        drop(owned);
    }
    Ok(())
}

/// The dialog's ranges (from 0) as pages (from 1), each once.
fn pages_of(ranges: impl Iterator<Item = (i32, i32)>) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::new();
    for (a, b) in ranges {
        for p in a.max(0)..=b.min(100_000) {
            let page = p.unsigned_abs() + 1;
            if !out.contains(&page) {
                out.push(page);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::pages_of;

    #[test]
    fn the_dialogs_ranges_are_pages() {
        assert_eq!(pages_of([(0, 1), (4, 4), (1, 2)].into_iter()), [1, 2, 5, 3]);
        assert_eq!(pages_of([(3, 2)].into_iter()), [] as [u32; 0]);
    }
}
