//! Contract of the Workspace engine — libraries, projects and the papers in them.
//!
//! See `engines/workspace/CONTRACT.md`. Paths are host-local strings: commands run on the
//! user's own machine, and project files store only project-relative paths.
#![deny(missing_docs)]

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use ep_types::{BlobRef, CollectionId, Hash, MediaType, PaperId, ProjectId};

mod attachments;
mod digests;
mod folders;
mod library;
mod notes;
mod provenance;
mod zotero;
pub use attachments::*;
pub use digests::*;
pub use folders::*;
pub use library::*;
pub use notes::*;
pub use provenance::*;
pub use zotero::*;

/// Contract version; experimental until a second host uses it (Draft 2.2 §8.3).
pub const VERSION: &str = "0.20.0";

/// Project folder format written by this version (ADR-010).
pub const PROJECT_FORMAT: u32 = 1;

/// Command names.
pub mod commands {
    /// Create a library or project folder.
    pub const CREATE_PROJECT: &str = "workspace.create_project";
    /// Open an existing library or project folder.
    pub const OPEN_PROJECT: &str = "workspace.open_project";
    /// Open (creating on first run) the user's default library.
    pub const OPEN_DEFAULT_LIBRARY: &str = "workspace.open_default_library";
    /// The open library or project.
    pub const CURRENT: &str = "workspace.current";
    /// What kind of file is this.
    pub const CLASSIFY: &str = "workspace.classify";
    /// Add a file as a managed copy.
    pub const ADD_FILE: &str = "workspace.add_file";
    /// One paper.
    pub const GET_PAPER: &str = "workspace.get_paper";
    /// Papers, newest first.
    pub const LIST_PAPERS: &str = "workspace.list_papers";
    /// Record metadata read from the paper.
    pub const SET_PAPER_METADATA: &str = "workspace.set_paper_metadata";
    /// Point a paper at a new version of its managed copy (the previous one is kept).
    pub const SET_PAPER_FILE: &str = "workspace.set_paper_file";
    /// Whether Zotero can be read: its local API, Better BibTeX, its data folder.
    pub const ZOTERO_STATUS: &str = "workspace.zotero_status";
    /// Zotero's collections and items (read only).
    pub const ZOTERO_LIBRARY: &str = "workspace.zotero_library";
    /// Bring Zotero items with PDFs into the library (Zotero is never written).
    pub const ZOTERO_IMPORT: &str = "workspace.zotero_import";
    /// Keep a paper or a folder offline, or stop.
    pub const SET_AIR_GAP: &str = "workspace.set_air_gap";
    /// Whether any of some papers (by id or file) is kept offline, itself or by a folder.
    pub const AIR_GAP: &str = "workspace.air_gap";
    /// Attach a supplementary file to a paper (plan C7).
    pub const ATTACH: &str = "workspace.attach";
    /// The files attached to a paper, or to every paper.
    pub const ATTACHMENTS: &str = "workspace.attachments";
    /// Take an attached file off a paper.
    pub const DETACH: &str = "workspace.detach";
    /// Command: take a paper out of the library (undoable until the library is next opened).
    pub const REMOVE_PAPER: &str = "workspace.remove_paper";
    /// Command: bring a removed paper back.
    pub const RESTORE_PAPER: &str = "workspace.restore_paper";
    /// Make a collection.
    pub const CREATE_COLLECTION: &str = "workspace.create_collection";
    /// Keep the digest of a paper.
    pub const SAVE_DIGEST: &str = "workspace.save_digest";
    /// Digests kept.
    pub const GET_DIGESTS: &str = "workspace.get_digests";
    /// Keep what was seen in a paper's figures.
    pub const SAVE_FIGURES: &str = "workspace.save_figures";
    /// What was seen in the figures of papers.
    pub const GET_FIGURES: &str = "workspace.get_figures";
    /// Keep a paper's AI outline with it.
    pub const SAVE_OUTLINE: &str = "workspace.save_outline";
    /// The AI outlines kept with papers.
    pub const GET_OUTLINES: &str = "workspace.get_outlines";
    /// Keep a paper's cells of the matrix with it.
    pub const SAVE_MATRIX: &str = "workspace.save_matrix";
    /// The cells of the matrix kept with papers.
    pub const GET_MATRICES: &str = "workspace.get_matrices";
    /// Keep the meanings a person gave to a paper's abbreviations with it.
    pub const SAVE_MEANINGS: &str = "workspace.save_meanings";
    /// The meanings persons gave to the abbreviations of papers.
    pub const GET_MEANINGS: &str = "workspace.get_meanings";
    /// Keep what is known of a paper's reference list.
    pub const SAVE_REFERENCES: &str = "workspace.save_references";
    /// What is known of the reference lists of papers.
    pub const GET_REFERENCES: &str = "workspace.get_references";
    /// Keep a chat with papers.
    pub const SAVE_CHAT: &str = "workspace.save_chat";
    /// Chats kept.
    pub const GET_CHATS: &str = "workspace.get_chats";
    /// Remove a chat.
    pub const REMOVE_CHAT: &str = "workspace.remove_chat";
    /// Keep one AI output or annotation change.
    pub const ADD_PROVENANCE: &str = "workspace.add_provenance";
    /// What AI said and what changed, newest first.
    pub const PROVENANCE: &str = "workspace.provenance";
    /// Keep the person's correction beside an entry.
    pub const EDIT_PROVENANCE: &str = "workspace.edit_provenance";
    /// Delete entries.
    pub const FORGET_PROVENANCE: &str = "workspace.forget_provenance";
    /// Move a folder into another one.
    pub const MOVE_COLLECTION: &str = "workspace.move_collection";
    /// Put groups of papers into folders.
    pub const APPLY_FOLDERS: &str = "workspace.apply_folders";
    /// Take `apply_folders` back.
    pub const UNDO_FOLDERS: &str = "workspace.undo_folders";
    /// Take several papers out of the library.
    pub const REMOVE_PAPERS: &str = "workspace.remove_papers";
    /// Bring several papers back.
    pub const RESTORE_PAPERS: &str = "workspace.restore_papers";
    /// Rename a collection.
    pub const RENAME_COLLECTION: &str = "workspace.rename_collection";
    /// Delete a collection (its papers stay in the library).
    pub const DELETE_COLLECTION: &str = "workspace.delete_collection";
    /// Collections, by name.
    pub const LIST_COLLECTIONS: &str = "workspace.list_collections";
    /// Put papers in a collection.
    pub const ADD_TO_COLLECTION: &str = "workspace.add_to_collection";
    /// Copy papers, with their details and tags, into another project or library folder.
    pub const ADD_TO_PROJECT: &str = "workspace.add_to_project";
    /// Take papers out of a collection.
    pub const REMOVE_FROM_COLLECTION: &str = "workspace.remove_from_collection";
    /// Replace a paper's tags.
    pub const SET_TAGS: &str = "workspace.set_tags";
    /// Every tag in use, with counts.
    pub const LIST_TAGS: &str = "workspace.list_tags";
    /// Where the reader was in a paper.
    pub const GET_READING_STATE: &str = "workspace.get_reading_state";
    /// Remember where the reader is.
    pub const SAVE_READING_STATE: &str = "workspace.save_reading_state";
    /// Add a named place.
    pub const ADD_BOOKMARK: &str = "workspace.add_bookmark";
    /// Remove a named place.
    pub const REMOVE_BOOKMARK: &str = "workspace.remove_bookmark";
    /// Count active reading time on a page.
    pub const RECORD_READING: &str = "workspace.record_reading";
    /// Reading time and pages read.
    pub const READING_STATS: &str = "workspace.reading_stats";
    /// The notebook of a paper.
    pub const GET_NOTES: &str = "workspace.get_notes";
    /// Save the notebook of a paper.
    pub const SAVE_NOTES: &str = "workspace.save_notes";
    /// Earlier versions of a paper's notebook.
    pub const NOTES_HISTORY: &str = "workspace.notes_history";
    /// Read one earlier version of a paper's notebook.
    pub const NOTES_VERSION: &str = "workspace.notes_version";
    /// Bring back an earlier version of a paper's notebook.
    pub const RESTORE_NOTES: &str = "workspace.restore_notes";
}

/// Library (the user's collection) or project (a focused piece of work).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProjectKind {
    /// The user's library.
    Library,
    /// A research project.
    Project,
}

/// Input of `workspace.create_project`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CreateProject {
    /// Folder to create (must not exist, or be empty).
    pub folder: String,
    /// Display name.
    pub name: String,
    /// Library or project.
    pub kind: ProjectKind,
}

/// Input of `workspace.open_project`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpenProject {
    /// The project folder.
    pub folder: String,
}

/// An open library or project.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectInfo {
    /// Stable id (kept when the folder moves).
    pub id: ProjectId,
    /// Display name.
    pub name: String,
    /// Library or project.
    pub kind: ProjectKind,
    /// Where it is on this machine.
    pub folder: String,
    /// Folder format version.
    pub format: u32,
    /// Created, ms since the Unix epoch.
    pub created_ms: i64,
    /// Number of papers.
    pub papers: u64,
    /// The event log may still hold keys an older version wrote: they could not be taken out.
    #[serde(default)]
    pub keys_in_log: bool,
}

/// Input of `workspace.classify` and `workspace.add_file`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FilePath {
    /// A file on this machine.
    pub path: String,
    /// `workspace.add_file` only: the web address the file was downloaded from (kept with the
    /// paper; the temporary download path is then not recorded).
    #[serde(default)]
    pub source_url: Option<String>,
}

/// What a file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum FileKind {
    /// A PDF (by content, not by name).
    Pdf,
    /// Anything else (not accepted in Phase 1).
    Unsupported,
}

/// Output of `workspace.classify`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Classification {
    /// Kind.
    pub kind: FileKind,
    /// Size in bytes.
    pub size: u64,
}

/// A paper in a library or project.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Paper {
    /// Id.
    pub id: PaperId,
    /// The managed copy.
    pub file: BlobRef,
    /// File name when added.
    pub original_name: String,
    /// Where it came from on this machine, if added from a file.
    #[serde(default)]
    pub original_path: Option<String>,
    /// The web address it was downloaded from, if any.
    #[serde(default)]
    pub source_url: Option<String>,
    /// Title, when known.
    #[serde(default)]
    pub title: Option<String>,
    /// Authors in order.
    #[serde(default)]
    pub authors: Vec<String>,
    /// DOI (lowercase, without `https://doi.org/`).
    #[serde(default)]
    pub doi: Option<String>,
    /// Year it came out, when known.
    #[serde(default)]
    pub year: Option<u32>,
    /// Journal, conference or repository, when known.
    #[serde(default)]
    pub venue: Option<String>,
    /// Number of pages, when known.
    #[serde(default)]
    pub pages: Option<u32>,
    /// Where the metadata came from (e.g. `pdf-info`), when set.
    #[serde(default)]
    pub metadata_source: Option<String>,
    /// When scholarly sources were asked for its details, ms since the Unix epoch: it is done
    /// once, also when they knew nothing. A new DOI is looked up again.
    #[serde(default)]
    pub looked_up_ms: Option<i64>,
    /// Tags.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Its ids in other programs (Zotero).
    #[serde(default)]
    pub external: Vec<ExternalId>,
    /// Kept offline: its text stays on this computer.
    #[serde(default)]
    pub air_gapped: bool,
    /// Added, ms since the Unix epoch.
    pub added_ms: i64,
    /// Last opened, ms since the Unix epoch.
    #[serde(default)]
    pub opened_ms: Option<i64>,
}

/// Input of `workspace.set_air_gap`: one paper or one folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SetAirGap {
    /// A paper.
    #[serde(default)]
    pub paper: Option<PaperId>,
    /// A folder (and everything in it).
    #[serde(default)]
    pub collection: Option<CollectionId>,
    /// Kept offline or not.
    pub on: bool,
}

/// Input of `workspace.air_gap`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AirGapQuery {
    /// Papers by id.
    #[serde(default)]
    pub papers: Vec<PaperId>,
    /// Papers by the hash of their file.
    #[serde(default)]
    pub files: Vec<Hash>,
    /// The whole library: any paper or folder in it.
    #[serde(default)]
    pub library: bool,
}

/// Output of `workspace.air_gap`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AirGap {
    /// At least one of them is kept offline.
    pub air_gapped: bool,
    /// The papers asked about, by id, also those given by a file.
    #[serde(default)]
    pub papers: Vec<String>,
}

/// Output of `workspace.add_file`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Added {
    /// The paper.
    pub paper: Paper,
    /// The same content was already in the library (nothing new was stored).
    pub already_present: bool,
}

/// Input of `workspace.get_paper`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GetPaper {
    /// Which paper.
    pub id: PaperId,
}

/// Input of `workspace.list_papers`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct ListPapers {
    /// At most this many (default 200).
    pub limit: Option<u32>,
    /// Skip this many.
    pub offset: u32,
    /// Only papers in this collection.
    pub collection: Option<CollectionId>,
    /// Only papers in no folder.
    #[serde(default)]
    pub unfiled: bool,
    /// Only papers with this tag.
    pub tag: Option<String>,
    /// Only papers whose title, authors, DOI or file name contain these words.
    pub query: Option<String>,
    /// Order.
    pub sort: PaperSort,
}

/// A tag and how many papers carry it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TagCount {
    /// Tag.
    pub tag: String,
    /// Papers.
    pub papers: u64,
}

/// Input of `workspace.set_paper_metadata`. Fields left `None` are unchanged.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SetPaperMetadata {
    /// Which paper.
    pub id: PaperId,
    /// Title; an empty one takes the title away (the paper shows its file name).
    #[serde(default)]
    pub title: Option<String>,
    /// Authors.
    #[serde(default)]
    pub authors: Option<Vec<String>>,
    /// DOI.
    #[serde(default)]
    pub doi: Option<String>,
    /// Page count.
    #[serde(default)]
    pub pages: Option<u32>,
    /// Year it came out.
    #[serde(default)]
    pub year: Option<u32>,
    /// Journal, conference or repository.
    #[serde(default)]
    pub venue: Option<String>,
    /// Where it came from; empty: not known (as before anything was recorded).
    pub source: String,
    /// What scholarly sources said (nothing, when they knew nothing). What a person typed, or
    /// Zotero gave, is not changed by it: only what is missing is filled in, and the source stays.
    #[serde(default)]
    pub looked_up: bool,
}

/// Input of `workspace.set_paper_file`: a new version of the paper's managed copy, already in
/// the library's blob store (for example a PDF with annotations saved into it).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SetPaperFile {
    /// Which paper.
    pub id: PaperId,
    /// The new file (must be a stored PDF).
    pub file: BlobRef,
}

/// Error kinds reported in `CommandError::Failed { kind }`.
pub mod errors {
    /// No library or project is open.
    pub const NO_PROJECT: &str = "no_project_open";
    /// No such paper or folder.
    pub const NOT_FOUND: &str = "not_found";
    /// Not a supported file.
    pub const UNSUPPORTED_FILE: &str = "unsupported_file";
    /// The folder is not empty / already a project.
    pub const FOLDER_IN_USE: &str = "folder_in_use";
    /// The folder was written by a newer version or is damaged.
    pub const BAD_FORMAT: &str = "bad_format";
    /// Disk or database failure.
    pub const IO: &str = "io";
    /// The notebook changed since the version the edit started from.
    pub const CONFLICT: &str = "conflict";
    /// Zotero cannot be read: not running, its local API off, or no `zotero.sqlite` in the folder.
    pub const ZOTERO_UNAVAILABLE: &str = "zotero_unavailable";
}

/// Events published on the hub.
pub mod events {
    /// The files attached to a paper changed. Data: `{ paper }`.
    pub const ATTACHMENTS_CHANGED: &str = "workspace.attachments_changed";
    /// A paper's notebook was saved. Data: `{ paper, version }`.
    pub const NOTES_CHANGED: &str = "workspace.notes_changed";
    /// A library or project was opened. Data: `ProjectInfo`.
    pub const OPENED: &str = "workspace.opened";
    /// Folders changed, or what is in them. Data: `{ collections, papers }`: the folders, and the
    /// papers that are in other folders than before.
    pub const FOLDERS_CHANGED: &str = "workspace.folders_changed";
    /// A paper was added. Data: `Paper`.
    pub const PAPER_ADDED: &str = "workspace.paper_added";
    /// A paper's metadata changed. Data: `Paper`.
    pub const PAPER_CHANGED: &str = "workspace.paper_changed";
    /// A paper was taken out of the library (`{ paper }`).
    pub const PAPER_REMOVED: &str = "workspace.paper_removed";
}

/// Input of `workspace.add_to_project`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AddToProject {
    /// The other project's (or library's) folder.
    pub folder: String,
    /// Papers of the open library to copy there.
    pub papers: Vec<PaperId>,
    /// Tags given to them there, besides their own.
    #[serde(default)]
    pub tags: Vec<String>,
}

/// Output of `workspace.add_to_project`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AddedToProject {
    /// The other project's name.
    pub project: String,
    /// Papers copied there.
    pub added: u32,
    /// Papers that were there already (their tags were added).
    pub already: u32,
}
