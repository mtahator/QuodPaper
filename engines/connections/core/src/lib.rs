//! Core of the Connections engine (design `docs/design/connections-2026-12-16.md`): pure logic,
//! no I/O.
//!
//! - [`ports`]: what the engine needs from outside (its tables, the pack shelf).
//! - [`fake`]: in-memory fakes of every port, made before the real adapters.
//! - [`conformance`]: the promises every implementation of a port keeps, run against the fakes
//!   here and against the real adapters in their own crates.
//! - [`graph`]: the queries over edges (strongest first, a paper's related edges, filters).
//! - [`pack`]: cutting a page into what a knowledge pack keeps.
//! - [`signature`]: equation signatures (normal form, class, family, reductions, comparison).
#![deny(missing_docs)]

pub mod conformance;
pub mod fake;
pub mod graph;
pub mod pack;
pub mod ports;
pub mod signature;
