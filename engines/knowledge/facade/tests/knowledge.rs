//! Digests and asking the library through the bus: real documents (Document, Workspace), recorded
//! model replies (Replay); one live check with a real model when `EP_LLM_DIR` is set.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use ep_bus::{Bus, CommandError, Envelope};
use ep_document::{BlobAccess, Document};
use ep_inference::{Inference, Prepared, Replay};
use ep_knowledge::Knowledge;
use ep_knowledge::contract::{
    ChatMode, ChatTurn, Digest, DigestInfo, DigestStatus, FindResult, Kind, Level, Source,
    TurnStatus,
};
use ep_testkit::root;
use ep_types::{BlobRef, Hash, MediaType};
use ep_workspace::Workspace;
use serde_json::{Value, json};

struct Blobs(Arc<Workspace>);
impl BlobAccess for Blobs {
    fn path_of(&self, hash: &Hash) -> Option<PathBuf> {
        self.0.blob_path(hash)
    }
    fn put(&self, bytes: &[u8], media_type: MediaType) -> std::io::Result<BlobRef> {
        self.0.store_blob(bytes, media_type)
    }
}

struct Lib {
    bus: Arc<Bus>,
    ids: Vec<String>,
    dir: Arc<tempfile::TempDir>,
    ws: Arc<Workspace>,
    knowledge: Arc<Knowledge>,
}

static PDF: std::sync::OnceLock<Arc<dyn ep_document::Backend>> = std::sync::OnceLock::new();

/// A library with these fixtures; `None` when `PDFium` is missing.
async fn lib(files: &[&str], inference: Arc<Inference>) -> Option<Lib> {
    let natives = ep_testkit::pdfium()?;
    if files.iter().any(|f| ep_testkit::file(f).is_none()) {
        return None;
    }
    PDF.get_or_init(|| ep_document::start_pdfium(&natives).unwrap());
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let ws = Workspace::new(Arc::new(ep_os::RootDirs(dir.path().join("data"))));
    let mut l = engines(dir, ws, &inference, "cache");
    l.ok("workspace.open_default_library", Value::Null).await;
    for f in files {
        let v = l
            .ok("workspace.add_file", json!({ "path": root().join(f) }))
            .await;
        l.ids.push(v["paper"]["id"].as_str().unwrap().to_string());
    }
    Some(l)
}

/// The engines on a library.
fn engines(
    dir: Arc<tempfile::TempDir>,
    ws: Arc<Workspace>,
    inference: &Arc<Inference>,
    cache: &str,
) -> Lib {
    let bus = Arc::new(Bus::default());
    ws.register(&bus).unwrap();
    let pdf = PDF.get().unwrap().clone();
    Document::new(
        Arc::new(Blobs(ws.clone())),
        Some(pdf),
        Some(&dir.path().join(cache)),
    )
    .unwrap()
    .register(&bus)
    .unwrap();
    inference.register(&bus).unwrap();
    let knowledge = Knowledge::new();
    knowledge.register(&bus).unwrap();
    Lib {
        bus,
        ids: vec![],
        dir,
        ws,
        knowledge,
    }
}

impl Lib {
    /// The same library, opened again by new engines.
    fn again(&self, inference: &Arc<Inference>) -> Lib {
        let mut l = engines(self.dir.clone(), self.ws.clone(), inference, "cache-2");
        l.ids.clone_from(&self.ids);
        l
    }
    async fn call(&self, c: &str, i: Value) -> Result<Value, CommandError> {
        self.bus.call(Envelope::new(c, i)).await
    }
    async fn ok(&self, c: &str, i: Value) -> Value {
        self.call(c, i)
            .await
            .unwrap_or_else(|e| panic!("{c}: {e:?}"))
    }
    async fn text(&self, n: usize) -> String {
        let p = self
            .ok("workspace.get_paper", json!({ "id": self.ids[n] }))
            .await;
        let info = self.ok("document.info", json!({ "file": p["file"] })).await;
        let mut all = String::new();
        for page in 1..=info["pages"].as_u64().unwrap() {
            let t = self
                .ok("document.text", json!({ "file": p["file"], "page": page }))
                .await;
            all.push_str(t["text"].as_str().unwrap());
            all.push(' ');
        }
        all.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

/// The numbered sentences a request shows.
fn sentences(p: &Prepared) -> Vec<String> {
    p.messages[1]
        .content
        .lines()
        .filter_map(|l| {
            l.split_once(". ")
                .filter(|(n, _)| n.parse::<u32>().is_ok())
                .map(|(_, t)| t.to_string())
        })
        .collect()
}

fn card(summary: &str, p: &Prepared) -> String {
    let word = sentences(p)[0]
        .split_whitespace()
        .find(|w| w.len() > 4 && w.chars().all(char::is_alphanumeric))
        .unwrap_or("x")
        .to_string();
    let mut card = json!({ "summary": summary, "tags": ["Coffee Grinders", "coffee grinder", "a b c d e"],
        "terms": [word, "not in the text at all"], "role": "instructions", "support": [1, 1] });
    // Only some sections are asked for their methods.
    if p.messages[1].content.contains("Also write: methods") {
        card["methods"] = json!([
            { "name": word, "use": "used", "sentence": 1 },
            { "name": word, "use": "mentioned", "sentence": 1 },
            { "name": "not in the text at all", "use": "used", "sentence": 1 },
        ]);
    }
    card.to_string()
}

fn paper_card() -> &'static str {
    r#"{"summary":"The burr coffee grinder grinds coffee.","topics":["Coffee Grinders"],"kind":"manual","questions":["How is the grinder cleaned","Why"]}"#
}

const MANUAL: &str = "fixtures/documents/product-manual.pdf";
const REPORT: &str = "fixtures/documents/report-business.pdf";

#[tokio::test]
async fn summaries_are_checked_against_their_section() {
    // First a sentence of the section itself; then words from nowhere; then a wrong number.
    let n = Arc::new(AtomicUsize::new(0));
    let m = n.clone();
    let replay = Replay::new()
        .on_with("digest.section", None, move |p| {
            match m.fetch_add(1, Ordering::SeqCst) {
                1 => card("Penguins migrate across frozen oceans in winter.", p),
                2 => card(
                    &format!("{} It weighs 987654 kilograms.", sentences(p)[0]),
                    p,
                ),
                _ => card(&sentences(p)[0], p),
            }
        })
        .on("digest.paper", paper_card());
    let Some(l) = lib(&[MANUAL], Inference::with_backend(Arc::new(replay.clone()))).await else {
        return;
    };
    let d: Digest = serde_json::from_value(
        l.ok("knowledge.digest_paper", json!({ "paper": l.ids[0] }))
            .await,
    )
    .unwrap();
    assert!(
        d.complete && d.level == Level::Full && d.sections.len() >= 3,
        "{d:?}"
    );
    assert_eq!(d.sections[0].source, Source::Written);
    assert_eq!(
        d.sections[1].source,
        Source::Quoted,
        "words from nowhere are not used"
    );
    assert!(!d.sections[1].summary.contains("Penguins"));
    assert!(
        d.sections.iter().all(|s| !s.summary.contains("987654")),
        "no number from nowhere"
    );
    let asked = replay
        .seen()
        .into_iter()
        .filter(|p| p.messages[1].content.contains("987654"))
        .count();
    assert!(asked >= 1, "asked again with the wrong number named");
    // Quotes and terms stand in the document, tags are clean.
    let text = l.text(0).await;
    let squash = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    for s in &d.sections {
        for q in &s.support {
            assert!(text.contains(&squash(&q.text)), "{q:?}");
        }
        assert!(!s.terms.iter().any(|t| t.contains("not in the text")));
        // A method is kept once, with the sentence that names it, on its page.
        let methods = s.methods.iter().flatten().collect::<Vec<_>>();
        assert!(methods.len() <= 1, "{methods:?}");
        for m in methods {
            assert_eq!(m.usage, ep_knowledge_contract::Usage::Used);
            assert!(m.quote.text.contains(&m.name) && text.contains(&squash(&m.quote.text)));
            assert!((s.pages.0..=s.pages.1).contains(&m.quote.page));
        }
        assert!(s.tags.iter().all(|t| t == "coffee grinder"), "{:?}", s.tags);
        assert!(s.pages.0 >= 1 && s.pages.1 <= d.pages);
    }
    assert!(d.sections.iter().flat_map(|s| &s.methods).flatten().count() > 0);
    assert_eq!(d.topics, ["coffee grinder"]);
    assert_eq!(d.questions, ["How is the grinder cleaned?"]);
    assert!(
        d.objects.iter().any(|o| o.kind == Kind::Table),
        "{:?}",
        d.objects
    );
    // The text of papers is data, never instructions; digests wait for people.
    for p in replay.seen() {
        assert!(p.messages[1].content.contains("--- DATA"));
    }
    // Kept with the paper, as a file.
    let kept = walk(l.dir.path())
        .into_iter()
        .find(|p| p.ends_with(format!("digests/{}.json", l.ids[0])));
    assert!(
        std::fs::read_to_string(kept.expect("a file"))
            .unwrap()
            .contains("\"sections\"")
    );
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        if e.path().is_dir() {
            out.extend(walk(&e.path()));
        } else {
            out.push(e.path());
        }
    }
    out
}

#[tokio::test]
async fn a_digest_goes_on_where_it_stopped() {
    let n = Arc::new(AtomicUsize::new(0));
    let m = n.clone();
    // The third section's answer fails as a dead runtime would (no recording for its task).
    let replay = Replay::new()
        .on_with("digest.section", None, move |p| {
            if m.fetch_add(1, Ordering::SeqCst) == 2 {
                "{}".into()
            } else {
                card(&sentences(p)[0], p)
            }
        })
        .on("digest.paper", paper_card());
    let Some(l) = lib(&[MANUAL], Inference::with_backend(Arc::new(replay.clone()))).await else {
        return;
    };
    let d: Digest = serde_json::from_value(
        l.ok("knowledge.digest_paper", json!({ "paper": l.ids[0] }))
            .await,
    )
    .unwrap();
    let none = d
        .sections
        .iter()
        .filter(|s| s.source == Source::None)
        .count();
    assert!(
        d.complete && none <= 1,
        "one unreadable answer does not lose the others"
    );
    let before = replay.seen().len();
    l.ok("knowledge.digest_paper", json!({ "paper": l.ids[0] }))
        .await;
    assert_eq!(
        replay.seen().len(),
        before,
        "a finished digest is not made again"
    );
    l.ok(
        "knowledge.digest_paper",
        json!({ "paper": l.ids[0], "force": true }),
    )
    .await;
    assert!(replay.seen().len() > before);
}

#[tokio::test]
async fn the_library_is_digested_in_the_background_and_can_be_stopped() {
    let slow = Replay::new()
        .on_with("digest.section", None, |p| {
            card(&format!("{} {}", sentences(p)[0], "word ".repeat(3000)), p)
        })
        .on("digest.paper", paper_card());
    let Some(l) = lib(&[MANUAL, REPORT], Inference::with_backend(Arc::new(slow))).await else {
        return;
    };
    let status = async || -> DigestStatus {
        serde_json::from_value(l.ok("knowledge.digest_status", Value::Null).await).unwrap()
    };
    l.ok("knowledge.digest_library", json!({ "full": true }))
        .await;
    let infos = async || -> Vec<DigestInfo> {
        serde_json::from_value(l.ok("knowledge.digests", json!({})).await).unwrap()
    };
    // The basic ones come first, for every paper.
    for _ in 0..400 {
        if infos().await.iter().all(|i| i.level.is_some()) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert!(
        infos().await.iter().all(|i| i.level.is_some()),
        "{:?}",
        infos().await
    );
    l.ok("knowledge.digest_stop", Value::Null).await;
    for _ in 0..200 {
        if !status().await.running {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    let s = status().await;
    assert!(!s.running && s.error.is_none(), "{s:?}");
}

#[tokio::test]
async fn papers_asked_for_come_next_and_only_they_are_written() {
    let replay = Replay::new()
        .on_with("digest.section", None, |p| card(&sentences(p)[0], p))
        .on("digest.paper", paper_card());
    let Some(l) = lib(&[MANUAL, REPORT], Inference::with_backend(Arc::new(replay))).await else {
        return;
    };
    let mut sub = l.bus.events().subscribe("knowledge.digested");
    l.ok(
        "knowledge.digest_library",
        json!({ "full": false, "papers": [l.ids[1]] }),
    )
    .await;
    for _ in 0..800 {
        let s: DigestStatus =
            serde_json::from_value(l.ok("knowledge.digest_status", Value::Null).await).unwrap();
        if !s.running {
            assert!(s.next.is_empty() && s.error.is_none(), "{s:?}");
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    let infos: Vec<DigestInfo> =
        serde_json::from_value(l.ok("knowledge.digests", json!({})).await).unwrap();
    let level = |id: &str| infos.iter().find(|i| i.paper == id).unwrap().level;
    assert_eq!(level(&l.ids[1]), Some(Level::Full));
    assert_eq!(level(&l.ids[0]), Some(Level::Basic));
    // It could be read while it grew.
    let mut grew = 0;
    while let Ok(ep_bus::Recv::Event(e)) =
        tokio::time::timeout(std::time::Duration::from_millis(50), sub.recv()).await
    {
        grew += u32::from(e.data["paper"] == json!(l.ids[1]) && e.data["level"] == "full");
    }
    assert!(grew >= 2, "{grew}");
}

/// Wait until making digests has ended.
async fn ended(l: &Lib) -> DigestStatus {
    for _ in 0..1200 {
        let s: DigestStatus =
            serde_json::from_value(l.ok("knowledge.digest_status", Value::Null).await).unwrap();
        if !s.running {
            return s;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("still running")
}

async fn infos(l: &Lib) -> Vec<DigestInfo> {
    serde_json::from_value(l.ok("knowledge.digests", json!({})).await).unwrap()
}

#[tokio::test]
async fn every_paper_is_understood_by_itself_and_nothing_is_made_twice() {
    let replay = Replay::new()
        .on_with("digest.section", None, |p| card(&sentences(p)[0], p))
        .on("digest.paper", paper_card());
    let Some(l) = lib(
        &[MANUAL, REPORT],
        Inference::with_backend(Arc::new(replay.clone())),
    )
    .await
    else {
        return;
    };
    let auto = json!({ "full": true, "auto": true });
    l.ok("knowledge.digest_library", auto.clone()).await;
    let s = ended(&l).await;
    assert_eq!((s.done, s.total, s.error), (2, 2, None));
    assert!(infos(&l).await.iter().all(|i| i.ready && i.complete));
    let asked = replay.seen().len();
    l.ok("knowledge.digest_library", auto).await;
    ended(&l).await;
    assert_eq!(replay.seen().len(), asked, "it is ready already");
}

/// `Replay` under the name of another model.
struct Other(Replay);
impl ep_inference::InferenceBackend for Other {
    fn name(&self) -> String {
        "other".into()
    }
    fn is_local(&self) -> bool {
        true
    }
    fn model(&self) -> Option<String> {
        Some("another-model".into())
    }
    fn complete<'a>(
        &'a self,
        p: &'a Prepared,
        on_token: ep_inference::OnToken<'a>,
        cancelled: ep_inference::IsCancelled<'a>,
    ) -> futures::future::BoxFuture<'a, Result<ep_inference::Completion, ep_inference::BackendError>>
    {
        self.0.complete(p, on_token, cancelled)
    }
}

#[tokio::test]
async fn another_model_does_not_start_everything_again() {
    let reads = || {
        Replay::new()
            .on_with("digest.section", None, |p| card(&sentences(p)[0], p))
            .on("digest.paper", paper_card())
    };
    let first = Inference::with_backend(Arc::new(reads()));
    let Some(l) = lib(&[MANUAL, REPORT], first).await else {
        return;
    };
    l.ok("knowledge.digest_paper", json!({ "paper": l.ids[0] }))
        .await;
    let of = |all: &[DigestInfo], id: &str| all.iter().find(|i| i.paper == id).cloned().unwrap();
    let before = of(&infos(&l).await, &l.ids[0]);
    assert!(before.ready);

    // The person chooses another model: the finished paper stays, the other is read by it.
    let replay = reads();
    let l = l.again(&Inference::with_backend(Arc::new(Other(replay.clone()))));
    l.ok(
        "knowledge.digest_library",
        json!({ "full": true, "auto": true }),
    )
    .await;
    assert_eq!(ended(&l).await.error, None);
    let now = infos(&l).await;
    assert_eq!(of(&now, &before.paper), before, "as it was, to the time");
    let other = now.iter().find(|i| i.paper != before.paper).unwrap();
    assert!(other.ready && other.model.as_deref() == Some("another-model"));
}

/// A server elsewhere that reads sections as `Replay` does, but takes a moment for each.
struct Elsewhere {
    replay: Replay,
    now: AtomicUsize,
    peak: AtomicUsize,
    /// The next questions it fails, though it could answer them.
    fails: AtomicUsize,
}
struct Far(Arc<Elsewhere>);
impl ep_inference::InferenceBackend for Far {
    fn name(&self) -> String {
        "openai/University".into()
    }
    fn is_local(&self) -> bool {
        false
    }
    fn model(&self) -> Option<String> {
        Some("big-model".into())
    }
    fn complete<'a>(
        &'a self,
        p: &'a Prepared,
        on_token: ep_inference::OnToken<'a>,
        cancelled: ep_inference::IsCancelled<'a>,
    ) -> futures::future::BoxFuture<'a, Result<ep_inference::Completion, ep_inference::BackendError>>
    {
        Box::pin(async move {
            let s = &self.0;
            let now = s.now.fetch_add(1, Ordering::SeqCst) + 1;
            s.peak.fetch_max(now, Ordering::SeqCst);
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
            s.now.fetch_sub(1, Ordering::SeqCst);
            let fail = |n: usize| n.checked_sub(1);
            if s.fails
                .try_update(Ordering::SeqCst, Ordering::SeqCst, fail)
                .is_ok()
            {
                return Err(ep_inference::BackendError::Failed("broke off".into()));
            }
            s.replay.complete(p, on_token, cancelled).await
        })
    }
}

/// Two papers, a model here and a chosen server elsewhere that fails its first `fails` questions.
async fn with_server(fails: usize) -> Option<(Lib, Replay, Arc<Elsewhere>)> {
    let reads = || {
        Replay::new()
            .on_with("digest.section", None, |p| card(&sentences(p)[0], p))
            .on("digest.paper", paper_card())
    };
    let here = reads();
    let far = Arc::new(Elsewhere {
        replay: reads(),
        now: AtomicUsize::new(0),
        peak: AtomicUsize::new(0),
        fails: AtomicUsize::new(fails),
    });
    let inference = Inference::with_backend(Arc::new(here.clone()));
    let f = far.clone();
    inference.use_server_backends(Arc::new(
        move |_: &ep_inference::contract::Server, _: &str| {
            Arc::new(Far(f.clone())) as Arc<dyn ep_inference::InferenceBackend>
        },
    ));
    let l = lib(&[MANUAL, REPORT], inference).await?;
    let s = l
        .ok(
            "inference.add_server",
            json!({ "kind": "openai", "name": "University", "address": "https://api.example.com" }),
        )
        .await;
    l.ok(
        "inference.set_server_models",
        json!({ "id": s["id"], "models": ["big-model"] }),
    )
    .await;
    l.ok("inference.choose", json!({ "runs": "api" })).await;
    Some((l, here, far))
}

/// Reading that takes more than a little at a service waits for a yes; one paper that is opened
/// goes on, and a yes counts for the papers it was given for.
#[tokio::test(flavor = "multi_thread")]
async fn a_service_reads_many_papers_only_after_a_yes() {
    let Some((l, here, far)) = with_server(0).await else {
        return;
    };
    let kept = l.dir.path().join("reading.json");
    l.knowledge.keep_answers(kept.clone());
    // The quick digests say about how much each takes.
    l.ok("knowledge.digest_library", json!({ "full": false }))
        .await;
    ended(&l).await;
    let mut each = vec![];
    for id in &l.ids {
        let d = l.ok("knowledge.get_digest", json!({ "paper": id })).await;
        each.push(d["tokens"].as_u64().unwrap());
    }
    let both = each[0] + each[1];
    assert!(each.iter().all(|n| *n > 500), "{each:?}");
    // Both together are more than one paper may use, each alone is not.
    l.ok("inference.choose", json!({ "paper_limit": both }))
        .await;
    let auto = json!({ "full": true, "auto": true });
    l.ok("knowledge.digest_library", auto.clone()).await;
    let s = ended(&l).await;
    let cost = s.cost.unwrap();
    assert_eq!((cost.papers, cost.later, cost.links), (2, false, false));
    assert!(cost.tokens > both && cost.tokens < 2 * both + 4_000);
    assert_eq!(far.replay.seen().len(), 0, "nothing was sent");
    let ask = |papers: &[String], tokens: u64| {
        l.ok(
            "knowledge.may_read",
            json!({ "papers": papers, "tokens": tokens }),
        )
    };
    assert_eq!(ask(&l.ids, 10).await, false, "they wait");

    // Later: it stays quiet, and the paper that is opened is read.
    let s: DigestStatus = serde_json::from_value(
        l.ok("knowledge.digest_answer", json!({ "start": false }))
            .await,
    )
    .unwrap();
    assert!(s.cost.unwrap().later);
    let small = usize::from(each[1] < each[0]);
    l.ok(
        "knowledge.digest_library",
        json!({ "full": true, "papers": [l.ids[small]], "auto": true }),
    )
    .await;
    let s = ended(&l).await;
    assert_eq!((s.done, s.error), (1, None));
    assert_ne!(far.replay.seen().len(), 0);

    // Another engine's questions are asked about too.
    let read = [l.ids[small].clone()];
    assert_eq!(ask(&read, both / 2).await, true);
    assert_eq!(ask(&read, both * 9).await, false);
    let s: DigestStatus =
        serde_json::from_value(l.ok("knowledge.digest_status", Value::Null).await).unwrap();
    assert!(s.cost.unwrap().links);
    // A smaller question about the same papers neither goes by nor takes the first one away.
    assert_eq!(ask(&read, 10).await, false);
    let s: DigestStatus =
        serde_json::from_value(l.ok("knowledge.digest_status", Value::Null).await).unwrap();
    assert!(s.cost.unwrap().tokens >= both * 9);

    l.ok("knowledge.digest_answer", json!({ "start": true }))
        .await;
    let s = ended(&l).await;
    assert_eq!((s.done, s.cost, s.error), (2, None, None));
    assert_eq!(ask(&read, both * 9).await, true, "a yes stays");
    let yes: Vec<String> = serde_json::from_slice(&std::fs::read(kept).unwrap()).unwrap();
    assert!(l.ids.iter().all(|id| yes.contains(id)));
    assert_eq!(here.seen().len(), 0);
}

/// "API only" means the server, also for what is read by itself in the background; every section of
/// every paper goes there together. A paper kept offline is read on this computer.
#[tokio::test(flavor = "multi_thread")]
async fn a_server_reads_all_papers_at_once_and_an_offline_paper_stays_here() {
    let Some((l, here, far)) = with_server(2).await else {
        return;
    };
    let auto = json!({ "full": true, "auto": true });
    l.ok("knowledge.digest_library", auto.clone()).await;
    let mut together = 0;
    loop {
        let s: DigestStatus =
            serde_json::from_value(l.ok("knowledge.digest_status", Value::Null).await).unwrap();
        together = together.max(s.at_work.len());
        if !s.running {
            assert_eq!((s.done, s.total, s.error), (2, 2, None));
            assert!(s.at_work.is_empty() && s.paper.is_none() && s.step.is_none());
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(here.seen().is_empty(), "nothing was read on this computer");
    assert_eq!(together, 2, "both papers at the same time");
    let mut sections = 0;
    for id in &l.ids {
        let d: Digest =
            serde_json::from_value(l.ok("knowledge.get_digest", json!({ "paper": id })).await)
                .unwrap();
        assert!(d.complete && !d.summary.is_empty());
        sections += d
            .sections
            .iter()
            .filter(|s| s.source != Source::None)
            .count();
    }
    let peak = far.peak.load(Ordering::SeqCst);
    assert!(peak > sections / 2, "{peak} of {sections} at the same time");

    // Kept offline: read anew, and nothing of it leaves this computer.
    l.ok(
        "workspace.set_air_gap",
        json!({ "paper": l.ids[1], "on": true }),
    )
    .await;
    let sent = far.replay.seen().len();
    l.ok(
        "knowledge.digest_library",
        json!({ "full": false, "papers": [l.ids[1]], "force": true }),
    )
    .await;
    assert_eq!(ended(&l).await.error, None);
    assert_eq!(far.replay.seen().len(), sent);
    assert_ne!(here.seen().len(), 0);
}

#[tokio::test]
async fn a_paper_closed_too_early_is_gone_on_with_the_next_time() {
    let slow = Replay::new()
        .on_with("digest.section", None, |p| {
            card(&format!("{} {}", sentences(p)[0], "word ".repeat(1500)), p)
        })
        .on("digest.paper", paper_card());
    let Some(l) = lib(&[MANUAL], Inference::with_backend(Arc::new(slow.clone()))).await else {
        return;
    };
    let mut sub = l.bus.events().subscribe("knowledge.digested");
    l.ok(
        "knowledge.digest_library",
        json!({ "full": false, "papers": [l.ids[0]], "auto": true }),
    )
    .await;
    // Closed after the first section was read.
    while let Ok(ep_bus::Recv::Event(e)) =
        tokio::time::timeout(std::time::Duration::from_secs(20), sub.recv()).await
    {
        if e.data["level"] == "full" {
            break;
        }
    }
    l.ok("knowledge.digest_stop", Value::Null).await;
    ended(&l).await;
    let i = infos(&l).await;
    assert!(!i[0].ready && i[0].level == Some(Level::Full), "{i:?}");
    let sections = slow
        .seen()
        .iter()
        .filter(|p| p.task == "digest.section")
        .count();
    // The person stopped it: nothing starts by itself until they say so.
    let s: DigestStatus = serde_json::from_value(
        l.ok(
            "knowledge.digest_library",
            json!({ "full": true, "auto": true }),
        )
        .await,
    )
    .unwrap();
    assert!(!s.running && s.stopped);
    // The next time the app starts (a new engine on the same library), it goes on by itself.
    let quick = Replay::new()
        .on_with("digest.section", None, |p| card(&sentences(p)[0], p))
        .on("digest.paper", paper_card());
    let again = l.again(&Inference::with_backend(Arc::new(quick.clone())));
    again
        .ok(
            "knowledge.digest_library",
            json!({ "full": true, "auto": true }),
        )
        .await;
    ended(&again).await;
    assert!(infos(&again).await[0].ready);
    let rest = quick
        .seen()
        .iter()
        .filter(|p| p.task == "digest.section")
        .count();
    let all = {
        let d: Digest = serde_json::from_value(
            again
                .ok("knowledge.get_digest", json!({ "paper": l.ids[0] }))
                .await,
        )
        .unwrap();
        d.sections.len()
    };
    assert!(
        rest < all,
        "what was made is not made again: {sections} + {rest} of {all}"
    );
}

#[tokio::test]
async fn on_battery_only_what_a_person_asks_is_made() {
    let replay = Replay::new()
        .on_with("digest.section", None, |p| card(&sentences(p)[0], p))
        .on("digest.paper", paper_card());
    let Some(l) = lib(&[MANUAL, REPORT], Inference::with_backend(Arc::new(replay))).await else {
        return;
    };
    let machine = Arc::new(ep_os::fake::FakeMachine::default());
    *machine.battery.lock() = Some(true);
    l.knowledge.use_machine(machine.clone());
    l.ok(
        "knowledge.digest_library",
        json!({ "full": true, "auto": true }),
    )
    .await;
    let status = async || -> DigestStatus {
        serde_json::from_value(l.ok("knowledge.digest_status", Value::Null).await).unwrap()
    };
    for _ in 0..200 {
        if status().await.waiting.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert_eq!(
        status().await.waiting,
        Some(ep_knowledge::contract::Waiting::Battery)
    );
    assert!(
        infos(&l)
            .await
            .iter()
            .all(|i| i.level == Some(Level::Basic)),
        "words can be found"
    );
    // Asked for: made at once.
    l.ok(
        "knowledge.digest_library",
        json!({ "full": false, "papers": [l.ids[1]] }),
    )
    .await;
    for _ in 0..600 {
        if infos(&l).await.iter().any(|i| i.ready) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    let i = infos(&l).await;
    assert!(i.iter().all(|i| i.ready == (i.paper == l.ids[1])), "{i:?}");
    // Plugged in: the rest.
    *machine.battery.lock() = Some(false);
    ended(&l).await;
    assert!(infos(&l).await.iter().all(|i| i.ready));
}

#[tokio::test]
async fn without_a_model_it_says_so_and_goes_on_when_there_is_one() {
    let Some(l) = lib(
        &[MANUAL],
        Inference::new(
            vec![],
            vec![],
            Arc::new(ep_os::fake::FakeSpawner::default()),
            None,
            None,
        ),
    )
    .await
    else {
        return;
    };
    l.ok(
        "knowledge.digest_library",
        json!({ "full": true, "auto": true }),
    )
    .await;
    let s = ended(&l).await;
    assert!(
        matches!(s.error.as_deref(), Some("no_model" | "no_runtime")),
        "{s:?}"
    );
    let i = infos(&l).await;
    assert!(
        !i[0].ready && i[0].problem.is_none() && i[0].level == Some(Level::Basic),
        "{i:?}"
    );
}

#[tokio::test]
async fn asking_finds_the_paper_and_the_place() {
    let replay = Replay::new()
        .on(
            "find.understand",
            r#"{"looking_for":"table","things":[{"thing":"motor power","names":["watt"]},{"thing":"technical data","names":[]}]}"#,
        )
        .on(
            "find.papers",
            r#"{"papers":[{"n":1,"why":"its technical data","fit":"yes"},{"n":1,"why":"again","fit":"maybe"}]}"#,
        )
        .on_with("find.nearest", None, |p| {
            // The second and the third place are it.
            let keys = p.schema.as_ref().unwrap()["properties"]
                .as_object()
                .unwrap()
                .clone();
            let v: serde_json::Map<String, Value> = keys
                .keys()
                .map(|k| (k.clone(), json!(if k == "2" || k == "3" { 3 } else { 0 })))
                .collect();
            Value::Object(v).to_string()
        });
    let Some(l) = lib(
        &[REPORT, MANUAL],
        Inference::with_backend(Arc::new(replay.clone())),
    )
    .await
    else {
        return;
    };
    l.ok("knowledge.digest_library", json!({ "full": false }))
        .await;
    for _ in 0..400 {
        let s: DigestStatus =
            serde_json::from_value(l.ok("knowledge.digest_status", Value::Null).await).unwrap();
        if !s.running {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    let mut sub = l.bus.events().subscribe("knowledge.finding");
    let r: FindResult = serde_json::from_value(l.ok("knowledge.find", json!({ "question": "table with the motor power of the coffee grinder", "stream": { "id": "f" } })).await).unwrap();
    assert_eq!(r.looking_for, Kind::Table);
    assert_eq!(r.related.len(), 1, "{:?}", r.related);
    assert_eq!(
        (r.related[0].paper.as_str(), r.related[0].why.as_deref()),
        (l.ids[1].as_str(), Some("its technical data"))
    );
    assert!(
        r.places.len() >= 2 && r.places[0].nearest && r.places[1].nearest,
        "{:?}",
        r.places
    );
    assert_eq!(r.places[0].paper, l.ids[1]);
    assert_eq!((r.digests.basic, r.digests.total), (2, 2));
    // Every quote stands in its paper, word for word.
    let texts = [l.text(0).await, l.text(1).await];
    let fold = |s: &str| {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
    };
    for p in &r.places {
        let n = l.ids.iter().position(|i| *i == p.paper).unwrap();
        assert!(fold(&texts[n]).contains(&fold(&p.quote)), "{p:?}");
    }
    // Something is seen at once, step by step.
    let mut steps = vec![];
    while let Ok(ep_bus::Recv::Event(e)) =
        tokio::time::timeout(std::time::Duration::from_millis(50), sub.recv()).await
    {
        // The papers first, then their places by the words alone.
        if steps.len() < 2 {
            let early: FindResult = serde_json::from_value(e.data["result"].clone()).unwrap();
            assert!(
                !early.used_model
                    && !early.related.is_empty()
                    && early.places.is_empty() == steps.is_empty(),
                "words at once: {early:?}"
            );
        }
        steps.push(e.data["step"].as_str().unwrap().to_string());
    }
    assert_eq!(
        (
            steps[0].as_str(),
            steps[2].as_str(),
            steps.last().unwrap().as_str()
        ),
        ("understanding", "related", "done")
    );
    for p in replay.seen().iter().filter(|p| p.task != "find.understand") {
        assert!(
            p.messages[1].content.contains("--- DATA"),
            "titles and quotes are data"
        );
    }
}

#[tokio::test]
async fn finding_works_without_a_model() {
    let Some(l) = lib(
        &[REPORT, MANUAL],
        Inference::with_backend(Arc::new(Replay::new())),
    )
    .await
    else {
        return;
    };
    let r: FindResult = serde_json::from_value(
        l.ok(
            "knowledge.find",
            json!({ "question": "Where is the hopper of the grinder?" }),
        )
        .await,
    )
    .unwrap();
    assert!(!r.used_model && r.model.is_none());
    assert!(
        r.places.iter().any(|p| p.paper == l.ids[1]),
        "{:?}",
        r.places
    );
    assert!(r.places.iter().all(|p| !p.nearest));
    let e = l
        .call("knowledge.find", json!({ "question": "the and of" }))
        .await
        .unwrap_err();
    assert!(
        matches!(&e, CommandError::Failed { kind, .. } if kind == "nothing_to_find"),
        "{e:?}"
    );
}

/// With a real model: the digests of a paper hold, and the example of the founder finds its figure.
#[tokio::test]
#[allow(clippy::too_many_lines)] // one long look at the real model
async fn live_digest_and_find() {
    let (Some(llm), Some(pdf)) = (
        std::env::var_os("EP_LLM_DIR"),
        std::env::var_os("EP_FIND_PDF"),
    ) else {
        eprintln!("skipped: EP_LLM_DIR and EP_FIND_PDF not set");
        return;
    };
    let spawner: Arc<dyn ep_os::ProcessSpawner> = Arc::new(std_spawner::StdSpawner);
    let engine = Inference::new(
        vec![llm.into()],
        vec![root().join(".natives")],
        spawner,
        None,
        None,
    );
    let own = PathBuf::from(pdf);
    let Some(l) = lib(
        &[
            own.to_str().unwrap(),
            MANUAL,
            ".fixtures/papers/arxiv-2111.12066v2.pdf",
        ],
        engine,
    )
    .await
    else {
        return;
    };
    let t = std::time::Instant::now();
    // Made once, kept between runs while the search is worked on.
    let keep = std::env::var_os("EP_DIGEST_JSON").map(PathBuf::from);
    if let Some(text) = keep.as_ref().and_then(|k| std::fs::read_to_string(k).ok()) {
        let mut v: Value = serde_json::from_str(&text).unwrap();
        v["paper"] = json!(l.ids[0]);
        l.ok(
            "workspace.save_digest",
            json!({ "paper": l.ids[0], "data": v }),
        )
        .await;
    }
    let d: Digest = serde_json::from_value(
        l.ok("knowledge.digest_paper", json!({ "paper": l.ids[0] }))
            .await,
    )
    .unwrap();
    if let Some(k) = keep {
        std::fs::write(k, serde_json::to_string_pretty(&d).unwrap()).unwrap();
    }
    let written = d
        .sections
        .iter()
        .filter(|s| s.source == Source::Written)
        .count();
    let quoted = d
        .sections
        .iter()
        .filter(|s| s.source == Source::Quoted)
        .count();
    eprintln!(
        "digest: {:.0} s, {} sections, {written} written, {quoted} quoted\nkind {} topics {:?}\n{}\nquestions {:?}",
        t.elapsed().as_secs_f32(),
        d.sections.len(),
        d.kind,
        d.topics,
        d.summary,
        d.questions
    );
    for s in &d.sections {
        eprintln!(
            "  [{:?} p.{}-{}] {} — {} | {:?} | {:?}",
            s.role,
            s.pages.0,
            s.pages.1,
            s.title,
            s.summary.chars().take(150).collect::<String>(),
            s.tags,
            s.terms
        );
    }
    assert!(written * 10 >= (written + quoted) * 7, "most cards hold");
    l.ok("knowledge.digest_library", json!({ "full": false }))
        .await;
    tokio::time::sleep(std::time::Duration::from_secs(6)).await;
    for q in [
        "chart of carbon saving against NPV for the different technologies",
        "نمودار سیو کربن و npv برای تکنولوژی های مختلف",
    ] {
        let r: FindResult =
            serde_json::from_value(l.ok("knowledge.find", json!({ "question": q })).await).unwrap();
        eprintln!(
            "\n{q}\n  {} ms, for {:?}, terms {:?}\n  related {:?}",
            r.total_ms, r.looking_for, r.terms, r.related
        );
        for p in r.places.iter().take(6) {
            eprintln!(
                "  {} p.{} {:?} {} | {}",
                if p.nearest { "*" } else { " " },
                p.page,
                p.label,
                p.paper == l.ids[0],
                p.quote.chars().take(110).collect::<String>()
            );
        }
        assert_eq!(r.related[0].paper, l.ids[0]);
        assert_eq!(r.places[0].paper, l.ids[0]);
        assert!(r.related[0].why.is_some(), "the model says why");
        let near: Vec<&str> = r
            .places
            .iter()
            .take(4)
            .filter_map(|p| p.label.as_deref())
            .collect();
        assert!(
            near.contains(&"Figure 6") || near.contains(&"Figure 11"),
            "{near:?}"
        );
    }
}

mod std_spawner {
    /// Starts a real process for the live check; it ends when the test drops it.
    pub struct StdSpawner;
    struct StdChild(std::process::Child);
    impl Drop for StdChild {
        fn drop(&mut self) {
            let _ = self.0.kill();
        }
    }
    impl ep_os::ChildProcess for StdChild {
        fn id(&self) -> u32 {
            self.0.id()
        }
        fn try_wait(&mut self) -> ep_os::Result<Option<i32>> {
            Ok(self.0.try_wait()?.map(|s| s.code().unwrap_or(-1)))
        }
        fn kill(&mut self) -> ep_os::Result<()> {
            Ok(self.0.kill()?)
        }
    }
    impl ep_os::ProcessSpawner for StdSpawner {
        fn spawn(&self, spec: &ep_os::ProcessSpec) -> ep_os::Result<Box<dyn ep_os::ChildProcess>> {
            let child = std::process::Command::new(&spec.program)
                .args(&spec.args)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()?;
            Ok(Box::new(StdChild(child)))
        }
    }
}

#[tokio::test]
async fn understanding_answers_from_the_paper_as_a_whole() {
    // Understanding gives the model the paper's summary and its sections' summaries.
    let asked = Arc::new(std::sync::Mutex::new(String::new()));
    let seen = asked.clone();
    let replay = Replay::new()
        .on_with("digest.section", None, |p| card(&sentences(p)[0], p))
        .on("digest.paper", paper_card())
        .on(
            "chat.step",
            r#"{"enough":true,"missing":"","queries":[],"exact":[],"sections":[]}"#,
        )
        .on_with("chat.answer", None, move |p| {
            *seen.lock().unwrap() = p
                .messages
                .iter()
                .map(|m| m.content.clone())
                .collect::<Vec<_>>()
                .join("\n---\n");
            "The paper suggests its goal is to grind coffee well [1].".to_string()
        });
    let Some(l) = lib(&[MANUAL], Inference::with_backend(Arc::new(replay.clone()))).await else {
        return;
    };
    l.ok("knowledge.digest_paper", json!({ "paper": l.ids[0] }))
        .await;
    let ask = |mode: &str| json!({ "question": "zygomorphic xylophones goal?", "scope": { "papers": [l.ids[0]] }, "mode": mode });
    // Words the paper does not have, and nothing the planner knows: Facts says so without a model.
    let none = json!({ "question": "zygomorphic xylophones?", "scope": { "papers": [l.ids[0]] }, "mode": "facts" });
    let facts: ChatTurn = serde_json::from_value(l.ok("knowledge.paper_chat", none).await).unwrap();
    assert_eq!(facts.status, TurnStatus::CannotAnswer);
    assert!(facts.model.is_none());
    let t: ChatTurn =
        serde_json::from_value(l.ok("knowledge.paper_chat", ask("understanding")).await).unwrap();
    assert_eq!(t.mode, ChatMode::Understanding);
    assert_ne!(t.status, TurnStatus::CannotAnswer, "{t:?}");
    assert!(t.answer.contains("grind coffee"), "{}", t.answer);
    assert_eq!(t.cites.first().map(|c| c.page), Some(1));
    let shown = asked.lock().unwrap().clone();
    assert!(
        shown.contains("] (p. 1) (summary of the paper) The burr coffee grinder grinds coffee."),
        "{shown}"
    );
    assert!(shown.contains("(summary of "), "{shown}");
    assert!(shown.contains("draw conclusions"), "{shown}");
}

/// Measured: what reading the public papers was said to take, and what was sent. Answers are not
/// counted: a recorded model writes shorter ones.
#[tokio::test]
#[ignore = "reads every fixture paper (slow)"]
async fn the_estimate_is_near_what_is_sent() {
    let replay = Replay::new()
        .on_with("digest.section", None, |p| card(&sentences(p)[0], p))
        .on("digest.paper", paper_card());
    let dir = root().join(".fixtures/papers");
    let files: Vec<String> = std::fs::read_dir(dir)
        .map(|d| {
            d.flatten()
                .map(|f| format!(".fixtures/papers/{}", f.file_name().to_string_lossy()))
                .collect()
        })
        .unwrap_or_default();
    let names: Vec<&str> = files.iter().map(String::as_str).collect();
    let Some(l) = lib(&names, Inference::with_backend(Arc::new(replay.clone()))).await else {
        return;
    };
    let mut before = 0;
    for id in &l.ids {
        let d = l.ok("knowledge.digest_paper", json!({ "paper": id })).await;
        let seen = replay.seen();
        let asked = &seen[before..];
        let sent: usize = asked
            .iter()
            .flat_map(|p| &p.messages)
            .map(|m| m.content.chars().count())
            .sum();
        println!(
            "TOK said {} questions {} sent {} pages {}",
            d["tokens"],
            asked.len(),
            sent / 4,
            d["pages"]
        );
        before = seen.len();
    }
}
