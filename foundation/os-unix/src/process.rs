//! Child processes tied to the app's lifetime (ADR-009), the Unix way: each child leads its own
//! process group, so stopping it stops whatever it started (`killpg`); on Linux the kernel also
//! ends it when the app's thread that started it exits in any way (`PR_SET_PDEATHSIG`). macOS has
//! nothing like it: there a small shell waits on a pipe that only the app holds, and ends the group
//! when the pipe closes, which it does however the app ends. The spawner ends every group it still
//! knows when it is dropped. Children get null stdin and
//! stdout/stderr only into a log file. Rust opens every descriptor close-on-exec, so only the
//! stdio descriptors reach the child.

use std::fs::OpenOptions;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use ep_os::{ChildProcess, ProcessSpawner, ProcessSpec, Result};

/// Starts children each in their own process group.
#[derive(Debug, Default)]
pub struct GroupSpawner {
    groups: Groups,
}

/// The groups that run, each with what watches over it.
type Groups = Arc<Mutex<Vec<(i32, Watch)>>>;

/// Ends a child's group when the app is gone (macOS).
#[cfg(target_os = "macos")]
type Watch = Option<Child>;
/// Nothing: the kernel does it (`PR_SET_PDEATHSIG`).
#[cfg(not(target_os = "macos"))]
#[derive(Clone, Copy, Debug)]
struct Watch;

/// A shell that ends `pgid` when the app is gone: it reads from a pipe whose other end only the app
/// holds. It is in a group of its own, so that what ends the child's group does not end it first.
#[cfg(target_os = "macos")]
fn watch(pgid: i32) -> Watch {
    Command::new("/bin/sh")
        .args(["-c", "read -r _; kill -KILL -- \"-$1\"", "sh"])
        .arg(pgid.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .ok()
}
#[cfg(not(target_os = "macos"))]
fn watch(_pgid: i32) -> Watch {
    Watch
}

/// The group is gone: its watch must not act any more, its number may be another's soon.
#[cfg(target_os = "macos")]
fn unwatch(watch: Watch) {
    if let Some(mut w) = watch {
        let _ = w.kill();
        let _ = w.wait();
    }
}
#[cfg(not(target_os = "macos"))]
fn unwatch(_: Watch) {}

/// Forget a group that has ended.
fn forget(groups: &Groups, pgid: i32) {
    let ended = groups.lock().ok().and_then(|mut g| {
        let at = g.iter().position(|(p, _)| *p == pgid)?;
        Some(g.swap_remove(at).1)
    });
    if let Some(w) = ended {
        unwatch(w);
    }
}

impl GroupSpawner {
    /// A spawner.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

#[allow(unsafe_code)]
fn kill_group(pgid: i32) {
    if pgid > 0 {
        // SAFETY: `killpg` only sends a signal; a group that is gone gives ESRCH, which is fine.
        unsafe { libc::killpg(pgid, libc::SIGKILL) };
    }
}

impl Drop for GroupSpawner {
    fn drop(&mut self) {
        if let Ok(mut g) = self.groups.lock() {
            for (pgid, w) in g.drain(..) {
                kill_group(pgid);
                unwatch(w);
            }
        }
    }
}

struct GroupChild {
    child: Child,
    pgid: i32,
    groups: Groups,
}

impl ChildProcess for GroupChild {
    fn id(&self) -> u32 {
        self.child.id()
    }
    fn try_wait(&mut self) -> Result<Option<i32>> {
        let ended = self.child.try_wait()?.map(|s| s.code().unwrap_or(-1));
        if ended.is_some() {
            forget(&self.groups, self.pgid);
        }
        Ok(ended)
    }
    fn kill(&mut self) -> Result<()> {
        kill_group(self.pgid);
        let _ = self.child.wait();
        forget(&self.groups, self.pgid);
        Ok(())
    }
}

impl ProcessSpawner for GroupSpawner {
    #[allow(unsafe_code)]
    fn spawn(&self, spec: &ProcessSpec) -> Result<Box<dyn ChildProcess>> {
        let mut c = Command::new(&spec.program);
        c.args(&spec.args).stdin(Stdio::null()).process_group(0);
        if let Some(d) = &spec.cwd {
            c.current_dir(d);
        }
        for (k, v) in &spec.env {
            c.env(k, v);
        }
        match &spec.log_file {
            Some(f) => {
                let out = OpenOptions::new().create(true).append(true).open(f)?;
                c.stderr(out.try_clone()?).stdout(out);
            }
            None => {
                c.stdout(Stdio::null()).stderr(Stdio::null());
            }
        }
        #[cfg(target_os = "linux")]
        // SAFETY: the closure runs in the child between fork and exec and calls only `prctl`,
        // which is async-signal-safe; it allocates nothing and takes no lock.
        unsafe {
            c.pre_exec(|| {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = c.spawn()?;
        // The child leads its own group, so its group id is its process id.
        let pgid = i32::try_from(child.id()).unwrap_or(0);
        if let Ok(mut g) = self.groups.lock() {
            g.push((pgid, watch(pgid)));
        }
        Ok(Box::new(GroupChild {
            child,
            pgid,
            groups: self.groups.clone(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopping_a_child_stops_what_it_started() {
        let s = GroupSpawner::new();
        let mut c = s
            .spawn(&ProcessSpec {
                program: "/bin/sh".into(),
                args: vec!["-c".into(), "sleep 30 & sleep 30".into()],
                ..ProcessSpec::default()
            })
            .unwrap_or_else(|e| unreachable!("{e}"));
        let pgid = i32::try_from(c.id()).unwrap_or(0);
        c.kill().unwrap_or_else(|e| unreachable!("{e}"));
        std::thread::sleep(std::time::Duration::from_millis(200));
        // SAFETY: signal 0 only asks whether the group still exists.
        #[allow(unsafe_code)]
        let alive = unsafe { libc::killpg(pgid, 0) } == 0;
        assert!(!alive, "the group outlived its leader");
    }

    /// What a crash of the app does: every pipe it held closes, and nothing else happens.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_child_does_not_outlive_an_app_that_is_gone() {
        let s = GroupSpawner::new();
        let mut c = s
            .spawn(&ProcessSpec {
                program: "/bin/sleep".into(),
                args: vec!["30".into()],
                ..ProcessSpec::default()
            })
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(c.try_wait().ok().flatten(), None);
        if let Ok(mut g) = s.groups.lock() {
            for (_, w) in g.iter_mut() {
                drop(w.as_mut().and_then(|w| w.stdin.take()));
            }
        }
        let gone = (0..100).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(50));
            matches!(c.try_wait(), Ok(Some(_)))
        });
        assert!(gone, "the child outlived the app");
    }

    #[test]
    fn a_child_that_ended_by_itself_is_forgotten() {
        let s = GroupSpawner::new();
        let mut c = s
            .spawn(&ProcessSpec {
                program: "/bin/sh".into(),
                args: vec!["-c".into(), "exit 3".into()],
                ..ProcessSpec::default()
            })
            .unwrap_or_else(|e| unreachable!("{e}"));
        let code = (0..100).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(20));
            c.try_wait().ok().flatten()
        });
        assert_eq!(code, Some(3));
        assert!(s.groups.lock().is_ok_and(|g| g.is_empty()));
    }
}
