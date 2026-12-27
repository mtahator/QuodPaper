//! Background work for a server goes there together: a server answers many questions at the same
//! time, unlike the one model of this computer. How many is found out: when the server says it is
//! busy they become fewer, and more again as answers come.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use ep_bus::{CommandError, Cx};
use ep_inference_contract::{LlmRequest, ServerKind};
use parking_lot::Mutex;

use super::Inference;
use super::catalog::CONTEXT;

/// Most background questions at a server at the same time (measured 2026-12-24 on a gateway: 60 were
/// answered as fast as 25; of 120 the last one waited 80 s).
pub(crate) const MOST: usize = 60;
/// What a model on a server elsewhere is taken to read, when its server does not say: today's
/// models read four times as much and more.
const ELSEWHERE: u32 = 32_000;
/// Refusals this close together are one: the questions had been sent together.
const TOGETHER: Duration = Duration::from_secs(8);
/// How often a waiting question looks whether it still goes there.
const LOOK: Duration = Duration::from_millis(300);
/// How often a question is asked again of a server that is busy.
pub(crate) const BUSY_TRIES: u32 = 8;
/// After so many answers it is known how long a server takes.
const KNOWN: u32 = 10;
/// A question that takes so many times longer than the others was lost there (measured 2026-12-24:
/// 2 of 100 were taken, said nothing for over a minute and ended empty; all others took 2 to 10 s).
const LOST: f64 = 3.0;
/// But never given up before.
const PATIENCE: Duration = Duration::from_secs(20);

/// The background questions at servers.
#[derive(Default)]
pub(crate) struct Lane {
    running: AtomicUsize,
    room: Mutex<Room>,
    left: tokio::sync::Notify,
    pace: Mutex<Pace>,
}

/// How long the answers of a model at a server take.
#[derive(Default)]
struct Pace {
    of: String,
    answers: u32,
    seconds: f64,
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

    /// How long to wait for `to` before the question is taken for lost and asked once more.
    pub(crate) fn patience(&self, to: &str) -> Option<Duration> {
        let p = self.pace.lock();
        (p.of == to && p.answers >= KNOWN)
            .then(|| Duration::from_secs_f64(p.seconds * LOST).max(PATIENCE))
    }

    /// Ends when a question that goes to `to` now has to be taken for lost. Looked at while it
    /// waits: the first ones are sent together, before anything is known of the server.
    pub(crate) async fn lost(&self, to: &str) {
        let begun = tokio::time::Instant::now();
        while self.patience(to).is_none_or(|p| begun.elapsed() < p) {
            tokio::time::sleep(LOOK).await;
        }
    }

    /// An answer of `to` came after `took`: one more question at the same time after as many
    /// answers as there are places.
    pub(crate) fn answered(&self, to: &str, took: Duration) {
        {
            let mut p = self.pace.lock();
            if p.of != to {
                *p = Pace {
                    of: to.into(),
                    ..Pace::default()
                };
            }
            p.answers += 1;
            // The mean at first, then mostly the latest ones.
            p.seconds += (took.as_secs_f64() - p.seconds) / f64::from(p.answers.min(20));
        }
        let mut r = self.room.lock();
        r.answered += 1;
        if r.answered >= r.most && r.most < MOST {
            r.most += 1;
            r.answered = 0;
        }
    }
}

impl Inference {
    /// Does this go to a service elsewhere? Those answer many at the same time; a server on this
    /// computer or at home has one graphics card and takes turns.
    pub(crate) fn apart(&self, to: Option<&str>) -> bool {
        let Some((id, _)) = to.and_then(|t| t.split_once('/')) else {
            return false;
        };
        let c = self.choices.read();
        c.servers
            .iter()
            .any(|s| s.id == id && !s.on_this_computer && !s.at_home)
    }

    /// How many questions of this kind are worth asking at the same time.
    pub(crate) fn at_once(&self, req: &LlmRequest) -> u32 {
        if self.apart(self.goes_to(req).as_deref()) {
            u32::try_from(MOST).unwrap_or(1)
        } else {
            1
        }
    }

    /// How many tokens the model reads that answers this kind of question.
    pub(crate) fn context(&self, req: &LlmRequest) -> u32 {
        let to = self.goes_to(req);
        let Some((id, model)) = to.as_deref().and_then(|t| t.split_once('/')) else {
            return CONTEXT;
        };
        let c = self.choices.read();
        let Some(s) = c.servers.iter().find(|s| s.id == id) else {
            return CONTEXT;
        };
        // Ollama cuts a longer text off without a word, unless it was told to read more.
        let guess = if s.on_this_computer || s.at_home || s.kind == ServerKind::Ollama {
            CONTEXT
        } else {
            ELSEWHERE
        };
        let said = s.checks.get(model).and_then(|c| c.context);
        said.unwrap_or(guess)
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
            l.answered("s/m", Duration::from_secs(9));
        }
        assert!(l.try_enter().is_some());
    }

    #[test]
    fn a_question_is_taken_for_lost_by_what_the_others_took() {
        let l = Lane::default();
        for _ in 0..KNOWN {
            assert_eq!(l.patience("s/m"), None);
            l.answered("s/m", Duration::from_secs(2));
        }
        assert_eq!(l.patience("s/m"), Some(PATIENCE));
        // A slow server is given its time, and another one is not known yet.
        for _ in 0..KNOWN {
            l.answered("s/slow", Duration::from_secs(40));
        }
        assert_eq!(l.patience("s/slow"), Some(Duration::from_secs(120)));
        assert_eq!(l.patience("s/m"), None);
    }
}
