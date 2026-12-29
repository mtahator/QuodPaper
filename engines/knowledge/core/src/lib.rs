//! Knowledge engine core (pure): cutting a document into sections, checking what a model wrote
//! against its source, cleaning tags, and ranking papers and places by words.

pub mod blocks;
pub mod chat;
pub mod check;
pub mod fuse;
pub mod hyphens;
pub mod index;
pub mod locate;
pub mod named;
pub mod pages;
pub mod passage;
pub mod plan;
pub mod rank;
pub mod split;

pub use ep_text::tables;
pub use ep_text::words::{content, is_stop, stem, words};
pub use ep_text::{head, squash};
