//! The window as a drawing board (ADR-019): the engine asks it to draw a formula and compares the
//! drawing with the page. A host without a window has no board, and no reading is ever sure there.

use std::collections::HashMap;
use std::sync::Weak;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{RecvTimeoutError, SyncSender, sync_channel};
use std::time::{Duration, Instant};

use ep_bus::Bus;
use ep_document_contract::{DrawnPicture, FormulaDrawn, intel_events};
use ep_document_core::intel::equation::{Drawer, Drawn, tree::Node};
use ep_document_core::intel::formula::Gray;
use parking_lot::Mutex;
use serde_json::json;

/// Longest wait for one drawing: a busy window answers in some tenths of a second.
const WAIT: Duration = Duration::from_millis(if cfg!(test) { 500 } else { 8000 });
/// No drawing is larger than this.
const MOST_PIXELS: usize = 60_000_000;

/// A window that was silent once is asked again after this long: it may only have been busy.
const AGAIN: Duration = Duration::from_secs(60);

/// What is known about the window.
#[derive(Default)]
struct Window {
    /// How often it was heard; none: there is no window.
    heard: u64,
    /// When it last left a question open, and was not heard since.
    silent: Option<Instant>,
}

/// Questions to the window that wait for an answer.
#[derive(Default)]
pub(crate) struct Board {
    window: Mutex<Window>,
    next: AtomicU64,
    waiting: Mutex<HashMap<u64, SyncSender<FormulaDrawn>>>,
}

impl Board {
    /// The window's answer, or its word that it can draw.
    pub(crate) fn answer(&self, a: FormulaDrawn) {
        {
            let mut w = self.window.lock();
            w.heard += 1;
            w.silent = None;
        }
        match a.id {
            Some(id) => {
                if let Some(to) = self.waiting.lock().remove(&id) {
                    let _ = to.send(a);
                }
            }
            // A page that has just begun knows nothing of the questions before it: whoever waits
            // asks again.
            None => self.waiting.lock().clear(),
        }
    }

    pub(crate) fn is_there(&self) -> bool {
        let w = self.window.lock();
        w.heard > 0 && w.silent.is_none_or(|at| at.elapsed() >= AGAIN)
    }

    fn ask(&self, bus: &Bus, latex: &str, picture: bool) -> Option<FormulaDrawn> {
        let until = Instant::now() + WAIT;
        while self.is_there() {
            let heard = self.window.lock().heard;
            let id = self.next.fetch_add(1, SeqCst) + 1;
            let (to, from) = sync_channel(1);
            self.waiting.lock().insert(id, to);
            bus.events().publish(
                intel_events::DRAW_FORMULA,
                json!({ "id": id, "latex": latex, "picture": picture }),
                0,
            );
            match from.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(a) => return (!a.failed).then_some(a),
                Err(RecvTimeoutError::Disconnected) => {}
                Err(RecvTimeoutError::Timeout) => {
                    self.waiting.lock().remove(&id);
                    let mut w = self.window.lock();
                    if w.heard == heard {
                        w.silent = Some(Instant::now());
                    }
                    tracing::warn!("the window did not draw a formula in time");
                    return None;
                }
            }
        }
        None
    }
}

/// Draws the formulas of one check, each once.
pub(crate) struct Drawing<'a> {
    board: &'a Board,
    bus: Weak<Bus>,
    signs: Mutex<HashMap<String, Option<Node>>>,
    silent: AtomicBool,
}

impl<'a> Drawing<'a> {
    pub(crate) fn new(board: &'a Board, bus: Weak<Bus>) -> Self {
        Self {
            silent: AtomicBool::new(!board.is_there()),
            board,
            bus,
            signs: Mutex::default(),
        }
    }

    /// Whether every question was answered: else nothing was learned about the LaTeX.
    pub(crate) fn answered(&self) -> bool {
        !self.silent.load(SeqCst)
    }

    fn ask(&self, latex: &str, picture: bool) -> Option<FormulaDrawn> {
        if latex.trim().is_empty() || !self.answered() {
            return None;
        }
        let got = self
            .bus
            .upgrade()
            .and_then(|b| self.board.ask(&b, latex, picture));
        if got.is_none() {
            self.silent.store(true, SeqCst);
        }
        got
    }
}

impl Drawer for Drawing<'_> {
    fn signs(&self, latex: &str) -> Option<Node> {
        if let Some(n) = self.signs.lock().get(latex) {
            return n.clone();
        }
        let n = self
            .ask(latex, false)?
            .mathml
            .as_deref()
            .and_then(ep_document_core::intel::equation::tree::read);
        self.signs.lock().insert(latex.to_string(), n.clone());
        n
    }

    fn draw(&self, latex: &str) -> Option<Drawn> {
        let a = self.ask(latex, true)?;
        Some(Drawn {
            signs: ep_document_core::intel::equation::tree::read(&a.mathml?)?,
            picture: grey(&a.picture?)?,
        })
    }
}

fn grey(p: &DrawnPicture) -> Option<Gray> {
    use base64::Engine as _;
    let data = base64::engine::general_purpose::STANDARD
        .decode(&p.data)
        .ok()?;
    let n = usize::try_from(u64::from(p.width) * u64::from(p.height)).ok()?;
    (n == data.len() && n <= MOST_PIXELS).then_some(Gray {
        width: p.width,
        height: p.height,
        data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_of_the_wrong_size_is_no_picture() {
        let p = |width| DrawnPicture {
            width,
            height: 1,
            data: "AAEC".into(),
        };
        assert_eq!(grey(&p(3)).map(|g| g.data), Some(vec![0, 1, 2]));
        assert_eq!(grey(&p(4)), None);
    }

    #[test]
    fn without_a_window_nothing_is_learned() {
        let board = Board::default();
        let d = Drawing::new(&board, Weak::new());
        assert!(d.signs("x").is_none());
        assert!(!d.answered());
    }

    #[test]
    fn a_page_that_begins_again_is_asked_again() {
        let hello = || FormulaDrawn {
            id: None,
            mathml: None,
            picture: None,
            failed: false,
        };
        let board = Board::default();
        board.answer(hello());
        let bus = Bus::default();
        std::thread::scope(|s| {
            let asked = s.spawn(|| board.ask(&bus, "x", false));
            let open = |id: u64| {
                while !board.waiting.lock().contains_key(&id) {
                    std::thread::yield_now();
                }
            };
            open(1);
            board.answer(hello());
            open(2);
            let mathml = Some("<math/>".to_string());
            board.answer(FormulaDrawn {
                id: Some(2),
                mathml: mathml.clone(),
                ..hello()
            });
            assert_eq!(asked.join().unwrap().and_then(|a| a.mathml), mathml);
        });
        assert!(board.ask(&bus, "y", false).is_none());
        assert!(!board.is_there(), "it left a question open");
        board.answer(hello());
        assert!(board.is_there());
    }
}
