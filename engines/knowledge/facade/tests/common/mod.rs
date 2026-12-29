//! A library with real documents on a bus, shared by the Knowledge tests.

#![allow(dead_code, clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::Arc;

use ep_bus::{Bus, CommandError, Envelope, Permission, Spec, Stability};
use ep_document::{BlobAccess, Document};
use ep_inference::Inference;
use ep_knowledge::Knowledge;
pub use ep_testkit::root;
use ep_types::{BlobRef, Hash, MediaType};
use ep_workspace::Workspace;
use serde_json::{Value, json};

pub const MANUAL: &str = "fixtures/documents/product-manual.pdf";
pub const REPORT: &str = "fixtures/documents/report-business.pdf";
/// The chat step saying the passages found are enough (task `chat.step`).
pub const ENOUGH: &str = r#"{"enough":true,"missing":"","queries":[],"exact":[],"sections":[]}"#;

pub struct Blobs(Arc<Workspace>);
impl BlobAccess for Blobs {
    fn path_of(&self, hash: &Hash) -> Option<PathBuf> {
        self.0.blob_path(hash)
    }
    fn put(&self, bytes: &[u8], media_type: MediaType) -> std::io::Result<BlobRef> {
        self.0.store_blob(bytes, media_type)
    }
    fn project(&self) -> Option<(String, PathBuf)> {
        self.0
            .project_folder()
            .map(|(id, dir)| (id.to_string(), dir))
    }
}

pub struct Lib {
    pub bus: Arc<Bus>,
    pub ids: Vec<String>,
    pub dir: Arc<tempfile::TempDir>,
    pub ws: Arc<Workspace>,
    pub knowledge: Arc<Knowledge>,
}

static PDF: std::sync::OnceLock<Arc<dyn ep_document::Backend>> = std::sync::OnceLock::new();

/// A library with these fixtures; `None` when `PDFium` is missing.
pub async fn lib(files: &[&str], inference: Arc<Inference>) -> Option<Lib> {
    lib_with(files, inference, &vec![]).await
}

/// Answers given in place of a command of the Document engine.
pub type Instead = Vec<(&'static str, fn(Value) -> Value)>;

/// The same, with some commands of the Document engine answered by the test (the layout model is
/// not on every machine).
pub async fn lib_with(files: &[&str], inference: Arc<Inference>, instead: &Instead) -> Option<Lib> {
    let natives = ep_testkit::pdfium()?;
    if files.iter().any(|f| ep_testkit::file(f).is_none()) {
        return None;
    }
    PDF.get_or_init(|| ep_document::start_pdfium(&natives).unwrap());
    let dir = Arc::new(tempfile::tempdir().unwrap());
    let ws = Workspace::new(Arc::new(ep_os::RootDirs(dir.path().join("data"))));
    let mut l = engines(dir, ws, &inference, "cache", instead);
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
    instead: &Instead,
) -> Lib {
    let bus = Arc::new(Bus::default());
    ws.register(&bus).unwrap();
    let pdf = PDF.get().unwrap().clone();
    let document = Document::new(
        Arc::new(Blobs(ws.clone())),
        Some(pdf),
        Some(&dir.path().join(cache)),
    )
    .unwrap();
    if let Some(models) = std::env::var_os("EP_MODELS_DIR") {
        document.load_page_models(&[models.into()]).unwrap();
    }
    if instead.is_empty() {
        document.register(&bus).unwrap();
    } else {
        // The engine on a bus of its own; its commands are passed on, but for those given.
        let inner = Arc::new(Bus::default());
        document.register(&inner).unwrap();
        for c in inner.commands() {
            let name: &'static str = Box::leak(c.name.clone().into_boxed_str());
            let (inner, own) = (
                inner.clone(),
                instead.iter().find(|x| x.0 == name).map(|x| x.1),
            );
            let spec = Spec {
                name,
                summary: "",
                stability: Stability::Experimental,
                permission: Permission::read(),
            };
            bus.register(spec, move |_cx, i: Value| {
                let inner = inner.clone();
                async move {
                    match own {
                        Some(f) => Ok(tokio::task::spawn_blocking(move || f(i)).await.unwrap()),
                        None => inner.call(Envelope::new(name, i)).await,
                    }
                }
            })
            .unwrap();
        }
    }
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
    pub fn again(&self, inference: &Arc<Inference>) -> Lib {
        let mut l = engines(
            self.dir.clone(),
            self.ws.clone(),
            inference,
            "cache-2",
            &vec![],
        );
        l.ids.clone_from(&self.ids);
        l
    }
    pub async fn call(&self, c: &str, i: Value) -> Result<Value, CommandError> {
        self.bus.call(Envelope::new(c, i)).await
    }
    pub async fn ok(&self, c: &str, i: Value) -> Value {
        self.call(c, i)
            .await
            .unwrap_or_else(|e| panic!("{c}: {e:?}"))
    }
}

/// The quick summaries of all papers, without a model.
pub async fn digested(l: &Lib) {
    l.ok("knowledge.digest_library", json!({ "full": false }))
        .await;
    for _ in 0..2400 {
        let s = l.ok("knowledge.digest_status", Value::Null).await;
        if s["running"] != true {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("the summaries are not made");
}

/// Inference with no model: every answer fails as when none is installed.
pub fn no_model() -> Arc<Inference> {
    Inference::with_backend(Arc::new(ep_inference::Replay::new()))
}

struct Spawner;
struct Child(std::process::Child);

impl Drop for Child {
    fn drop(&mut self) {
        let _ = self.0.kill();
    }
}

impl ep_os::ChildProcess for Child {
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

impl ep_os::ProcessSpawner for Spawner {
    fn spawn(&self, spec: &ep_os::ProcessSpec) -> ep_os::Result<Box<dyn ep_os::ChildProcess>> {
        let child = std::process::Command::new(&spec.program)
            .args(&spec.args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()?;
        Ok(Box::new(Child(child)))
    }
}

/// The real language model of `EP_LLM_DIR` (the user's own choices are never read or written).
pub fn real_model() -> Option<Arc<Inference>> {
    let Some(dir) = std::env::var_os("EP_LLM_DIR") else {
        eprintln!("skipped: EP_LLM_DIR is not set");
        return None;
    };
    Some(Inference::new(
        vec![PathBuf::from(dir)],
        vec![root().join(".natives")],
        Arc::new(Spawner),
        None,
        None,
    ))
}

/// Ask through `command` and stop: at once, or when the first words of the answer are there.
/// The chat as it is kept afterwards.
pub async fn stopped(l: &Lib, command: &str, mut i: Value, at_once: bool) -> Value {
    const LONGEST: std::time::Duration = std::time::Duration::from_secs(20);
    let turns = |c: &Value| c[0]["turns"].as_u64().unwrap_or(0);
    let scope = json!({ "scope": { "papers": [l.ids[0]] } });
    let before = turns(&l.ok("knowledge.chats", scope.clone()).await);
    i["stream"] = json!({ "id": "stop" });
    let mut said = l.bus.events().subscribe("knowledge.chatting");
    let env = Envelope::new(command, i);
    let id = env.id;
    let bus = l.bus.clone();
    let run = tokio::spawn(async move { bus.call(env).await });
    tokio::time::timeout(LONGEST, async {
        if !at_once {
            loop {
                if let ep_bus::Recv::Event(e) = said.recv().await
                    && e.data["step"] == "answering"
                    && e.data["text"].as_str().is_some_and(|t| !t.is_empty())
                {
                    break;
                }
            }
        }
        while !l.bus.cancel(id) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("the answer is under way");
    let r = run.await.unwrap();
    assert!(matches!(r, Err(CommandError::Cancelled)), "{r:?}");
    let chat = tokio::time::timeout(LONGEST, async {
        loop {
            let c = l.ok("knowledge.chats", scope.clone()).await;
            if turns(&c) > before {
                break c[0]["id"].clone();
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the stopped question is kept");
    let c = l.ok("knowledge.chat", json!({ "id": chat })).await;
    assert_eq!(
        c["turns"].as_array().unwrap().len() as u64,
        before + 1,
        "kept once"
    );
    c
}

/// A made-up document as a PDF: a page for each text, its paragraphs apart.
pub fn made_up_pdf(pages: &[Vec<String>]) -> Vec<u8> {
    use std::fmt::Write as _;
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        String::new(),
        // The codes 2, 3 and 4 are shapes whose names say nothing, as many journals print ffi and fi.
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding << /Type /Encoding \
         /BaseEncoding /WinAnsiEncoding /Differences [2 /g17 /g18 /g19] >> >>"
            .to_owned(),
    ];
    let mut kids = String::new();
    for paragraphs in pages {
        let mut draw = String::from("BT /F1 10 Tf 12 TL 60 780 Td\n");
        for p in paragraphs {
            let mut line = String::new();
            for w in p.split(' ') {
                if line.len() + w.len() > 88 {
                    writeln!(draw, "({line}) Tj T*").unwrap();
                    line.clear();
                }
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(w);
            }
            writeln!(draw, "({line}) Tj T* T*").unwrap();
        }
        draw.push_str("ET");
        let n = objects.len() + 1;
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents {} 0 R \
             /Resources << /Font << /F1 3 0 R >> >> >>",
            n + 1
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{draw}\nendstream",
            draw.len()
        ));
        write!(kids, "{n} 0 R ").unwrap();
    }
    objects[1] = format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", pages.len());
    let mut out = String::from("%PDF-1.4\n");
    let mut at = vec![];
    for (n, o) in objects.iter().enumerate() {
        at.push(out.len());
        write!(out, "{} 0 obj\n{o}\nendobj\n", n + 1).unwrap();
    }
    let xref = out.len();
    write!(out, "xref\n0 {}\n0000000000 65535 f \n", at.len() + 1).unwrap();
    for a in &at {
        writeln!(out, "{a:010} 00000 n ").unwrap();
    }
    write!(
        out,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        at.len() + 1
    )
    .unwrap();
    out.into_bytes()
}

impl Lib {
    /// Add a made-up document.
    pub async fn add_made_up(&mut self, name: &str, pages: &[Vec<String>]) {
        let file = self.dir.path().join(name);
        std::fs::write(&file, made_up_pdf(pages)).unwrap();
        let v = self.ok("workspace.add_file", json!({ "path": file })).await;
        self.ids.push(v["paper"]["id"].as_str().unwrap().to_owned());
    }
}
