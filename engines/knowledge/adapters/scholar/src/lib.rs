//! `ScholarSource` adapters (P1.M6.KNO.7): OpenAlex, Semantic Scholar, arXiv, Crossref and
//! Europe PMC, read into one `Work`, over one client with rate limits, a cache, retries and a log.
//! Tests answer from recorded replies (`Recorded`); only `Http` uses the network.

mod client;
mod http;
pub mod matching;
pub mod notices;
pub mod parse;
mod sources;

pub use client::{
    CACHE_FOR, Fetch, OnEntry, REST, Recorded, Reply, Scholar, TIMEOUT, TRIES, asks_to_wait,
    spacing,
};
pub use http::{CLIENT_NAME, Http};
pub use sources::{Lookup, base, url};
