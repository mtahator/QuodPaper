//! Child processes tied to the app's lifetime (ADR-009), the Unix way: each child leads its own
//! process group, so stopping it stops whatever it started (`killpg`); on Linux the kernel also
//! ends it when the app's thread that started it exits in any way (`PR_SET_PDEATHSIG`), and the
//! spawner ends every group it still knows when it is dropped. Children get null stdin and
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
    groups: Arc<Mutex<Vec<i32>>>,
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
        if let Ok(g) = self.groups.lock() {
            g.iter().copied().for_each(kill_group);
        }
    }
}

struct GroupChild {
    child: Child,
    pgid: i32,
    groups: Arc<Mutex<Vec<i32>>>,
}

impl ChildProcess for GroupChild {
    fn id(&self) -> u32 {
        self.child.id()
    }
    fn try_wait(&mut self) -> Result<Option<i32>> {
        Ok(self.child.try_wait()?.map(|s| s.code().unwrap_or(-1)))
    }
    fn kill(&mut self) -> Result<()> {
        kill_group(self.pgid);
        let _ = self.child.wait();
        if let Ok(mut g) = self.groups.lock() {
            g.retain(|&x| x != self.pgid);
        }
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
            g.push(pgid);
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
}
