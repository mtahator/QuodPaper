//! What the window needs of one system only. A file for each system, with the same functions; the
//! rest of the host is the same on all three (ADR-002). The ports of the engines are picked in
//! `ep_app::system`.

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod this;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod this;
#[cfg(windows)]
#[path = "windows.rs"]
mod this;

pub use this::{configure, menu, on_event, without_console};
