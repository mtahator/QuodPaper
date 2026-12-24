//! What the tests of every crate share: where the repository, its fixtures and the native
//! libraries are, and what it means when one is missing.
//!
//! A test that needs a file that is not on this machine is skipped, and says so. With
//! `EP_TEST_REQUIRE=1` (CI sets it where the files were fetched) it fails instead, so that a
//! wrong path cannot make every test that needs `PDFium` pass without running.
#![allow(clippy::panic)] // for tests only
#![deny(missing_docs)]

use std::path::{Path, PathBuf};

/// The root of the repository.
#[must_use]
pub fn root() -> PathBuf {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    here.parent().unwrap_or(here).to_path_buf()
}

/// The folder of the `PDFium` library for this system, when it was fetched
/// (`cargo xtask fetch-natives`); else the test is to be skipped.
#[must_use]
pub fn pdfium() -> Option<PathBuf> {
    let base = root().join(".natives/pdfium");
    let found = [
        ("bin", "pdfium.dll"),
        ("lib", "libpdfium.so"),
        ("lib", "libpdfium.dylib"),
    ]
    .iter()
    .find(|(dir, lib)| base.join(dir).join(lib).exists())
    .map(|(dir, _)| base.join(dir));
    if found.is_none() {
        missing("PDFium (cargo xtask fetch-natives)");
    }
    found
}

/// A file of the repository or one fetched into it, when it is there; else the test is to be
/// skipped.
#[must_use]
pub fn file(path: &str) -> Option<PathBuf> {
    let p = root().join(path);
    if p.exists() {
        return Some(p);
    }
    // The papers are fetched apart from the libraries (they come from other servers).
    if path.starts_with(".fixtures/") {
        eprintln!("skipped: {path} is missing (cargo xtask fetch-fixtures)");
    } else {
        missing(path);
    }
    None
}

/// Say that the test is skipped because `what` is missing.
///
/// # Panics
/// With `EP_TEST_REQUIRE=1`: here nothing may be missing.
pub fn missing(what: &str) {
    assert!(
        std::env::var_os("EP_TEST_REQUIRE").is_none(),
        "{what} is missing, and EP_TEST_REQUIRE is set"
    );
    eprintln!("skipped: {what} is missing");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_repository_is_found() {
        assert!(root().join("Cargo.toml").exists());
        assert!(file("fixtures/documents/report-business.pdf").is_some());
        assert!(file(".fixtures/none.pdf").is_none());
    }
}
