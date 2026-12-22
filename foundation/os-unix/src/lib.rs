//! Linux (and other Unix) adapters of the `ep-os` ports (plan 2026-12-12 C11).
//!
//! This is a boundary crate: the only crate allowed Unix system calls. Each `unsafe` block is
//! allowed one item at a time and carries a `SAFETY:` comment. The rules (where folders are, how
//! a battery reads) are plain functions, tested on every system; the calls are Unix-only.
#![deny(missing_docs)]

mod dirs;
mod power;
#[cfg(unix)]
mod process;
#[cfg(unix)]
mod secrets;
#[cfg(unix)]
mod shell;

pub use dirs::{XdgDirs, xdg_dirs};
pub use power::{UnixMachine, low_on_power};
#[cfg(unix)]
pub use process::GroupSpawner;
#[cfg(unix)]
pub use secrets::SecretStore;
#[cfg(unix)]
pub use shell::XdgShell;
