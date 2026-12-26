//! Page models (ADR-007): kept in the app's `models` folder (or `EP_MODELS_DIR`), downloaded on
//! the user's request from their pinned address, resumable, checked against their SHA-256 before
//! use. The Document engine loads them when they are present.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ep_bus::Bus;
use ep_document::ModelSpec;
use ep_inference::RequestPurpose;
use serde_json::json;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::downloads::{STOPPED, link_of, part_of};
use crate::{AppState, curl};

/// What the id of a download from a link begins with; the file name follows.
pub const LINK: &str = "link:";

fn sha256_of(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    let mut out = String::with_capacity(64);
    for b in h.finalize() {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    Ok(out)
}

/// What one download is.
pub struct Download<'a> {
    /// Named in progress events.
    pub id: &'a str,
    pub url: &'a str,
    pub dest: PathBuf,
    /// Checked before the file is kept; a file from a link of the user's own has none.
    pub sha256: Option<&'a str>,
    /// What `curl` may use (`=https`).
    pub protocols: &'a str,
    /// For the network log.
    pub purpose: RequestPurpose,
}

/// Download one model file, resuming a partial one, with progress counted from `before` bytes
/// of `total` for the whole model; verified against its SHA-256 (when known) before it is kept.
pub async fn fetch_file(
    app: &AppHandle,
    d: &Download<'_>,
    before: u64,
    total: u64,
) -> Result<(), String> {
    let part = part_of(&d.dest);
    if let Some(parent) = d.dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let state = app.state::<AppState>();
    if state.downloads.is_stopped(d.id) {
        return Err(STOPPED.into());
    }
    let bus = state.bus.clone();
    let mut download = curl::start(bus, d.purpose, d.protocols, d.url, |cmd| {
        cmd.args(["--retry", "3", "--continue-at", "-", "--output"])
            .arg(&part);
    })?;
    state.downloads.runs(d.id, download.handle());
    // Progress from the size of the partial file.
    while !download.ended()? {
        let received = std::fs::metadata(&part).map_or(0, |m| m.len());
        let _ = app.emit(
            "model-progress",
            json!({ "id": d.id, "received": before + received, "total": total }),
        );
        tokio::time::sleep(Duration::from_millis(400)).await;
    }
    let out = download.finish();
    state.downloads.ended(d.id);
    let out = out?;
    if state.downloads.is_stopped(d.id) {
        return Err(STOPPED.into());
    }
    if !out.status.success() {
        return Err(curl::why(&out));
    }
    if let Some(want) = d.sha256 {
        let p = part.clone();
        let hash = tauri::async_runtime::spawn_blocking(move || sha256_of(&p))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        if hash != want {
            let _ = std::fs::remove_file(&part);
            return Err(format!(
                "the downloaded {} did not match its expected checksum and was removed",
                d.id
            ));
        }
    }
    std::fs::rename(&part, &d.dest).map_err(|e| e.to_string())
}

/// Download a page model the user asked for: every file of it (a model can have several, e.g.
/// the formula model's encoder, decoder, resizer and tokens), verify each, then load it.
#[tauri::command]
pub async fn fetch_model(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let files = ep_document::group_of(&id);
    if files.is_empty() {
        return Err(format!("unknown model {id}"));
    }
    state.downloads.begin(&id);
    let dir = state.models_dir.clone();
    let missing: Vec<ModelSpec> = files
        .iter()
        .filter(|f| !f.present(&state.model_dirs))
        .copied()
        .collect();
    let total: u64 = files.iter().map(|f| f.size).sum();
    let mut before: u64 = total - missing.iter().map(|f| f.size).sum::<u64>();
    for f in &missing {
        let d = Download {
            id: &id,
            url: f.url,
            dest: f.path(&dir),
            sha256: Some(f.sha256),
            protocols: "=https",
            purpose: RequestPurpose::Download,
        };
        fetch_file(&app, &d, before, total).await?;
        before += f.size;
    }
    let _ = app.emit(
        "model-progress",
        json!({ "id": id, "received": total, "total": total, "done": true }),
    );
    state.document.load_page_models(&state.model_dirs)?;
    Ok(())
}

/// Remove a downloaded page model, all its files (Settings). Models shipped with the app cannot
/// be removed.
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri commands take their arguments by value
pub fn remove_model(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let files = ep_document::group_of(&id);
    if files.is_empty() {
        return Err(format!("unknown model {id}"));
    }
    if files.iter().any(|f| f.bundled) {
        return Err(format!("{id} is part of the app and cannot be removed"));
    }
    for f in &files {
        let path = f.path(&state.models_dir);
        if path.exists() {
            std::fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
        let _ = std::fs::remove_dir(path.parent().unwrap_or(&state.models_dir));
    }
    state.document.use_page_models(&state.model_dirs);
    Ok(())
}

/// A language model the first-run setup offers (docs/design/first-run-setup.md): GGUF files pinned
/// to a revision, checked against their SHA-256, with licences that allow any use.
struct Offer {
    spec: ModelSpec,
    name: &'static str,
    /// What it is good for, in a few words.
    note: &'static str,
}

#[allow(clippy::too_many_arguments)] // one argument per column of the table below
const fn offer(
    id: &'static str,
    name: &'static str,
    note: &'static str,
    url: &'static str,
    file: &'static str,
    sha256: &'static str,
    size: u64,
    licence: &'static str,
) -> Offer {
    Offer {
        spec: ModelSpec {
            id,
            folder: "llm",
            purpose: "Answers, explanations and summaries on this computer",
            file,
            url,
            sha256,
            size,
            licence,
            bundled: false,
        },
        name,
        note,
    }
}

/// Smallest first.
const OFFERS: [Offer; 7] = [
    offer(
        "qwen3-1.7b",
        "Qwen3 1.7B",
        "Very small; simple questions only.",
        "https://huggingface.co/unsloth/Qwen3-1.7B-GGUF/resolve/d7f544eead698dbd1f15126ef60b45a1e1933222/Qwen3-1.7B-Q4_K_M.gguf",
        "Qwen3-1.7B-Q4_K_M.gguf",
        "b139949c5bd74937ad8ed8c8cf3d9ffb1e99c866c823204dc42c0d91fa181897",
        1_107_409_472,
        "Apache-2.0",
    ),
    offer(
        "phi-4-mini",
        "Phi-4 mini",
        "Small; short explanations.",
        "https://huggingface.co/unsloth/Phi-4-mini-instruct-GGUF/resolve/78eb92a46fc37e6b524df991ed9aca9bc6aa7b80/Phi-4-mini-instruct-Q4_K_M.gguf",
        "Phi-4-mini-instruct-Q4_K_M.gguf",
        "88c00229914083cd112853aab84ed51b87bdf6b9ce42f532d8c85c7c63b1730a",
        2_491_874_272,
        "MIT",
    ),
    offer(
        "qwen3-4b-instruct",
        "Qwen3 4B Instruct",
        "Small; short explanations and summaries.",
        "https://huggingface.co/unsloth/Qwen3-4B-Instruct-2507-GGUF/resolve/a06e946bb6b655725eafa393f4a9745d460374c9/Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
        "Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
        "3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597",
        2_497_281_120,
        "Apache-2.0",
    ),
    offer(
        "qwen3-8b",
        "Qwen3 8B",
        "Better answers; slow without a good GPU.",
        "https://huggingface.co/unsloth/Qwen3-8B-GGUF/resolve/a6adef130ffb23ddaf1a62fec9dced968c9bc482/Qwen3-8B-Q4_K_M.gguf",
        "Qwen3-8B-Q4_K_M.gguf",
        "120307ba529eb2439d6c430d94104dabd578497bc7bfe7e322b5d9933b449bd4",
        5_027_784_512,
        "Apache-2.0",
    ),
    offer(
        "qwen3-14b",
        "Qwen3 14B",
        "Strong answers; needs a GPU with much memory.",
        "https://huggingface.co/unsloth/Qwen3-14B-GGUF/resolve/a04a82c4739b3ef5fa6da7d10261db2c67dd1985/Qwen3-14B-Q4_K_M.gguf",
        "Qwen3-14B-Q4_K_M.gguf",
        "5eaa0870bd81ed3b58a630a271234cfa604e43ffb3a19cd68e54a80dd9d52a66",
        9_001_753_984,
        "Apache-2.0",
    ),
    offer(
        "gpt-oss-20b",
        "gpt-oss 20B",
        "OpenAI's open model; thinks before it answers.",
        "https://huggingface.co/ggml-org/gpt-oss-20b-GGUF/resolve/41e8a94d15d62070b36cf4553a0250717ecf46b8/gpt-oss-20b-MXFP4.gguf",
        "gpt-oss-20b-MXFP4.gguf",
        "27cd6c432c7672cb812a92f611cf3ba7bbc35928262bb1e1253ff4ee6ae35901",
        12_109_566_624,
        "Apache-2.0",
    ),
    offer(
        "qwen3-30b-a3b-instruct",
        "Qwen3 30B-A3B Instruct",
        "The strongest here; quick for its size.",
        "https://huggingface.co/unsloth/Qwen3-30B-A3B-Instruct-2507-GGUF/resolve/eea7b2be5805a5f151f8847ede8e5f9a9284bf77/Qwen3-30B-A3B-Instruct-2507-Q4_K_M.gguf",
        "Qwen3-30B-A3B-Instruct-2507-Q4_K_M.gguf",
        "6c997b8af17debdfb01d890214400ccbab00db6acc0ba8da5de1cc906c4774d0",
        18_556_686_752,
        "Apache-2.0",
    ),
];

/// The files of a model the app offers, a page model or a language model; none for another id.
pub fn files_of(id: &str) -> Vec<ModelSpec> {
    match OFFERS.iter().find(|o| o.spec.id == id) {
        Some(o) => vec![o.spec],
        None => ep_document::group_of(id)
            .into_iter()
            .filter(|f| !f.bundled)
            .collect(),
    }
}

/// Every model the app can download: its id, its name (page models are named by the window) and
/// its files.
pub fn known() -> Vec<(&'static str, Option<&'static str>, Vec<ModelSpec>)> {
    let pages = ["egret-medium", "latex-ocr"];
    pages
        .iter()
        .map(|id| (*id, None, files_of(id)))
        .chain(
            OFFERS
                .iter()
                .map(|o| (o.spec.id, Some(o.name), vec![o.spec])),
        )
        .collect()
}

const GIB: u64 = 1 << 30;

/// How a model of `size` bytes would run on a computer with `ram` and a graphics card with `gpu`
/// bytes of memory: `gpu` (all of it on the card), `good` (on the processor, small enough to be
/// usable: under 1.5 GiB), `slow`, `no` (it does not fit), or `unknown`. A model needs about its size, a fifth
/// more for the conversation, and some room for the runtime. `shared`: the graphics use the
/// computer's own memory (a Mac), so the two are not added.
fn fit(size: u64, ram: Option<u64>, gpu: Option<u64>, shared: bool) -> &'static str {
    let need = size + size / 5 + GIB / 2;
    if gpu.is_some_and(|g| need <= g / 10 * 9) {
        return "gpu";
    }
    let Some(ram) = ram else {
        return "unknown";
    };
    // The system and other programs keep part of the memory.
    let (on_card, beside) = (gpu.map_or(0, |g| g / 10 * 9), ram / 10 * 7);
    let room = if shared {
        on_card.max(beside)
    } else {
        on_card + beside
    };
    if need > room {
        "no"
    } else if size <= GIB / 2 * 3 {
        "good"
    } else {
        "slow"
    }
}

/// The model measured to answer right: the one the Inference engine suggests too.
fn measured() -> Option<&'static str> {
    let of = |o: &&Offer| o.spec.file == ep_inference::MEASURED_FILE;
    OFFERS.iter().find(of).map(|o| o.spec.id)
}
/// The memory from which it is suggested although it is slow: a computer sold with 16 GB says a
/// little less.
const ROOMY: u64 = 12 * GIB;

/// The one to suggest: the largest that is fast, else the smallest that runs. With enough memory it
/// is never smaller than the measured one: a quick wrong answer helps nobody.
fn best<'a>(fits: &[(&'a str, &str)], ram: Option<u64>) -> Option<&'a str> {
    let at = fits
        .iter()
        .rposition(|(_, f)| matches!(*f, "gpu" | "good"))
        .or_else(|| fits.iter().position(|(_, f)| *f != "no"))?;
    let measured = fits
        .iter()
        .position(|(id, f)| Some(*id) == measured() && *f != "no")
        .filter(|_| ram.is_some_and(|r| r >= ROOMY));
    Some(fits[measured.map_or(at, |m| m.max(at))].0)
}

/// The language models the first-run setup offers, each with how it would run here, and the
/// computer's memory and graphics card (asked of the runtime; it takes about a second).
#[tauri::command]
pub async fn llm_offer(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let ram = state.inference.computer_memory();
    let card = state.inference.graphics_card().await;
    let gpu = card.as_ref().map(|c| c.total);
    let shared = state.inference.shares_memory();
    let dirs = std::slice::from_ref(&state.models_dir);
    let fits: Vec<(&str, &str)> = OFFERS
        .iter()
        .map(|o| (o.spec.id, fit(o.spec.size, ram, gpu, shared)))
        .collect();
    let best = best(&fits, ram);
    let models: Vec<serde_json::Value> = OFFERS
        .iter()
        .zip(&fits)
        .map(|(o, (_, f))| {
            json!({
                "id": o.spec.id,
                "name": o.name,
                "note": o.note,
                "size": o.spec.size,
                "licence": o.spec.licence,
                "present": o.spec.present(dirs),
                "fit": f,
                "best": best == Some(o.spec.id),
            })
        })
        .collect();
    Ok(json!({
        "ram": ram,
        "gpu": card.map(|c| json!({ "device": c.device, "total": c.total })),
        "folder": state.models_dir.join("llm").to_string_lossy(),
        "models": models,
    }))
}

/// Download one of the offered language models (resumable, checked against its SHA-256), with
/// the same `model-progress` events as the page models; returns the folder it is in.
#[tauri::command]
pub async fn fetch_llm(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<String, String> {
    let o = OFFERS
        .iter()
        .find(|o| o.spec.id == id)
        .ok_or_else(|| format!("unknown model {id}"))?;
    state.downloads.begin(&id);
    let dir = state.models_dir.clone();
    if !o.spec.present(std::slice::from_ref(&dir)) {
        let d = Download {
            id: o.spec.id,
            url: o.spec.url,
            dest: o.spec.path(&dir),
            sha256: Some(o.spec.sha256),
            protocols: "=https",
            purpose: RequestPurpose::Download,
        };
        fetch_file(&app, &d, 0, o.spec.size).await?;
    }
    let size = o.spec.size;
    let _ = app.emit(
        "model-progress",
        json!({ "id": o.spec.id, "received": size, "total": size, "done": true }),
    );
    Ok(dir.join("llm").to_string_lossy().into_owned())
}

/// The file name of a link to a GGUF model: an `https` address whose path ends in `.gguf`; only
/// letters, digits, `.`, `-` and `_` are kept.
pub fn gguf_name(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let path = rest.split(['?', '#']).next()?;
    let last = path.rsplit('/').next()?;
    let name: String = last
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    (path.contains('/') && name.to_ascii_lowercase().ends_with(".gguf") && name.len() > 5)
        .then_some(name)
}

/// The size a link says, when it says.
fn remote_size(bus: Arc<Bus>, url: &str) -> Option<u64> {
    let out = curl::start(bus, RequestPurpose::Download, "=https", url, |cmd| {
        cmd.arg("--head");
    })
    .and_then(curl::Started::finish)
    .ok()?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim()
                .eq_ignore_ascii_case("content-length")
                .then(|| v.trim().parse::<u64>().ok())?
        })
        .next_back()
}

/// Download a GGUF model from a link the user gave. It has no known checksum: the file is kept
/// only when it begins as a GGUF file does.
#[tauri::command]
pub async fn fetch_llm_url(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
) -> Result<String, String> {
    let name =
        gguf_name(&url).ok_or("the link must be an https address of a .gguf file".to_string())?;
    let dir = state.models_dir.join("llm");
    let dest = dir.join(&name);
    let id = format!("{LINK}{name}");
    state.downloads.begin(&id);
    let (u, bus) = (url.clone(), state.bus.clone());
    let total = tauri::async_runtime::spawn_blocking(move || remote_size(bus, &u))
        .await
        .ok()
        .flatten()
        .unwrap_or(0);
    if !dest.exists() {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        // What another link of the same file name left is of another file.
        let link = link_of(&dest);
        let before = std::fs::read_to_string(&link).unwrap_or_default();
        if before.lines().next().is_some_and(|l| l != url) {
            let _ = std::fs::remove_file(part_of(&dest));
        }
        std::fs::write(&link, format!("{url}\n{total}")).map_err(|e| e.to_string())?;
        let d = Download {
            id: &id,
            url: &url,
            dest: dest.clone(),
            sha256: None,
            protocols: "=https",
            purpose: RequestPurpose::Download,
        };
        fetch_file(&app, &d, 0, total).await?;
        let _ = std::fs::remove_file(&link);
        let mut magic = [0u8; 4];
        let ok = std::fs::File::open(&dest)
            .and_then(|mut f| f.read_exact(&mut magic))
            .is_ok()
            && &magic == b"GGUF";
        if !ok {
            let _ = std::fs::remove_file(&dest);
            return Err("the file is not a GGUF model and was removed".into());
        }
    }
    let size = std::fs::metadata(&dest).map_or(total, |m| m.len());
    let _ = app.emit(
        "model-progress",
        json!({ "id": id, "received": size, "total": size, "done": true }),
    );
    Ok(dir.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A computer whose graphics card has memory of its own.
    fn fit(size: u64, ram: Option<u64>, gpu: Option<u64>) -> &'static str {
        super::fit(size, ram, gpu, false)
    }

    #[test]
    fn a_mac_s_graphics_do_not_add_memory() {
        // 8 GB, of which the graphics may use 5.3; 16 GB, of which 10.7.
        let mac = |size, ram: u64, gpu| super::fit(size, Some(ram * GIB), Some(gpu), true);
        assert_eq!(mac(5 * GIB / 2, 8, 16 * GIB / 3), "gpu");
        assert_eq!(mac(5 * GIB, 8, 16 * GIB / 3), "no");
        assert_eq!(mac(5 * GIB, 16, 32 * GIB / 3), "gpu");
        assert_eq!(mac(9 * GIB, 16, 32 * GIB / 3), "no");
    }

    #[test]
    fn a_model_that_fits_the_card_runs_there() {
        assert_eq!(fit(5 * GIB, Some(16 * GIB), Some(8 * GIB)), "gpu");
        assert_eq!(fit(9 * GIB, Some(16 * GIB), Some(8 * GIB)), "slow");
        assert_eq!(fit(18 * GIB, Some(16 * GIB), Some(8 * GIB)), "no");
    }

    #[test]
    fn without_a_card_small_models_are_good_and_large_ones_slow() {
        assert_eq!(fit(GIB, Some(8 * GIB), None), "good");
        assert_eq!(fit(5 * GIB, Some(16 * GIB), None), "slow");
        // 8 GB and no card: only the smallest is quick enough, and it is the one suggested.
        let fits: Vec<(&str, &str)> = OFFERS
            .iter()
            .map(|o| (o.spec.id, fit(o.spec.size, Some(8 * GIB), None)))
            .collect();
        assert_eq!(best(&fits, Some(8 * GIB)), Some("qwen3-1.7b"));
        assert_eq!(fits[2], ("qwen3-4b-instruct", "slow"));
        assert_eq!(fit(9 * GIB, Some(8 * GIB), None), "no");
        assert_eq!(fit(11 * GIB, Some(16 * GIB), Some(4 * GIB)), "slow");
        assert_eq!(fit(GIB, None, None), "unknown");
    }

    #[test]
    fn with_enough_memory_the_measured_model_is_suggested_although_it_is_slow() {
        let suggested = |ram: u64, gpu| {
            let fits: Vec<(&str, &str)> = OFFERS
                .iter()
                .map(|o| (o.spec.id, fit(o.spec.size, Some(ram), gpu)))
                .collect();
            best(&fits, Some(ram))
        };
        assert!(measured().is_some(), "the measured model is offered");
        // 16 GB, less what the hardware keeps.
        assert_eq!(suggested(15 * GIB, None), measured());
        assert_eq!(suggested(15 * GIB, Some(2 * GIB)), measured());
        // A larger one that is fast on the card stays the suggestion.
        assert_eq!(suggested(15 * GIB, Some(8 * GIB)), Some("qwen3-8b"));
    }

    #[test]
    fn the_largest_model_that_runs_well_is_suggested() {
        let f = [("a", "gpu"), ("b", "gpu"), ("c", "slow"), ("d", "no")];
        assert_eq!(best(&f, None), Some("b"));
        let f = [("a", "slow"), ("b", "no")];
        assert_eq!(best(&f, None), Some("a"));
        assert_eq!(best(&[("a", "no")], None), None);
    }

    #[test]
    fn only_https_links_to_gguf_files_are_taken() {
        assert_eq!(
            gguf_name("https://huggingface.co/x/y/resolve/main/M-Q4_K_M.gguf?download=true"),
            Some("M-Q4_K_M.gguf".into())
        );
        assert_eq!(gguf_name("http://example.org/m.gguf"), None);
        assert_eq!(gguf_name("https://example.org/m.bin"), None);
        assert_eq!(gguf_name("https://example.org/"), None);
    }

    #[test]
    fn the_offers_are_pinned_and_smallest_first() {
        for o in &OFFERS {
            assert!(o.spec.url.contains("/resolve/") && o.spec.url.ends_with(o.spec.file));
            assert_eq!(o.spec.sha256.len(), 64);
        }
        assert!(OFFERS.windows(2).all(|w| w[0].spec.size <= w[1].spec.size));
    }
}
