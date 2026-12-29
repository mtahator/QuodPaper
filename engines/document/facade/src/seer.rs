//! Correcting an equation with a model that sees pictures (ADR-019): only what the rule could not
//! prove, only when the person asks and agrees, and once per equation. What the model leaves is
//! judged by the rule again; its word alone never makes a reading sure.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use ep_bus::{CommandError, Cx};
use ep_document_contract::{
    CorrectEquation, DocObject, Equation, EquationCheck, EquationTrial, PickEquation, intel_errors,
};
use ep_document_core::intel::equation::correct::{Part, Seer, correct};
use ep_document_core::intel::equation::{Drawer, Print, judge, likely, shape::strict};
use ep_document_core::intel::formula::Gray;
use ep_types::Hash;
use futures::future::BoxFuture;
use parking_lot::Mutex;

use crate::drawing::Drawing;
use crate::equations::{Known, found};
use crate::{Document, blocking};

/// A piece of a question to the picture model.
#[derive(Clone, Debug)]
pub enum Shown {
    /// Words.
    Text(String),
    /// A picture as PNG.
    Png(Vec<u8>),
}

/// Port: the model the person chose for equations, wherever it runs. The host knows it, and knows
/// which papers may leave this computer.
pub trait PictureModel: Send + Sync {
    /// The name of the model that may look at this file; without a file, at something made up.
    ///
    /// # Errors
    /// None was chosen, or the paper must stay here.
    fn who<'a>(
        &'a self,
        cx: &'a Cx,
        file: Option<&'a Hash>,
    ) -> BoxFuture<'a, Result<String, CommandError>>;

    /// Ask it. `by_itself`: nobody waits for this, so it stops where work of its own stops.
    ///
    /// # Errors
    /// As [`PictureModel::who`], or it gave no answer, or it may not work by itself.
    fn ask<'a>(
        &'a self,
        cx: &'a Cx,
        file: Option<&'a Hash>,
        by_itself: bool,
        system: &'a str,
        question: Vec<Shown>,
    ) -> BoxFuture<'a, Result<String, CommandError>>;

    /// Keep what a trial of the model found (`document.try_equation_model`).
    ///
    /// # Errors
    /// Another model was chosen meanwhile, or it could not be kept.
    fn tried(&self, trial: &EquationTrial) -> Result<(), CommandError>;
}

fn grey_png(g: &Gray) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, g.width, g.height);
    enc.set_color(png::ColorType::Grayscale);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(&g.data).map_err(|e| e.to_string())?;
    w.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

pub(crate) fn silent() -> CommandError {
    CommandError::failed(
        intel_errors::NOT_DRAWN,
        "the window did not draw the formula, so nothing could be compared",
    )
}

/// The picture model as the correction asks it, from threads of its own.
pub(crate) struct Asked<'a> {
    pub(crate) model: &'a dyn PictureModel,
    pub(crate) cx: &'a Cx,
    /// The paper it is from; none for something made up.
    pub(crate) file: Option<Hash>,
    pub(crate) board: &'a Drawing<'a>,
    pub(crate) rt: tokio::runtime::Handle,
    /// Nobody asked for it.
    pub(crate) by_itself: bool,
    /// No answer counts after this moment.
    pub(crate) until: Option<Instant>,
    /// Questions that had an answer.
    pub(crate) answers: AtomicUsize,
    /// The first thing that went wrong.
    pub(crate) wrong: Mutex<Option<CommandError>>,
}

impl Seer for Asked<'_> {
    fn ask(&self, system: &str, parts: &[Part]) -> Result<String, String> {
        if !self.board.answered() {
            return Err("the window does not draw".into());
        }
        let question = parts
            .iter()
            .map(|p| match p {
                Part::Text(t) => Ok(Shown::Text(t.clone())),
                Part::Picture(g) => grey_png(g).map(Shown::Png),
            })
            .collect::<Result<Vec<_>, _>>()?;
        let asked = self.model.ask(
            self.cx,
            self.file.as_ref(),
            self.by_itself,
            system,
            question,
        );
        let said = match self.until {
            None => self.rt.block_on(asked),
            Some(until) => {
                let left = until.saturating_duration_since(Instant::now());
                self.rt
                    .block_on(async { tokio::time::timeout(left, asked).await })
                    .map_err(|_| "it took too long".to_owned())?
            }
        };
        said.inspect(|_| {
            self.answers.fetch_add(1, Ordering::SeqCst);
        })
        .map_err(|e| {
            let said = e.to_string();
            self.wrong.lock().get_or_insert(e);
            said
        })
    }
}

/// Why there is no answer, as the person is told.
fn no_answer(why: String, board: &Drawing<'_>, asked: Asked<'_>) -> CommandError {
    match asked.wrong.into_inner() {
        Some(e) => e,
        None if !board.answered() => silent(),
        None => CommandError::failed(intel_errors::NO_ANSWER, why),
    }
}

impl Document {
    /// Use this model to correct equations (the host's choice; none by default).
    pub fn use_picture_model(&self, model: Arc<dyn PictureModel>) {
        *self.pictures.write() = Some(model);
    }

    /// `document.correct_equation`.
    pub(crate) async fn correct_equation(
        self: Arc<Self>,
        cx: Cx,
        i: CorrectEquation,
    ) -> Result<Equation, CommandError> {
        if !i.consent {
            return Err(CommandError::failed(
                intel_errors::CONSENT_NEEDED,
                "the picture of an equation is only sent when the person agrees",
            ));
        }
        let model = self.pictures.read().clone().ok_or_else(|| {
            CommandError::failed(
                intel_errors::MODEL_MISSING,
                "there is no model for equations here",
            )
        })?;
        if !self.board.is_there() {
            return Err(silent());
        }
        let who = model.who(&cx, Some(&i.file.hash)).await?;
        let path = self.path(&i.file)?;
        let me = self.clone();
        let rt = tokio::runtime::Handle::current();
        blocking(move || {
            let o = me.find_object(&i.file, &path, &i.object)?;
            let known = me.read_equation(&i.file, &path, &o)?;
            let open = known.as_ref().is_none_or(|k| {
                // What the person wrote is theirs: it is neither sent nor changed.
                !k.edited
                    && k.check != EquationCheck::Sure
                    && (k.looked_by.is_none() || !i.by_itself && k.half_looked())
            }) && !me.is_confirmed(&i.file, &o, known.as_ref());
            let known = if open {
                let first = known.and_then(|k| k.latex).unwrap_or_default();
                Some(me.look(&cx, &i, &path, &o, first, (&*model, who), rt)?)
            } else {
                known
            };
            me.equation_of(&i.file, &path, o, known)
        })
        .await
    }

    /// Have the model look at one equation, and keep what came of it.
    #[allow(clippy::too_many_arguments)] // one equation, its reading and who is asked
    fn look(
        &self,
        cx: &Cx,
        i: &CorrectEquation,
        path: &Path,
        o: &DocObject,
        first: String,
        (model, who): (&dyn PictureModel, String),
        rt: tokio::runtime::Handle,
    ) -> Result<Known, CommandError> {
        let file = &i.file;
        self.one_at_a_time(file, o, |key| {
            // Someone else may have asked for the same one meanwhile.
            let before = self.known_equation(file, o);
            let looked = before.as_ref().filter(|k| k.looked_by.is_some());
            if let Some(k) = looked.filter(|k| i.by_itself || !k.half_looked()) {
                return Ok(k.clone());
            }
            let cut = self.cut_equation(file, path, o)?;
            let print = self.print_of(file, path, &cut)?;
            let board = Drawing::new(&self.board, self.bus.lock().clone());
            let asked = Asked {
                model,
                cx,
                file: Some(file.hash),
                board: &board,
                rt,
                by_itself: i.by_itself,
                until: None,
                answers: AtomicUsize::new(0),
                wrong: Mutex::new(None),
            };
            if let Some(k) = looked {
                // An earlier build did not note how its look ended, so that is asked once more.
                let mut k = k.clone();
                return match Self::settle(
                    &mut k,
                    (&print, o.doubtful || cut.open),
                    false,
                    &board,
                    &asked,
                ) {
                    Ok(()) => {
                        self.keep_equation(file, o, key, &k);
                        Ok(k)
                    }
                    Err(why) => Err(no_answer(why, &board, asked)),
                };
            }
            let done = correct(&print, &first, &board, &asked);
            // Nothing is changed or kept when a question had no answer.
            let done = match done {
                Ok(d) if board.answered() => d,
                Ok(_) => return Err(silent()),
                Err(why) => return Err(no_answer(why, &board, asked)),
            };
            tracing::info!(end = ?done.end, "a picture model looked at an equation");
            // The person confirmed it meanwhile: it stays as it is.
            if let Some(k) = before.filter(|k| self.is_confirmed(file, o, Some(k))) {
                return Ok(k);
            }
            let verdict = judge(&print, &done.latex, &board);
            let (was, now) = (board.signs(&first), board.signs(&verdict.latex));
            if !board.answered() {
                return Err(silent());
            }
            // What cannot be drawn does not take the place of what can.
            let keep = now.is_none() && was.is_some();
            let corrected = !keep
                && match (&was, &now) {
                    (Some(a), Some(b)) => strict(a) != strict(b),
                    _ => first != verdict.latex,
                };
            // Of two readings that are both not proven the person picks: a model can spoil one. One
            // that cannot be drawn is no choice.
            let other = (corrected && !verdict.sure() && was.is_some()).then(|| first.clone());
            let latex = if keep { first } else { verdict.latex.clone() };
            let (check, why) = found(&verdict, o.doubtful || cut.open);
            let mut known = Known {
                latex: Some(latex).filter(|l| !l.trim().is_empty()),
                check,
                why,
                corrected,
                looked_by: Some(who),
                other,
                picked: false,
                undrawn: now.is_none() && was.is_none(),
                ..Known::default()
            };
            // Kept first: what comes now can fail, as at the limit of the paper, and then there is
            // only no mark.
            self.keep_quietly(key, &known);
            if !i.by_itself && known.half_looked() {
                let same = done.same && !keep && now == board.signs(&done.latex);
                let ended = Self::settle(
                    &mut known,
                    (&print, o.doubtful || cut.open),
                    same,
                    &board,
                    &asked,
                );
                if let Err(e) = ended {
                    tracing::info!(error = %e, "not asked whether it is likely right");
                }
            }
            self.keep_equation(file, o, key, &known);
            Ok(known)
        })
    }

    /// Ask what *likely right* needs beyond the correction, and note the answer. `same`: the
    /// correction ended with no difference between the print and this LaTeX.
    fn settle(
        k: &mut Known,
        (print, part): (&Print, bool),
        same: bool,
        board: &Drawing<'_>,
        asked: &Asked<'_>,
    ) -> Result<(), String> {
        let latex = k.latex.clone().unwrap_or_default();
        // A box that may hold only a part of the formula tells nothing about the rest.
        let earned = !part && likely::earned(print, &latex, same, board, asked)?;
        if !board.answered() {
            return Err("the window does not draw".into());
        }
        k.settled = true;
        k.likely = earned.then_some(latex);
        Ok(())
    }

    /// `document.pick_equation`: which of the two readings of an equation is used.
    pub(crate) async fn pick_equation(
        self: Arc<Self>,
        _cx: Cx,
        i: PickEquation,
    ) -> Result<Equation, CommandError> {
        let path = self.path(&i.file)?;
        blocking(move || {
            let o = self.find_object(&i.file, &path, &i.object)?;
            if let Some(k) = self.edited(&i.file, &path, &o) {
                return self.equation_of(&i.file, &path, o, Some(k));
            }
            let known = self.one_at_a_time(&i.file, &o, |key| {
                let mut k = self
                    .known_equation(&i.file, &o)
                    .filter(|k| k.other.is_some())
                    .ok_or_else(|| {
                        CommandError::failed(
                            intel_errors::NO_OBJECT,
                            "there is only one reading of this equation",
                        )
                    })?;
                if k.corrected == i.first {
                    std::mem::swap(&mut k.latex, &mut k.other);
                    k.corrected = !i.first;
                    // It was noted for the other one.
                    k.why = None;
                }
                k.picked = true;
                self.confirm_only(&i.file, &o, k.latex.as_deref())?;
                self.keep_equation(&i.file, &o, key, &k);
                Ok::<_, CommandError>(k)
            })?;
            self.equation_of(&i.file, &path, o, Some(known))
        })
        .await
    }
}
