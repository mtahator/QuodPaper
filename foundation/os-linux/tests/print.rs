//! The print dialog on a real screen (CI: `xvfb-run`): "Print to File" stands for a printer. It runs on
//! the main thread, as GTK asks, so it is a program of its own.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines
)]

#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
#[link(name = "gtk-3")]
unsafe extern "C" {
    fn gtk_print_unix_dialog_set_settings(
        dialog: *mut gtk::ffi::GtkDialog,
        settings: *mut gtk::ffi::GtkPrintSettings,
    );
}

#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
fn main() {
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use gtk::glib::translate::ToGlibPtr;
    use gtk::prelude::*;

    /// Let GTK work until `done`, for at most `secs`.
    fn wait(secs: u64, done: impl Fn() -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(secs);
        while !done() {
            if Instant::now() > end {
                return false;
            }
            while gtk::events_pending() {
                gtk::main_iteration();
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        true
    }

    /// The file printed under `dir`, wherever the dialog's default folder is.
    fn printed(dir: &Path) -> Option<Vec<u8>> {
        for e in std::fs::read_dir(dir).ok()?.flatten() {
            let p = e.path();
            if p.is_dir() {
                if let Some(found) = printed(&p) {
                    return Some(found);
                }
            } else if p.extension().is_some_and(|x| x == "pdf") {
                return std::fs::read(p).ok().filter(|b| !b.is_empty());
            }
        }
        None
    }

    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::env::set_current_dir(&home).unwrap();
    // SAFETY: nothing else runs yet.
    unsafe { std::env::set_var("HOME", &home) };
    let (whole, some) = (tmp.path().join("whole.pdf"), tmp.path().join("some.pdf"));
    std::fs::write(&whole, b"%PDF-1.4 the whole paper").unwrap();
    std::fs::write(&some, b"%PDF-1.4 pages two and three").unwrap();

    gtk::init().unwrap();
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.show();
    let dialogs = || -> Vec<gtk::Dialog> {
        gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Dialog>().ok())
            .filter(|d| ObjectExt::type_(d).name() == "GtkPrintUnixDialog")
            .collect()
    };

    for pages in [false, true] {
        let asked: Rc<RefCell<Vec<u32>>> = Rc::default();
        let failed: Rc<RefCell<Option<String>>> = Rc::default();
        let (hear, why, chosen): (_, _, PathBuf) = (asked.clone(), failed.clone(), some.clone());
        ep_os_linux::print(
            &window,
            &whole,
            "A paper",
            move |p| {
                hear.replace(p.to_vec());
                Ok(chosen.clone())
            },
            move |e| {
                why.replace(Some(e));
            },
        )
        .unwrap();
        let dialog = dialogs().pop().expect("the print dialog is there");
        assert!(wait(10, || dialog.is_mapped()), "the dialog shows");
        let settings = gtk::PrintSettings::new();
        settings.set_printer("Print to File");
        if pages {
            settings.set_print_pages(gtk::PrintPages::Ranges);
            settings.set_page_ranges(&[gtk::PageRange::new(1, 2)]);
        }
        // SAFETY: the dialog is a living `GtkPrintUnixDialog`, the settings are valid.
        unsafe {
            gtk_print_unix_dialog_set_settings(dialog.to_glib_none().0, settings.to_glib_none().0);
        }
        wait(1, || false);
        dialog.response(gtk::ResponseType::Ok);
        assert!(wait(10, || dialogs().is_empty()), "the dialog closes");
        let there = wait(20, || printed(&home).is_some() || failed.borrow().is_some());
        assert_eq!(*failed.borrow(), None);
        assert!(there, "something is printed");
        let want = std::fs::read(if pages { &some } else { &whole }).unwrap();
        assert!(
            wait(10, || printed(&home).as_ref() == Some(&want)),
            "the PDF itself is printed"
        );
        assert_eq!(*asked.borrow(), if pages { vec![2, 3] } else { vec![] });
        std::fs::remove_dir_all(&home).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        std::env::set_current_dir(&home).unwrap();
    }

    // Cancelled: nothing is printed.
    ep_os_linux::print(
        &window,
        &whole,
        "A paper",
        |_| Err("asked".into()),
        |e| panic!("{e}"),
    )
    .unwrap();
    let dialog = dialogs().pop().unwrap();
    dialog.response(gtk::ResponseType::Cancel);
    assert!(wait(10, || dialogs().is_empty()));
    wait(1, || false);
    assert!(printed(&home).is_none());
    println!("print dialog: ok");
}

#[cfg(not(target_os = "linux"))]
fn main() {}
