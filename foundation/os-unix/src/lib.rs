//! What Linux and macOS share of the `ep-os` adapters: child processes in groups. What belongs to one
//! of them is in `ep-os-linux` or `ep-os-macos`.
//!
//! This is a boundary crate: each `unsafe` block is allowed one item at a time and carries a
//! `SAFETY:` comment.
#![cfg(unix)]
#![deny(missing_docs)]

mod process;

pub use process::GroupSpawner;
