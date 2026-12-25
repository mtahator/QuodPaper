//! The adapters of the system this program runs on. Everything a host needs of the system is asked
//! here, so that the rest of the hosts is the same on Windows, Linux and macOS (ADR-002): a file for
//! each system, with the same functions.

use std::sync::Arc;

use ep_os::{AppDirs, KeyStore, Machine, ProcessSpawner, ShellOpen};

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod this;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod this;
#[cfg(windows)]
#[path = "windows.rs"]
mod this;

/// The app's folders for this user.
///
/// # Errors
/// The system says no folder for this user.
pub fn dirs() -> anyhow::Result<Arc<dyn AppDirs>> {
    this::dirs()
}

/// Starts helper processes tied to this program's lifetime (ADR-009).
///
/// # Errors
/// The system refuses what ties them together.
pub fn spawner() -> anyhow::Result<Arc<dyn ProcessSpawner>> {
    this::spawner()
}

/// Memory, graphics and battery.
#[must_use]
pub fn machine() -> Arc<dyn Machine> {
    this::machine()
}

/// Where the keys of model servers are kept.
#[must_use]
pub fn keys() -> Arc<dyn KeyStore> {
    this::keys()
}

/// Opens files and addresses in other programs, and prints.
#[must_use]
pub fn shell() -> Arc<dyn ShellOpen> {
    this::shell()
}

/// The program that started this one, where the system says.
#[must_use]
pub fn started_by() -> Option<String> {
    this::started_by()
}

/// One key or mouse event for the end-to-end suites, given to the app's own window: `{"mouse": …}` or
/// `{"key": …}`. Only macOS needs it: elsewhere the web view's `DevTools` do it.
///
/// # Errors
/// The system has none, or the event says something it does not know.
#[cfg(feature = "test-port")]
pub fn test_input(event: &serde_json::Value) -> anyhow::Result<()> {
    this::test_input(event)
}
