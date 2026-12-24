//! macOS adapters of the `ep-os` ports (docs/design/macos-2026-12-24.md §4).
//!
//! This is a boundary crate: each `unsafe` block is allowed one item at a time and carries a
//! `SAFETY:` comment. The rules (where folders are, what the system's tools say) are plain functions,
//! tested on every system; what talks to the system is built for macOS only.
#![deny(missing_docs)]

mod dirs;
#[cfg(all(target_os = "macos", feature = "test-input"))]
pub mod input;
#[cfg(target_os = "macos")]
mod keychain;
mod machine;
#[cfg(target_os = "macos")]
mod print;
mod shell;

pub use dirs::{MacDirs, mac_dirs};
#[cfg(target_os = "macos")]
pub use ep_os_unix::GroupSpawner;
#[cfg(target_os = "macos")]
pub use keychain::Keychain;
pub use machine::{MacMachine, battery_low, memory_free};
#[cfg(target_os = "macos")]
pub use print::print;
pub use shell::MacShell;
