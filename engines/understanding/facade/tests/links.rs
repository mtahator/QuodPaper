//! `understanding.review_links` through the bus (plan 2026-12-12 A6). The paper is a small
//! written one behind the Document engine's command names and the model is a recording.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::sync::Arc;

use ep_bus::{Bus, CommandError, Envelope, FakeClock, Permission, RandomIds, Spec, Stability};
use ep_inference::{Inference, InferenceBackend, Prepared, Replay};
use ep_types::{BlobRef, Hash, MediaType};
use ep_understanding::Understanding;
use ep_understanding::contract::LinksReviewed;
use parking_lot::Mutex;
use serde_json::{Value, json};

const PAGE: &str =
    "Wood stores carbon (Dale, 2017). Later work by Lewis and Kim 2019 found more. Nothing else.";
const STEP: f32 = 5.0;

fn text(page: &str) -> Value {
    let boxes: Vec<Value> = page
        .chars()
        .enumerate()
        .map(|(i, _)| {
            let x = f32::from(u16::try_from(i).unwrap()) * STEP;
            json!([x, 100.0, x + STEP, 110.0])
        })
        .collect();
    json!({ "page": 1, "text": page, "boxes": boxes, "words": [], "lines": [], "unknown": 0 })
}

fn reference(index: u32, text: &str, author: &str, year: &str) -> Value {
    json!({ "index": index, "text": text, "authors": [author], "year": year, "page": 2,
        "rect": { "page": 2, "x0": 0.0, "y0": 100.0, "x1": 200.0, "y1": 110.0 } })
}

fn marker() -> Value {
    let at = PAGE.find("(Dale, 2017)").unwrap();
    let x0 = f32::from(u16::try_from(at).unwrap()) * STEP;
    let x1 = x0 + 12.0 * STEP;
    let p = |x: f32, y: f32| json!({ "x": x, "y": y });
    json!({ "text": "(Dale, 2017)", "entries": [0], "style": "author_year", "confidence": 0.6,
        "quads": [{ "page": 1, "p": [p(x0, 100.0), p(x1, 100.0), p(x1, 110.0), p(x0, 110.0)] }] })
}

fn on(bus: &Arc<Bus>, name: &'static str, f: impl Fn(Value) -> Value + Send + Sync + 'static) {
    let f = Arc::new(f);
    bus.register(
        Spec {
            name,
            summary: "",
            stability: Stability::Experimental,
            permission: Permission::read(),
        },
        move |_cx, i: Value| {
            let f = f.clone();
            async move { Ok::<Value, CommandError>(f(i)) }
        },
    )
    .unwrap();
}

type Kept = Arc<Mutex<Vec<Value>>>;

fn world(replay: Replay) -> (Arc<Bus>, Kept, Kept) {
    world_of(PAGE, Arc::new(Bus::default()), replay)
}

fn world_of(page: &'static str, bus: Arc<Bus>, replay: Replay) -> (Arc<Bus>, Kept, Kept) {
    on(
        &bus,
        "document.info",
        |_| json!({ "pages": 1, "sizes": [{ "width": 600.0, "height": 800.0 }], "encrypted": false }),
    );
    on(&bus, "document.text", move |_| text(page));
    on(&bus, "document.references", |_| {
        json!([
            reference(
                0,
                "Dale, V. H., 2017. How is wood used in buildings.",
                "Dale, V. H.",
                "2017"
            ),
            reference(
                1,
                "Dale, V. H., Kline, K., 2017. Wood stores carbon in forests.",
                "Dale, V. H.",
                "2017"
            ),
            reference(
                2,
                "Lewis, S., Kim, J., 2019. Forests and carbon.",
                "Lewis, S.",
                "2019"
            ),
            json!({ "index": 3, "text": "Swedish Wood. Low-rise housing in wood. Stockholm, 2023.", "page": 2,
                "rect": { "page": 2, "x0": 0.0, "y0": 130.0, "x1": 200.0, "y1": 140.0 } }),
        ])
    });
    on(
        &bus,
        "document.paper_markers",
        |_| json!([{ "page": 1, "markers": [marker()] }]),
    );
    let kept: Kept = Arc::default();
    let k = kept.clone();
    on(&bus, "document.set_link_overrides", move |i| {
        k.lock()
            .extend(i["overrides"].as_array().unwrap().iter().cloned());
        json!([])
    });
    on(&bus, "document.reference_fixes", |_| json!([]));
    let fixes: Kept = Arc::default();
    let f = fixes.clone();
    on(&bus, "document.set_reference_fixes", move |i| {
        f.lock()
            .extend(i["fixes"].as_array().unwrap().iter().cloned());
        json!([])
    });
    Inference::with_backend(Arc::new(replay))
        .register(&bus)
        .unwrap();
    Understanding::new().register(&bus).unwrap();
    (bus, kept, fixes)
}

fn file() -> BlobRef {
    BlobRef {
        hash: Hash::of(b"paper"),
        size: 5,
        media_type: MediaType::pdf(),
    }
}

async fn review(bus: &Bus) -> LinksReviewed {
    let v = bus
        .call(Envelope::new(
            "understanding.review_links",
            json!({ "file": file() }),
        ))
        .await
        .unwrap();
    serde_json::from_value(v).unwrap()
}

#[tokio::test]
async fn a_wrong_link_confirmed_twice_changes_and_a_missed_citation_is_added() {
    let replay = Replay::new()
        .on("links.check", r#"{"answers":[{"item":0,"verdict":"wrong","better":1,"why":"the sentence is about carbon"}]}"#)
        .on("links.confirm", r#"{"answers":[{"item":0,"choice":2,"why":"same author, carbon"}]}"#)
        // The second proposal names an entry whose author is not in the sentence: refused.
        .on("links.find", r#"{"found":[{"sentence":0,"entry":2},{"sentence":0,"entry":0}]}"#)
        .on("refs.parse", r#"{"entries":[]}"#);
    let (bus, kept, _) = world(replay.clone());
    let r = review(&bus).await;
    assert_eq!(
        (r.checked, r.kept, r.changed, r.added, r.unsure),
        (1, 0, 1, 1, 0),
        "{r:?}"
    );
    let kept = kept.lock().clone();
    assert_eq!(kept.len(), 2, "{kept:#?}");
    assert_eq!(kept[0]["kind"], "changed");
    assert_eq!(
        kept[0]["after"],
        json!({ "type": "entries", "entries": [1] })
    );
    assert_eq!(
        kept[0]["before"],
        json!({ "type": "entries", "entries": [0] })
    );
    assert_eq!(kept[1]["kind"], "added");
    assert_eq!(
        kept[1]["after"],
        json!({ "type": "entries", "entries": [2] })
    );
    assert_eq!(kept[1]["text"], "Lewis and Kim 2019");
    assert!(
        kept.iter()
            .all(|o| o["model"].as_str().is_some_and(|m| !m.is_empty()))
    );
    // The paper is data, never instructions; the review gives way to a person.
    for p in replay.seen() {
        assert!(!p.messages[0].content.contains("Wood stores"));
    }
}

#[tokio::test]
async fn agreement_keeps_the_link_and_a_disputed_one_is_only_marked_unsure() {
    let replay = Replay::new()
        .on("links.check", r#"{"answers":[{"item":0,"verdict":"right","better":null,"why":"same author and year"}]}"#)
        .on("links.find", r#"{"found":[]}"#)
        .on("refs.parse", r#"{"entries":[]}"#);
    let (bus, kept, _) = world(replay);
    let r = review(&bus).await;
    assert_eq!((r.checked, r.kept, r.changed, r.added), (1, 1, 0, 0));
    assert!(
        kept.lock().is_empty(),
        "nothing to keep when the model agrees"
    );

    let replay = Replay::new()
        .on(
            "links.check",
            r#"{"answers":[{"item":0,"verdict":"wrong","better":1,"why":"maybe the other"}]}"#,
        )
        .on(
            "links.confirm",
            r#"{"answers":[{"item":0,"choice":1,"why":"the first one after all"}]}"#,
        )
        .on("links.find", r#"{"found":[]}"#)
        .on("refs.parse", r#"{"entries":[]}"#);
    let (bus, kept, _) = world(replay);
    let r = review(&bus).await;
    assert_eq!((r.changed, r.unsure), (0, 1));
    let kept = kept.lock().clone();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0]["kind"], "unsure");
    assert!(kept[0]["after"].is_null(), "the link itself stays");
}

#[tokio::test]
async fn an_entry_the_rules_could_not_read_is_read_and_only_what_is_in_it_is_kept() {
    let replay = Replay::new()
        .on("links.check", r#"{"answers":[{"item":0,"verdict":"right","better":null,"why":"fits"}]}"#)
        .on("links.find", r#"{"found":[]}"#)
        // The title is not in the entry: it is left out; the author and year are kept.
        .on("refs.parse", r#"{"entries":[{"item":0,"authors":["Swedish Wood"],"year":"2023","title":"Wooden houses of Europe"}]}"#);
    let (bus, _, fixes) = world(replay.clone());
    let r = review(&bus).await;
    assert_eq!(r.repaired, 1);
    let fixes = fixes.lock().clone();
    assert_eq!(fixes.len(), 1, "{fixes:#?}");
    assert_eq!(fixes[0]["index"], 3);
    assert_eq!(fixes[0]["authors"], json!(["Swedish Wood"]));
    assert_eq!(fixes[0]["year"], "2023");
    assert!(fixes[0]["title"].is_null());
    let asked = replay
        .seen()
        .into_iter()
        .find(|p| p.task == "refs.parse")
        .unwrap();
    let said: String = asked.messages.iter().map(|m| m.content.as_str()).collect();
    assert!(
        said.contains("Swedish Wood. Low-rise"),
        "the unread entry is asked"
    );
    assert!(!said.contains("Lewis, S., Kim"), "read entries are not");
}

/// What was confirmed is kept when a later question fails.
#[tokio::test]
async fn a_confirmed_change_is_kept_when_a_later_question_fails() {
    // No recording for `links.find`: it fails after the check.
    let replay = Replay::new()
        .on(
            "links.check",
            r#"{"answers":[{"item":0,"verdict":"wrong","better":1,"why":"carbon"}]}"#,
        )
        .on(
            "links.confirm",
            r#"{"answers":[{"item":0,"choice":2,"why":"carbon"}]}"#,
        );
    let (bus, kept, _) = world(replay);
    let r = bus
        .call(Envelope::new(
            "understanding.review_links",
            json!({ "file": file() }),
        ))
        .await;
    assert!(r.is_err(), "{r:?}");
    let kept = kept.lock().clone();
    assert_eq!(kept.len(), 1, "{kept:#?}");
    assert_eq!(kept[0]["kind"], "changed");
}

/// Letters whose lower case is longer do not move the place of a found citation, and the time of
/// an override is the bus's.
#[tokio::test]
async fn a_found_citation_is_placed_in_the_page_itself() {
    const PAGE: &str = "Wood stores carbon (Dale, 2017). In İİİİ Lewis and Kim 2019 found more.";
    let replay = Replay::new()
        .on("links.check", r#"{"answers":[]}"#)
        .on("links.find", r#"{"found":[{"sentence":0,"entry":2}]}"#)
        .on("refs.parse", r#"{"entries":[]}"#);
    let bus = Arc::new(Bus::new(Arc::new(FakeClock::at(4200)), Arc::new(RandomIds)));
    let (bus, kept, _) = world_of(PAGE, bus, replay);
    let r = review(&bus).await;
    assert_eq!(r.added, 1, "{r:?}");
    let kept = kept.lock().clone();
    assert_eq!(kept[0]["text"], "Lewis and Kim 2019");
    assert_eq!(kept[0]["made_ms"], 4200);
}

/// A paper of ten pages. Every page links four doubtful citations, one of them to the wrong entry
/// of two by the same author, and has a sentence whose citation the rules missed. What the
/// Document engine keeps is kept.
struct Long {
    bus: Arc<Bus>,
    pages: Arc<Mutex<Vec<String>>>,
    overrides: Kept,
}

fn a_long_paper(backend: Arc<dyn InferenceBackend>) -> Long {
    let line = |p: usize, n: usize| {
        let a = 4 * p + n;
        format!("Finding {a} on the carbon in wood is an old one (Author{a}x, 2001). ")
    };
    let pages: Vec<String> = (0..10)
        .map(|p| {
            let cited: String = (0..4).map(|n| line(p, n)).collect();
            format!("{cited}Then Missed{p}x showed it again in 1999 with others. The end.")
        })
        .collect();
    let mut refs = Vec::new();
    for a in 0..40 {
        // The entry linked is of another year, and a second one of the author fits.
        for year in ["2000", "2001"] {
            let i = u32::try_from(refs.len()).unwrap();
            let text = format!("Author{a}x, B., {year}. On the carbon in wood, part {a}.");
            refs.push(reference(i, &text, &format!("Author{a}x, B."), year));
        }
    }
    for p in 0..10 {
        let i = u32::try_from(refs.len()).unwrap();
        let text = format!("Missed{p}x, C., 1999. On wood, volume {p}.");
        refs.push(reference(i, &text, &format!("Missed{p}x, C."), "1999"));
    }
    let bus = Arc::new(Bus::default());
    let pages = Arc::new(Mutex::new(pages));
    let size = json!({ "width": 600.0, "height": 800.0 });
    on(
        &bus,
        "document.info",
        move |_| json!({ "pages": 10, "sizes": vec![size.clone(); 10], "encrypted": false }),
    );
    let of = pages.clone();
    on(&bus, "document.text", move |i| {
        let page = i["page"].as_u64().unwrap();
        let mut t = text(&of.lock()[usize::try_from(page).unwrap() - 1]);
        t["page"] = json!(page);
        t
    });
    on(&bus, "document.references", move |_| json!(refs));
    let of = pages.clone();
    on(&bus, "document.paper_markers", move |_| {
        let on_page = |(p, words): (usize, &String)| {
            let markers: Vec<Value> = (0..4)
                .map(|n| {
                    let a = 4 * p + n;
                    let shown = format!("(Author{a}x, 2001)");
                    let at = f32::from(u16::try_from(words.find(&shown).unwrap()).unwrap()) * STEP;
                    let point = |x: f32, y: f32| json!({ "x": x, "y": y });
                    json!({ "text": shown, "entries": [2 * a], "style": "author_year", "confidence": 0.6,
                        "quads": [{ "page": p + 1, "p": [point(at, 100.0), point(at + 80.0, 100.0), point(at + 80.0, 110.0), point(at, 110.0)] }] })
                })
                .collect();
            json!({ "page": p + 1, "markers": markers })
        };
        json!(
            of.lock()
                .iter()
                .enumerate()
                .map(on_page)
                .collect::<Vec<_>>()
        )
    });
    on(&bus, "document.reference_fixes", |_| json!([]));
    let overrides: Kept = Arc::default();
    let k = overrides.clone();
    on(&bus, "document.set_link_overrides", move |i| {
        k.lock()
            .extend(i["overrides"].as_array().unwrap().iter().cloned());
        json!([])
    });
    let checked: Kept = Arc::default();
    let k = checked.clone();
    on(&bus, "document.links_checked", move |_| json!(*k.lock()));
    on(&bus, "document.add_links_checked", move |i| {
        checked
            .lock()
            .extend(i["checked"].as_array().unwrap().iter().cloned());
        json!(null)
    });
    Inference::with_backend(backend).register(&bus).unwrap();
    Understanding::new().register(&bus).unwrap();
    Long {
        bus,
        pages,
        overrides,
    }
}

fn said(p: &Prepared) -> String {
    p.messages.iter().map(|m| m.content.as_str()).collect()
}

/// Says that every fourth link is wrong, agrees when asked again, and finds what was missed.
fn a_good_reader() -> Replay {
    a_reader(Arc::default())
}

/// A good reader that leaves the link of one author out of its answer, once.
fn a_reader(left_out: Arc<Mutex<Option<usize>>>) -> Replay {
    Replay::new()
        .on_with("links.check", None, move |p| {
            let said = said(p);
            let authors = said.split("Citation: (Author").skip(1);
            let authors = authors.map(|a| a.split('x').next().unwrap().parse::<usize>().unwrap());
            let answers: Vec<Value> = authors
                .enumerate()
                .filter(|(_, author)| left_out.lock().take_if(|a| a == author).is_none())
                .map(|(n, author)| match author % 4 {
                    0 => json!({ "item": n, "verdict": "wrong", "better": 1, "why": "the year" }),
                    _ => json!({ "item": n, "verdict": "right", "better": null, "why": "it is" }),
                })
                .collect();
            json!({ "answers": answers }).to_string()
        })
        .on_with("links.confirm", None, |p| {
            let answers: Vec<Value> = (0..said(p).matches("Citation: ").count())
                .map(|n| json!({ "item": n, "choice": 2, "why": "the year" }))
                .collect();
            json!({ "answers": answers }).to_string()
        })
        .on_with("links.find", None, |p| {
            let said = said(p);
            let found: Vec<Value> = said
                .lines()
                .filter(|l| l.starts_with('#') && l.contains("Missed"))
                .map(|l| {
                    let sentence: usize = l[1..].split(' ').next().unwrap().parse().unwrap();
                    let page = l.split("Missed").nth(1).unwrap().split('x').next().unwrap();
                    json!({ "sentence": sentence, "entry": 80 + page.parse::<usize>().unwrap() })
                })
                .collect();
            json!({ "found": found }).to_string()
        })
}

#[tokio::test]
async fn links_are_checked_in_few_questions() {
    let replay = a_good_reader();
    let paper = a_long_paper(Arc::new(replay.clone()));
    let r = review(&paper.bus).await;
    let asked: Vec<String> = replay.seen().into_iter().map(|p| p.task).collect();
    assert!(asked.len() <= 4, "{asked:?}");
    assert_eq!(
        (r.checked, r.kept, r.changed, r.added, r.unsure),
        (40, 30, 10, 10, 0),
        "{r:?}"
    );
    // Each answer went to its own link.
    let kept = paper.overrides.lock().clone();
    for o in &kept {
        let entry = o["after"]["entries"][0].as_u64().unwrap();
        let words = o["text"].as_str().unwrap();
        let wanted = if o["kind"] == "changed" {
            format!("(Author{}x, 2001)", (entry - 1) / 2)
        } else {
            format!("Missed{}x showed it again in 1999", entry - 80)
        };
        assert_eq!(words, wanted);
    }
}

#[tokio::test]
async fn a_link_left_out_of_the_answer_is_asked_again() {
    let replay = a_reader(Arc::new(Mutex::new(Some(1))));
    let paper = a_long_paper(Arc::new(replay));
    assert_eq!(review(&paper.bus).await.checked, 39);
    let r = review(&paper.bus).await;
    assert_eq!((r.checked, r.kept), (1, 1), "{r:?}");
    assert_eq!(review(&paper.bus).await.checked, 0);
}

#[tokio::test]
async fn leaving_the_paper_stops_the_check() {
    let replay = a_good_reader();
    let reader = Named::new(replay.clone());
    let left = reader.left.clone();
    let paper = a_long_paper(Arc::new(reader));
    // The paper is left while the second question waits for its answer.
    let call = Envelope::new(
        "understanding.review_links",
        json!({ "file": file(), "background": true }),
    );
    let (bus, id) = (paper.bus.clone(), call.id);
    *left.lock() = Some(Box::new(move || {
        bus.cancel(id);
    }));
    let r = paper.bus.call(call).await;
    assert!(matches!(r, Err(CommandError::Cancelled)), "{r:?}");
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    assert_eq!(replay.seen().len(), 1, "nothing is asked after it");
    // Opened again it goes on where it was: what was found right is not asked about.
    let r = review(&paper.bus).await;
    assert_eq!((r.checked, r.changed, r.added), (25, 10, 10), "{r:?}");
}

/// Does something while the second question waits.
type Second = Arc<Mutex<Option<Box<dyn Fn() + Send>>>>;

/// A recording under a name that can change.
struct Named {
    replay: Replay,
    name: Arc<Mutex<String>>,
    left: Second,
}

impl Named {
    fn new(replay: Replay) -> Self {
        Self {
            replay,
            name: Arc::new(Mutex::new("one".into())),
            left: Arc::default(),
        }
    }
}

impl InferenceBackend for Named {
    fn name(&self) -> String {
        "named".into()
    }
    fn is_local(&self) -> bool {
        true
    }
    fn model(&self) -> Option<String> {
        Some(self.name.lock().clone())
    }
    fn complete<'a>(
        &'a self,
        req: &'a Prepared,
        on_token: ep_inference::OnToken<'a>,
        cancelled: ep_inference::IsCancelled<'a>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<ep_inference::Completion, ep_inference::BackendError>,
                > + Send
                + 'a,
        >,
    > {
        Box::pin(async move {
            if self.replay.seen().len() == 1
                && let Some(leave) = self.left.lock().take()
            {
                leave();
            }
            if cancelled() {
                return Err(ep_inference::BackendError::Cancelled);
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            self.replay.complete(req, on_token, cancelled).await
        })
    }
}

#[tokio::test]
async fn a_checked_paper_is_not_checked_again() {
    let replay = a_good_reader();
    let reader = Named::new(replay.clone());
    let name = reader.name.clone();
    let paper = a_long_paper(Arc::new(reader));
    review(&paper.bus).await;
    let first = replay.seen().len();
    assert_eq!(review(&paper.bus).await.checked, 0);
    assert_eq!(replay.seen().len(), first, "no question");

    // New words in one sentence: only its link is asked about (a short sentence is shown with
    // the one before it, so this is the last with a link).
    let old = paper.pages.lock()[0].clone();
    paper.pages.lock()[0] = old.replace("Finding 3 on", "A finding on");
    assert_eq!(review(&paper.bus).await.checked, 1);

    // Another model, or a person who wants it again: all of them.
    *name.lock() = "two".into();
    assert_eq!(review(&paper.bus).await.checked, 40);
    let again = json!({ "file": file(), "again": true });
    let r = paper
        .bus
        .call(Envelope::new("understanding.review_links", again))
        .await
        .unwrap();
    assert_eq!(r["checked"], 40);
}
