//! The app's folders by Apple's rules: `~/Library/Application Support/<app>`,
//! `~/Library/Caches/<app>` and `~/Library/Logs/<app>` (docs/design/macos-2026-12-24.md §4).

use std::path::{Path, PathBuf};

use ep_os::AppDirs;

/// The folders of the app on a Mac.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MacDirs {
    support: PathBuf,
    cache: PathBuf,
    logs: PathBuf,
}

/// The folders for `app` of the person whose home is `home`.
#[must_use]
pub fn mac_dirs(app: &str, home: &Path) -> MacDirs {
    let library = home.join("Library");
    MacDirs {
        support: library.join("Application Support").join(app),
        cache: library.join("Caches").join(app),
        logs: library.join("Logs").join(app),
    }
}

impl MacDirs {
    /// The folders for `app`, made if missing.
    ///
    /// # Errors
    /// The home folder is not known, or a folder cannot be made.
    pub fn new(app: &str) -> std::io::Result<Self> {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|h| h.is_absolute())
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "no home folder"))?;
        let d = mac_dirs(app, &home);
        for p in [&d.support, &d.cache, &d.logs] {
            std::fs::create_dir_all(p)?;
        }
        Ok(d)
    }
}

impl AppDirs for MacDirs {
    fn data(&self) -> PathBuf {
        self.support.clone()
    }
    fn config(&self) -> PathBuf {
        self.support.clone()
    }
    fn cache(&self) -> PathBuf {
        self.cache.clone()
    }
    fn logs(&self) -> PathBuf {
        self.logs.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_follow_apple_s_rules() {
        let home = Path::new("/Users/ana");
        let d = mac_dirs("QuodPaper", home);
        let library = home.join("Library");
        assert_eq!(d.data(), library.join("Application Support/QuodPaper"));
        assert_eq!(d.cache(), library.join("Caches/QuodPaper"));
        assert_eq!(d.logs(), library.join("Logs/QuodPaper"));
    }
}
