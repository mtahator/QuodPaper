//! Equations as LaTeX, checked against the page (ADR-015, ADR-019).
//!
//! The formula model reads the picture of a formula at one size after the other until a reading is
//! proven to be the printed formula. Raw readings and what became of them are kept apart: a
//! reading of an older version is used again, but it is never taken for a checked one.

use std::path::Path;
use std::sync::Arc;

use ep_bus::CommandError;
use ep_bus::cache::cache_key;
use ep_document_contract::{DocObject, EquationCheck, EquationDoubt, intel_events};
use ep_document_core::intel::equation::{Print, Verdict, Why, judge, print::printed, tidy};
use ep_document_core::intel::formula::{self, FormulaModel, Gray, Reading};
use ep_document_core::intel::resize::{Filter, resize};
use ep_types::{BlobRef, Hash};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::drawing::Drawing;
use crate::{Document, backend_err};

/// Version of the cut-out, the lines and the reading.
const READING_IMPL: &str = "reading-2";
/// Version of the rule and of the choice among readings.
pub(crate) const RULE_IMPL: &str = "rule-4";
/// Those before: what a model made of an equation then is judged again and not asked again.
const RULES_BEFORE: [&str; 2] = ["rule-3", "rule-2"];
/// Sizes the picture is read at, as shares of 288 dots per inch, the best one first. Of 308
/// equations 0.55 read 130 right and 1 read 90; one of the two was right for 150.
const SIZES: [f64; 2] = [0.55, 1.0];

/// What is known of an equation.
#[allow(clippy::struct_excessive_bools)] // facts that do not depend on each other
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Known {
    /// The LaTeX; none when no reading came to its end.
    pub(crate) latex: Option<String>,
    /// Whether it is proven.
    pub(crate) check: EquationCheck,
    /// Why it is not proven.
    #[serde(default, deserialize_with = "doubt")]
    pub(crate) why: Option<EquationDoubt>,
    /// A picture model corrected it.
    pub(crate) corrected: bool,
    /// The picture model that looked at it: it is not asked again.
    pub(crate) looked_by: Option<String>,
    /// When nothing is proven and the model changed the reading: the one that is not used.
    #[serde(default)]
    pub(crate) other: Option<String>,
    /// The person picked one of the two.
    #[serde(default)]
    pub(crate) picked: bool,
    /// A model looked at it or the person wrote it, and it is not known to be drawn.
    #[serde(default)]
    pub(crate) undrawn: bool,
    /// What *likely right* asks beyond the correction was asked, or need not be.
    #[serde(default)]
    pub(crate) settled: bool,
    /// The LaTeX that was found likely right: a model and the characters of the PDF agree.
    #[serde(default)]
    pub(crate) likely: Option<String>,
    /// The person wrote the LaTeX (`edits.rs`); never kept with the readings.
    #[serde(skip)]
    pub(crate) edited: bool,
}

impl Known {
    /// The person is still to say which of two readings is the printed one.
    pub(crate) fn to_pick(&self) -> bool {
        self.other.is_some() && !self.picked
    }

    /// Not proven, and a model and the characters of the PDF agree on this LaTeX.
    pub(crate) fn is_likely(&self) -> bool {
        self.check != EquationCheck::Sure && self.likely.is_some() && self.likely == self.latex
    }

    /// A model looked at it, and what *likely right* asks beyond that is still to be asked.
    pub(crate) fn half_looked(&self) -> bool {
        self.looked_by.is_some()
            && !self.settled
            && !self.edited
            && !self.undrawn
            && self.check != EquationCheck::Sure
    }
}

/// A reason of an earlier version that is none any more counts as none.
pub(crate) fn doubt<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<EquationDoubt>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(v).ok())
}

/// Whether a reading is proven and, if not, why.
pub(crate) type Found = (EquationCheck, Option<EquationDoubt>);

/// Tell it from a verdict. In a box that may hold only a part (`part`)
/// nothing is.
pub(crate) fn found(v: &Verdict, part: bool) -> Found {
    let why = match v.why {
        Why::Same if part => EquationDoubt::Part,
        Why::Same => return (EquationCheck::Sure, None),
        Why::NoText => EquationDoubt::Scan,
        Why::NotDrawable => EquationDoubt::Undrawn,
        Why::NoMeasure => EquationDoubt::Few,
        Why::Points | Why::Letters | Why::OtherSigns | Why::SmallSigns => EquationDoubt::Signs,
        Why::Places | Why::Partner | Why::Elsewhere | Why::ChangedOver => EquationDoubt::Places,
        Why::Styles => EquationDoubt::Style,
        Why::Shapes | Why::Looks | Why::Twin => EquationDoubt::Looks,
    };
    (EquationCheck::Compare, Some(why))
}

/// The picture of a formula without its number, and how high a line of text is in it.
pub(crate) struct Cut {
    picture: Gray,
    line: u32,
    /// Points of the picture to a point of the page, and where the picture begins.
    scale: f32,
    from: (f32, f32),
    /// The part of the page it shows.
    rect: ep_types::PageRect,
    /// A part of the formula may be outside: then nothing is proven.
    pub(crate) open: bool,
}

fn reading_key(file: &BlobRef, o: &DocObject, model: &str, size: f64) -> Hash {
    // The box is part of the key: after OCR an object of the same id can be another formula.
    cache_key(
        "document.equation_reading",
        READING_IMPL,
        &json!({ "file": file.hash, "object": o.id, "rect": o.rect, "model": model, "size": size }),
    )
}

fn known_key(file: &BlobRef, o: &DocObject, model: &str) -> Hash {
    key_under(RULE_IMPL, file, o, model)
}

fn key_under(rule: &str, file: &BlobRef, o: &DocObject, model: &str) -> Hash {
    cache_key(
        "document.equation_known",
        rule,
        &json!({ "file": file.hash, "object": o.id, "rect": o.rect, "model": model, "reading": READING_IMPL, "sizes": SIZES }),
    )
}

/// One reading: every line of the picture read, and the lines joined. Not whole when a line was
/// cut off.
fn read(model: &dyn FormulaModel, cut: &Cut, size: f64) -> Result<Reading, String> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // positive, bounded
    let of = |v: u32| ((f64::from(v) * size) as u32).max(8);
    let small;
    let (g, line) = if (size - 1.0).abs() < 1e-9 {
        (&cut.picture, cut.line)
    } else {
        let p = &cut.picture;
        small = resize(p, of(p.width), of(p.height), Filter::Lanczos);
        (&small, of(cut.line))
    };
    let (mut lines, mut whole) = (Vec::new(), true);
    for (y0, y1) in formula::split_lines(g, line) {
        let r = model.latex(&g.rows(y0.saturating_sub(4), y1 + 4))?;
        whole &= r.whole;
        lines.push(tidy::ended(&r.latex));
    }
    Ok(Reading {
        latex: formula::join_lines(&lines),
        whole,
    })
}

impl Document {
    /// What was found out about an equation before.
    pub(crate) fn known_equation(&self, file: &BlobRef, o: &DocObject) -> Option<Known> {
        let (_, index) = self.renders.as_ref()?;
        let model = self.formula_id().unwrap_or("none");
        let v = index.get(&known_key(file, o, model))?;
        serde_json::from_value(v).ok()
    }

    /// What a picture model made of an equation under a rule before: its LaTeX is judged again,
    /// so nothing that was paid for is lost.
    fn looked_at_before(&self, file: &BlobRef, o: &DocObject, model: &str) -> Option<Known> {
        let (_, index) = self.renders.as_ref()?;
        RULES_BEFORE.iter().find_map(|rule| {
            let v = index.get(&key_under(rule, file, o, model))?;
            let k: Known = serde_json::from_value(v).ok()?;
            (k.looked_by.is_some() && k.latex.is_some()).then_some(k)
        })
    }

    /// Whether nothing is left to do for an equation: its check is done or, where nothing can be
    /// drawn, it was read.
    pub(crate) fn equation_done(&self, file: &BlobRef, o: &DocObject) -> bool {
        if let Some(judged) = self.edit_judged(file, o) {
            return judged || !self.board.is_there();
        }
        self.known_equation(file, o).is_some()
            || (!self.board.is_there()
                && self
                    .formula_id()
                    .is_some_and(|m| self.kept_reading(file, o, m, SIZES[0]).is_some()))
    }

    fn kept_reading(
        &self,
        file: &BlobRef,
        o: &DocObject,
        model: &str,
        size: f64,
    ) -> Option<Reading> {
        let (_, index) = self.renders.as_ref()?;
        let v = index.get(&reading_key(file, o, model, size))?;
        Some(Reading {
            latex: v.get("latex")?.as_str()?.to_string(),
            whole: v.get("whole")?.as_bool()?,
        })
    }

    /// The formula cut from a drawing of the page at 288 dots per inch, without its number.
    pub(crate) fn cut_equation(
        &self,
        file: &BlobRef,
        path: &Path,
        o: &DocObject,
    ) -> Result<Cut, CommandError> {
        let (sizes, _) = self.sizes(file.hash, path)?;
        let idx = Self::page_index_of(sizes.len(), o.rect.page)?;
        let size = sizes[idx as usize];
        let a = self.analysis(file, path)?;
        let mut r = Self::without_number(&a.pages[idx as usize], o);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // positive, bounded
        let width = ((size.width * 4.0) as u32).clamp(800, 8192);
        let bmp = self
            .backend()?
            .render(path, idx, width)
            .map_err(backend_err)?;
        #[allow(clippy::cast_precision_loss)]
        let s = bmp.width as f32 / size.width.max(1.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let px = |v: f32| (v * s).max(0.0).round() as u32;
        let pad = 3.0;
        let gray = Gray::from_bitmap(
            &bmp,
            px(r.x0 - pad),
            px(r.y0 - pad),
            px(r.x1 + pad),
            px(r.y1 + pad),
        );
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let line = (11.0 * s) as u32;
        // Ink that comes in from the rows above and below is left out. Where nothing on the page
        // tells whose it is, it may be a part of this formula.
        let (from, to, above, below) = formula::own_rows(&gray, line);
        let whose = |y: f32| self.someone_s(file, path, &a, o, &r, y);
        let mut open = above && !whose(r.y0 - pad) || below && !whose(r.y1 + pad);
        let gray = gray.rows(from, to);
        #[allow(clippy::cast_precision_loss)]
        let start = (px(r.x0 - pad) as f32, (px(r.y0 - pad) + from) as f32);
        open |= formula::over_the_edge(&gray);
        #[allow(clippy::cast_precision_loss)]
        {
            let top = px(r.y0 - pad) as f32;
            if above {
                r.y0 = r.y0.max((top + from as f32) / s + 2.0);
            }
            if below {
                r.y1 = r.y1.min((top + to as f32) / s - 2.0);
            }
        }
        // The printed number is cut off even when its box was not found in the text; then its
        // characters do not count either.
        let picture = formula::drop_number(&gray, line);
        if picture.width < gray.width {
            #[allow(clippy::cast_precision_loss)]
            let end = (px(r.x0 - pad) + picture.width) as f32 / s;
            r.x1 = r.x1.min(end + 1.0);
        }
        Ok(Cut {
            picture,
            line,
            scale: s,
            from: start,
            rect: r,
            open,
        })
    }

    /// Whether the height `y`, just above or below the formula in `r`, belongs to another equation
    /// or to a line of text.
    fn someone_s(
        &self,
        file: &BlobRef,
        path: &Path,
        a: &crate::intel::Analysis,
        o: &DocObject,
        r: &ep_types::PageRect,
        y: f32,
    ) -> bool {
        let there = |q: &ep_types::PageRect| {
            q.x0 < r.x1
                && q.x1 > r.x0
                && q.y0 < y + 2.0
                && q.y1 > y - 2.0
                && !(q.y0 - 2.0..q.y1 + 2.0).contains(&f32::midpoint(r.y0, r.y1))
        };
        let text = |t: &str| {
            t.split(|c: char| !c.is_alphabetic())
                .filter(|w| w.chars().count() > 3)
                .count()
                > 2
        };
        a.lines[(r.page - 1) as usize]
            .iter()
            .any(|l| there(&l.rect) && text(&l.text))
            || self
                .found_objects(file, path, r.page, true)
                .is_ok_and(|p| p.objects.iter().any(|q| q.id != o.id && there(&q.rect)))
    }

    /// The printed formula: its picture, and what the PDF holds of it (nothing for a scan).
    pub(crate) fn print_of(
        &self,
        file: &BlobRef,
        path: &Path,
        cut: &Cut,
    ) -> Result<Print, CommandError> {
        let idx = cut.rect.page - 1;
        let pdf = self.backend()?;
        let geom = pdf.page_geom(path, idx).map_err(backend_err)?;
        let set = pdf.setting(path, idx).map_err(backend_err)?;
        let scanned = {
            let a = self.analysis(file, path)?;
            a.sources.get(idx as usize) != Some(&ep_document_contract::TextSource::Pdf)
        };
        let mut around = cut.rect;
        (around.x0, around.y0) = (around.x0 - 2.0, around.y0 - 2.0);
        around.y1 += 2.0;
        let chars = if scanned {
            Vec::new()
        } else {
            printed(&geom, &set, &around)
        };
        let ((x, y), s) = (cut.from, cut.scale);
        let place =
            |r: &ep_types::PageRect| [r.x0 * s - x, r.y0 * s - y, r.x1 * s - x, r.y1 * s - y];
        Ok(Print::new(cut.picture.clone(), chars).placed(place))
    }

    /// An equation as LaTeX, and whether that is proven: what the person wrote, else the app's own
    /// reading.
    pub(crate) fn read_equation(
        &self,
        file: &BlobRef,
        path: &Path,
        o: &DocObject,
    ) -> Result<Option<Known>, CommandError> {
        match self.edited(file, path, o) {
            Some(k) => Ok(Some(k)),
            None => self.app_reading(file, path, o),
        }
    }

    /// The app's own reading of an equation: from the cache, else read and checked.
    /// `None` when the formula model is not installed, or failed on a line (such a formula is
    /// asked for again the next time).
    fn app_reading(
        &self,
        file: &BlobRef,
        path: &Path,
        o: &DocObject,
    ) -> Result<Option<Known>, CommandError> {
        if let Some(k) = self.known_equation(file, o) {
            return Ok(Some(k));
        }
        let Some(model) = self.formula_model() else {
            return Ok(None);
        };
        self.one_at_a_time(file, o, |key| match self.known_equation(file, o) {
            Some(k) => Ok(Some(k)),
            None => self.read_and_check(file, path, o, &model, key),
        })
    }

    /// Work on one equation: who asks for the same one meanwhile waits for it.
    pub(crate) fn one_at_a_time<T>(
        &self,
        file: &BlobRef,
        o: &DocObject,
        work: impl FnOnce(&Hash) -> T,
    ) -> T {
        let key = known_key(file, o, self.formula_id().unwrap_or("none"));
        let turn = self.equation_turns.lock().entry(key).or_default().clone();
        let out = {
            let _one = turn.lock();
            work(&key)
        };
        self.equation_turns.lock().remove(&key);
        out
    }

    pub(crate) fn keep_equation(&self, file: &BlobRef, o: &DocObject, key: &Hash, known: &Known) {
        self.keep_quietly(key, known);
        self.tell_equation(file, o, known, false);
    }

    /// Keep it without a word: more is still to come of the same work.
    pub(crate) fn keep_quietly(&self, key: &Hash, known: &Known) {
        if let Some((_, index)) = self.renders.as_ref() {
            let _ = index.put(key, &json!(known));
        }
    }

    /// Say what is known of an equation now; `by_hand`: because a person changed it.
    pub(crate) fn tell_equation(
        &self,
        file: &BlobRef,
        o: &DocObject,
        known: &Known,
        by_hand: bool,
    ) {
        if let Some(bus) = self.bus.lock().upgrade() {
            bus.events().publish(
                intel_events::EQUATION_CHECKED,
                json!({ "file": file.hash, "object": o.id, "page": o.rect.page,
                        "check": known.check, "looked_by": known.looked_by, "by_hand": by_hand }),
                ep_bus::Clock::now_ms(&ep_bus::SystemClock),
            );
        }
    }

    fn read_and_check(
        &self,
        file: &BlobRef,
        path: &Path,
        o: &DocObject,
        model: &Arc<dyn FormulaModel>,
        key: &Hash,
    ) -> Result<Option<Known>, CommandError> {
        let index = self.renders.as_ref().map(|r| &r.1);
        let cut = self.cut_equation(file, path, o)?;
        let board = Drawing::new(&self.board, self.bus.lock().clone());
        let print = if board.answered() {
            Some(self.print_of(file, path, &cut)?)
        } else {
            None
        };
        if let Some(mut k) = self.looked_at_before(file, o, model.id()) {
            if let Some((page, latex)) = print.as_ref().zip(k.latex.clone()) {
                let verdict = judge(page, &latex, &board);
                (k.check, k.why) = found(&verdict, o.doubtful || cut.open);
                if k.check == EquationCheck::Sure {
                    k.latex = Some(verdict.latex);
                    (k.other, k.undrawn) = (None, false);
                }
                if board.answered() {
                    self.keep_equation(file, o, key, &k);
                }
            }
            return Ok(Some(k));
        }
        // Without a drawing, or on a scan, nothing can be proven: one reading is enough.
        let provable = print.as_ref().is_some_and(|p| !p.chars.is_empty());
        let scan = print.as_ref().filter(|p| p.chars.is_empty());
        let scan = scan.map(|_| EquationDoubt::Scan);
        let mut best: Option<(i32, String, Option<EquationDoubt>)> = None;
        for size in SIZES {
            let reading = match self.kept_reading(file, o, model.id(), size) {
                Some(r) => r,
                None => match read(model.as_ref(), &cut, size) {
                    Ok(r) => {
                        if let Some(index) = index {
                            let _ = index.put(
                                &reading_key(file, o, model.id(), size),
                                &json!({ "latex": r.latex, "whole": r.whole }),
                            );
                        }
                        r
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "formula model failed on a line");
                        // An earlier size may have been read: it is shown, and not kept, so the
                        // rest is done the next time.
                        return Ok(best.map(|b| Known {
                            latex: Some(b.1),
                            check: EquationCheck::Compare,
                            ..Known::default()
                        }));
                    }
                },
            };
            if !reading.whole {
                continue;
            }
            let Some(page) = print.as_ref().filter(|_| provable) else {
                best = Some((0, reading.latex, scan));
                break;
            };
            let verdict = judge(page, &tidy::mend(&reading.latex, &board), &board);
            let (check, why) = found(&verdict, o.doubtful || cut.open);
            if check == EquationCheck::Sure {
                let known = Known {
                    latex: Some(verdict.latex),
                    check: EquationCheck::Sure,
                    ..Known::default()
                };
                self.keep_equation(file, o, key, &known);
                return Ok(Some(known));
            }
            // How far it is from the characters of the PDF; one that cannot be drawn comes last.
            // (Where a reading was right but not proven, this found it in 103 of 106 cases.)
            let far = verdict
                .drawn
                .as_ref()
                .map_or(i32::MAX, |d| page.far(&d.signs));
            if best.as_ref().is_none_or(|b| far < b.0) {
                best = Some((far, verdict.latex, why));
            }
        }
        let known = Known {
            why: best.as_ref().and_then(|b| b.2),
            latex: best.map(|b| b.1).filter(|l| !l.trim().is_empty()),
            check: EquationCheck::Compare,
            ..Known::default()
        };
        // Not kept when the window did not answer: the check is still to be done.
        if board.answered() {
            self.keep_equation(file, o, key, &known);
        }
        Ok(Some(known))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use ep_bus::{Bus, Cx, Recv};
    use ep_document_contract::{FormulaDrawn, ObjectRef};
    use ep_types::MediaType;
    use parking_lot::Mutex;

    use super::*;
    use crate::models::Lazy;

    /// The file, and the folder of the open project.
    struct OneFile(PathBuf, PathBuf);
    impl crate::BlobAccess for OneFile {
        fn path_of(&self, _: &Hash) -> Option<PathBuf> {
            Some(self.0.clone())
        }
        fn project(&self) -> Option<(String, PathBuf)> {
            Some(("p".into(), self.1.clone()))
        }
    }

    /// Writes down what it is shown, and always answers the same.
    struct Reader {
        seen: Arc<Mutex<Vec<u32>>>,
        whole: bool,
    }
    impl FormulaModel for Reader {
        fn id(&self) -> &'static str {
            "reader"
        }
        fn latex(&self, g: &Gray) -> Result<Reading, String> {
            self.seen.lock().push(g.width);
            Ok(Reading {
                latex: "x=1".into(),
                whole: self.whole,
            })
        }
    }

    struct Desk {
        doc: Arc<Document>,
        file: PathBuf,
        blob: BlobRef,
        object: DocObject,
        seen: Arc<Mutex<Vec<u32>>>,
        tmp: tempfile::TempDir,
        bus: Arc<Bus>,
    }

    fn desk(whole: bool) -> Option<Desk> {
        let dir = ep_testkit::pdfium()?;
        let file = ep_testkit::root().join("fixtures/documents/report-business.pdf");
        let tmp = tempfile::tempdir().unwrap();
        let pdf = crate::start_pdfium(&dir).unwrap();
        let blobs = OneFile(file.clone(), tmp.path().to_path_buf());
        let doc = Document::new(Arc::new(blobs), Some(pdf), Some(tmp.path())).unwrap();
        let seen = Arc::<Mutex<Vec<u32>>>::default();
        let model: Arc<dyn FormulaModel> = Arc::new(Reader {
            seen: seen.clone(),
            whole,
        });
        doc.models.write().formula = Some(Lazy::new("reader", vec![], move || Ok(model.clone())));
        let bus = Arc::new(Bus::default());
        doc.register(&bus).unwrap();
        let bytes = std::fs::read(&file).unwrap();
        Some(Desk {
            doc,
            blob: BlobRef {
                hash: Hash::of(&bytes),
                size: bytes.len() as u64,
                media_type: MediaType::pdf(),
            },
            file,
            // Any part of the page with print on it will do as "the formula".
            object: serde_json::from_value(json!({
                "id": "p1-equation-1", "kind": "equation", "score": 1.0, "order": 0,
                "rect": { "page": 1, "x0": 40.0, "y0": 40.0, "x1": 550.0, "y1": 200.0 },
                "label": null, "number": null, "text": "", "caption_rect": null
            }))
            .unwrap(),
            seen,
            tmp,
            bus,
        })
    }

    impl Desk {
        fn read(&self) -> Known {
            let k = self.doc.read_equation(&self.blob, &self.file, &self.object);
            k.unwrap().unwrap()
        }

        /// How many lines were read.
        fn lines(&self) -> usize {
            self.seen.lock().len()
        }

        /// A window that answers every question with "this cannot be drawn".
        fn open_window(&self) {
            let mut sub = self.bus.events().subscribe(intel_events::DRAW_FORMULA);
            let doc = self.doc.clone();
            std::thread::spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .build()
                    .unwrap();
                while let Recv::Event(e) = rt.block_on(sub.recv()) {
                    doc.board.answer(FormulaDrawn {
                        id: e.data["id"].as_u64(),
                        ..FormulaDrawn::default()
                    });
                }
            });
            self.doc.board.answer(FormulaDrawn::default());
        }
    }

    fn files_in(dir: &Path) -> usize {
        std::fs::read_dir(dir).map_or(0, |all| {
            all.flatten()
                .map(|f| match f.path() {
                    p if p.is_dir() => files_in(&p),
                    _ => 1,
                })
                .sum()
        })
    }

    #[tokio::test]
    async fn equations_are_read_together_and_no_picture_is_made() {
        let there = ep_testkit::file(".fixtures/papers/arxiv-2111.12066v2.pdf");
        let Some((mut d, paper)) = desk(true).zip(there) else {
            return;
        };
        let bytes = std::fs::read(&paper).unwrap();
        d.blob.hash = Hash::of(&bytes);
        d.blob.size = bytes.len() as u64;
        let blobs = OneFile(paper, d.tmp.path().to_path_buf());
        let pdf = crate::start_pdfium(&ep_testkit::pdfium().unwrap()).unwrap();
        let doc = Document::new(Arc::new(blobs), Some(pdf), Some(d.tmp.path())).unwrap();
        let most = |n: u32| ep_document_contract::ReadEquations {
            file: d.blob.clone(),
            most: n,
        };
        let pictures = || files_in(&d.tmp.path().join("images"));
        // Without the formula model there is nothing to read them with.
        let none = doc.clone().read_equations(Cx::test(), most(3)).await;
        assert!(none.unwrap().equations.len() > 3);
        assert_eq!(d.lines(), 0);
        let (seen, whole) = (d.seen.clone(), true);
        let model: Arc<dyn FormulaModel> = Arc::new(Reader { seen, whole });
        doc.models.write().formula = Some(Lazy::new("reader", vec![], move || Ok(model.clone())));
        doc.clone()
            .read_equations(Cx::test(), most(1))
            .await
            .unwrap();
        let one = d.lines();
        assert!(one > 0, "the first is read");
        doc.clone()
            .read_equations(Cx::test(), most(3))
            .await
            .unwrap();
        assert!(d.lines() > one, "and the others when more are asked for");
        assert_eq!(pictures(), 0);
    }

    #[test]
    fn without_a_window_an_equation_is_read_once_and_never_sure() {
        let Some(d) = desk(true) else { return };
        let k = d.read();
        assert_eq!(k.check, EquationCheck::Compare);
        assert!(k.latex.is_some());
        let once = d.lines();
        assert_eq!(once, 4, "one size, line by line");
        assert!(
            d.doc.known_equation(&d.blob, &d.object).is_none(),
            "the check is still to be done"
        );
        assert!(d.doc.equation_done(&d.blob, &d.object));
        d.open_window();
        assert!(
            !d.doc.equation_done(&d.blob, &d.object),
            "now it can be checked"
        );
        assert_eq!(d.read().check, EquationCheck::Compare);
        assert_eq!(d.lines(), 2 * once, "only the other size is read");
        assert!(d.doc.equation_done(&d.blob, &d.object));
        d.read();
        assert_eq!(d.lines(), 2 * once, "and nothing the third time");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_equation_that_was_checked_is_told() {
        let Some(mut d) = desk(true) else { return };
        d.with_eyes(Err(()));
        d.open_window();
        let mut told = d.bus.events().subscribe(intel_events::EQUATION_CHECKED);
        d.read();
        let Recv::Event(e) = told.recv().await else {
            panic!("nothing was told")
        };
        assert_eq!(e.data["object"], json!(d.object.id));
        assert_eq!(e.data["check"], json!("compare"));
        d.read();
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(200), told.recv())
                .await
                .is_err(),
            "told once"
        );
    }

    #[test]
    fn a_silent_window_leaves_the_check_open() {
        let Some(d) = desk(true) else { return };
        d.doc.board.answer(FormulaDrawn::default());
        assert_eq!(d.read().check, EquationCheck::Compare);
        assert!(d.doc.known_equation(&d.blob, &d.object).is_none());
    }

    #[test]
    fn a_reading_that_was_cut_off_is_not_shown() {
        let Some(d) = desk(false) else { return };
        d.open_window();
        let k = d.read();
        assert_eq!((k.latex, k.check), (None, EquationCheck::Compare));
    }

    /// A picture model that answers `said`, and counts how often it is asked.
    struct Eyes {
        asked: Arc<std::sync::atomic::AtomicUsize>,
        said: Result<&'static str, ()>,
    }
    impl crate::PictureModel for Eyes {
        fn who<'a>(
            &'a self,
            _: &'a ep_bus::Cx,
            _: Option<&'a Hash>,
        ) -> futures::future::BoxFuture<'a, Result<String, CommandError>> {
            Box::pin(async { Ok("eyes".into()) })
        }
        fn ask<'a>(
            &'a self,
            _: &'a ep_bus::Cx,
            _: Option<&'a Hash>,
            _: bool,
            _: &'a str,
            q: Vec<crate::Shown>,
        ) -> futures::future::BoxFuture<'a, Result<String, CommandError>> {
            assert!(
                q.iter()
                    .any(|p| matches!(p, crate::Shown::Png(b) if b.starts_with(b"\x89PNG")))
            );
            self.asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let said = self.said;
            Box::pin(async move {
                said.map(str::to_string)
                    .map_err(|()| CommandError::failed("server_failed", "no answer"))
            })
        }
        fn tried(&self, _: &ep_document_contract::EquationTrial) -> Result<(), CommandError> {
            Ok(())
        }
    }

    impl Desk {
        async fn correct(
            &self,
            consent: bool,
        ) -> Result<ep_document_contract::Equation, CommandError> {
            self.ask(consent, false).await
        }

        async fn ask(
            &self,
            consent: bool,
            by_itself: bool,
        ) -> Result<ep_document_contract::Equation, CommandError> {
            let object = ep_document_contract::ObjectRef {
                page: 1,
                id: self.object.id.clone(),
            };
            let i = ep_document_contract::CorrectEquation {
                file: self.blob.clone(),
                object,
                consent,
                by_itself,
            };
            self.doc
                .clone()
                .correct_equation(ep_bus::Cx::test(), i)
                .await
        }

        /// Use any object of the page as "the equation".
        fn with_eyes(
            &mut self,
            said: Result<&'static str, ()>,
        ) -> Arc<std::sync::atomic::AtomicUsize> {
            let page = self.doc.all_objects(&self.blob, &self.file).unwrap();
            self.object = page[0].objects[0].clone();
            let asked = Arc::<std::sync::atomic::AtomicUsize>::default();
            self.doc.use_picture_model(Arc::new(Eyes {
                asked: asked.clone(),
                said,
            }));
            asked
        }
    }

    fn kind(e: &CommandError) -> &str {
        match e {
            CommandError::Failed { kind, .. } => kind,
            _ => "",
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_picture_goes_out_only_with_consent_and_once() {
        use std::sync::atomic::Ordering::SeqCst;
        let Some(mut d) = desk(true) else { return };
        let asked = d.with_eyes(Ok("```latex\ny=2\n```"));
        assert_eq!(kind(&d.correct(false).await.unwrap_err()), "consent_needed");
        assert_eq!(kind(&d.correct(true).await.unwrap_err()), "not_drawn");
        assert_eq!(asked.load(SeqCst), 0, "nothing was sent");
        d.open_window();
        let e = d.correct(true).await.unwrap();
        assert_eq!(e.looked_by.as_deref(), Some("eyes"));
        assert_eq!(e.check, EquationCheck::Compare, "its word is no proof");
        let once = asked.load(SeqCst);
        assert!(once > 0);
        let again = d.correct(true).await.unwrap();
        assert_eq!((again.latex, again.looked_by), (e.latex, e.looked_by));
        assert_eq!(asked.load(SeqCst), once, "kept: it costs once");
        assert_eq!(d.read().looked_by.as_deref(), Some("eyes"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_first_reading_is_kept_and_the_person_picks() {
        let Some(mut d) = desk(true) else { return };
        d.with_eyes(Ok("```latex\ny=2\n```"));
        d.open_window();
        let first = d.read().latex.unwrap();
        let e = d.correct(true).await.unwrap();
        if e.other.is_none() {
            // The window here draws nothing, and what cannot be drawn is no choice.
            assert!(d.read().undrawn && !d.read().to_pick());
            let mut k = d.read();
            (k.latex, k.other, k.corrected) = (Some("y=2".into()), Some(first.clone()), true);
            let id = d.doc.formula_id().unwrap_or("none").to_owned();
            let key = known_key(&d.blob, &d.object, &id);
            d.doc.keep_equation(&d.blob, &d.object, &key, &k);
        }
        assert!(d.read().to_pick());
        let now = d.read().latex;
        assert!(d.confirm(now.as_deref()).await.confirmed);
        let i = |first| ep_document_contract::PickEquation {
            file: d.blob.clone(),
            object: ObjectRef {
                page: d.object.rect.page,
                id: d.object.id.clone(),
            },
            first,
        };
        let e = d
            .doc
            .clone()
            .pick_equation(Cx::test(), i(true))
            .await
            .unwrap();
        assert_eq!(e.latex.as_deref(), Some(&*first));
        assert_eq!(
            (e.other.as_deref(), e.corrected, e.picked),
            (Some("y=2"), false, true)
        );
        assert_eq!(e.check, EquationCheck::Compare, "a choice is no proof");
        let e = d
            .doc
            .clone()
            .pick_equation(Cx::test(), i(false))
            .await
            .unwrap();
        assert_eq!((e.latex.as_deref(), e.corrected), (Some("y=2"), true));
        assert!(!d.read().to_pick());
        assert!(
            !e.confirmed,
            "it went with the other one, also when this one is back"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_model_that_fails_changes_nothing() {
        let Some(mut d) = desk(true) else { return };
        d.with_eyes(Err(()));
        d.open_window();
        let before = d.read();
        assert_eq!(kind(&d.correct(true).await.unwrap_err()), "server_failed");
        assert_eq!(d.read(), before);
    }

    /// The letters printed in the box, as the window would draw them.
    fn window_that_draws_the_page(d: &Desk) {
        use base64::Engine as _;
        let cut = d.doc.cut_equation(&d.blob, &d.file, &d.object).unwrap();
        let print = d.doc.print_of(&d.blob, &d.file, &cut).unwrap();
        let signs = |text: &str| {
            // The sample is set in Helvetica.
            let sign = |c| format!(r#"<mi mathvariant="sans-serif">{c}</mi>"#);
            let all: String = text.chars().map(sign).collect();
            format!("<math><mrow>{all}</mrow></math>")
        };
        let (right, wrong) = (signs(&print.text), signs("zzz"));
        let picture = ep_document_contract::DrawnPicture {
            width: print.picture.width,
            height: print.picture.height,
            data: base64::engine::general_purpose::STANDARD.encode(&print.picture.data),
        };
        // The same signs in another picture: a bar where the letters are.
        let blank = {
            let g = &print.picture;
            let (w, h) = (g.width as usize, g.height as usize);
            let mut data = vec![255u8; w * h];
            data[w * (h / 2)..w * (h / 2 + 2)].fill(0);
            ep_document_contract::DrawnPicture {
                width: g.width,
                height: g.height,
                data: base64::engine::general_purpose::STANDARD.encode(&data),
            }
        };
        let mut sub = d.bus.events().subscribe(intel_events::DRAW_FORMULA);
        let doc = d.doc.clone();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap();
            while let Recv::Event(e) = rt.block_on(sub.recv()) {
                let mathml = match e.data["latex"].as_str() {
                    Some("right" | "alike") => Some(right.clone()),
                    Some("wrong") => Some(wrong.clone()),
                    _ => None,
                };
                let shown = match e.data["latex"].as_str() {
                    Some("alike") => &blank,
                    _ => &picture,
                };
                doc.board.answer(FormulaDrawn {
                    id: e.data["id"].as_u64(),
                    picture: mathml.as_ref().map(|_| shown.clone()),
                    mathml,
                    failed: false,
                });
            }
        });
        d.doc.board.answer(FormulaDrawn::default());
    }

    impl Desk {
        async fn write(&self, latex: Option<&str>) -> ep_document_contract::Equation {
            let i = ep_document_contract::EditEquation {
                file: self.blob.clone(),
                object: ObjectRef {
                    page: self.object.rect.page,
                    id: self.object.id.clone(),
                },
                latex: latex.map(str::to_owned),
            };
            let done = self.doc.clone().edit_equation(Cx::test(), i).await;
            done.unwrap()
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn what_a_person_wrote_is_proven_as_any_reading_and_never_changed() {
        use std::sync::atomic::Ordering::SeqCst;
        let Some(mut d) = desk(true) else { return };
        let asked = d.with_eyes(Ok("```latex\ny=2\n```"));
        window_that_draws_the_page(&d);
        let own = d.read();
        assert_eq!(own.check, EquationCheck::Compare);

        // Not proven: kept as it was written, and no model is asked.
        let e = d.write(Some(" wrong ")).await;
        let not = (Some("wrong"), EquationCheck::Compare, true);
        assert_eq!((e.latex.as_deref(), e.check, e.edited), not);
        assert!(!d.read().undrawn, "the connections may use it");
        let e = d.correct(true).await.unwrap();
        assert_eq!((e.latex.as_deref(), e.check, e.edited), not);
        assert_eq!((asked.load(SeqCst), e.looked_by), (0, None));

        // What cannot be drawn is kept too.
        let e = d.write(Some(r"\nothing{")).await;
        assert_eq!(e.latex.as_deref(), Some(r"\nothing{"));
        assert_eq!(e.check, EquationCheck::Compare);
        assert!(d.read().undrawn);

        // Proven, like any other.
        let e = d.write(Some("right")).await;
        assert_eq!((e.check, e.edited), (EquationCheck::Sure, true));

        // Another reading of the page finds it by its place, whatever the name of the box; a box
        // that moved is judged anew.
        let mut moved = d.object.clone();
        moved.id = "p1-equation-9".into();
        assert_eq!(d.doc.edit_judged(&d.blob, &moved), Some(true));
        moved.rect.x1 += 1.0;
        assert_eq!(d.doc.edit_judged(&d.blob, &moved), Some(false));
        let k = d.doc.edits(&d.blob).known(&moved).unwrap();
        assert_eq!((k.check, k.edited), (EquationCheck::Compare, true));
        moved.rect.y0 += 300.0;
        moved.rect.y1 += 300.0;
        assert!(d.doc.edits(&d.blob).known(&moved).is_none());

        // A new reading of the app does not come in its place.
        let id = d.doc.formula_id().unwrap_or("none").to_owned();
        let key = known_key(&d.blob, &d.object, &id);
        d.doc.keep_equation(&d.blob, &d.object, &key, &own);
        assert_eq!(d.read().latex.as_deref(), Some("right"));

        // Back to the app's reading.
        let e = d.write(None).await;
        assert_eq!((e.latex, e.edited), (own.latex.clone(), false));
        assert_eq!(d.read(), own);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn what_a_person_wrote_is_there_after_a_restart_and_judged_when_a_window_can_draw() {
        let Some(mut d) = desk(true) else { return };
        d.with_eyes(Err(()));
        let e = d.write(Some("right")).await;
        assert_eq!((e.check, e.edited), (EquationCheck::Compare, true));
        assert_eq!(d.lines(), 0, "nothing had to be read for it");
        assert!(d.doc.equation_done(&d.blob, &d.object));
        assert!(d.read().undrawn, "nobody has drawn it yet");

        let blobs = OneFile(d.file.clone(), d.tmp.path().to_path_buf());
        let pdf = crate::start_pdfium(&ep_testkit::pdfium().unwrap()).unwrap();
        // Also without the results that were kept: an edit is not one of them.
        let empty = tempfile::tempdir().unwrap();
        d.doc = Document::new(Arc::new(blobs), Some(pdf), Some(empty.path())).unwrap();
        d.bus = Arc::new(Bus::default());
        d.doc.register(&d.bus).unwrap();
        assert_eq!(d.read().latex.as_deref(), Some("right"));
        window_that_draws_the_page(&d);
        assert!(!d.doc.equation_done(&d.blob, &d.object));
        assert_eq!(d.read().check, EquationCheck::Sure);
        assert!(d.doc.equation_done(&d.blob, &d.object));
    }

    impl Desk {
        async fn confirm(&self, latex: Option<&str>) -> ep_document_contract::Equation {
            let i = ep_document_contract::ConfirmEquation {
                file: self.blob.clone(),
                object: ObjectRef {
                    page: self.object.rect.page,
                    id: self.object.id.clone(),
                },
                latex: latex.map(str::to_owned),
            };
            let done = self.doc.clone().confirm_equation(Cx::test(), i).await;
            done.unwrap()
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn what_a_person_confirms_is_their_word_and_no_proof() {
        use std::sync::atomic::Ordering::SeqCst;
        let Some(mut d) = desk(true) else { return };
        let asked = d.with_eyes(Ok("```latex\nwrong\n```"));
        window_that_draws_the_page(&d);
        let own = d.read();
        let latex = own.latex.clone().unwrap();
        let e = d.confirm(Some(&latex)).await;
        assert_eq!((e.confirmed, e.check), (true, EquationCheck::Compare));
        assert_eq!(d.read(), own, "nothing else changes");

        // No model is asked about it.
        let e = d.correct(true).await.unwrap();
        assert_eq!((e.latex.as_deref(), e.confirmed), (Some(&*latex), true));
        assert_eq!(asked.load(SeqCst), 0);

        // Pressed again it is off, and the model may look at it.
        assert!(!d.confirm(None).await.confirmed);
        let e = d.correct(true).await.unwrap();
        assert!(asked.load(SeqCst) > 0 && !e.confirmed);

        // What was not on screen is not confirmed.
        assert!(!d.confirm(Some("something else")).await.confirmed);

        // It is there after a restart, for the same LaTeX only.
        let now = d.read().latex.unwrap();
        assert!(d.confirm(Some(&now)).await.confirmed);
        let blobs = OneFile(d.file.clone(), d.tmp.path().to_path_buf());
        let pdf = crate::start_pdfium(&ep_testkit::pdfium().unwrap()).unwrap();
        let again = Document::new(Arc::new(blobs), Some(pdf), None).unwrap();
        let kept = again.confirmed(&d.blob);
        assert!(kept.of(&d.object, Some(&now)).is_some());
        assert!(kept.of(&d.object, Some("x=2")).is_none());

        // Another LaTeX takes it away for good.
        let e = d.write(Some("right")).await;
        assert_eq!((e.check, e.confirmed), (EquationCheck::Sure, false));
        assert!(!d.write(None).await.confirmed);

        // Sure and confirmed: both are kept, and the proof is there when the tick is taken off.
        d.write(Some("right")).await;
        let e = d.confirm(Some("right")).await;
        assert_eq!((e.check, e.confirmed), (EquationCheck::Sure, true));
        let e = d.confirm(None).await;
        assert_eq!((e.check, e.confirmed), (EquationCheck::Sure, false));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_confirmed_reading_that_cannot_be_drawn_is_said_to_be_so() {
        let Some(mut d) = desk(true) else { return };
        d.with_eyes(Err(()));
        window_that_draws_the_page(&d);
        for (latex, drawn) in [("wrong", true), (r"\nothing{", false)] {
            d.write(Some(latex)).await;
            d.confirm(Some(latex)).await;
            let all = d.doc.confirmed(&d.blob);
            let c = all.of(&d.object, Some(latex)).unwrap();
            assert_eq!(c.drawn, drawn);
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn it_says_why_it_is_not_proven() {
        let Some(mut d) = desk(true) else { return };
        d.with_eyes(Err(()));
        window_that_draws_the_page(&d);
        assert_eq!(d.write(Some("right")).await.why, None);
        assert_eq!(d.write(Some("wrong")).await.why, Some(EquationDoubt::Few));
        assert_eq!(
            d.write(Some(r"\nothing{")).await.why,
            Some(EquationDoubt::Undrawn)
        );
        // A verdict kept without a reason shows none.
        let old =
            json!({ "latex": "x", "check": "compare", "corrected": false, "looked_by": null });
        let old: Known = serde_json::from_value(old).unwrap();
        assert_eq!(old.why, None);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn what_a_model_made_under_an_older_rule_is_judged_again_and_not_asked_again() {
        use std::sync::atomic::Ordering::SeqCst;
        let Some(mut d) = desk(true) else { return };
        let asked = d.with_eyes(Ok("```latex\nwrong\n```"));
        window_that_draws_the_page(&d);
        let model = d.doc.formula_id().unwrap_or("none").to_owned();
        let key = key_under(RULES_BEFORE[0], &d.blob, &d.object, &model);
        let k = Known {
            latex: Some("right".into()),
            corrected: true,
            looked_by: Some("m".into()),
            other: Some("wrong".into()),
            ..Known::default()
        };
        d.doc.keep_equation(&d.blob, &d.object, &key, &k);
        let now = d.read();
        assert_eq!((now.check, now.why), (EquationCheck::Sure, None));
        assert_eq!((now.looked_by.as_deref(), now.other), (Some("m"), None));
        d.correct(true).await.unwrap();
        assert_eq!(asked.load(SeqCst), 0);
    }
    /// A picture model that has an answer for each kind of question.
    struct Looks {
        /// To the correction.
        first: &'static str,
        /// To the comparison; an error stands for the limit of the paper.
        whole: Mutex<Result<&'static str, ()>>,
        asked: Mutex<Vec<&'static str>>,
    }
    impl crate::PictureModel for Looks {
        fn who<'a>(
            &'a self,
            _: &'a Cx,
            _: Option<&'a Hash>,
        ) -> futures::future::BoxFuture<'a, Result<String, CommandError>> {
            Box::pin(async { Ok("eyes".into()) })
        }
        fn ask<'a>(
            &'a self,
            _: &'a Cx,
            _: Option<&'a Hash>,
            _: bool,
            system: &'a str,
            q: Vec<crate::Shown>,
        ) -> futures::future::BoxFuture<'a, Result<String, CommandError>> {
            let (kind, said) = if system.starts_with("You compare two pictures") {
                assert!(matches!(&q[..], [crate::Shown::Png(_)]), "one picture");
                ("whole", *self.whole.lock())
            } else if system.starts_with("You are a proofreader") {
                ("first", Ok(self.first))
            } else {
                ("copy", Ok("```latex\nalike\n```"))
            };
            self.asked.lock().push(kind);
            Box::pin(async move {
                said.map(str::to_owned)
                    .map_err(|()| CommandError::failed("paper_limit", "no more"))
            })
        }
        fn tried(&self, _: &ep_document_contract::EquationTrial) -> Result<(), CommandError> {
            Ok(())
        }
    }
    impl Looks {
        fn given(&self, kind: &str) -> usize {
            self.asked.lock().iter().filter(|k| **k == kind).count()
        }
    }

    const SAME: &str = r#"{"differences": [], "same": true}"#;

    /// A desk whose equation has the signs of the page and another picture, so that it is not
    /// proven; `known`: what an earlier build kept.
    fn alike(first: &'static str, whole: Result<&'static str, ()>) -> Option<(Desk, Arc<Looks>)> {
        let mut d = desk(true)?;
        d.with_eyes(Err(()));
        let eyes = Arc::new(Looks {
            first,
            whole: Mutex::new(whole),
            asked: Mutex::default(),
        });
        d.doc.use_picture_model(eyes.clone());
        window_that_draws_the_page(&d);
        let model = d.doc.formula_id().unwrap_or("none").to_owned();
        let key = known_key(&d.blob, &d.object, &model);
        let k = Known {
            latex: Some("alike".into()),
            ..Known::default()
        };
        d.doc.keep_equation(&d.blob, &d.object, &key, &k);
        Some((d, eyes))
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn likely_right_takes_two_looks_and_the_characters_of_the_page() {
        let Some((d, eyes)) = alike("SAME", Ok(SAME)) else {
            return;
        };
        let e = d.correct(true).await.unwrap();
        assert_eq!((e.likely, e.half_looked), (true, false));
        assert_eq!(e.check, EquationCheck::Compare, "it is no proof");
        assert_eq!(eyes.given("whole"), 1);
        d.correct(true).await.unwrap();
        assert_eq!(eyes.given("whole"), 1, "it costs once");
        // Another LaTeX has not earned it.
        assert!(!d.write(Some("wrong")).await.likely);

        // The comparison names a difference.
        let no = r#"{"differences": ["A has 2, B has 3"], "same": false}"#;
        let (d, _) = alike("SAME", Ok(no)).unwrap();
        let e = d.correct(true).await.unwrap();
        assert_eq!((e.likely, e.half_looked), (false, false));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn at_the_limit_there_is_no_mark_and_the_correction_is_kept() {
        let Some((d, eyes)) = alike("SAME", Err(())) else {
            return;
        };
        let e = d.correct(true).await.unwrap();
        assert_eq!(e.looked_by.as_deref(), Some("eyes"));
        assert_eq!((e.likely, e.half_looked), (false, true));
        // Asked for again, with room for it: one look and the comparison, and no correction.
        *eyes.whole.lock() = Ok(SAME);
        eyes.asked.lock().clear();
        let e = d.correct(true).await.unwrap();
        assert_eq!((e.likely, e.half_looked), (true, false));
        assert_eq!(*eyes.asked.lock(), ["first", "whole"]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn what_an_older_build_looked_at_is_asked_only_what_is_missing_and_only_on_a_press() {
        let Some((d, eyes)) = alike("SAME", Ok(SAME)) else {
            return;
        };
        let model = d.doc.formula_id().unwrap_or("none").to_owned();
        let key = known_key(&d.blob, &d.object, &model);
        let old =
            json!({ "latex": "alike", "check": "compare", "corrected": false, "looked_by": "m" });
        let old: Known = serde_json::from_value(old).unwrap();
        d.doc.keep_equation(&d.blob, &d.object, &key, &old);
        assert!(d.read().half_looked());
        d.ask(true, true).await.unwrap();
        assert!(eyes.asked.lock().is_empty(), "not by itself");
        let e = d.correct(true).await.unwrap();
        assert_eq!((e.likely, e.looked_by.as_deref()), (true, Some("m")));
        assert_eq!(*eyes.asked.lock(), ["first", "whole"]);

        // Other signs than the page has: nothing is asked for it.
        let old = Known {
            latex: Some("wrong".into()),
            ..old
        };
        d.doc.keep_equation(&d.blob, &d.object, &key, &old);
        eyes.asked.lock().clear();
        let e = d.correct(true).await.unwrap();
        assert_eq!((e.likely, e.half_looked), (false, false));
        assert!(eyes.asked.lock().is_empty());
    }
}
