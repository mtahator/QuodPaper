//! Background work for a server goes there together: a server answers many questions at the same
//! time, unlike the one model of this computer. How many is found out: when the server says it is
//! busy they become fewer, and more again as answers come.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use ep_bus::{CommandError, Cx};
use ep_inference_contract::LlmRequest;
use parking_lot::Mutex;

use super::Inference;

/// Most background questions at a server at the same time (measured 2026-12-24 on a gateway: 60 were
/// answered as fast as 25; of 120 the last one waited 80 s).
pub(crate) const MOST: usize = 60;
/// Refusals this close together are one: the questions had been sent together.
const TOGETHER: Duration = Duration::from_secs(8);
/// How often a waiting question looks whether it still goes there.
const LOOK: Duration = Duration::from_millis(300);
/// How often a question is asked again of a server that is busy.
pub(crate) const BUSY_TRIES: u32 = 8;

/// The background questions at servers.
#[derive(Default)]
pub(crate) struct Lane {
    running: AtomicUsize,
    room: Mutex<Room>,
    left: tokio::sync::Notify,
}

struct Room {
    most: usize,
    answered: usize,
    cut: Option<Instant>,
}

impl Default for Room {
    fn default() -> Self {
        Self {
            most: MOST,
            answered: 0,
            cut: None,
        }
    }
}

/// One question on its way.
pub(crate) struct Place<'a>(&'a Lane);

impl Drop for Place<'_> {
    fn drop(&mut self) {
        self.0.running.fetch_sub(1, Ordering::SeqCst);
        self.0.left.notify_one();
    }
}

impl Lane {
    fn try_enter(&self) -> Option<Place<'_>> {
        let room = self.room.lock();
        (self.running.load(Ordering::SeqCst) < room.most).then(|| {
            self.running.fetch_add(1, Ordering::SeqCst);
            Place(self)
        })
    }

    /// A place, or `None` after a moment without one: look again where the question goes.
    pub(crate) async fn enter(&self, cx: &Cx) -> Result<Option<Place<'_>>, CommandError> {
        if let Some(p) = self.try_enter() {
            return Ok(Some(p));
        }
        tokio::select! {
            () = self.left.notified() => {}
            () = tokio::time::sleep(LOOK) => {}
            () = cx.cancel.cancelled() => return Err(CommandError::Cancelled),
        }
        Ok(self.try_enter())
    }

    /// The server said it is busy: half as many from now on.
    pub(crate) fn busy(&self) {
        let mut r = self.room.lock();
        if r.cut.is_none_or(|t| t.elapsed() > TOGETHER) {
            r.most = (r.most.min(self.running.load(Ordering::SeqCst)) / 2).max(1);
            r.cut = Some(Instant::now());
        }
        r.answered = 0;
    }

    /// An answer came: one more after as many answers as there are places.
    pub(crate) fn answered(&self) {
        let mut r = self.room.lock();
        r.answered += 1;
        if r.answered >= r.most && r.most < MOST {
            r.most += 1;
            r.answered = 0;
        }
    }
}

impl Inference {
    /// Does this go to a server that is another computer? Those answer many at the same time; a
    /// server on this computer shares its one graphics card and takes turns.
    pub(crate) fn apart(&self, to: Option<&str>) -> bool {
        let Some((id, _)) = to.and_then(|t| t.split_once('/')) else {
            return false;
        };
        let c = self.choices.read();
        c.servers.iter().any(|s| s.id == id && !s.on_this_computer)
    }

    /// How many questions of this kind are worth asking at the same time.
    pub(crate) fn at_once(&self, req: &LlmRequest) -> u32 {
        if self.apart(self.goes_to(req).as_deref()) {
            u32::try_from(MOST).unwrap_or(1)
        } else {
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_server_gets_fewer_and_then_more_again() {
        let l = Lane::default();
        let mut all: Vec<_> = std::iter::from_fn(|| l.try_enter()).collect();
        assert_eq!(all.len(), MOST);
        // Refused together: halved once.
        l.busy();
        l.busy();
        all.truncate(MOST / 2 - 1);
        assert!(l.try_enter().is_some_and(|p| {
            all.push(p);
            true
        }));
        assert!(l.try_enter().is_none());
        for _ in 0..MOST / 2 {
            l.answered();
        }
        assert!(l.try_enter().is_some());
    }
}
