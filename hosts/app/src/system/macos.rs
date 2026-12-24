//! macOS.

use std::sync::Arc;

use ep_os::{AppDirs, KeyStore, Machine, ProcessSpawner, ShellOpen};

pub fn dirs() -> anyhow::Result<Arc<dyn AppDirs>> {
    Ok(Arc::new(ep_os_macos::MacDirs::new(ep_config::STORAGE)?))
}

#[allow(clippy::unnecessary_wraps)] // the same signature on every system
pub fn spawner() -> anyhow::Result<Arc<dyn ProcessSpawner>> {
    Ok(Arc::new(ep_os_macos::GroupSpawner::new()))
}

pub fn machine() -> Arc<dyn Machine> {
    Arc::new(ep_os_macos::MacMachine)
}

pub fn keys() -> Arc<dyn KeyStore> {
    Arc::new(ep_os_macos::Keychain::new(ep_config::STORAGE))
}

pub fn shell() -> Arc<dyn ShellOpen> {
    Arc::new(ep_os_macos::MacShell)
}

pub fn started_by() -> Option<String> {
    None
}

#[cfg(feature = "test-port")]
pub fn test_input(event: &serde_json::Value) -> anyhow::Result<()> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "lowercase")]
    enum Input {
        Mouse {
            kind: String,
            x: f64,
            y: f64,
            right: bool,
            clicks: isize,
            modifiers: u32,
        },
        Key {
            down: bool,
            types: String,
            code: u16,
            modifiers: u32,
        },
    }
    match serde::Deserialize::deserialize(event)? {
        Input::Mouse {
            kind,
            x,
            y,
            right,
            clicks,
            modifiers,
        } => ep_os_macos::input::mouse(&kind, x, y, right, clicks, modifiers)?,
        Input::Key {
            down,
            types,
            code,
            modifiers,
        } => ep_os_macos::input::key(down, &types, code, modifiers)?,
    }
    Ok(())
}
