//! Secrets in the desktop's keyring, through the freedesktop Secret Service over D-Bus (GNOME
//! Keyring, `KWallet`, `KeePassXC`); docs/design/install-2026-12-22.md §2.
//!
//! A system without a keyring holds them in memory until the app closes, never in a file, and
//! [`KeyStore::lasts`] says so. A keyring that is there and refuses is an error.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError, mpsc};
use std::time::Duration;

use ep_os::{KeyStore, OsError, Result};
use zbus::blocking::connection::Builder;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{DynamicType, ObjectPath, OwnedObjectPath, OwnedValue, Value};

const SERVICE: &str = "org.freedesktop.secrets";
const ROOT: &str = "/org/freedesktop/secrets";
/// The longest an unlock or create prompt waits for the person.
const PATIENCE: Duration = Duration::from_mins(2);
/// The longest one answer of the keyring may take.
const ANSWER: Duration = Duration::from_secs(20);

/// A secret as the service carries it: session, parameters, value, content type.
type Secret = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);

/// The keyring, with every entry marked by the app's name.
#[derive(Debug)]
pub struct SecretStore {
    app: String,
    /// The bus asked; the session's own when `None`.
    address: Option<String>,
    /// Kept here only while no keyring answers.
    held: Mutex<HashMap<String, String>>,
}

/// Why the keyring did not do it.
enum Failure {
    /// There is no keyring on this system.
    Absent,
    /// It is there, and said no.
    Refused(OsError),
}

impl From<zbus::Error> for Failure {
    fn from(e: zbus::Error) -> Self {
        Self::Refused(OsError::Io(std::io::Error::other(format!("keyring: {e}"))))
    }
}

/// The bus knows of no such service and cannot start one.
fn is_absent(e: &zbus::Error) -> bool {
    let zbus::Error::MethodError(name, _, _) = e else {
        return false;
    };
    let name = name.as_str();
    name == "org.freedesktop.DBus.Error.ServiceUnknown"
        || name == "org.freedesktop.DBus.Error.NameHasNoOwner"
        || name.starts_with("org.freedesktop.DBus.Error.Spawn.")
}

impl SecretStore {
    /// Secrets stored with the attributes `application: <app>` and `name: <name>`.
    #[must_use]
    pub fn new(app: &str) -> Self {
        Self {
            app: app.into(),
            address: None,
            held: Mutex::default(),
        }
    }

    fn held(&self) -> MutexGuard<'_, HashMap<String, String>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Ask the keyring on a thread of its own: the blocking calls must not run on a thread that
    /// drives async work, and a prompt nobody answers must not hold the app for ever.
    fn ask<T: Send + 'static>(
        &self,
        name: &str,
        f: impl FnOnce(&Keyring) -> std::result::Result<T, Failure> + Send + 'static,
    ) -> std::result::Result<T, Failure> {
        let (send, receive) = mpsc::channel();
        let (app, name, address) = (self.app.clone(), name.to_string(), self.address.clone());
        std::thread::spawn(move || {
            let done = Keyring::open(app, name, address.as_deref()).and_then(|k| f(&k));
            let _ = send.send(done);
        });
        receive.recv_timeout(PATIENCE).unwrap_or_else(|_| {
            Err(Failure::Refused(OsError::Io(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "the keyring did not answer",
            ))))
        })
    }
}

impl KeyStore for SecretStore {
    fn get(&self, name: &str) -> Result<Option<String>> {
        if let Some(s) = self.held().get(name) {
            return Ok(Some(s.clone()));
        }
        match self.ask(name, Keyring::read) {
            Ok(s) => Ok(s),
            Err(Failure::Absent) => Ok(None),
            Err(Failure::Refused(e)) => Err(e),
        }
    }

    fn set(&self, name: &str, secret: &str) -> Result<()> {
        let bytes = secret.as_bytes().to_vec();
        match self.ask(name, move |k| k.write(bytes)) {
            Ok(()) => {
                self.held().remove(name);
                Ok(())
            }
            Err(Failure::Absent) => {
                self.held().insert(name.into(), secret.into());
                Ok(())
            }
            Err(Failure::Refused(e)) => Err(e),
        }
    }

    fn delete(&self, name: &str) -> Result<()> {
        self.held().remove(name);
        match self.ask(name, Keyring::remove) {
            Ok(()) | Err(Failure::Absent) => Ok(()),
            Err(Failure::Refused(e)) => Err(e),
        }
    }

    fn lasts(&self, name: &str) -> bool {
        !self.held().contains_key(name)
    }
}

/// An open session with the keyring, about one entry.
struct Keyring {
    bus: Connection,
    session: OwnedObjectPath,
    app: String,
    name: String,
}

impl Keyring {
    fn open(
        app: String,
        name: String,
        address: Option<&str>,
    ) -> std::result::Result<Self, Failure> {
        // No bus, no keyring.
        let bus = match address {
            Some(a) => Builder::address(a),
            None => Builder::session(),
        }
        .and_then(|b| b.method_timeout(ANSWER).build())
        .map_err(|_| Failure::Absent)?;
        let opened: zbus::Result<(OwnedValue, OwnedObjectPath)> =
            Proxy::new(&bus, SERVICE, ROOT, "org.freedesktop.Secret.Service")
                .and_then(|p| p.call("OpenSession", &("plain", Value::from(""))));
        let (_, session) = opened.map_err(|e| {
            if is_absent(&e) {
                Failure::Absent
            } else {
                e.into()
            }
        })?;
        Ok(Self {
            bus,
            session,
            app,
            name,
        })
    }

    fn call<B, R>(&self, path: &str, interface: &str, method: &str, body: &B) -> zbus::Result<R>
    where
        B: serde::Serialize + DynamicType,
        R: for<'d> zbus::zvariant::DynamicDeserialize<'d>,
    {
        let interface = format!("org.freedesktop.Secret.{interface}");
        Proxy::new(&self.bus, SERVICE, path, interface)?.call(method, body)
    }

    fn attributes(&self) -> HashMap<&str, &str> {
        HashMap::from([
            ("application", self.app.as_str()),
            ("name", self.name.as_str()),
        ])
    }

    /// The entry, unlocked, if there is one.
    fn item(&self) -> std::result::Result<Option<OwnedObjectPath>, Failure> {
        let (open, locked): (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>) =
            self.call(ROOT, "Service", "SearchItems", &(self.attributes(),))?;
        if let Some(i) = open.into_iter().next() {
            return Ok(Some(i));
        }
        let Some(i) = locked.into_iter().next() else {
            return Ok(None);
        };
        self.unlock(&i)?;
        Ok(Some(i))
    }

    fn unlock(&self, what: &OwnedObjectPath) -> std::result::Result<(), Failure> {
        let (_, prompt): (Vec<OwnedObjectPath>, OwnedObjectPath) =
            self.call(ROOT, "Service", "Unlock", &(vec![what],))?;
        self.answer(&prompt).map(|_| ())
    }

    /// Show the keyring's prompt, if it asks for one, and wait for the person.
    fn answer(&self, prompt: &OwnedObjectPath) -> std::result::Result<Option<OwnedValue>, Failure> {
        if prompt.as_str() == "/" {
            return Ok(None);
        }
        let p = Proxy::new(
            &self.bus,
            SERVICE,
            prompt.as_str(),
            "org.freedesktop.Secret.Prompt",
        )?;
        // Listen first: the answer may come before the call returns.
        let mut done = p.receive_signal("Completed")?;
        p.call::<_, _, ()>("Prompt", &("",))?;
        let Some(m) = done.next() else {
            return Err(Failure::Refused(OsError::Cancelled));
        };
        let (dismissed, result): (bool, OwnedValue) = m.body().deserialize()?;
        if dismissed {
            Err(Failure::Refused(OsError::Cancelled))
        } else {
            Ok(Some(result))
        }
    }

    /// The default collection, unlocked; made when the keyring has none yet.
    fn collection(&self) -> std::result::Result<OwnedObjectPath, Failure> {
        let path: OwnedObjectPath = self.call(ROOT, "Service", "ReadAlias", &("default",))?;
        if path.as_str() != "/" {
            self.unlock(&path)?;
            return Ok(path);
        }
        let label = HashMap::from([(
            "org.freedesktop.Secret.Collection.Label",
            Value::from("Default"),
        )]);
        let (made, prompt): (OwnedObjectPath, OwnedObjectPath) =
            self.call(ROOT, "Service", "CreateCollection", &(label, "default"))?;
        match self.answer(&prompt)? {
            Some(v) => ObjectPath::try_from(v)
                .map(OwnedObjectPath::from)
                .map_err(|e| zbus::Error::from(e).into()),
            None => Ok(made),
        }
    }

    fn read(&self) -> std::result::Result<Option<String>, Failure> {
        let Some(item) = self.item()? else {
            return Ok(None);
        };
        let (secret,): (Secret,) = self.call(&item, "Item", "GetSecret", &(&self.session,))?;
        String::from_utf8(secret.2).map(Some).map_err(|_| {
            Failure::Refused(OsError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "stored secret is not UTF-8",
            )))
        })
    }

    fn write(&self, secret: Vec<u8>) -> std::result::Result<(), Failure> {
        let collection = self.collection()?;
        let properties = HashMap::from([
            (
                "org.freedesktop.Secret.Item.Label",
                Value::from(format!("{} {}", self.app, self.name)),
            ),
            (
                "org.freedesktop.Secret.Item.Attributes",
                Value::from(self.attributes()),
            ),
        ]);
        let secret = (
            &self.session,
            Vec::<u8>::new(),
            secret,
            "text/plain; charset=utf8",
        );
        let (_, prompt): (OwnedObjectPath, OwnedObjectPath) = self.call(
            &collection,
            "Collection",
            "CreateItem",
            &(properties, secret, true),
        )?;
        self.answer(&prompt).map(|_| ())
    }

    fn remove(&self) -> std::result::Result<(), Failure> {
        let Some(item) = self.item()? else {
            return Ok(());
        };
        let prompt: OwnedObjectPath = self.call(&item, "Item", "Delete", &())?;
        self.answer(&prompt).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_keyring_a_key_is_held_until_the_app_closes() {
        let mut s = SecretStore::new("QuodPaper-test");
        s.address = Some("unix:path=/nonexistent/quodpaper-bus".into());
        assert_eq!(s.get("server:a").unwrap_or_default(), None);
        assert!(s.set("server:a", "one").is_ok());
        assert_eq!(
            s.get("server:a").unwrap_or_default().as_deref(),
            Some("one")
        );
        assert!(!s.lasts("server:a"), "the person is told it does not last");
        assert!(s.delete("server:a").is_ok());
        assert_eq!(s.get("server:a").unwrap_or_default(), None);
    }

    /// Needs a keyring that is unlocked (CI starts GNOME Keyring for it).
    #[test]
    #[ignore = "needs an unlocked keyring on the session bus"]
    fn a_key_is_kept_in_the_keyring() -> Result<()> {
        let s = SecretStore::new("QuodPaper-test");
        s.delete("server:a")?;
        assert_eq!(s.get("server:a")?, None);
        s.set("server:a", "one")?;
        s.set("server:a", "two é")?;
        s.set("server:b", "other")?;
        assert!(s.lasts("server:a"));
        // Another run of the app reads it.
        let again = SecretStore::new("QuodPaper-test");
        assert_eq!(again.get("server:a")?.as_deref(), Some("two é"));
        assert_eq!(SecretStore::new("Another app").get("server:a")?, None);
        again.delete("server:a")?;
        assert_eq!(s.get("server:a")?, None);
        assert_eq!(s.get("server:b")?.as_deref(), Some("other"));
        s.delete("server:b")
    }
}
