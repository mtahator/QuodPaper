//! Checking the LaTeX of an equation against the page, without a language model (ADR-019).
//!
//! A reading is *sure* only when every sign, its level and its letter style are the PDF's own and
//! every part of its drawing stands where the print has it. Everything else is to be compared by
//! the reader, or read again. The spike `spikes/s8-equation-loop` holds the same rule in Python and
//! the measurements; both gave the same verdicts on the saved sets. The order of the letters (`order`)
//! is only here.

pub mod correct;
pub mod diff;
pub mod levels;
pub mod likely;
pub mod order;
pub mod parts;
pub mod pixels;
pub mod print;
pub mod rule;
pub mod shape;
pub mod signs;
pub mod style;
pub mod tidy;
pub mod tree;

pub use rule::{Drawer, Drawn, Print, Printed, Verdict, Why, judge};
