//! The app's folders by the XDG Base Directory rules: `$XDG_DATA_HOME/<app>` (else
//! `~/.local/share/<app>`), `$XDG_CONFIG_HOME` (`~/.config`), `$XDG_CACHE_HOME` (`~/.cache`), and
//! logs under `$XDG_STATE_HOME` (`~/.local/state`). A relative XDG value is ignored, as the rules
//! say.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use ep_os::AppDirs;

/// The four folders of the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XdgDirs {
    data: PathBuf,
    config: PathBuf,
    cache: PathBuf,
    logs: PathBuf,
}

/// The folders for `app`, from the environment `env` (a variable's value, if set).
#[must_use]
pub fn xdg_dirs(app: &str, env: impl Fn(&str) -> Option<OsString>) -> XdgDirs {
    let home = env("HOME").map(PathBuf::from).unwrap_or_default();
    let base = |var: &str, under_home: &str| -> PathBuf {
        env(var)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(under_home))
            .join(app)
    };
    XdgDirs {
        data: base("XDG_DATA_HOME", ".local/share"),
        config: base("XDG_CONFIG_HOME", ".config"),
        cache: base("XDG_CACHE_HOME", ".cache"),
        logs: base("XDG_STATE_HOME", ".local/state").join("logs"),
    }
}

impl XdgDirs {
    /// The folders for `app` from this process's environment, made if missing.
    ///
    /// # Errors
    /// A folder cannot be made.
    pub fn new(app: &str) -> std::io::Result<Self> {
        let d = xdg_dirs(app, |k| std::env::var_os(k));
        for p in [&d.data, &d.config, &d.cache, &d.logs] {
            std::fs::create_dir_all(p)?;
        }
        Ok(d)
    }

    fn at(p: &Path) -> PathBuf {
        p.to_path_buf()
    }
}

impl AppDirs for XdgDirs {
    fn data(&self) -> PathBuf {
        Self::at(&self.data)
    }
    fn config(&self) -> PathBuf {
        Self::at(&self.config)
    }
    fn cache(&self) -> PathBuf {
        Self::at(&self.cache)
    }
    fn logs(&self) -> PathBuf {
        Self::at(&self.logs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_follow_the_xdg_rules() {
        let home = if cfg!(windows) {
            "C:/home/ana"
        } else {
            "/home/ana"
        };
        let cache = if cfg!(windows) { "C:/fast" } else { "/fast" };
        let env = |k: &str| match k {
            "HOME" => Some(home.into()),
            "XDG_CACHE_HOME" => Some(cache.into()),
            "XDG_CONFIG_HOME" => Some("relative/is/ignored".into()),
            _ => None,
        };
        let d = xdg_dirs("QuodPaper", env);
        let h = PathBuf::from(home);
        assert_eq!(d.data(), h.join(".local/share").join("QuodPaper"));
        assert_eq!(d.config(), h.join(".config").join("QuodPaper"));
        assert_eq!(d.cache(), PathBuf::from(cache).join("QuodPaper"));
        assert_eq!(
            d.logs(),
            h.join(".local/state").join("QuodPaper").join("logs")
        );
    }
}
