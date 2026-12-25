//! Linux.

use std::sync::Arc;

use ep_os::{AppDirs, KeyStore, Machine, ProcessSpawner, ShellOpen};

pub fn dirs() -> anyhow::Result<Arc<dyn AppDirs>> {
    Ok(Arc::new(ep_os_linux::XdgDirs::new(ep_config::STORAGE)?))
}

#[allow(clippy::unnecessary_wraps)] // the same signature on every system
pub fn spawner() -> anyhow::Result<Arc<dyn ProcessSpawner>> {
    Ok(Arc::new(ep_os_linux::GroupSpawner::new()))
}

pub fn machine() -> Arc<dyn Machine> {
    Arc::new(ep_os_linux::LinuxMachine)
}

pub fn keys() -> Arc<dyn KeyStore> {
    Arc::new(ep_os_linux::SecretStore::new(ep_config::STORAGE))
}

pub fn shell() -> Arc<dyn ShellOpen> {
    Arc::new(ep_os_linux::XdgShell)
}

pub fn started_by() -> Option<String> {
    None
}

#[cfg(feature = "test-port")]
pub fn test_input(_event: &serde_json::Value) -> anyhow::Result<()> {
    anyhow::bail!("the suites give the input here themselves (e2e/lib/x11.mjs)")
}
