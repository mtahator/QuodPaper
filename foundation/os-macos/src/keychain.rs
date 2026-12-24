//! Secrets in the login Keychain, one entry for each name (docs/design/macos-2026-12-24.md §4).

use ep_os::{KeyStore, OsError, Result};
use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};

/// The Keychain's "there is no such entry" (`errSecItemNotFound`).
const NOT_FOUND: i32 = -25300;

/// The Keychain, with every entry under the app's name.
#[derive(Clone, Debug)]
pub struct Keychain {
    app: String,
}

impl Keychain {
    /// Secrets stored as `<app>` (service) and `<name>` (account).
    #[must_use]
    pub fn new(app: &str) -> Self {
        Self { app: app.into() }
    }
}

fn refused(e: &security_framework::base::Error) -> OsError {
    OsError::Io(std::io::Error::other(format!("Keychain: {e}")))
}

impl KeyStore for Keychain {
    fn get(&self, name: &str) -> Result<Option<String>> {
        match get_generic_password(&self.app, name) {
            Ok(bytes) => String::from_utf8(bytes).map(Some).map_err(|_| {
                OsError::Io(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "stored secret is not UTF-8",
                ))
            }),
            Err(e) if e.code() == NOT_FOUND => Ok(None),
            Err(e) => Err(refused(&e)),
        }
    }

    fn set(&self, name: &str, secret: &str) -> Result<()> {
        set_generic_password(&self.app, name, secret.as_bytes()).map_err(|e| refused(&e))
    }

    fn delete(&self, name: &str) -> Result<()> {
        match delete_generic_password(&self.app, name) {
            Err(e) if e.code() != NOT_FOUND => Err(refused(&e)),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs an unlocked login Keychain (a GitHub runner has one).
    #[test]
    #[ignore = "writes to the login Keychain"]
    fn a_key_is_kept_in_the_keychain() -> Result<()> {
        let s = Keychain::new("QuodPaper-test");
        s.delete("server:a")?;
        assert_eq!(s.get("server:a")?, None);
        s.set("server:a", "one")?;
        s.set("server:a", "two é")?;
        s.set("server:b", "other")?;
        assert!(s.lasts("server:a"));
        let again = Keychain::new("QuodPaper-test");
        assert_eq!(again.get("server:a")?.as_deref(), Some("two é"));
        assert_eq!(Keychain::new("Another app").get("server:a")?, None);
        again.delete("server:a")?;
        assert_eq!(s.get("server:a")?, None);
        assert_eq!(s.get("server:b")?.as_deref(), Some("other"));
        s.delete("server:b")
    }
}
