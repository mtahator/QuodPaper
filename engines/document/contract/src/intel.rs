//! Document intelligence (P1.M4): background preparation and what it finds — objects on the page
//! (figures, tables, equations, headings…), the generated outline and jump lists, mentions of
//! figures and tables in the text, citation markers and the reference list, OCR of scanned pages,
//! equations as LaTeX and tables as cells.
//!
//! Deterministic first: the PDF's own text, outline and printed labels; the layout, OCR and
//! formula models (ADR-007) fill what the text cannot give. Positions are in page space.

use ep_types::{BlobRef, PagePoint, PageQuad, PageRect};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::OutlineItem;

// ------------------------------------------------------------------------- preparation ----

/// A stage of background preparation, in the order they run.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// Characters of every page; marks pages without a usable text layer.
    Text,
    /// Section headings (the generated outline).
    Outline,
    /// Figures, tables, equations and the rest, by the layout model.
    Objects,
    /// Text for pages that have none (scanned).
    Ocr,
    /// Reference list, citation markers and mentions of figures, tables and equations.
    Links,
    /// LaTeX of every equation (the formula model, ADR-015).
    Equations,
}

/// How a stage stands for one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StageStatus {
    /// Not started.
    Pending,
    /// Running now.
    Running,
    /// Finished.
    Done,
    /// Not possible here (e.g. the layout model is not downloaded); `note` says why.
    Skipped,
    /// Failed; `note` says why. Other stages still run.
    Failed,
}

/// One stage's state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StageState {
    /// Which stage.
    pub stage: Stage,
    /// Where it stands.
    pub status: StageStatus,
    /// Pages done.
    pub done: u32,
    /// Pages to do.
    pub total: u32,
    /// Why it was skipped or failed.
    #[serde(default)]
    pub note: Option<String>,
}

/// Input of `document.prepare`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PrepareRequest {
    /// The file.
    pub file: BlobRef,
    /// Pages to do first (the ones in view).
    #[serde(default)]
    pub first_pages: Vec<u32>,
}

/// Output of `document.prepare` (and `document.preparation`): every stage's state. The call
/// streams a `StageState` each time a stage moves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Preparation {
    /// The file.
    pub file: BlobRef,
    /// Stages in order.
    pub stages: Vec<StageState>,
    /// Pages without a usable text layer (scanned), 1-based.
    pub image_only_pages: Vec<u32>,
}

// ----------------------------------------------------------------------------- objects ----

/// What an object on the page is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ObjectKind {
    /// A figure, picture or chart.
    Figure,
    /// A table.
    Table,
    /// A displayed equation.
    Equation,
    /// A section heading.
    Heading,
    /// The paper's title.
    Title,
    /// A figure or table caption.
    Caption,
    /// A paragraph of body text.
    Text,
    /// A list item.
    ListItem,
    /// A footnote.
    Footnote,
    /// Running header or footer.
    PageFurniture,
    /// Program code or an algorithm.
    Code,
    /// A numbered statement: theorem, lemma, definition, proposition, corollary, box.
    Statement,
}

/// An object on a page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DocObject {
    /// Stable within the file: `p<page>-<kind>-<n>`.
    pub id: String,
    /// What it is.
    pub kind: ObjectKind,
    /// Where it is.
    pub rect: PageRect,
    /// Printed label: "Figure 3", "Table 2", "(7)", "4.2".
    #[serde(default)]
    pub label: Option<String>,
    /// The number alone: "3", "2", "7", "4.2".
    #[serde(default)]
    pub number: Option<String>,
    /// Figures and tables: the caption text; headings: the heading text.
    #[serde(default)]
    pub text: Option<String>,
    /// The caption's box.
    #[serde(default)]
    pub caption_rect: Option<PageRect>,
    /// Detector confidence 0–1 (1 when found from the text alone).
    pub score: f32,
    /// Position in reading order on the page (0 = first).
    pub order: u32,
    /// The pieces a figure was merged from (panels drawn as separate pictures); empty when whole.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<PageRect>,
    /// Lettered panels ("a", "B") with their boxes, when they could be found.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub panels: Vec<Panel>,
    /// Equations: the box may not hold one whole equation. Its reading is then never `sure`, and
    /// it is not sent to a model unasked.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub doubtful: bool,
}

/// One lettered panel of a figure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Panel {
    /// The letter as printed, without brackets ("a", "B").
    pub letter: String,
    /// Its box.
    pub rect: PageRect,
}

/// Objects of one page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PageObjects {
    /// 1-based page.
    pub page: u32,
    /// In reading order.
    pub objects: Vec<DocObject>,
    /// The layout model ran on this page (otherwise only text-derived objects are listed).
    pub detected: bool,
}

/// Input naming one page of a file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ObjectsRequest {
    /// The file.
    pub file: BlobRef,
    /// 1-based page.
    pub page: u32,
}

/// Input of `document.region`: a point (click) or a rectangle (drag) on a page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RegionRequest {
    /// The file.
    pub file: BlobRef,
    /// 1-based page.
    pub page: u32,
    /// A clicked point.
    #[serde(default)]
    pub point: Option<PagePoint>,
    /// A dragged rectangle.
    #[serde(default)]
    pub rect: Option<PageRect>,
    /// Width of the cropped image in pixels (default 800).
    #[serde(default)]
    pub width_px: Option<u32>,
    /// Paper colours for a dark paper (as `document.render`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colors: Option<crate::PageColors>,
    /// Crop exactly `rect` (a known object's box) instead of snapping a drag to the object it
    /// covers best.
    #[serde(default)]
    pub exact: bool,
}

/// Output of `document.region`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RegionHit {
    /// The object under the point or best covering the rectangle, if any.
    #[serde(default)]
    pub object: Option<DocObject>,
    /// The region (the object's box, or the dragged rectangle).
    pub rect: PageRect,
    /// The region as a PNG.
    pub image: BlobRef,
    /// Text inside the region.
    pub text: String,
}

/// Output of `document.contents`: what the paper contains, for navigation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Contents {
    /// Section headings found in the text (used when the PDF has no bookmarks).
    pub sections: Vec<OutlineItem>,
    /// Figures in order.
    pub figures: Vec<DocObject>,
    /// Tables in order.
    pub tables: Vec<DocObject>,
    /// Numbered equations in order.
    pub equations: Vec<DocObject>,
}

/// Input naming a file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FileOnly {
    /// The file.
    pub file: BlobRef,
}

// ------------------------------------------------------------------- mentions and refs ----

/// What a mention points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MentionKind {
    /// "Fig. 3", "Figure 3(b)", "Figs. 2–4".
    Figure,
    /// "Table 2".
    Table,
    /// "Eq. (5)", "Equation 5", "(5)" after "in".
    Equation,
    /// "Section 4.2", "Sec. 4".
    Section,
    /// "Appendix A", "Appendix B.2".
    Appendix,
    /// "Theorem 1", "Lemma 2", "Definition 3", "Proposition 4", "Corollary 5", "Box 1".
    Statement,
    /// "Algorithm 2".
    Algorithm,
    /// "Supplementary Data 3", "Supplementary Note 2": material that is not in the PDF.
    Supplementary,
}

/// Why a mentioned thing has no place in this PDF.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Missing {
    /// In the supplementary material ("Figure S7", "Supplementary Table 2").
    Supplementary,
    /// A number beyond what the paper has ("Figure 9" in a paper with 6 figures).
    NotInPaper,
}

/// One number of a mention and what it points at.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MentionTarget {
    /// The number as printed, with its prefix ("3", "S7", "A.2").
    pub number: String,
    /// The panel letter, when the mention names one ("Fig. 2B" → "B").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel: Option<String>,
    /// The object, when found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object: Option<ObjectRef>,
    /// Why there is none, when that is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing: Option<Missing>,
    /// Set when the language model changed or added this link (see `document.link_overrides`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<LinkReview>,
}

/// A mention of a figure, table, equation or section in the text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Mention {
    /// What kind.
    pub kind: MentionKind,
    /// The text as printed ("Fig. 3(b)").
    pub text: String,
    /// Numbers referred to ("3"; "2", "3", "4" for a range).
    pub numbers: Vec<String>,
    /// Where it is (one quad per line piece).
    pub quads: Vec<PageQuad>,
    /// The object it refers to (the first number's), when found: `(page, object id)`.
    /// Deprecated since 0.5.0: read `targets`, which has every number.
    #[serde(default)]
    pub target: Option<ObjectRef>,
    /// Every number with its object, in the order printed ("Figs. 4–7" → four).
    #[serde(default)]
    pub targets: Vec<MentionTarget>,
    /// The words naming the kind ("Fig.", "Theorem", "Supplementary Table").
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub word: String,
}

/// A reference to an object in the same file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ObjectRef {
    /// 1-based page.
    pub page: u32,
    /// The object's id.
    pub id: String,
}

/// How a citation is printed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MarkerStyle {
    /// "[12]", "[3–5, 9]", "Ref. 12".
    #[default]
    Bracket,
    /// Raised small numbers: "emissions¹²".
    Superscript,
    /// "(Smith et al., 2020a, b; Lee, 2019)".
    AuthorYear,
    /// "Smith et al. (2020)".
    Narrative,
    /// Found from the PDF's own link into the reference list.
    Link,
}

/// What the language model said about a link (A6), kept with the link it changed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LinkReview {
    /// The override's id (for `document.clear_link_override`).
    pub id: String,
    /// `changed`, `added` or `unsure`.
    pub verdict: OverrideKind,
    /// Why, in a few words, as the model said it.
    #[serde(default)]
    pub why: String,
    /// The model that said it.
    #[serde(default)]
    pub model: String,
}

/// An in-text citation marker ("[12]", "[3–5, 9]", "(Smith et al., 2020)").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CitationMarker {
    /// The text as printed.
    pub text: String,
    /// Where it is.
    pub quads: Vec<PageQuad>,
    /// Indexes into the reference list (0-based), in order.
    pub entries: Vec<u32>,
    /// How it is printed.
    #[serde(default)]
    pub style: MarkerStyle,
    /// 1 when the code is sure; lower when a link had to be guessed (a surname shared by entries).
    #[serde(default = "one")]
    pub confidence: f32,
    /// Set when the language model changed, added or doubted this link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<LinkReview>,
}

/// Input of `document.add_links_checked`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AddLinksChecked {
    /// File content.
    pub file: BlobRef,
    /// One word for each thing looked at; the asker makes it from all that the question was made
    /// of, so what changed since has another one.
    pub checked: Vec<String>,
}

/// The citation markers of one page (`document.paper_markers`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PageCitations {
    /// 1-based page.
    pub page: u32,
    /// Its markers, as `document.citation_markers` gives them.
    pub markers: Vec<CitationMarker>,
}

fn one() -> f32 {
    1.0
}

/// One entry of the reference list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Reference {
    /// 0-based position in the list.
    pub index: u32,
    /// Printed label: "12" for "[12]", or `None` for author–year lists.
    #[serde(default)]
    pub label: Option<String>,
    /// The whole entry, line breaks joined.
    pub text: String,
    /// Authors as printed (surnames first when the entry gives them that way).
    #[serde(default)]
    pub authors: Vec<String>,
    /// Year.
    #[serde(default)]
    pub year: Option<String>,
    /// The letter after the year that tells apart two entries of one author and year ("2021a").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year_suffix: Option<String>,
    /// Other names the entry is cited by: an organisation's acronym ("EC" for "European
    /// Commission (EC)"), the first author as printed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    /// Title (best guess).
    #[serde(default)]
    pub title: Option<String>,
    /// DOI, lowercase.
    #[serde(default)]
    pub doi: Option<String>,
    /// arXiv identifier.
    #[serde(default)]
    pub arxiv: Option<String>,
    /// Web address in the entry.
    #[serde(default)]
    pub url: Option<String>,
    /// 1-based page of the entry's first line.
    pub page: u32,
    /// The entry's box on that page.
    pub rect: PageRect,
}

// --------------------------------------------------------------------- equations, tables ----

/// Input of `document.equation`: an equation object, or a printed number.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EquationRequest {
    /// The file.
    pub file: BlobRef,
    /// The object, as returned by `document.objects`.
    #[serde(default)]
    pub object: Option<ObjectRef>,
    /// Or the printed number ("12", "2.3").
    #[serde(default)]
    pub number: Option<String>,
}

/// Input of `document.correct_equation`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CorrectEquation {
    /// The file.
    pub file: BlobRef,
    /// The object, as returned by `document.objects`.
    pub object: ObjectRef,
    /// The person agreed that the picture and the LaTeX go to the model chosen for equations.
    #[serde(default)]
    pub consent: bool,
    /// The app does this by itself, behind the connections: only a model that passed the check and
    /// that the person allowed it for, and only up to the limit of the paper.
    #[serde(default)]
    pub by_itself: bool,
}

/// Input of `document.pick_equation`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PickEquation {
    /// The file.
    pub file: BlobRef,
    /// The object, as returned by `document.objects`.
    pub object: ObjectRef,
    /// The first reading; else the one the model corrected.
    pub first: bool,
}

/// Input of `document.edit_equation`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EditEquation {
    /// The file.
    pub file: BlobRef,
    /// The object, as returned by `document.objects`.
    pub object: ObjectRef,
    /// What the person wrote; none: back to the app's own reading.
    #[serde(default)]
    pub latex: Option<String>,
}

/// Input of `document.confirm_equation`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConfirmEquation {
    /// The file.
    pub file: BlobRef,
    /// The object, as returned by `document.objects`.
    pub object: ObjectRef,
    /// The LaTeX that the person saw and confirms; when another one is in use by now, nothing is
    /// kept. None: the confirmation is taken back.
    #[serde(default)]
    pub latex: Option<String>,
}

/// Output of `document.try_equation_model`: what the model did with a few made-up equations.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EquationTrial {
    /// The model.
    pub model: String,
    /// The verdict.
    pub fit: EquationFit,
    /// Equations that were right at the end.
    pub right: u32,
    /// Equations it was asked about.
    pub of: u32,
    /// Time for one equation (the median).
    pub ms: u32,
    /// Every one meant what is printed at the end: it may differ in style alone. Good enough for
    /// the connections, however quick it is.
    #[serde(default)]
    pub keeps_meaning: bool,
}

/// Whether a picture model is fit for correcting equations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EquationFit {
    /// Right often enough, and quick enough.
    Suitable,
    /// It leaves mistakes, or makes new ones.
    Mistakes,
    /// It takes too long.
    Slow,
}

/// Output of `document.equation` and `document.correct_equation`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[allow(clippy::struct_excessive_bools)] // facts that do not depend on each other
pub struct Equation {
    /// The equation object.
    pub object: DocObject,
    /// 1-based page.
    pub page: u32,
    /// LaTeX from the formula model, when it is available and the conversion succeeded.
    #[serde(default)]
    pub latex: Option<String>,
    /// Why there is no LaTeX.
    #[serde(default)]
    pub note: Option<String>,
    /// The equation as a PNG.
    pub image: BlobRef,
    /// Text of the equation from the PDF (often partial for math).
    pub text: String,
    /// Whether the LaTeX was proven to be the printed formula (ADR-019).
    #[serde(default)]
    pub check: EquationCheck,
    /// Why it is not proven; none when it is, or when nobody noted it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<EquationDoubt>,
    /// A picture model changed the first reading.
    #[serde(default)]
    pub corrected: bool,
    /// The picture model that compared the LaTeX with the page, if one did.
    #[serde(default)]
    pub looked_by: Option<String>,
    /// The model changed the reading and neither is proven: the reading that is not in `latex`
    /// (the first one when `corrected`). `document.pick_equation` changes them over.
    #[serde(default)]
    pub other: Option<String>,
    /// The person picked one of the two.
    #[serde(default)]
    pub picked: bool,
    /// Not proven, but likely right: a model saw no difference, asked twice, and the characters of
    /// the PDF agree (ADR-019).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub likely: bool,
    /// A model looked at it, and was not yet asked what `likely` needs: `document.correct_equation`
    /// asks only that.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub half_looked: bool,
    /// The person wrote the LaTeX (`document.edit_equation`). It is checked as any reading is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub edited: bool,
    /// The person confirmed that this LaTeX is the printed formula (`document.confirm_equation`).
    /// That is their word, and no proof: `check` stays as it is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub confirmed: bool,
}

/// Input of `document.read_equations`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadEquations {
    /// The file.
    pub file: BlobRef,
    /// Only the first so many equations are read.
    pub most: u32,
}

/// Output of `document.known_equations` and `document.read_equations`: the equations `document.contents` lists, in its order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KnownEquations {
    /// One for each.
    pub equations: Vec<KnownEquation>,
}

/// What is known of one equation. Nothing is read or drawn to tell it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[allow(clippy::struct_excessive_bools)] // each says one thing the list shows
pub struct KnownEquation {
    /// The object, as `document.objects` names it.
    pub object: String,
    /// 1-based page.
    pub page: u32,
    /// It was read and checked. If not, the rest says nothing yet.
    pub read: bool,
    /// Its LaTeX, if the reading came to its end.
    #[serde(default)]
    pub latex: Option<String>,
    /// Whether the LaTeX was proven to be the printed formula.
    #[serde(default)]
    pub check: EquationCheck,
    /// The picture model that looked at it: it is not asked again.
    #[serde(default)]
    pub looked_by: Option<String>,
    /// A model changed the reading, neither is proven, and the person has not picked one.
    #[serde(default)]
    pub to_pick: bool,
    /// Not proven, but likely right: a model saw no difference, asked twice, and the characters of
    /// the PDF agree (ADR-019).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub likely: bool,
    /// A model looked at it, and was not yet asked what `likely` needs: `document.correct_equation`
    /// asks only that.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub half_looked: bool,
    /// Its box may not hold one whole equation (`DocObject::doubtful`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub doubtful: bool,
    /// The person wrote its LaTeX: no model is asked about it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub edited: bool,
    /// The person confirmed this LaTeX: no model is asked about it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub confirmed: bool,
    /// A model looked at it, or the person wrote or confirmed it, and it cannot be drawn. What a person wrote is
    /// also said to be so until a window has tried to draw it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub undrawn: bool,
    /// How often the text of the paper refers to it.
    #[serde(default)]
    pub mentions: u32,
}

/// Why the LaTeX of an equation is not proven, as far as a person can use it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EquationDoubt {
    /// The page has no text of its own there: a scan or a picture.
    Scan,
    /// The LaTeX cannot be drawn.
    Undrawn,
    /// Too few characters, or too many others, to tell.
    Few,
    /// Letters or other signs differ from those of the PDF.
    Signs,
    /// The same signs, and some stand elsewhere.
    Places,
    /// Bold, italic, script … differ.
    Style,
    /// The drawn letters look different from the printed ones.
    Looks,
    /// All agrees, and the box may hold only a part of the equation.
    Part,
}

/// How far the LaTeX of an equation can be trusted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EquationCheck {
    /// Its signs, their places and styles are those of the PDF, and its drawing matches the page.
    Sure,
    /// Not proven: compare it with the picture. Always so for scans.
    #[default]
    Compare,
}

/// Input of `document.formula_drawn`: the window's answer to a
/// [`intel_events::DRAW_FORMULA`] event.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FormulaDrawn {
    /// The `id` of the event; without one the window only says that it can draw.
    #[serde(default)]
    pub id: Option<u64>,
    /// The formula as `MathML`; none when the LaTeX cannot be drawn.
    #[serde(default)]
    pub mathml: Option<String>,
    /// Its picture, when one was asked for.
    #[serde(default)]
    pub picture: Option<DrawnPicture>,
    /// The window could not draw at all: this says nothing about the LaTeX.
    #[serde(default)]
    pub failed: bool,
}

/// A grey picture, dark on white.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DrawnPicture {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// One byte per pixel, rows top to bottom, in Base64.
    pub data: String,
}

/// Input of `document.table`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TableRequest {
    /// The file.
    pub file: BlobRef,
    /// The table object.
    pub object: ObjectRef,
}

/// One table cell.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Cell {
    /// Text.
    pub text: String,
    /// The number in it, when the cell is numeric ("1.2e-3", "45 %", "−0.7 ± 0.1" → −0.7).
    #[serde(default)]
    pub value: Option<f64>,
    /// Box on the page.
    pub rect: PageRect,
    /// Columns it covers: more than 1 for a heading over several columns, 0 for a column covered
    /// by the cell before it.
    #[serde(default = "one_column")]
    pub span: u32,
    /// Significance stars after its number ("0.081***" → 3).
    #[serde(default)]
    pub stars: u8,
    /// Whether its text stands in the page's text in that order (spaces aside); a cell that does
    /// not is shown marked, to be checked by eye.
    #[serde(default = "yes")]
    pub found: bool,
}

fn one_column() -> u32 {
    1
}

fn yes() -> bool {
    true
}

/// What a row of a table is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RowKind {
    /// A header row.
    Header,
    /// Entries.
    Data,
    /// Bracketed numbers under a coefficient row: standard errors, t- or z-values.
    Error,
    /// Observations, R², Log likelihood, fixed effects, controls …
    Statistic,
}

/// Output of `document.table`: cells in rows and columns, from the words inside the table box.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Table {
    /// The table object.
    pub object: DocObject,
    /// 1-based page.
    pub page: u32,
    /// Rows of cells (every row has the same number of columns).
    pub rows: Vec<Vec<Cell>>,
    /// How many leading rows are headers.
    pub header_rows: u32,
    /// Units found in header cells, per column ("K", "W/m²", "%"), when printed.
    pub units: Vec<Option<String>>,
    /// The table as CSV (RFC 4180), without the notes.
    pub csv: String,
    /// What each row is.
    #[serde(default)]
    pub kinds: Vec<RowKind>,
    /// Notes at the foot of the table or just under it, as printed.
    #[serde(default)]
    pub notes: Vec<String>,
    /// Whether it is a regression table (error rows or significance stars).
    #[serde(default)]
    pub regression: bool,
}

impl Table {
    /// The cells as text, row by row. A merged heading names every column it covers. The bracketed
    /// errors under a coefficient are no values: their rows stay, empty, so that rows keep their
    /// places.
    #[must_use]
    pub fn texts(&self) -> Vec<Vec<String>> {
        let error = |i: usize| self.kinds.get(i) == Some(&RowKind::Error);
        self.rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let mut out: Vec<String> = Vec::with_capacity(r.len());
                for c in r {
                    out.push(if error(i) {
                        String::new()
                    } else if c.span == 0 {
                        out.last().cloned().unwrap_or_default()
                    } else {
                        ep_text::squash(&c.text)
                    });
                }
                out
            })
            .collect()
    }

    /// The same without the rows of errors, for one who only reads the values.
    #[must_use]
    pub fn entries(&self) -> Vec<Vec<String>> {
        let mut rows = self.texts();
        let mut kinds = self.kinds.iter();
        rows.retain(|_| kinds.next() != Some(&RowKind::Error));
        rows
    }
}

/// Output of `document.ocr`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Ocred {
    /// The new file: the original followed by an invisible text layer on scanned pages.
    pub file: BlobRef,
    /// Pages that received text.
    pub pages: Vec<u32>,
    /// Words written.
    pub words: u32,
}

/// Page models the engine can use, and whether each is present.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ModelInfo {
    /// Id ("egret-medium", "ppocrv5-det", …).
    pub id: String,
    /// What it does.
    pub purpose: String,
    /// Download size in bytes.
    pub size: u64,
    /// Present and verified.
    pub present: bool,
    /// Licence.
    pub licence: String,
    /// Shipped with the app (cannot be removed).
    pub bundled: bool,
    /// The model this file belongs to (files of one model are got and removed together; the
    /// file whose id equals its group stands for the model).
    pub group: String,
    /// Why the model is present and cannot be used, known once it was needed (a damaged file).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// Error kinds of the intelligence commands.
pub mod intel_errors {
    /// A model this needs is not downloaded (`document.models` lists them).
    pub const MODEL_MISSING: &str = "model_missing";
    /// No such object, equation number or table.
    pub const NO_OBJECT: &str = "no_object";
    /// A picture is only sent to a model with consent.
    pub const CONSENT_NEEDED: &str = "consent_needed";
    /// No window drew the formula, so it could not be compared.
    pub const NOT_DRAWN: &str = "not_drawn";
    /// The picture model said nothing of use.
    pub const NO_ANSWER: &str = "no_answer";
}

/// Hub events.
pub mod intel_events {
    /// A stage moved: `{ file, stage: StageState }`.
    pub const PREPARING: &str = "document.preparing";
    /// Every stage finished: `Preparation`.
    pub const PREPARED: &str = "document.prepared";
    /// An equation was read and checked, or a picture model looked at it:
    /// `{ file: Hash, object, page, check: EquationCheck, looked_by? }`.
    pub const EQUATION_CHECKED: &str = "document.equation_checked";
    /// The window is asked to draw a formula, to compare it with the page:
    /// `{ id, latex, picture: bool }`. It answers with `document.formula_drawn`.
    pub const DRAW_FORMULA: &str = "document.draw_formula";
}

// ------------------------------------------------------------------------ page furniture ----

/// A line printed in a margin of every page (running header, page number, journal name, a
/// download note set on its side): not part of the paper's text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FurnitureLine {
    /// Where it is.
    pub rect: PageRect,
    /// First character index in the page text.
    pub start: u32,
    /// One past the last character.
    pub end: u32,
    /// The text.
    pub text: String,
}

/// Output of `document.furniture`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Furniture {
    /// Furniture lines of every page, in page order.
    pub lines: Vec<FurnitureLine>,
    /// Pictures that are furniture (a journal banner, a publisher logo, the same picture on
    /// several pages), from the pages whose objects were found.
    pub images: Vec<PageRect>,
}

// ---------------------------------------------------------------------- link overrides ----

/// What an override does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OverrideKind {
    /// The link now points elsewhere.
    Changed,
    /// A link the code had missed.
    Added,
    /// The link is kept, but the model doubts it.
    Unsure,
}

/// What a link points at, for an override.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LinkTo {
    /// Entries of the reference list (0-based).
    Entries {
        /// The entries.
        entries: Vec<u32>,
    },
    /// Objects of the paper.
    Objects {
        /// The objects.
        objects: Vec<ObjectRef>,
    },
}

/// A correction of one citation marker or mention, made after the language model was asked
/// (A6). Detection is never edited; overrides are applied over it and can be undone one by one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LinkOverride {
    /// Stable id.
    pub id: String,
    /// What it does.
    pub kind: OverrideKind,
    /// 1-based page.
    pub page: u32,
    /// The printed text of the marker or mention it is about.
    pub text: String,
    /// Where that text is (for `added`, the words the model pointed at).
    pub rect: PageRect,
    /// `true` for a citation marker, `false` for a mention.
    pub citation: bool,
    /// What it pointed at before (`None` for `added`).
    #[serde(default)]
    pub before: Option<LinkTo>,
    /// What it points at now (the alternative for `unsure`).
    #[serde(default)]
    pub after: Option<LinkTo>,
    /// The model that was asked.
    pub model: String,
    /// Why, as the model said it.
    #[serde(default)]
    pub why: String,
    /// When, ms since 1970.
    pub made_ms: i64,
}

/// Input of `document.set_link_overrides`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SetLinkOverrides {
    /// The file.
    pub file: BlobRef,
    /// Overrides to add (an override with the id of an existing one replaces it).
    pub overrides: Vec<LinkOverride>,
}

/// Input of `document.clear_link_override`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ClearLinkOverride {
    /// The file.
    pub file: BlobRef,
    /// The override, or `None` for all of them.
    #[serde(default)]
    pub id: Option<String>,
}

/// Fields of a reference entry read by the language model where the rules could not (plan
/// 2026-12-12 A6 c). Each field was checked to be in the entry's text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReferenceFix {
    /// The entry (`Reference::index`).
    pub index: u32,
    /// Authors as printed.
    #[serde(default)]
    pub authors: Vec<String>,
    /// Year.
    #[serde(default)]
    pub year: Option<String>,
    /// Title.
    #[serde(default)]
    pub title: Option<String>,
    /// Model that read them.
    pub model: String,
    /// When, milliseconds since 1970.
    pub made_ms: i64,
}

/// Input of `document.set_reference_fixes`: the file's fixes (an empty list removes them all).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SetReferenceFixes {
    /// The file.
    pub file: BlobRef,
    /// Every fix of the file.
    pub fixes: Vec<ReferenceFix>,
}
