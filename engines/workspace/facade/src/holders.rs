//! Who has a library folder open, between programs: every program holds a shared lock on a file in
//! the folder, and removed papers are deleted only by one that can first take it alone.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use parking_lot::Mutex;

/// The lock file of a library folder.
const LOCK: &str = ".open.lock";

/// This program's hold on a folder; dropping every clone lets it go.
pub(crate) type Held = Arc<File>;

/// The holds of this program: one per folder, or its second opening would count as another program.
static HELD: Mutex<Option<HashMap<PathBuf, Weak<File>>>> = Mutex::new(None);

fn lock_of(root: &Path) -> PathBuf {
    ep_os::paths::canonical(root)
        .unwrap_or_else(|_| root.to_path_buf())
        .join(LOCK)
}

/// Whether this program has `root` open already.
pub(crate) fn held_here(root: &Path) -> bool {
    HELD.lock()
        .as_ref()
        .and_then(|h| h.get(&lock_of(root)))
        .is_some_and(|f| f.strong_count() > 0)
}

/// Hold `root` open, running `alone` first when no other program holds it. Where the file system
/// has no locks, `alone` always runs and nothing is held.
pub(crate) fn hold(root: &Path, alone: impl FnOnce(bool)) -> Option<Held> {
    let path = lock_of(root);
    let mut held = HELD.lock();
    let held = held.get_or_insert_default();
    let mine = held.get(&path).and_then(Weak::upgrade);
    let file = if let Some(f) = mine {
        let _ = f.unlock();
        f
    } else if let Ok(f) = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
    {
        Arc::new(f)
    } else {
        alone(false);
        return None;
    };
    match file.try_lock() {
        Ok(()) => {
            alone(true);
            let _ = file.unlock();
        }
        Err(std::fs::TryLockError::WouldBlock) => {}
        Err(std::fs::TryLockError::Error(e)) => {
            tracing::warn!(%e, "the library folder cannot be locked");
            alone(false);
            return None;
        }
    }
    if let Err(e) = file.lock_shared() {
        tracing::warn!(%e, "the library folder cannot be locked");
        return None;
    }
    held.insert(path, Arc::downgrade(&file));
    Some(file)
}
