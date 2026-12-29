//! Finding models: the chosen folders are searched, sub-folders too, and every GGUF file is
//! recognised from its header (contract: automatic model search). A suggestion is made for this
//! machine; what the user chose is kept in a small settings file.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use ep_inference_contract::ModelKind;
use ep_inference_core::gguf;
use serde::{Deserialize, Serialize};

use crate::modes::{self, Mode};

/// How deep, how many entries and how long one folder is searched.
const DEPTH: usize = 8;
const ENTRIES: usize = 60_000;
const TIME: Duration = Duration::from_secs(8);
/// Models up to this size run whole on a 4 GB GPU, and well enough on the processor (ADR-005).
const RUNS_WELL: u64 = 3_000_000_000;
/// The model measured to answer right, with a graphics card and without (ADR-005).
const MEASURED: &str = "qwen3-4b-instruct-2507";
/// Its file, by which the setup finds it among the models it offers.
pub const MEASURED_FILE: &str = "Qwen3-4B-Instruct-2507-Q4_K_M.gguf";
/// Longest context used.
pub(crate) const CONTEXT: u32 = 8192;
/// Folders never searched.
const SKIP: [&str; 6] = [
    "node_modules",
    "target",
    "Windows",
    "$RECYCLE.BIN",
    "System Volume Information",
    "site-packages",
];

/// A model file whose name and licence are known here.
struct Known {
    id: &'static str,
    name: &'static str,
    file: &'static str,
    licence: &'static str,
}

const KNOWN: &[Known] = &[
    Known {
        id: MEASURED,
        name: "Qwen3 4B Instruct (2507), Q4_K_M",
        file: MEASURED_FILE,
        licence: "Apache-2.0",
    },
    Known {
        id: "lfm2.5-1.2b-instruct",
        name: "LFM2.5 1.2B Instruct, Q8_0",
        file: "LFM2.5-1.2B-Instruct-Q8_0.gguf",
        licence: "LFM Open License 1.0",
    },
];

/// A model file that was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    pub licence: String,
    pub kind: ModelKind,
    pub architecture: String,
    pub quantisation: Option<String>,
    pub context: u32,
    /// Bytes of cache per token of context, when the file says so.
    pub cache_per_token: Option<u64>,
}

/// What a search of one folder gave.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderFound {
    pub models: usize,
    /// Files of models in other formats (they cannot be used).
    pub other_formats: usize,
    /// The folder is not there.
    pub missing: bool,
    /// The search stopped at its limit.
    pub partial: bool,
}

/// What a settings file holds; the defaults when there is none or it cannot be read.
pub(crate) fn read_json<T: serde::de::DeserializeOwned + Default>(file: Option<&Path>) -> T {
    file.and_then(|f| fs::read(f).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Write a settings file whole or not at all.
pub(crate) fn write_json(file: Option<&Path>, what: &impl Serialize) -> std::io::Result<()> {
    let Some(file) = file else { return Ok(()) };
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let part = file.with_extension("part");
    fs::write(&part, serde_json::to_vec_pretty(what)?)?;
    fs::rename(&part, file)
}

/// Every model found.
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    pub models: Vec<Found>,
    pub folders: HashMap<PathBuf, FolderFound>,
}

/// Headers already read, by path, size and time.
pub type Cache = HashMap<PathBuf, (u64, Option<SystemTime>, Option<gguf::Header>)>;

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn stem(p: &Path) -> String {
    p.file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The number of a later part of a split model (`-00002-of-00003`), which is not a model itself.
fn is_later_part(stem: &str) -> bool {
    let Some((head, total)) = stem.rsplit_once("-of-") else {
        return false;
    };
    let digits = |s: &str| s.len() == 5 && s.bytes().all(|b| b.is_ascii_digit());
    digits(total) && head.len() > 5 && digits(&head[head.len() - 5..]) && !head.ends_with("00001")
}

fn header(
    path: &Path,
    size: u64,
    time: Option<SystemTime>,
    cache: &mut Cache,
) -> Option<gguf::Header> {
    if let Some((s, t, h)) = cache.get(path)
        && (*s, *t) == (size, time)
    {
        return h.clone();
    }
    let h = fs::File::open(path)
        .ok()
        .and_then(|f| gguf::read(&mut std::io::BufReader::new(f)).ok());
    cache.insert(path.to_path_buf(), (size, time, h.clone()));
    h
}

/// Not empty, and not a code such as a commit hash (some converters write one).
fn is_a_name(s: &str) -> bool {
    let s = s.trim();
    let code = s.len() >= 16 && s.bytes().all(|b| b.is_ascii_hexdigit());
    !s.is_empty() && !code
}

fn recognise(path: &Path, cache: &mut Cache) -> Option<Found> {
    let meta = fs::metadata(path).ok()?;
    let h = header(path, meta.len(), meta.modified().ok(), cache)?;
    let file = file_name(path);
    let known = KNOWN.iter().find(|k| k.file.eq_ignore_ascii_case(&file));
    let quantisation = h.quantisation().map(str::to_string);
    let title = h
        .name
        .clone()
        .filter(|n| is_a_name(n))
        .unwrap_or_else(|| stem(path));
    let name = match &quantisation {
        Some(q) if !title.contains(q.as_str()) => format!("{title}, {q}"),
        _ => title,
    };
    Some(Found {
        id: known.map_or_else(|| stem(path).to_lowercase(), |k| k.id.to_string()),
        name: known.map_or(name, |k| k.name.to_string()),
        path: path.to_path_buf(),
        size: meta.len(),
        licence: known.map_or_else(
            || h.licence.clone().unwrap_or_default(),
            |k| k.licence.to_string(),
        ),
        kind: match h.use_for() {
            gguf::Kind::Chat => ModelKind::Chat,
            gguf::Kind::Embedding => ModelKind::Embedding,
            gguf::Kind::VisionPart => ModelKind::VisionPart,
            gguf::Kind::Other => ModelKind::Other,
        },
        cache_per_token: h.cache_per_token(),
        context: h.context.map_or(CONTEXT, |c| c.clamp(512, CONTEXT)),
        architecture: h.architecture,
        quantisation,
    })
}

/// The same file in another folder: its name, its size, how it begins (the header names the model) and
/// how it ends. Two fine-tunes of one model can have the same end.
fn same_model(a: &Found, b: &Found) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    const PART: u64 = 64 * 1024;
    let ends = |p: &Path| -> Option<(Vec<u8>, Vec<u8>)> {
        let mut f = fs::File::open(p).ok()?;
        let (mut first, mut last) = (Vec::new(), Vec::new());
        f.by_ref().take(PART).read_to_end(&mut first).ok()?;
        f.seek(SeekFrom::Start(a.size.saturating_sub(PART))).ok()?;
        f.read_to_end(&mut last).ok()?;
        Some((first, last))
    };
    a.size == b.size
        && a.architecture == b.architecture
        && file_name(&a.path).eq_ignore_ascii_case(&file_name(&b.path))
        && ends(&a.path).is_some_and(|e| ends(&b.path) == Some(e))
}

/// Search `dir` and its sub-folders, nearest first.
fn search(
    dir: &Path,
    cache: &mut Cache,
    seen: &mut HashSet<PathBuf>,
    out: &mut Vec<Found>,
) -> FolderFound {
    let mut r = FolderFound::default();
    if !dir.is_dir() {
        r.missing = true;
        return r;
    }
    let started = Instant::now();
    let mut entries = 0usize;
    let mut queue = std::collections::VecDeque::from([(dir.to_path_buf(), 0usize)]);
    while let Some((d, depth)) = queue.pop_front() {
        let Ok(read) = fs::read_dir(&d) else { continue };
        let mut list: Vec<_> = read.flatten().collect();
        list.sort_by_key(fs::DirEntry::file_name);
        for e in list {
            entries += 1;
            if entries > ENTRIES || started.elapsed() > TIME {
                r.partial = true;
                return r;
            }
            let path = e.path();
            let name = file_name(&path);
            let Ok(ty) = e.file_type() else { continue };
            // Folder links are not followed (they can lead in circles); file links are.
            if ty.is_dir() {
                if depth < DEPTH
                    && !name.starts_with('.')
                    && !SKIP.iter().any(|s| s.eq_ignore_ascii_case(&name))
                {
                    queue.push_back((path, depth + 1));
                }
                continue;
            }
            match path
                .extension()
                .and_then(|x| x.to_str())
                .map(str::to_lowercase)
                .as_deref()
            {
                Some("gguf") if !is_later_part(&stem(&path)) => {
                    let target = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
                    if !seen.insert(target) {
                        continue;
                    }
                    if let Some(mut f) = recognise(&path, cache) {
                        // A copy of a model already found: listed once, counted in its folder.
                        if out.iter().any(|o| same_model(o, &f)) {
                            r.models += 1;
                            continue;
                        }
                        // The same name twice: the second one is told apart by its folder.
                        if out.iter().any(|o| o.id == f.id) {
                            let parent = path.parent().map(file_name).unwrap_or_default();
                            f.id = format!("{}@{}", f.id, parent.to_lowercase());
                            f.name = format!("{} ({parent})", f.name);
                        }
                        if out.iter().all(|o| o.id != f.id) {
                            r.models += 1;
                            out.push(f);
                        }
                    }
                }
                Some("safetensors" | "pth" | "onnx") => r.other_formats += 1,
                _ => {}
            }
        }
    }
    r
}

/// Search every folder.
pub fn scan(dirs: &[PathBuf], cache: &mut Cache) -> Catalog {
    let mut c = Catalog::default();
    let mut seen = HashSet::new();
    for d in dirs {
        let r = search(d, cache, &mut seen, &mut c.models);
        c.folders.insert(d.clone(), r);
    }
    c
}

/// The model suggested, with a graphics card and without: the measured one, else the largest chat
/// model that runs well, else the smallest one.
pub fn suggested(models: &[Found]) -> Option<&Found> {
    let chat = || models.iter().filter(|m| m.kind == ModelKind::Chat);
    chat()
        .find(|m| m.id == MEASURED)
        .or_else(|| {
            chat()
                .filter(|m| m.size <= RUNS_WELL)
                .max_by_key(|m| m.size)
        })
        .or_else(|| chat().min_by_key(|m| m.size))
}

/// The model that looks at pictures: the smallest chat model with its picture part beside it.
pub fn vision(models: &[Found]) -> Option<(&Found, &Found)> {
    let beside = |a: &Found, b: &Found| a.path.parent() == b.path.parent();
    models
        .iter()
        .filter(|m| m.kind == ModelKind::Chat)
        .filter_map(|m| {
            let parts = models
                .iter()
                .filter(|p| p.kind == ModelKind::VisionPart && beside(m, p));
            let alone = models
                .iter()
                .filter(|o| o.kind == ModelKind::Chat && beside(m, o))
                .count()
                == 1;
            parts
                .filter(|p| alone || same_family(&stem(&m.path), &stem(&p.path)))
                .min_by_key(|p| p.size)
                .map(|p| (m, p))
        })
        .min_by_key(|(m, p)| m.size + p.size)
}

/// `Qwen2.5-VL-3B-Instruct-Q4_K_M` and `mmproj-Qwen2.5-VL-3B-Instruct-f16` are one model.
fn same_family(model: &str, part: &str) -> bool {
    let words = |s: &str| {
        s.to_lowercase()
            .split(['-', '_', '.', ' '])
            .filter(|w| !w.is_empty() && *w != "mmproj" && *w != "model")
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    let (m, p) = (words(model), words(part));
    let same = m.iter().zip(&p).take_while(|(a, b)| a == b).count();
    same >= 2 && same + 2 >= p.len()
}

/// What the user chose, kept between starts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choices {
    /// Folders added by the user.
    #[serde(default)]
    pub folders: Vec<PathBuf>,
    /// Models in the order they are tried (empty: automatic).
    #[serde(default)]
    pub order: Vec<String>,
    /// Models the person took off the list; their files stay.
    #[serde(default)]
    pub hidden: Vec<String>,
    /// No model is loaded before it is needed.
    #[serde(default)]
    pub on_demand: bool,
    /// The graphics card is not used.
    #[serde(default)]
    pub no_gpu: bool,
    /// Where models run.
    #[serde(default)]
    pub runs: ep_inference_contract::Runs,
    /// One table for all modes, as 0.3.0 kept it. Still written, for the mode that is on, so that an
    /// older version finds it; read only when `modes` is missing.
    #[serde(default)]
    pub routes: std::collections::BTreeMap<String, String>,
    /// What was chosen for each mode; missing in the files of older versions.
    #[serde(default)]
    pub modes: Option<std::collections::BTreeMap<ep_inference_contract::Runs, Mode>>,
    /// Servers added by the person (their keys are in the key store, never here).
    #[serde(default)]
    pub servers: Vec<ep_inference_contract::Server>,
    /// For each server at home, the networks the person trusted (never shown).
    #[serde(default)]
    pub networks: std::collections::BTreeMap<String, Vec<String>>,
    /// Most tokens a service may use for one paper; 0: no limit; none: the usual one.
    #[serde(default)]
    pub paper_limit: Option<u64>,
    /// Whether a model may correct equations by itself, and which one was asked about.
    #[serde(default)]
    pub enhance: Option<(String, bool)>,
}

impl Choices {
    /// Read them; a missing or broken file means none.
    pub fn read(file: Option<&Path>) -> Self {
        let mut c: Self = read_json(file);
        // Judged anew: an older version may have taken a name such as `127.example.com` for this
        // computer.
        for s in &mut c.servers {
            s.on_this_computer = ep_inference_remote::on_this_computer(&s.address);
            s.at_home = ep_inference_remote::at_home(&s.address);
        }
        modes::migrate(&mut c);
        c
    }

    pub fn write(&self, file: Option<&Path>) -> std::io::Result<()> {
        let mut c = self.clone();
        c.routes = self.mode().routes();
        write_json(file, &c)
    }

    /// What was chosen for the mode that is on.
    pub fn mode(&self) -> Mode {
        let all = self.modes.as_ref();
        all.and_then(|m| m.get(&self.runs))
            .cloned()
            .unwrap_or_default()
    }

    /// Change what was chosen for the mode that is on, and for no other.
    pub fn change_mode(&mut self, f: impl FnOnce(&mut Mode)) {
        f(self
            .modes
            .get_or_insert_default()
            .entry(self.runs)
            .or_default());
    }

    /// The model files taken off the list, and their order. Put in the order, a model is on the
    /// list again.
    pub(crate) fn set_files(&mut self, hidden: Option<Vec<String>>, order: Option<Vec<String>>) {
        if let Some(hidden) = hidden {
            self.order.retain(|m| !hidden.contains(m));
            self.keep_models(|to| {
                to.strip_prefix("local/")
                    .is_none_or(|id| !hidden.iter().any(|h| h == id))
            });
            self.hidden = hidden;
        }
        if let Some(order) = order {
            self.hidden.retain(|m| !order.contains(m));
            let mut seen = HashSet::new();
            self.order = order
                .into_iter()
                .filter(|x| seen.insert(x.clone()))
                .collect();
        }
    }

    /// Forget, in every mode, the models that `f` does not keep.
    pub fn keep_models(&mut self, f: impl Fn(&str) -> bool) {
        for m in self.modes.iter_mut().flat_map(|m| m.values_mut()) {
            m.retain(&f);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_not_a_name() {
        assert!(is_a_name("Qwen3 4B Instruct"));
        assert!(!is_a_name("4cd563d5a96af9e7c738b76cd89a0a200db7608f"));
        assert!(!is_a_name("  "));
    }

    #[test]
    fn later_parts_of_a_split_model_are_not_models() {
        assert!(is_later_part("big-00002-of-00003"));
        assert!(!is_later_part("big-00001-of-00003"));
        assert!(!is_later_part("made-of-steel"));
        assert!(!is_later_part("x-of-00003"));
    }

    fn model(id: &str, size: u64, kind: ModelKind) -> Found {
        Found {
            id: id.into(),
            name: id.into(),
            path: PathBuf::from(id),
            size,
            licence: String::new(),
            kind,
            architecture: "llama".into(),
            quantisation: None,
            context: CONTEXT,
            cache_per_token: None,
        }
    }

    #[test]
    fn the_model_that_looks_at_pictures_has_its_part_beside_it() {
        let at = |path: &str, size, kind| Found {
            path: PathBuf::from(path),
            ..model(path, size, kind)
        };
        let (chat, part) = (ModelKind::Chat, ModelKind::VisionPart);
        let ids = |v: &[Found]| vision(v).map(|(m, p)| (m.id.clone(), p.id.clone()));
        let alone = [
            at("a/plain.gguf", 9, chat),
            at("b/mmproj-f16.gguf", 1, part),
        ];
        assert_eq!(ids(&alone), None, "in another folder");
        let pair = [
            at("v/See-VL-3B-Q4_K_M.gguf", 9, chat),
            at("v/mmproj-See-VL-3B-Q8_0.gguf", 2, part),
            at("v/plain-4B-Q4.gguf", 3, chat),
        ];
        assert_eq!(
            ids(&pair),
            Some((pair[0].id.clone(), pair[1].id.clone())),
            "not the model without a part, though it is smaller"
        );
        let only = [at("v/x.gguf", 9, chat), at("v/mmproj.gguf", 2, part)];
        assert!(ids(&only).is_some(), "the only pair of its folder");
    }

    #[test]
    fn the_measured_model_is_suggested_on_every_machine() {
        let chat = |id, gb: u64| model(id, gb * 100_000_000, ModelKind::Chat);
        let pick = |v: &[Found]| suggested(v).map(|m| m.id.clone());
        let mut all = vec![
            chat("lfm2.5-1.2b-instruct", 12),
            chat("middle", 28),
            chat("huge", 400),
            model("vec", 1, ModelKind::Embedding),
        ];
        assert_eq!(
            pick(&all).as_deref(),
            Some("middle"),
            "the largest that runs well, not the small one because its name is known"
        );
        assert_eq!(pick(&all[2..]).as_deref(), Some("huge"), "better than none");
        assert_eq!(pick(&all[3..]), None, "a search model never answers");
        all.push(chat(MEASURED, 25));
        assert_eq!(pick(&all).as_deref(), Some(MEASURED), "measured first");
    }
}
