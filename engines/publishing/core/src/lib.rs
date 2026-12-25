//! Publishing engine core: citations in seven styles and four reference file formats, written by
//! hand (no style files), and the text files of a library exported as a folder. Pure: no I/O.
#![deny(missing_docs)]

pub mod details;
pub mod export;
pub mod library;
pub mod names;
pub mod notes;
pub mod styles;

pub use details::{complete, known, missing, of_paper};
pub use export::export;
pub use styles::cite;
