//! The reader's word that the LaTeX of an equation is the printed formula (ADR-019). It belongs to
//! exactly the LaTeX that was on screen, and is kept in the project's database beside the edits.
//! It is never taken for the proof of the app.

use std::sync::Arc;

use ep_bus::{CommandError, Cx};
use ep_document_contract::{ConfirmEquation, DocObject, Equation};
use ep_document_core::intel::equation::Drawer;
use ep_types::{BlobRef, PageRect};
use serde::{Deserialize, Serialize};

use crate::corrections::Kind;
use crate::drawing::Drawing;
use crate::edits::same_box;
use crate::equations::Known;
use crate::{Document, blocking};

/// The LaTeX a person confirmed for the equation in a box of the page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Confirmation {
    rect: PageRect,
    latex: String,
    /// It could be drawn when it was confirmed.
    pub(crate) drawn: bool,
}

/// What a person confirmed of one file.
pub(crate) struct Confirmed(Vec<Confirmation>);

impl Confirmed {
    /// The confirmation of this equation, as long as this is its LaTeX.
    pub(crate) fn of(&self, o: &DocObject, latex: Option<&str>) -> Option<&Confirmation> {
        self.0
            .iter()
            .find(|c| Some(c.latex.as_str()) == latex && same_box(&c.rect, o).is_some())
    }
}

impl Document {
    /// The confirmations of a file; none when they cannot be read.
    pub(crate) fn confirmed(&self, file: &BlobRef) -> Confirmed {
        Confirmed(self.corrections(file, Kind::Confirmed).unwrap_or_else(|e| {
            tracing::warn!(error = %e, "confirmed equations could not be read");
            Vec::new()
        }))
    }

    /// Whether the person confirmed what is known of an equation now.
    pub(crate) fn is_confirmed(
        &self,
        file: &BlobRef,
        o: &DocObject,
        known: Option<&Known>,
    ) -> bool {
        let latex = known.and_then(|k| k.latex.as_deref());
        self.confirmed(file).of(o, latex).is_some()
    }

    /// Another LaTeX is used for an equation now: what was confirmed of the one before goes for
    /// good, also when that one comes back.
    pub(crate) fn confirm_only(
        &self,
        file: &BlobRef,
        o: &DocObject,
        now: Option<&str>,
    ) -> Result<(), CommandError> {
        let old = |c: &Confirmation| same_box(&c.rect, o).is_some() && Some(&*c.latex) != now;
        if self.confirmed(file).0.iter().any(old) {
            self.change_corrections(file, Kind::Confirmed, |all: &mut Vec<Confirmation>| {
                all.retain(|c| !old(c));
            })?;
        }
        Ok(())
    }

    /// `document.confirm_equation`.
    pub(crate) async fn confirm_equation(
        self: Arc<Self>,
        _cx: Cx,
        i: ConfirmEquation,
    ) -> Result<Equation, CommandError> {
        let path = self.path(&i.file)?;
        blocking(move || {
            let o = self.find_object(&i.file, &path, &i.object)?;
            let known = self.read_equation(&i.file, &path, &o)?.unwrap_or_default();
            // Only what is in use can be confirmed: it may have changed since it was shown.
            if i.latex.is_none() || i.latex == known.latex {
                let new = i.latex.map(|latex| {
                    let board = Drawing::new(&self.board, self.bus.lock().clone());
                    Confirmation {
                        rect: o.rect,
                        drawn: board.signs(&latex).is_some(),
                        latex,
                    }
                });
                self.change_corrections(
                    &i.file,
                    Kind::Confirmed,
                    |all: &mut Vec<Confirmation>| {
                        all.retain(|c| same_box(&c.rect, &o).is_none());
                        all.extend(new);
                    },
                )?;
                self.tell_equation(&i.file, &o, &known, true);
            }
            self.equation_of(&i.file, &path, o, Some(known))
        })
        .await
    }
}
