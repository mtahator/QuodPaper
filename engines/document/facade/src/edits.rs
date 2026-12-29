//! LaTeX of an equation that a person wrote by hand (ADR-019). It is kept in the project's
//! database beside the readings, never in their place: no later reading and no model changes it,
//! and the app's own reading is there again when the person wants it back. The same rule as for a
//! reading says whether it is proven; that a person wrote it proves nothing.

use std::path::Path;
use std::sync::Arc;

use ep_bus::{CommandError, Cx};
use ep_document_contract::{DocObject, EditEquation, Equation, EquationCheck, EquationDoubt};
use ep_document_core::intel::equation::{Drawer, judge, shape::strict};
use ep_document_core::intel::iou;
use ep_types::{BlobRef, PageRect};
use serde::{Deserialize, Serialize};

use crate::corrections::Kind;
use crate::drawing::Drawing;
use crate::equations::{Found, Known, RULE_IMPL, doubt, found};
use crate::{Document, blocking};

/// Longest LaTeX that is kept.
const LONGEST: usize = 20_000;
/// A box found anew is the same equation when it shares this much with the old one.
const SAME: f32 = 0.6;

/// What a person wrote for the equation in a box of the page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Edit {
    rect: PageRect,
    latex: String,
    check: EquationCheck,
    /// Why it is not proven.
    #[serde(default, deserialize_with = "doubt")]
    why: Option<EquationDoubt>,
    /// The version of the rule that judged it; none: it is still to be judged.
    #[serde(default)]
    rule: Option<String>,
    /// Whether it can be drawn; none: nobody has tried.
    #[serde(default)]
    drawn: Option<bool>,
}

/// How well what is kept for a box belongs to this equation: the box counts, since after a new look
/// at the page the same id can be another formula.
pub(crate) fn same_box(rect: &PageRect, o: &DocObject) -> Option<f32> {
    let share = iou(rect, &o.rect);
    (rect.page == o.rect.page && share >= SAME).then_some(share)
}

impl Edit {
    fn fits(&self, o: &DocObject) -> Option<f32> {
        same_box(&self.rect, o)
    }

    /// Whether it was judged against this very box, by the rule of today.
    fn judged(&self, o: &DocObject) -> bool {
        self.rule.as_deref() == Some(RULE_IMPL)
            && self.drawn.is_some()
            && iou(&self.rect, &o.rect) > 0.999
    }

    fn known(self, o: &DocObject) -> Known {
        let judged = self.judged(o);
        let sure = self.check == EquationCheck::Sure && judged && !o.doubtful;
        Known {
            check: if sure {
                EquationCheck::Sure
            } else {
                EquationCheck::Compare
            },
            why: self.why.filter(|_| judged),
            latex: Some(self.latex),
            edited: true,
            undrawn: self.drawn != Some(true),
            ..Known::default()
        }
    }
}

/// The edit of this equation among those of its file.
fn of<'a>(all: &'a [Edit], o: &DocObject) -> Option<&'a Edit> {
    all.iter()
        .filter_map(|e| Some((e.fits(o)?, e)))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, e)| e)
}

/// What a person wrote for the equations of one file.
pub(crate) struct Edits(Vec<Edit>);

impl Edits {
    /// What is known of an equation from the person, as last judged.
    pub(crate) fn known(&self, o: &DocObject) -> Option<Known> {
        of(&self.0, o).map(|e| e.clone().known(o))
    }
}

impl Document {
    /// The edits of a file; none when they cannot be read.
    pub(crate) fn edits(&self, file: &BlobRef) -> Edits {
        Edits(self.corrections(file, Kind::Equations).unwrap_or_else(|e| {
            tracing::warn!(error = %e, "edited equations could not be read");
            Vec::new()
        }))
    }

    /// Whether what the person wrote for an equation is still to be judged; none: they wrote
    /// nothing for it.
    pub(crate) fn edit_judged(&self, file: &BlobRef, o: &DocObject) -> Option<bool> {
        of(&self.edits(file).0, o).map(|e| e.judged(o))
    }

    /// What the person wrote for an equation, judged now if it was not yet.
    pub(crate) fn edited(&self, file: &BlobRef, path: &Path, o: &DocObject) -> Option<Known> {
        let e = of(&self.edits(file).0, o)?.clone();
        if e.judged(o) || !self.board.is_there() {
            return Some(e.known(o));
        }
        let ((check, why), drawn) = match self.judge_edit(file, path, o, &e.latex) {
            Ok(Some(found)) => found,
            // It stays as it is, not proven, and is judged the next time.
            Ok(None) => return Some(e.known(o)),
            Err(why) => {
                tracing::warn!(error = %why, "an edited equation could not be judged");
                return Some(e.known(o));
            }
        };
        let now = Edit {
            rect: o.rect,
            check,
            why,
            rule: Some(RULE_IMPL.into()),
            drawn: Some(drawn),
            ..e.clone()
        };
        let kept = self.change_corrections(file, Kind::Equations, |all: &mut Vec<Edit>| {
            // The person may have written something else meanwhile.
            if let Some(x) = all.iter_mut().find(|x| **x == e) {
                *x = now.clone();
            }
        });
        match kept {
            Ok(all) => {
                let k = of(&all, o)?.clone().known(o);
                self.tell_equation(file, o, &k, true);
                Some(k)
            }
            Err(why) => {
                tracing::warn!(error = %why, "the check of an edited equation could not be kept");
                Some(now.known(o))
            }
        }
    }

    /// The proof for what a person wrote, and whether it can be drawn; none when the window did not
    /// answer.
    fn judge_edit(
        &self,
        file: &BlobRef,
        path: &Path,
        o: &DocObject,
        latex: &str,
    ) -> Result<Option<(Found, bool)>, CommandError> {
        let cut = self.cut_equation(file, path, o)?;
        let print = self.print_of(file, path, &cut)?;
        let board = Drawing::new(&self.board, self.bus.lock().clone());
        let verdict = judge(&print, latex, &board);
        // The rule judges a tidied form. What the person wrote stays as they wrote it, so the
        // proof counts only when both are the same formula.
        let own = board.signs(latex);
        let same = verdict.latex == latex
            || matches!(
                (&own, board.signs(&verdict.latex)),
                (Some(a), Some(b)) if strict(a) == strict(&b)
            );
        Ok(board.answered().then(|| {
            let is = found(&verdict, o.doubtful || cut.open);
            // Its tidied form is proven, and it is not the same: there is no plain word for it.
            let other = verdict.sure() && !same;
            let is = if other {
                (EquationCheck::Compare, None)
            } else {
                is
            };
            (is, own.is_some())
        }))
    }

    /// `document.edit_equation`.
    pub(crate) async fn edit_equation(
        self: Arc<Self>,
        _cx: Cx,
        i: EditEquation,
    ) -> Result<Equation, CommandError> {
        let latex = i.latex.map(|l| l.trim().to_owned());
        if latex
            .as_ref()
            .is_some_and(|l| l.is_empty() || l.len() > LONGEST)
        {
            return Err(CommandError::InvalidInput {
                message: format!("LaTeX must have between 1 and {LONGEST} bytes"),
            });
        }
        let path = self.path(&i.file)?;
        blocking(move || {
            let o = self.find_object(&i.file, &path, &i.object)?;
            let back = latex.is_none();
            // Kept before it is judged: the words of a person are not lost with the window.
            self.change_corrections(&i.file, Kind::Equations, |all: &mut Vec<Edit>| {
                all.retain(|e| e.fits(&o).is_none());
                all.extend(latex.map(|latex| Edit {
                    rect: o.rect,
                    latex,
                    check: EquationCheck::Compare,
                    why: None,
                    rule: None,
                    drawn: None,
                }));
            })?;
            let known = self.read_equation(&i.file, &path, &o)?;
            let now = known.as_ref().and_then(|k| k.latex.as_deref());
            self.confirm_only(&i.file, &o, now)?;
            if back || self.edit_judged(&i.file, &o) == Some(false) {
                self.tell_equation(&i.file, &o, &known.clone().unwrap_or_default(), true);
            }
            self.equation_of(&i.file, &path, o, known)
        })
        .await
    }
}
