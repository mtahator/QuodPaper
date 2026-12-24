//! Windows.

use std::sync::Arc;

use ep_os::{AppDirs, KeyStore, Machine, ProcessSpawner, ShellOpen};

pub fn dirs() -> anyhow::Result<Arc<dyn AppDirs>> {
    Ok(Arc::new(ep_os_windows::WinDirs::new(ep_config::STORAGE)?))
}

pub fn spawner() -> anyhow::Result<Arc<dyn ProcessSpawner>> {
    Ok(Arc::new(ep_os_windows::JobSpawner::new()?))
}

pub fn machine() -> Arc<dyn Machine> {
    Arc::new(ep_os_windows::WinMachine)
}

pub fn keys() -> Arc<dyn KeyStore> {
    Arc::new(ep_os_windows::CredentialStore::new(ep_config::STORAGE))
}

pub fn shell() -> Arc<dyn ShellOpen> {
    Arc::new(ep_os_windows::WinShell)
}

pub fn started_by() -> Option<String> {
    ep_os_windows::parent_program()
}

#[cfg(feature = "test-port")]
pub fn test_input(_event: &serde_json::Value) -> anyhow::Result<()> {
    anyhow::bail!("the web view's DevTools give the input here")
}
