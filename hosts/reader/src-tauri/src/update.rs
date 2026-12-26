//! New versions of the app (docs/design/updates-2026-12-26.md): look whether a newer one is
//! published, and put it in the place of this one when the person asks for it.
//!
//! The list of versions is the project's releases on GitHub. A package is used only when its
//! signature holds for the key built into this app and names that very file, so neither another
//! program nor an older version under a new name can take the app's place.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::{Engine, engine::general_purpose::STANDARD};
use ep_bus::Bus;
use ep_inference::RequestPurpose;
use minisign_verify::{PublicKey, Signature};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::models::{Download, fetch_file};
use crate::shell::{NoDownload, air_gapped};
use crate::{AppState, curl, system};

/// The project's releases, newest first.
const RELEASES: &str = "https://api.github.com/repos/mtahator/QuodPaper/releases?per_page=20";
/// The public half of the key that signs the packages. Empty: no key yet, so nothing is installed
/// and a new version is offered with its page.
const KEY: &str = include_str!("../update-key.pub");
/// The download's name in progress events and for `stop_download`.
const ID: &str = "update";

/// Where versions come from and who signs them.
struct Source {
    releases: String,
    key: String,
    /// What `curl` may use.
    protocols: &'static str,
}

impl Source {
    /// GitHub; or a stand-in on this computer, for the end-to-end checks (`EP_UPDATE_URL`, with its
    /// own `EP_UPDATE_KEY`). No other address is taken from the environment.
    fn new(stand_in: Option<String>, key: Option<String>) -> Self {
        match stand_in {
            Some(releases) if releases.starts_with("http://127.0.0.1:") => Self {
                releases,
                key: key.unwrap_or_default(),
                protocols: "=http",
            },
            _ => Self {
                releases: RELEASES.into(),
                key: KEY.trim().into(),
                protocols: "=https",
            },
        }
    }

    fn here() -> Self {
        let var = |name| std::env::var(name).ok();
        Self::new(var("EP_UPDATE_URL"), var("EP_UPDATE_KEY"))
    }

    fn stands_in(&self) -> bool {
        self.releases != RELEASES
    }
}

/// A release, as GitHub tells it.
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
}

/// A newer version, for the window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Update {
    /// `0.3.0`.
    version: String,
    /// What is new (Markdown).
    notes: String,
    /// Its page, with the packages.
    page: String,
    /// Bytes to download (0: this installation cannot replace itself).
    size: u64,
    /// Whether the app can install it itself; if not, the person gets it from the page.
    installs: bool,
}

/// The package that replaces this installation.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Package {
    name: String,
    url: String,
    signature: String,
    size: u64,
}

/// What the last look found, and where packages are downloaded to.
pub struct Updates {
    found: parking_lot::Mutex<Option<(String, Package)>>,
    folder: PathBuf,
}

impl Updates {
    /// Packages go to `folder`; what an earlier run left there is removed.
    pub fn new(folder: PathBuf) -> Self {
        let _ = std::fs::remove_dir_all(&folder);
        Self {
            found: parking_lot::Mutex::default(),
            folder,
        }
    }
}

type Version = (u64, u64, u64);

/// `v0.3.0-alpha` or `0.3.0`: its three numbers. The word after them is the same for all releases of
/// a time and says nothing about their order.
fn version(tag: &str) -> Option<Version> {
    let tag = tag.trim().trim_start_matches('v');
    let mut n = tag.split(['-', '+']).next()?.split('.').map(str::parse);
    let v = (n.next()?.ok()?, n.next()?.ok()?, n.next()?.ok()?);
    n.next().is_none().then_some(v)
}

/// The newest release above `now`, and the package in it for this installation (`package` names it).
fn newest(
    releases: Vec<Release>,
    now: Version,
    package: impl Fn(&str) -> Option<String>,
) -> Option<(Update, Option<Package>)> {
    let (v, release) = releases
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|r| Some((version(&r.tag_name)?, r)))
        .filter(|(v, _)| *v > now)
        .max_by_key(|(v, _)| *v)?;
    let version = format!("{}.{}.{}", v.0, v.1, v.2);
    let asset = |name: &str| release.assets.iter().find(|a| a.name == name);
    let package = package(&version).and_then(|name| {
        let (file, signature) = (asset(&name)?, asset(&format!("{name}.sig"))?);
        Some(Package {
            url: file.browser_download_url.clone(),
            signature: signature.browser_download_url.clone(),
            size: file.size,
            name,
        })
    });
    let update = Update {
        version,
        notes: release.body.unwrap_or_default(),
        page: release.html_url,
        size: package.as_ref().map_or(0, |p| p.size),
        installs: package.is_some(),
    };
    Some((update, package))
}

/// A small text from the network.
fn text(bus: &Arc<Bus>, protocols: &str, url: &str) -> Result<String, NoDownload> {
    let out = curl::start(bus.clone(), RequestPurpose::Update, protocols, url, |cmd| {
        cmd.args(["--max-filesize", "4194304", "--max-time", "20"]);
    })?
    .finish()?;
    if !out.status.success() {
        return Err(NoDownload::from_curl(&out));
    }
    let said = String::from_utf8_lossy(&out.stdout);
    // The last line is the status (curl.rs).
    Ok(said
        .rsplit_once('\n')
        .map_or("", |(body, _)| body)
        .to_string())
}

/// Whether `file`, called `name`, is signed with `key`. Both are as the Tauri tools write them:
/// minisign's text in base64.
fn verify(file: &Path, name: &str, signature: &str, key: &str) -> Result<(), String> {
    let plain = |s: &str| {
        let bytes = STANDARD.decode(s.trim()).map_err(|e| e.to_string())?;
        String::from_utf8(bytes).map_err(|e| e.to_string())
    };
    let key = PublicKey::decode(&plain(key)?).map_err(|e| e.to_string())?;
    let signature = Signature::decode(&plain(signature)?).map_err(|e| e.to_string())?;
    let mut check = key.verify_stream(&signature).map_err(|e| e.to_string())?;
    let mut file = File::open(file).map_err(|e| e.to_string())?;
    let mut buf = vec![0; 1 << 20];
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        check.update(&buf[..n]);
    }
    check.finalize().map_err(|e| e.to_string())?;
    // The comment is signed too: a signed older package under a new name is refused.
    let signed = signature
        .trusted_comment()
        .split('\t')
        .find_map(|part| part.strip_prefix("file:"));
    if signed == Some(name) {
        Ok(())
    } else {
        Err(format!("it is signed as {signed:?}, not as {name}"))
    }
}

/// Look for a newer version; `None`: this is the newest. `automatic` is the look at the start, which
/// a run with its own data folder (tests) leaves out. While the app is air-gapped nothing is asked.
#[tauri::command]
pub async fn update_check(
    app: AppHandle,
    state: State<'_, AppState>,
    automatic: bool,
) -> Result<Option<Update>, NoDownload> {
    let source = Source::here();
    if automatic && !source.stands_in() && std::env::var_os("EP_DATA_DIR").is_some() {
        return Ok(None);
    }
    let bus = state.bus.clone();
    if air_gapped(&bus).await {
        return Err(NoDownload::new(
            "air_gapped",
            "the app is air-gapped: nothing is asked",
        ));
    }
    let list = tauri::async_runtime::spawn_blocking(move || {
        let said = text(&bus, source.protocols, &source.releases)?;
        let releases: Vec<Release> =
            serde_json::from_str(&said).map_err(|e| format!("the list of versions: {e}"))?;
        Ok::<_, NoDownload>((releases, !source.key.is_empty()))
    });
    let (releases, signed) = list.await.map_err(|e| e.to_string())??;
    let v = &app.package_info().version;
    let found = newest(releases, (v.major, v.minor, v.patch), |new| {
        signed.then(|| system::package(new)).flatten()
    });
    *state.updates.found.lock() = found
        .as_ref()
        .and_then(|(u, p)| Some((u.version.clone(), p.clone()?)));
    Ok(found.map(|(update, _)| update))
}

/// Download the version the last look found, check its signature, put it in place of this one and
/// start it. Answers only when that did not work; the app is then as it was.
#[tauri::command]
pub async fn update_install(
    app: AppHandle,
    state: State<'_, AppState>,
    version: String,
) -> Result<(), NoDownload> {
    let found = state.updates.found.lock().clone();
    let package = match found {
        Some((v, p)) if v == version => p,
        _ => return Err(NoDownload::new("failed", "this version was not looked up")),
    };
    let bus = state.bus.clone();
    if air_gapped(&bus).await {
        return Err(NoDownload::new(
            "air_gapped",
            "the app is air-gapped: nothing is downloaded",
        ));
    }
    let source = Source::here();
    let (protocols, key) = (source.protocols, source.key);
    let file = state.updates.folder.join(&package.name);
    state.downloads.begin(ID);
    let download = Download {
        id: ID,
        url: &package.url,
        dest: file.clone(),
        sha256: None,
        protocols,
        purpose: RequestPurpose::Update,
    };
    fetch_file(&app, &download, 0, package.size).await?;
    let on = app.clone();
    let done = tauri::async_runtime::spawn_blocking(move || {
        let ready = text(&bus, protocols, &package.signature)
            .and_then(|s| {
                verify(&file, &package.name, &s, &key).map_err(|e| NoDownload::new("not_signed", e))
            })
            .and_then(|()| {
                system::install(&on, &file).map_err(|e| NoDownload::new("not_installed", e))
            });
        if ready.is_err() {
            let _ = std::fs::remove_file(&file);
        }
        ready
    });
    done.await.map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made with `tauri signer` for these tests; its private half was thrown away.
    const TEST_KEY: &str = include_str!("../tests/update/key.pub");
    const SIGNED: &str = include_str!("../tests/update/QuodPaper_9.9.9_x64-setup.exe.sig");
    const NAME: &str = "QuodPaper_9.9.9_x64-setup.exe";
    const CONTENT: &[u8] = b"a new version of the app\n";

    fn release(tag: &str, files: &[&str]) -> Release {
        let assets: Vec<_> = files
            .iter()
            .map(|f| serde_json::json!({ "name": f, "browser_download_url": format!("https://x/{f}"), "size": 7 }))
            .collect();
        serde_json::from_value(serde_json::json!({
            "tag_name": tag, "html_url": format!("https://x/{tag}"), "body": "**New**", "assets": assets,
        }))
        .unwrap()
    }

    #[allow(clippy::unnecessary_wraps)] // it stands for `system::package`
    fn setup(v: &str) -> Option<String> {
        Some(format!("QuodPaper_{v}_x64-setup.exe"))
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        assert_eq!(version("v0.2.1-alpha"), Some((0, 2, 1)));
        assert_eq!(version("0.10.0"), Some((0, 10, 0)));
        assert!(version("v0.10.0") > version("v0.9.9"));
        for not in ["nightly", "v1", "v1.2", "v1.2.3.4", "v1.x.3", ""] {
            assert_eq!(version(not), None, "{not}");
        }
    }

    #[test]
    fn the_newest_release_above_this_one_is_offered() {
        let name = "QuodPaper_0.10.0_x64-setup.exe";
        let sig = format!("{name}.sig");
        let list = || {
            vec![
                release("v0.9.0-alpha", &[]),
                release("v0.10.0-alpha", &[name, &sig, "SHA256SUMS.txt"]),
                release("tools-3", &[]),
            ]
        };
        let (update, package) = newest(list(), (0, 2, 1), setup).unwrap();
        assert_eq!(
            (update.version.as_str(), update.installs, update.size),
            ("0.10.0", true, 7)
        );
        assert_eq!(update.notes, "**New**");
        assert_eq!(package.unwrap().signature, format!("https://x/{sig}"));
        assert!(newest(list(), (0, 10, 0), setup).is_none());
        assert!(newest(vec![], (0, 2, 1), setup).is_none());
    }

    #[test]
    fn a_draft_is_not_offered() {
        let mut draft = release("v3.0.0", &[]);
        draft.draft = true;
        assert!(newest(vec![draft], (0, 2, 1), setup).is_none());
    }

    #[test]
    fn a_version_that_cannot_install_itself_is_offered_with_its_page() {
        // Not signed; and an installation without a package of its own (a .deb).
        let unsigned = release("v0.3.0", &["QuodPaper_0.3.0_x64-setup.exe"]);
        let (update, package) = newest(vec![unsigned], (0, 2, 1), setup).unwrap();
        assert!(!update.installs && package.is_none() && update.page == "https://x/v0.3.0");
        let (update, _) = newest(vec![release("v0.3.0", &[])], (0, 2, 1), |_| None).unwrap();
        assert!(!update.installs);
    }

    #[test]
    fn only_the_signed_file_under_its_own_name_is_accepted() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(NAME);
        std::fs::write(&file, CONTENT).unwrap();
        verify(&file, NAME, SIGNED, TEST_KEY).unwrap();
        // An older signed package under a new name.
        assert!(verify(&file, "QuodPaper_10.0.0_x64-setup.exe", SIGNED, TEST_KEY).is_err());
        // No key, no signature.
        assert!(verify(&file, NAME, SIGNED, "").is_err());
        assert!(verify(&file, NAME, "", TEST_KEY).is_err());
        // Changed on the way.
        std::fs::write(&file, b"another program\n").unwrap();
        assert!(verify(&file, NAME, SIGNED, TEST_KEY).is_err());
    }

    #[test]
    fn only_a_stand_in_on_this_computer_replaces_github() {
        let own = Some("their key".to_string());
        for elsewhere in ["https://evil.example/r", "http://127.0.0.1.evil.example/r"] {
            let s = Source::new(Some(elsewhere.into()), own.clone());
            assert!(!s.stands_in() && s.key == KEY.trim() && s.protocols == "=https");
        }
        assert!(Source::new(Some("http://127.0.0.1:5000/r".into()), own).stands_in());
    }
}
