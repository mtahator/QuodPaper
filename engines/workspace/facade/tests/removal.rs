//! Removing papers: what goes when a library is next opened, what stays, and how a removed paper
//! comes back.
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ep_bus::{Bus, CommandError, Envelope, Recv, Subscription};
use ep_os::fake::FakeDirs;
use ep_workspace::Workspace;
use ep_workspace_contract::{Added, AirGap, Attachment, Paper, ProjectInfo, TagCount};
use serde_json::{Value, json};
use tokio::time::timeout;

struct Lib {
    bus: Arc<Bus>,
    ws: Arc<Workspace>,
}

impl Lib {
    /// New engines on the default library under `dir` (as another run of the program would be).
    async fn open(dir: &Path) -> Lib {
        let bus = Arc::new(Bus::default());
        let ws = Workspace::new(Arc::new(FakeDirs(dir.join("app"))));
        ws.register(&bus).unwrap();
        let l = Lib { bus, ws };
        let _: ProjectInfo = l.ok("workspace.open_default_library", json!(null)).await;
        l
    }

    async fn call<T: serde::de::DeserializeOwned>(
        &self,
        name: &str,
        input: Value,
    ) -> Result<T, CommandError> {
        let out = self.bus.call(Envelope::new(name, input)).await?;
        Ok(serde_json::from_value(out).expect("contract"))
    }

    async fn ok<T: serde::de::DeserializeOwned>(&self, name: &str, input: Value) -> T {
        self.call(name, input)
            .await
            .unwrap_or_else(|e| panic!("{name}: {e:?}"))
    }

    async fn add(&self, file: &Path) -> Added {
        self.ok("workspace.add_file", json!({ "path": file })).await
    }

    async fn remove(&self, paper: &Paper) {
        self.ok::<()>("workspace.remove_paper", json!({ "id": paper.id }))
            .await;
    }

    async fn listed(&self) -> Vec<Paper> {
        self.ok("workspace.list_papers", json!({})).await
    }

    /// Kinds of the records in the library's event log.
    fn recorded(&self) -> Vec<String> {
        let mut seen = vec![];
        self.ws
            .opened()
            .unwrap()
            .events
            .as_ref()
            .unwrap()
            .replay(1, |r| seen.push(r.event.kind.clone()))
            .unwrap();
        seen
    }
}

fn file(dir: &Path, name: &str, content: &str) -> PathBuf {
    let f = dir.join(name);
    std::fs::write(&f, content).unwrap();
    f
}

async fn published(sub: &mut Subscription) -> Vec<String> {
    let mut kinds = vec![];
    while let Ok(Recv::Event(e)) = timeout(Duration::from_millis(50), sub.recv()).await {
        kinds.push(e.kind);
    }
    kinds
}

#[tokio::test]
async fn a_removed_paper_with_attachments_is_deleted_and_others_keep_theirs() {
    let d = tempfile::tempdir().unwrap();
    let l = Lib::open(d.path()).await;
    let kept = l
        .add(&file(d.path(), "kept.pdf", "%PDF-1.4 kept"))
        .await
        .paper;
    let gone = l
        .add(&file(d.path(), "gone.pdf", "%PDF-1.4 gone"))
        .await
        .paper;
    let si = file(d.path(), "si.pdf", "%PDF-1.4 si");
    let sheet: Attachment = l
        .ok(
            "workspace.attach",
            json!({ "paper": gone.id, "path": file(d.path(), "s.csv", "a,b\n") }),
        )
        .await;
    let si_row: Attachment = l
        .ok("workspace.attach", json!({ "paper": kept.id, "path": si }))
        .await;
    let si_paper: Paper = l
        .ok("workspace.get_paper", json!({ "id": si_row.as_paper }))
        .await;
    l.remove(&gone).await;
    l.remove(&si_paper).await;
    drop(l);

    let l = Lib::open(d.path()).await;
    for id in [gone.id, si_paper.id] {
        let e = l
            .call::<Paper>("workspace.get_paper", json!({ "id": id }))
            .await;
        assert!(e.is_err(), "a removed paper is deleted");
    }
    // The paper that is still there keeps its file, which is no longer a paper of the library.
    let rows: Vec<Attachment> = l.ok("workspace.attachments", json!({})).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!((rows[0].paper, rows[0].as_paper), (kept.id, None));
    assert!(l.ws.blob_path(&si_row.file.hash).is_some());
    assert!(l.ws.blob_path(&sheet.file.hash).is_none(), "its sheet went");
    assert!(l.ws.blob_path(&gone.file.hash).is_none());

    // Added again, the file is a paper once more, and the attachment says so.
    let again = l.add(&si).await.paper;
    let rows: Vec<Attachment> = l.ok("workspace.attachments", json!({})).await;
    assert_eq!(rows[0].as_paper, Some(again.id));
}

#[tokio::test]
async fn adding_a_removed_paper_brings_it_back() {
    let d = tempfile::tempdir().unwrap();
    let l = Lib::open(d.path()).await;
    let f = file(d.path(), "a.pdf", "%PDF-1.4 a");
    let paper = l.add(&f).await.paper;
    l.remove(&paper).await;
    let mut sub = l.bus.events().subscribe("workspace.paper");
    let again = l.add(&f).await;
    assert_eq!((again.paper.id, again.already_present), (paper.id, true));
    assert_eq!(l.listed().await.len(), 1, "it is in the library again");
    assert_eq!(published(&mut sub).await, ["workspace.paper_added"]);
    assert!(
        l.recorded()
            .contains(&"workspace.papers_restored".to_string())
    );
    drop(l);
    assert_eq!(Lib::open(d.path()).await.listed().await.len(), 1);
}

#[tokio::test]
async fn restoring_one_or_several_is_recorded_and_said() {
    let d = tempfile::tempdir().unwrap();
    let l = Lib::open(d.path()).await;
    let a = l.add(&file(d.path(), "a.pdf", "%PDF-1.4 a")).await.paper;
    let b = l.add(&file(d.path(), "b.pdf", "%PDF-1.4 b")).await.paper;
    let count = |l: &Lib| {
        l.recorded()
            .iter()
            .filter(|k| *k == "workspace.papers_restored")
            .count()
    };
    l.remove(&a).await;
    let mut sub = l.bus.events().subscribe("workspace.paper");
    let _: Paper = l.ok("workspace.restore_paper", json!({ "id": a.id })).await;
    assert_eq!(published(&mut sub).await, ["workspace.paper_added"]);
    assert_eq!(count(&l), 1);

    l.ok::<()>("workspace.remove_papers", json!({ "ids": [a.id, b.id] }))
        .await;
    published(&mut sub).await;
    l.ok::<()>("workspace.restore_papers", json!({ "ids": [a.id, b.id] }))
        .await;
    assert_eq!(published(&mut sub).await, ["workspace.paper_added"; 2]);
    assert_eq!(count(&l), 2);
}

#[tokio::test]
async fn removed_papers_are_not_counted() {
    let d = tempfile::tempdir().unwrap();
    let l = Lib::open(d.path()).await;
    let a = l.add(&file(d.path(), "a.pdf", "%PDF-1.4 a")).await.paper;
    let _: Paper = l
        .ok(
            "workspace.set_tags",
            json!({ "paper": a.id, "tags": ["x"] }),
        )
        .await;
    l.remove(&a).await;
    let info: Option<ProjectInfo> = l.ok("workspace.current", json!(null)).await;
    assert_eq!(info.unwrap().papers, 0);
    let tags: Vec<TagCount> = l.ok("workspace.list_tags", json!(null)).await;
    assert!(tags.is_empty(), "{tags:?}");
}

#[tokio::test]
async fn nothing_is_deleted_while_another_program_has_the_library_open() {
    let d = tempfile::tempdir().unwrap();
    let l = Lib::open(d.path()).await;
    let a = l.add(&file(d.path(), "a.pdf", "%PDF-1.4 a")).await.paper;
    l.remove(&a).await;
    drop(l);
    // Another program that has the library open holds this lock.
    let lock = std::fs::File::open(d.path().join("app/data/Library/.open.lock"))
        .or_else(|_| std::fs::File::create(d.path().join("app/data/Library/.open.lock")))
        .unwrap();
    lock.lock_shared().unwrap();
    let l = Lib::open(d.path()).await;
    let _: Paper = l.ok("workspace.restore_paper", json!({ "id": a.id })).await;
    l.remove(&a).await;
    drop((l, lock));
    // Alone again: the next opening deletes it.
    let l = Lib::open(d.path()).await;
    let e = l
        .call::<Paper>("workspace.restore_paper", json!({ "id": a.id }))
        .await;
    assert!(e.is_err());
}

/// As an older version left it: a key in the log, and nothing that says it was looked through.
fn with_a_key(dir: &Path) -> PathBuf {
    let events = dir.join("app/data/Library/events");
    let log = ep_events::EventLog::open(&events).unwrap();
    log.append(ep_events::Event {
        at_ms: 1,
        actor: ep_types::Actor::User,
        kind: "command.completed".into(),
        data: json!({ "command": "inference.add_server", "input": { "name": "U", "key": "sk-made-up" } }),
    })
    .unwrap();
    std::fs::remove_file(events.join("keys-removed")).unwrap();
    events.join("seg-000001.jsonl")
}

#[tokio::test]
async fn a_key_of_an_older_version_leaves_the_log_when_no_other_program_is_open() {
    let d = tempfile::tempdir().unwrap();
    drop(Lib::open(d.path()).await);
    let log = with_a_key(d.path());
    let held = || std::fs::read_to_string(&log).unwrap().contains("made-up");
    let lock = std::fs::File::open(d.path().join("app/data/Library/.open.lock")).unwrap();
    lock.lock_shared().unwrap();
    // Another program is open: the library opens as usual, and the person is told.
    let l = Lib::open(d.path()).await;
    let info: ProjectInfo = l.ok("workspace.current", json!(null)).await;
    assert!(held() && info.keys_in_log);
    l.add(&file(d.path(), "a.pdf", "%PDF-1.4 a")).await;
    drop((l, lock));
    let l = Lib::open(d.path()).await;
    let info: ProjectInfo = l.ok("workspace.current", json!(null)).await;
    assert!(!held() && !info.keys_in_log);
    // Every record is still there, and the log goes on.
    let before = l.recorded().len();
    assert!(before > 2, "{before}");
    l.add(&file(d.path(), "b.pdf", "%PDF-1.4 b")).await;
    assert!(l.recorded().len() > before);
}

#[tokio::test]
async fn an_earlier_version_of_a_paper_kept_offline_is_kept_offline() {
    let d = tempfile::tempdir().unwrap();
    let l = Lib::open(d.path()).await;
    let a = l.add(&file(d.path(), "a.pdf", "%PDF-1.4 a")).await.paper;
    let new =
        l.ws.store_blob(b"%PDF-1.4 annotated", ep_types::MediaType::pdf())
            .unwrap();
    let _: Paper = l
        .ok(
            "workspace.set_paper_file",
            json!({ "id": a.id, "file": new }),
        )
        .await;
    let _: Value = l
        .ok(
            "workspace.set_air_gap",
            json!({ "paper": a.id, "on": true }),
        )
        .await;
    let gap: AirGap = l
        .ok(
            "workspace.air_gap",
            json!({ "papers": [], "files": [a.file.hash] }),
        )
        .await;
    assert!(gap.air_gapped);
}
