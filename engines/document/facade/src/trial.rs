//! Is the model chosen for equations fit for the work? It gets a few made-up equations with the
//! loop that corrects real ones. Nothing here is from a paper. A model that passes may be used by
//! the app itself (`docs/adr/ADR-020-one-service-for-all-work.md`); the rule still judges each of
//! its results.
//!
//! There are two verdicts. The strict one asks for the printed equation, sign by sign, and quickly.
//! The other one is for the connections: does every equation still say what is printed?

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use ep_bus::{CommandError, Cx};
use ep_document_contract::{EquationFit, EquationTrial, intel_errors};
use ep_document_core::intel::equation::correct::correct;
use ep_document_core::intel::equation::shape::{meaning, strict};
use ep_document_core::intel::equation::tree::Node;
use ep_document_core::intel::equation::{Drawer, Print};
use parking_lot::Mutex;

use crate::drawing::Drawing;
use crate::seer::{Asked, silent};
use crate::{Document, blocking};

/// What is printed, and the first reading of it: three hold a mistake LaTeX-OCR often makes, the
/// last one is right and has to stay so, strange as it looks.
const MADE_UP: [(&str, &str); 4] = [
    (
        r"\frac{\partial u}{\partial t}+u\frac{\partial u}{\partial x}=\nu\frac{\partial^{2}u}{\partial x^{2}}",
        r"\frac{\partial u}{\partial t}+u\frac{\partial u}{\partial x}=v\frac{\partial^{2}u}{\partial x^{3}}",
    ),
    (
        r"\hat{\beta}_{i}=\sum_{j=1}^{n}w_{ij}y_{j}-\lambda\tilde{\beta}_{i}",
        r"\bar{\beta}_{i}=\sum_{j=1}^{n}w_{ji}y_{j}-\lambda\tilde{\beta}_{i}",
    ),
    (
        r"E_{k}\leq\int_{0}^{1}\left|f(s)-g_{k}(s)\right|^{2}ds+\frac{C}{k^{2}}",
        r"E_{k}<\int_{0}^{1}\left|f(s)-g_{k}(s)\right|ds+\frac{C}{k^{2}}",
    ),
    (
        r"q(x)=\frac{1}{\sqrt{3\pi}\tau}\exp\left(-\frac{(x+\mu)^{3}}{2\tau^{2}}\right)",
        r"q(x)=\frac{1}{\sqrt{3\pi}\tau}\exp\left(-\frac{(x+\mu)^{3}}{2\tau^{2}}\right)",
    ),
];
/// So many have to be right at the end.
const ENOUGH: u32 = 3;
/// Quick enough: the median time for one equation.
const QUICK: Duration = Duration::from_secs(30);
/// An equation is given up after this long, and counts as not right.
const LONGEST: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 60 });

/// How one equation went.
#[derive(Clone, Copy, Debug)]
struct Went {
    was_right: bool,
    right: bool,
    /// It says what is printed, whatever its style.
    meant: bool,
    took: Duration,
}

/// The verdict, how many were right, and the median time.
fn verdict(all: &[Went], quick: Duration) -> (EquationFit, u32, Duration) {
    let mut times: Vec<Duration> = all.iter().map(|w| w.took).collect();
    times.sort_unstable();
    let n = times.len();
    let median = if n == 0 {
        Duration::ZERO
    } else {
        (times[(n - 1) / 2] + times[n / 2]) / 2
    };
    let right = u32::try_from(all.iter().filter(|w| w.right).count()).unwrap_or(u32::MAX);
    let spoiled = all.iter().any(|w| w.was_right && !w.right);
    // One that was given up is not right only because it was slow.
    let fit = if median > quick {
        EquationFit::Slow
    } else if right < ENOUGH || spoiled {
        EquationFit::Mistakes
    } else {
        EquationFit::Suitable
    };
    (fit, right, median)
}

/// Good enough for the connections: every equation says what is printed at the end. A model that
/// leaves a wrong sign does not pass, nor one that makes it.
fn keeps_meaning(all: &[Went]) -> bool {
    !all.is_empty() && all.iter().all(|w| w.meant)
}

impl Document {
    /// `document.try_equation_model`.
    pub(crate) async fn try_equation_model(
        self: Arc<Self>,
        cx: Cx,
        (): (),
    ) -> Result<EquationTrial, CommandError> {
        let model = self.pictures.read().clone().ok_or_else(|| {
            CommandError::failed(
                intel_errors::MODEL_MISSING,
                "there is no model for equations here",
            )
        })?;
        if !self.board.is_there() {
            return Err(silent());
        }
        let who = model.who(&cx, None).await?;
        let rt = tokio::runtime::Handle::current();
        let me = self.clone();
        blocking(move || {
            let board = Drawing::new(&me.board, me.bus.lock().clone());
            let mut all = Vec::new();
            let mut answers = 0;
            for (printed, first) in MADE_UP {
                if cx.is_cancelled() {
                    return Err(CommandError::Cancelled);
                }
                let truth = board.draw(printed).ok_or_else(silent)?;
                let print = Print::new(truth.picture, Vec::new());
                let begun = Instant::now();
                let asked = Asked {
                    model: &*model,
                    cx: &cx,
                    file: None,
                    board: &board,
                    rt: rt.clone(),
                    by_itself: false,
                    until: Some(begun + LONGEST),
                    answers: AtomicUsize::new(0),
                    wrong: Mutex::new(None),
                };
                let done = correct(&print, first, &board, &asked);
                let took = begun.elapsed();
                answers += asked.answers.load(Ordering::SeqCst);
                // A service that cannot be reached says nothing about the model.
                if let Some(e) = asked.wrong.into_inner() {
                    return Err(e);
                }
                let same = |latex: &str, how: fn(&Node) -> String| {
                    board
                        .signs(latex)
                        .is_some_and(|m| how(&m) == how(&truth.signs))
                };
                let end = done.map(|d| d.latex);
                let went = Went {
                    was_right: same(first, strict),
                    right: end.as_ref().is_ok_and(|l| same(l, strict)),
                    meant: end.as_ref().is_ok_and(|l| same(l, meaning)),
                    took,
                };
                if !went.right {
                    tracing::info!(printed, ?end, meant = went.meant, "not as printed");
                }
                if !board.answered() {
                    return Err(silent());
                }
                all.push(went);
            }
            if answers == 0 {
                return Err(CommandError::failed(
                    intel_errors::NO_ANSWER,
                    "the model gave no answer in time",
                ));
            }
            let (fit, right, median) = verdict(&all, QUICK);
            let trial = EquationTrial {
                model: who,
                fit,
                right,
                of: u32::try_from(all.len()).unwrap_or(u32::MAX),
                ms: u32::try_from(median.as_millis()).unwrap_or(u32::MAX),
                keeps_meaning: keeps_meaning(&all),
            };
            tracing::info!(?trial, "the model for equations was tried");
            model.tried(&trial)?;
            Ok(trial)
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn went(was_right: bool, right: bool, secs: u64) -> Went {
        Went {
            was_right,
            right,
            meant: right,
            took: Duration::from_secs(secs),
        }
    }

    #[test]
    fn a_model_is_fit_when_it_is_right_spoils_nothing_and_is_quick() {
        let fit = |all: &[Went]| verdict(all, QUICK).0;
        let good = [
            went(false, true, 9),
            went(false, true, 12),
            went(false, false, 50),
            went(true, true, 5),
        ];
        assert_eq!(
            verdict(&good, QUICK),
            (EquationFit::Suitable, 3, Duration::from_millis(10_500))
        );
        let spoils = [went(false, true, 9); 3]
            .into_iter()
            .chain([went(true, false, 5)]);
        assert_eq!(fit(&spoils.collect::<Vec<_>>()), EquationFit::Mistakes);
        let blind = [
            went(false, false, 3),
            went(false, false, 3),
            went(false, false, 3),
            went(true, true, 3),
        ];
        assert_eq!(fit(&blind), EquationFit::Mistakes, "it always says SAME");
        let slow = [
            went(false, true, 40),
            went(false, true, 45),
            went(false, false, 60),
            went(true, true, 20),
        ];
        assert_eq!(fit(&slow), EquationFit::Slow);
    }

    #[test]
    fn for_the_connections_style_may_differ_and_meaning_may_not() {
        let styled = Went {
            meant: true,
            ..went(false, false, 50)
        };
        // Not one as printed, and slow: still each says the same.
        assert!(keeps_meaning(&[styled; 4]));
        assert_eq!(verdict(&[styled; 4], QUICK).0, EquationFit::Slow);
        assert!(!keeps_meaning(&[
            styled,
            styled,
            styled,
            went(true, false, 5)
        ]));
        assert!(!keeps_meaning(&[]));
    }

    #[test]
    fn three_hold_a_mistake_and_one_is_right_already() {
        assert_eq!(MADE_UP.iter().filter(|(a, b)| a == b).count(), 1);
    }
}
