//! Linux adapters of the `ep-os` ports (plan 2026-12-12 C11).
//!
//! The rules (where folders are, how a battery reads) are plain functions, tested on every system;
//! what talks to the system is built for Linux only.
#![deny(missing_docs)]

mod dirs;
#[cfg(target_os = "linux")]
mod keyring;
mod machine;
#[cfg(all(target_os = "linux", feature = "print"))]
mod print;
mod shell;

pub use dirs::{XdgDirs, xdg_dirs};
#[cfg(target_os = "linux")]
pub use ep_os_unix::GroupSpawner;
#[cfg(target_os = "linux")]
pub use keyring::SecretStore;
pub use machine::{LinuxMachine, low_on_power};
#[cfg(all(target_os = "linux", feature = "print"))]
pub use print::print;
pub use shell::XdgShell;
