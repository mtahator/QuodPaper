//! PDF reading commands (P1.M2.DOC.1): info, text, render, thumbnails, outline, links.
//!
//! Every position is in **page space** (ADR-003): PDF points, origin at the top-left of the
//! visible page, y down, page rotation applied.

use ep_types::{BlobRef, PageRect};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Input naming one stored PDF.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FileRequest {
    /// The stored PDF.
    pub file: BlobRef,
}

/// Size of one page in points, rotation applied.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PageSize {
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

/// Output of `document.info`: everything the viewer needs before drawing anything.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DocInfo {
    /// Number of pages.
    pub pages: u32,
    /// Size of every page, in order (so the scroll height never jumps).
    pub sizes: Vec<PageSize>,
    /// The file declares encryption.
    pub encrypted: bool,
}

/// Input naming one page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PageRequest {
    /// The stored PDF.
    pub file: BlobRef,
    /// 1-based page number.
    pub page: u32,
    /// Nobody is waiting: pages that are looked at go first.
    #[serde(default)]
    pub background: bool,
}

/// A run of characters (a word or a line) and its box.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TextSpan {
    /// First character index in `PageText::text` (in characters, not bytes).
    pub start: u32,
    /// One past the last character.
    pub end: u32,
    /// Box around the run.
    pub rect: PageRect,
}

/// Output of `document.text`: the page's characters with their boxes, grouped into words and
/// lines (layout level 0; reading order across columns comes with the layout model in M4).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PageText {
    /// 1-based page.
    pub page: u32,
    /// The characters, in content order, except that a line holding right-to-left letters is in
    /// reading order. Line ends are `\n`; a soft hyphen is U+00AD.
    pub text: String,
    /// One box per character (`[x0, y0, x1, y1]`), or `None` for generated characters such as
    /// line breaks.
    pub boxes: Vec<Option<[f32; 4]>>,
    /// Words.
    pub words: Vec<TextSpan>,
    /// Lines.
    pub lines: Vec<TextSpan>,
    /// Characters the font could not map to text (U+FFFD, private use); never quote these.
    pub unknown: u32,
}

/// Where the text of a page came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum TextSource {
    /// The PDF's own text layer.
    Pdf,
    /// A scanned page, recognised (OCR).
    Ocr,
    /// A scanned page that has not been recognised: what little the PDF has.
    Unread,
}

/// Characters `[start, end)` of one page's text (characters, as `TextSpan`, not bytes).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TextRange {
    /// First character.
    pub start: u32,
    /// One past the last character.
    pub end: u32,
}

/// Input of `document.paper_text`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PaperTextRequest {
    /// The stored PDF.
    pub file: BlobRef,
    /// Leave out the character boxes and words (much smaller): each page's `boxes` and `words`
    /// come back empty.
    #[serde(default)]
    pub text_only: bool,
    /// Nobody is waiting: pages that are looked at go first.
    #[serde(default)]
    pub background: bool,
}

/// One page of `PaperText`: the fields of `PageText`, and what is known about them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PaperPage {
    /// The page as `document.text` gives it (nothing is taken out or rewritten).
    #[serde(flatten)]
    pub text: PageText,
    /// Where the text came from.
    pub source: TextSource,
    /// Running heads and feet, page numbers, side strips and print notes, as ranges of `text`,
    /// in order.
    pub furniture: Vec<TextRange>,
}

impl PaperPage {
    /// The page without its furniture: those characters are spaces (line breaks stay), so every
    /// position is where it was.
    #[must_use]
    pub fn body(self) -> PageText {
        let inside = |i: u32| self.furniture.iter().any(|r| (r.start..r.end).contains(&i));
        let text = (0u32..)
            .zip(self.text.text.chars())
            .map(|(i, c)| if c != '\n' && inside(i) { ' ' } else { c })
            .collect();
        PageText { text, ..self.text }
    }
}

/// A section heading of `PaperText`. Its section runs from `start` on `page` to the next heading.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PaperHeading {
    /// "4.2", "II", "A", or empty for unnumbered names.
    pub number: String,
    /// Heading text without the number.
    pub title: String,
    /// 1 for top level.
    pub depth: u32,
    /// 1-based page of the heading line.
    pub page: u32,
    /// First character of the heading line in that page's text.
    pub start: u32,
    /// One past the last character of the heading line (of its first line, if it wraps).
    pub end: u32,
}

/// Output of `document.paper_text`: the text of a whole paper.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PaperText {
    /// Changes exactly when the text does (a scanned page was recognised, or the rules changed):
    /// key what is derived from this text by it.
    pub text_version: String,
    /// Every page, in order.
    pub pages: Vec<PaperPage>,
    /// Section headings, in order.
    pub headings: Vec<PaperHeading>,
}

/// Input of `document.render`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RenderRequest {
    /// The stored PDF.
    pub file: BlobRef,
    /// 1-based page.
    pub page: u32,
    /// Width of the image in device pixels (height follows the page's shape).
    pub width_px: u32,
    /// Page colours for dark papers: text and lines take `foreground`, the page `background`;
    /// colour figures keep their colours. `None`: the page as printed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colors: Option<PageColors>,
    /// Background work (previews of pages ahead): waits behind what the user is looking at.
    #[serde(default)]
    pub background: bool,
    /// Draw the annotations stored in the file too (printing an annotated copy). The viewer
    /// draws annotations itself, so pages are drawn without them by default.
    #[serde(default)]
    pub annotations: bool,
}

/// Page colours (`#rrggbb`) for drawing a page on a coloured paper.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PageColors {
    /// The page.
    pub background: String,
    /// Text and lines, for a dark paper. Without it the page is drawn like ink on a paper of the
    /// `background`: all its colours stay, tinted by the paper.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foreground: Option<String>,
}

/// A rendered page image (PNG in the render cache).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Rendered {
    /// 1-based page.
    pub page: u32,
    /// The PNG.
    pub image: BlobRef,
    /// Width in pixels.
    pub width_px: u32,
    /// Height in pixels.
    pub height_px: u32,
}

/// Input of `document.thumbnails`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ThumbnailsRequest {
    /// The stored PDF.
    pub file: BlobRef,
    /// Pages to render (empty: all).
    #[serde(default)]
    pub pages: Vec<u32>,
    /// Width of each thumbnail in device pixels.
    pub width_px: u32,
}

/// A place a link or bookmark points to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[non_exhaustive]
pub enum LinkTarget {
    /// A page in the same document; `top` is the y to show at the top of the view.
    Page {
        /// 1-based page.
        page: u32,
        /// Page-space y, when the destination gives one.
        #[serde(default)]
        top: Option<f32>,
    },
    /// A web address (`http`, `https` or `mailto` only; others are reported as `unsupported`).
    Url {
        /// The address.
        url: String,
    },
    /// Anything else (launch actions, scripts, other files). Never followed.
    Unsupported,
}

/// One entry of the document's outline (bookmarks).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct OutlineItem {
    /// Title.
    pub title: String,
    /// Where it goes, if anywhere.
    #[serde(default)]
    pub target: Option<LinkTarget>,
    /// Sub-entries.
    #[serde(default)]
    pub children: Vec<OutlineItem>,
}

/// A link area on a page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Link {
    /// The clickable area.
    pub rect: PageRect,
    /// Where it goes.
    pub target: LinkTarget,
}

/// Error kinds of the PDF commands (in addition to `not_found` and `unreadable`).
pub mod pdf_errors {
    /// The PDF needs a password.
    pub const PASSWORD_REQUIRED: &str = "password_required";
    /// Page number out of range.
    pub const BAD_PAGE: &str = "bad_page";
    /// The PDF backend did not answer in time (a pathological file).
    pub const TIMEOUT: &str = "timeout";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn furniture_is_blanked_and_offsets_stay() {
        let page = PaperPage {
            text: PageText {
                page: 1,
                text: "Journal of Things 12\nBody text here.\n".into(),
                boxes: vec![],
                words: vec![],
                lines: vec![],
                unknown: 0,
            },
            source: TextSource::Pdf,
            furniture: vec![TextRange { start: 0, end: 20 }],
        };
        assert_eq!(
            page.body().text,
            format!("{}\nBody text here.\n", " ".repeat(20))
        );
    }
}
