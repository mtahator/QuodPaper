//! The engine's work through the bus with fake engines around it (design §16): profiles (E3),
//! registry and packs (E5, E6), sources (E7, recorded answers), edges (E8), cards (E4) and
//! explanations (E9) with recorded model answers (Replay).
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::too_many_lines,
    clippy::needless_pass_by_value
)] // tests stop loudly; one fake world per test

use std::sync::Arc;

use ep_bus::{Bus, CommandError, Envelope, Permission, Spec, Stability};
use ep_connections::Connections;
use ep_connections::contract::profile::ProfileInfo;
use ep_connections::contract::work::{
    Discovery, EnhanceState, Enhancing, LibraryMap, LinkTopics, MethodCard, PackNear, Reached,
    SourceRead,
};
use ep_connections::contract::{
    Channel, Edge, EdgeKind, Graph, MethodUse, PaperId, commands as cmd,
};
use ep_connections_adapter_pack::Library;
use ep_connections_core::fake::MemoryTables;
use ep_connections_core::ports::Tables;
use ep_knowledge_contract::NoticeKind;
use parking_lot::Mutex;
use serde_json::{Value, json};

const BEM: &str = "00000000-0000-0000-0000-000000000001";
const HEAT: &str = "00000000-0000-0000-0000-000000000002";
/// A paper with a bibliography but no DOI, whose title no source knows.
const NO_DOI: &str = "00000000-0000-0000-0000-000000000003";

fn id(s: &str) -> PaperId {
    s.parse().unwrap()
}

fn paper_json(id: &str, title: &str) -> Value {
    json!({ "added_ms": 0, "air_gapped": false, "authors": [], "doi": null, "external": [],
        "file": { "hash": "7bd2fecb5c47bb46cdb16f962579ea18da8481e6290f7d20773178104b081c4a", "media_type": "application/pdf", "size": 1 },
        "id": id, "metadata_source": null, "opened_ms": null, "original_name": "x.pdf", "original_path": null,
        "pages": 1, "source_url": null, "tags": [], "title": title })
}

fn passage(paper: &str, n: u32, role: &str, title: &str, text: &str) -> Value {
    json!({ "id": format!("{paper}/{n}"), "paper": paper, "n": n, "section": format!("s{n}"),
        "section_title": title, "role": role, "kind": "text", "pages": [1, 1], "text": text, "quads": [] })
}

/// What the fake engines answer, and what they were asked.
#[allow(clippy::struct_excessive_bools)] // one switch per thing a test turns
#[derive(Default)]
struct World {
    /// Tokens the links explained ahead were said to take, and whether the person wants that.
    tokens: Option<u64>,
    refused: bool,
    network: bool,
    model: Option<String>,
    asked: Vec<String>,
    /// A library of 201 papers, of which only the last has text.
    many: bool,
    /// The model says an edge is not shown by its quotes.
    unrelated: bool,
    /// Asked again in other words, it says that the reason holds.
    unsure: bool,
    /// The language models in the order they are tried.
    order: Vec<String>,
    /// The papers' text may leave this computer.
    open: bool,
    /// Where each model request said its text may go.
    went: Vec<Value>,
    /// What `document.paper_text` was asked.
    read: Vec<Value>,
    /// Papers taken out of the library.
    removed: Vec<String>,
    /// The models are on a server on another computer.
    far: bool,
    /// Entries of the bibliography (0: the one of the BEM paper), and how many of them the list
    /// match finds.
    entries: usize,
    matched: usize,
    matches: usize,
    /// Entries looked up by themselves.
    resolved: Vec<u64>,
    /// Questions to sources out now, and the most there were at the same time.
    lookups: usize,
    most_lookups: usize,
    /// From this look-up on the sources ask to wait.
    waits_from: Option<usize>,
    /// How long a source thinks: the work's number decides, so answers overtake each other.
    slow: bool,
    /// The papers hold equations; the second of each is proven once it is `mended`.
    equations: bool,
    mended: bool,
    /// The person wrote LaTeX for the second of each.
    edited: bool,
    /// The person confirmed the second equation.
    confirmed: bool,
    /// The model for equations, as `inference.models` tells it, and the limit of a paper.
    equations_model: Option<Value>,
    limit: u64,
    /// Tokens a service used for a paper.
    used: u64,
    /// Equations the model was sent, and whether it mends them.
    sent: Vec<Value>,
    mends: bool,
    /// The model was tried on the made-up equations.
    trials: usize,
    /// The library holds the five papers of [`five`].
    five: bool,
    /// Titles searched for; from this one on a search never ends.
    searched: usize,
    hangs_from: Option<usize>,
    /// No source answers.
    dead: bool,
    /// How often the abbreviations of a paper were asked for.
    meanings: usize,
    /// How often it was asked whether sources are allowed.
    settings: usize,
    /// The heat paper's title in the library.
    heat_title: Option<&'static str>,
    /// Its DOI, when the library has it.
    heat_doi: Option<&'static str>,
    /// Citing works that hold a critique of the start paper.
    critique: bool,
}

/// A paper of a small library of five, each known to the sources by its title.
fn five(n: usize) -> String {
    format!("00000000-0000-0000-0005-{n:012}")
}

fn dead(w: &Mutex<World>) -> Result<(), CommandError> {
    if w.lock().dead {
        return Err(CommandError::failed("source_failed", "no answer"));
    }
    Ok(())
}

/// A question to a source: counted while it is out.
async fn at_source(w: &Mutex<World>, n: u64) {
    let slow = {
        let mut w = w.lock();
        w.lookups += 1;
        w.most_lookups = w.most_lookups.max(w.lookups);
        w.slow
    };
    let ms = if slow { 5 + (n * 7) % 30 } else { 5 };
    tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
    w.lock().lookups -= 1;
}

fn reg(
    bus: &Bus,
    name: &'static str,
    f: impl Fn(Value) -> Result<Value, CommandError> + Send + Sync + 'static,
) {
    let f = Arc::new(f);
    bus.register(
        Spec {
            name,
            summary: "fake",
            stability: Stability::Experimental,
            permission: Permission::read(),
        },
        move |_cx, i: Value| {
            let f = Arc::clone(&f);
            async move { f(i) }
        },
    )
    .unwrap();
}

fn engine(world: Arc<Mutex<World>>, packs: &std::path::Path) -> Arc<Bus> {
    engines(world, packs).0
}

fn engines(world: Arc<Mutex<World>>, packs: &std::path::Path) -> (Arc<Bus>, Arc<Connections>) {
    engines_over(world, packs, Arc::new(MemoryTables::default()))
}

fn engines_over(
    world: Arc<Mutex<World>>,
    packs: &std::path::Path,
    tables: Arc<MemoryTables>,
) -> (Arc<Bus>, Arc<Connections>) {
    let bus = Arc::new(Bus::default());
    reg(&bus, "workspace.get_paper", |i| {
        let p = i["id"].as_str().unwrap().to_owned();
        let title = if p == BEM || p.starts_with("00000000-0000-0000-0005-") {
            "Boundary elements for a disk"
        } else {
            "Steady heat conduction in plates"
        };
        Ok(paper_json(&p, title))
    });
    let w = Arc::clone(&world);
    reg(&bus, "workspace.list_papers", move |i| {
        if w.lock().five {
            return Ok(json!(
                (0..5)
                    .map(|n| paper_json(&five(n), "a"))
                    .collect::<Vec<_>>()
            ));
        }
        if !w.lock().many {
            let gone = w.lock().removed.clone();
            let heat = w.lock().heat_title.unwrap_or("Heat in plates of brick");
            let doi = w.lock().heat_doi;
            return Ok(json!(
                [(BEM, "a"), (HEAT, heat)]
                    .iter()
                    .filter(|(p, _)| !gone.iter().any(|g| g == p))
                    .map(|(p, t)| {
                        let mut j = paper_json(p, t);
                        if *p == HEAT {
                            j["doi"] = json!(doi);
                        }
                        j
                    })
                    .collect::<Vec<_>>()
            ));
        }
        // As the workspace does: 200 unless asked for more.
        let limit = usize::try_from(i["limit"].as_u64().unwrap_or(200).min(10_000)).unwrap();
        let offset = usize::try_from(i["offset"].as_u64().unwrap_or(0)).unwrap();
        let mut all: Vec<Value> = (0..200)
            .map(|n| paper_json(&format!("00000000-0000-0000-0001-{n:012}"), "scan"))
            .collect();
        all.push(paper_json(HEAT, "b"));
        Ok(json!(
            all.into_iter().skip(offset).take(limit).collect::<Vec<_>>()
        ))
    });
    let w = Arc::clone(&world);
    reg(&bus, "inference.models", move |_| {
        Ok(
            json!({ "models": [], "folders": [], "order": w.lock().order, "own_order": false,
            "keep_ready": false, "runtime": { "backend": "cpu" }, "runs": "local",
            "paper_limit": w.lock().limit, "equations": w.lock().equations_model }),
        )
    });
    let w = Arc::clone(&world);
    reg(&bus, "inference.paper_use", move |i| {
        let w = w.lock();
        Ok(json!([{ "paper": i["papers"][0], "tokens": w.used, "limit": w.limit }]))
    });
    let w = Arc::clone(&world);
    reg(&bus, "document.try_equation_model", move |_| {
        let mut w = w.lock();
        w.trials += 1;
        if let Some(m) = &mut w.equations_model {
            m["fit"] = json!("suitable");
            m["keeps_meaning"] = json!(true);
        }
        Ok(json!({}))
    });
    let (w, b) = (Arc::clone(&world), Arc::downgrade(&bus));
    reg(&bus, "document.correct_equation", move |i| {
        let mut w = w.lock();
        w.used += 11_200;
        w.sent.push(i.clone());
        w.mended |= w.mends;
        let check = if w.mends { "sure" } else { "compare" };
        drop(w);
        if let Some(b) = b.upgrade() {
            b.events().publish(
                "document.equation_checked",
                json!({ "file": i["file"]["hash"], "object": i["object"]["id"], "page": 2, "check": check, "looked_by": "m" }),
                0,
            );
        }
        let rect = json!({ "page": 2, "x0": 0.0, "y0": 0.0, "x1": 9.0, "y1": 9.0 });
        Ok(json!({
            "object": { "id": i["object"]["id"], "kind": "equation", "rect": rect, "score": 1.0, "order": 0 },
            "page": 2, "latex": "x", "text": "x", "image": i["file"], "check": check, "looked_by": "m"
        }))
    });
    reg(&bus, "knowledge.index_paper", |_| Ok(json!({})));
    reg(&bus, "knowledge.passages", |i| {
        let p = i["paper"].as_str().unwrap();
        let of_five = p.starts_with("00000000-0000-0000-0005-");
        Ok(if p != BEM && p != HEAT && p != NO_DOI && !of_five {
            json!([])
        } else if p == BEM || of_five {
            json!([
                passage(
                    p,
                    0,
                    "introduction",
                    "1 Introduction",
                    "We solve Laplace's equation on the unit disk with the boundary element method (BEM) [3]. The BEM needs the boundary only."
                ),
                passage(
                    p,
                    1,
                    "method",
                    "2 Method",
                    "The boundary element method turns the problem into a boundary integral. Laplace's equation has a logarithmic kernel. The BEM matrix for Laplace's equation is dense."
                ),
            ])
        } else {
            json!([passage(
                p,
                0,
                "method",
                "2 Model",
                "In the steady state the temperature obeys the heat equation without its time derivative. The heat equation is solved on the plate. A finite element method discretises the heat equation."
            ),])
        })
    });
    let w = Arc::clone(&world);
    reg(&bus, "knowledge.references", move |i| {
        let (entries, matched) = {
            let w = w.lock();
            (w.entries, if w.matches > 0 { w.matched } else { 0 })
        };
        if entries > 0 && i["paper"].as_str() == Some(BEM) {
            return Ok(json!(
                (0..entries)
                    .map(|n| json!({ "index": n, "text": format!("Entry {n}"), "page": 9,
                        "rect": { "page": 9, "x0": 0.0, "y0": 0.0, "x1": 1.0, "y1": 1.0 },
                        "resolved": n < matched,
                        "work": { "title": format!("Entry {n} of the list"),
                            "ids": if n < matched { json!({ "doi": format!("10.2/{n}") }) } else { json!({}) } } }))
                    .collect::<Vec<_>>()
            ));
        }
        Ok(
            if i["paper"].as_str() == Some(BEM) || i["paper"].as_str() == Some(NO_DOI) {
                json!([{ "index": 2, "text": "Brebbia, The boundary element method for engineers, 1978.", "page": 9,
                "rect": { "page": 9, "x0": 0.0, "y0": 0.0, "x1": 1.0, "y1": 1.0 },
                "work": { "title": "The boundary element method for engineers", "ids": {} } }])
            } else {
                json!([])
            },
        )
    });
    reg(&bus, "document.paper_markers", |_| {
        let one = json!([{ "text": "[3]", "quads": [], "entries": [2], "style": "bracket", "confidence": 1.0 }]);
        Ok(json!([{ "page": 1, "markers": one }]))
    });
    // Two equations: the first is proven once it is read, the other never is.
    let w = Arc::clone(&world);
    let known = move || {
        let w = w.lock();
        if !w.equations {
            return Err(CommandError::failed("no_object", "none"));
        }
        let sure = |yes: bool| if yes { "sure" } else { "compare" };
        let by = (!w.sent.is_empty()).then_some("m");
        let read = !w.read.is_empty();
        Ok(json!({ "equations": [
            { "object": "p1-equation-1", "page": 1, "read": read, "latex": r"-\Delta u = g", "check": sure(read) },
            { "object": "p2-equation-1", "page": 2, "read": read, "latex": r"\Delta v = 0", "check": sure(w.mended), "looked_by": by, "edited": w.edited, "confirmed": w.confirmed },
        ] }))
    };
    let of = known.clone();
    reg(&bus, "document.known_equations", move |_| of());
    let w = Arc::clone(&world);
    reg(&bus, "document.read_equations", move |i| {
        if w.lock().equations && w.lock().read.is_empty() {
            w.lock().read.push(i);
        }
        known()
    });
    let w = Arc::clone(&world);
    reg(&bus, "knowledge.may_read", move |i| {
        let mut w = w.lock();
        w.tokens = i["tokens"].as_u64();
        Ok(json!(!w.refused))
    });
    let w = Arc::clone(&world);
    reg(&bus, "knowledge.sensitivity", move |_| {
        Ok(json!({ "local_only": !w.lock().open }))
    });
    let w = Arc::clone(&world);
    reg(&bus, "inference.embedder", move |_| {
        Ok(w.lock()
            .model
            .clone()
            .map_or(Value::Null, |m| json!({ "model": m })))
    });
    reg(&bus, "inference.embed", |_| {
        Err(CommandError::failed("no_embedding_model", "none"))
    });
    let w = Arc::clone(&world);
    reg(&bus, "inference.at_once", move |i| {
        let far = w.lock().far && i["sensitivity"] == json!("any");
        Ok(json!({ "most": if far { 60 } else { 1 } }))
    });
    let w = Arc::clone(&world);
    let answer = move |i: Value| -> Result<Value, CommandError> {
        let data = i["data"].as_str().unwrap_or("").to_owned();
        w.lock().asked.push(data.clone());
        w.lock().went.push(i["sensitivity"].clone());
        // Recorded answers: a card with one good and one made-up quote; an explanation.
        let content = if i["messages"][0]["content"]
            .as_str()
            .unwrap_or("")
            .contains("method card")
            || i["messages"][1]["content"]
                .as_str()
                .unwrap_or("")
                .contains("method card")
        {
            json!({ "lines": [
                { "field": "core", "value": "a boundary integral equation", "quote": "turns the problem into a boundary integral" },
                { "field": "problem", "value": "made up", "quote": "this is not in the section at all" },
            ] })
        } else if data.starts_with("[first paper]") {
            let holds = w.lock().unsure;
            json!({ "reason": "Two passages.", "shown": holds })
        } else if w.lock().unrelated {
            json!({ "explanation": "Not so.", "quotes": [1], "shown": false })
        } else {
            json!({ "explanation": "Both rest on Laplace's equation: A solves it with boundary elements, B as steady heat conduction.", "quotes": [1, 2], "shown": true })
        };
        Ok(
            json!({ "content": content.to_string(), "model": "replay", "route_reason": "replay",
            "usage": { "prompt_tokens": 1, "completion_tokens": 1, "first_token_ms": 1, "total_ms": 1 } }),
        )
    };
    let answer = Arc::new(answer);
    bus.register(
        Spec {
            name: "inference.complete",
            summary: "fake",
            stability: Stability::Experimental,
            permission: Permission::read(),
        },
        move |_cx, i: Value| {
            let answer = Arc::clone(&answer);
            async move {
                tokio::time::sleep(std::time::Duration::from_millis(40)).await;
                answer(i)
            }
        },
    )
    .unwrap();
    let w = Arc::clone(&world);
    reg(&bus, "knowledge.network_setting", move |_| {
        let mut w = w.lock();
        w.settings += 1;
        Ok(json!({ "allowed": w.network, "air_gapped": false }))
    });
    let w = Arc::clone(&world);
    reg(&bus, "knowledge.match_references", move |_| {
        dead(&w)?;
        let mut w = w.lock();
        w.matches += 1;
        Ok(json!(w.matched))
    });
    let w = Arc::clone(&world);
    bus.register(
        Spec {
            name: "knowledge.resolve_reference",
            summary: "fake",
            stability: Stability::Experimental,
            permission: Permission::read(),
        },
        move |_cx, i: Value| {
            let w = Arc::clone(&w);
            async move {
                if w.lock().entries == 0 {
                    return Ok(json!({ "title": "The Boundary Element Method for Engineers", "ids": { "doi": "10.1/bem" }, "year": 1978,
                        "abstract": "An introduction to the boundary element method for engineers." }));
                }
                let n = i["index"].as_u64().unwrap();
                let waits = {
                    let mut w = w.lock();
                    w.resolved.push(n);
                    w.waits_from.is_some_and(|f| w.resolved.len() > f)
                };
                at_source(&w, n).await;
                if waits {
                    return Err(CommandError::failed("sources_wait", "HTTP 429"));
                }
                Ok(json!({ "title": format!("Entry {n} of the list"), "ids": { "doi": format!("10.2/{n}") }, "authors": ["A. Author"], "year": 2001 }))
            }
        },
    )
    .unwrap();
    // A small citation graph, by DOI: who each work cites, and who cites it.
    let graph = |doi: &str| -> (Vec<&'static str>, Vec<&'static str>) {
        match doi {
            "10.1/start" => (vec!["10.1/r1", "10.1/r2"], vec!["10.1/c1"]),
            "10.1/r1" => (vec!["10.1/r11"], vec!["10.1/start", "10.1/c1"]),
            "10.1/r2" => (vec!["10.1/r1"], vec![]),
            "10.1/c1" => (vec!["10.1/start", "10.1/r1"], vec!["10.1/c11"]),
            "10.1/r11" => (vec!["10.1/r111"], vec![]),
            _ => (vec![], vec![]),
        }
    };
    let work = |doi: &str| {
        // The second reference is the library's other paper, by its title.
        let title = if doi == "10.1/r2" {
            "Heat in plates of brick".to_string()
        } else {
            format!("Work {doi}")
        };
        json!({ "ids": { "doi": doi }, "title": title, "abstract": format!("About {doi}.") })
    };
    for (name, refs) in [
        ("knowledge.work_references", true),
        ("knowledge.citing", false),
    ] {
        let w = Arc::clone(&world);
        reg(&bus, name, move |i| {
            dead(&w)?;
            let doi = i["work"]["ids"]["doi"].as_str().unwrap_or("").to_owned();
            let limit = i["limit"].as_u64().unwrap();
            w.lock().asked.push(format!("{name}:{doi}:{limit}"));
            let (r, c) = graph(&doi);
            Ok(json!(
                (if refs { r } else { c })
                    .into_iter()
                    .map(work)
                    .collect::<Vec<_>>()
            ))
        });
    }
    let w = Arc::clone(&world);
    reg(&bus, "knowledge.notices", move |i| {
        dead(&w)?;
        let doi = i["work"]["ids"]["doi"].as_str().unwrap_or("").to_owned();
        w.lock().asked.push(format!("knowledge.notices:{doi}"));
        Ok(if w.lock().critique {
            json!([{ "kind": "comment", "work": { "ids": { "doi": "10.9/critique" },
                "title": "Limits of measuring anything", "cited_by": 0 } }])
        } else {
            json!([])
        })
    });
    // No source knows the heat paper's title.
    let w = Arc::clone(&world);
    bus.register(
        Spec {
            name: "knowledge.scholar_search",
            summary: "fake",
            stability: Stability::Experimental,
            permission: Permission::read(),
        },
        move |_cx, i: Value| {
            let w = Arc::clone(&w);
            async move {
                let hangs = {
                    let mut w = w.lock();
                    w.searched += 1;
                    w.hangs_from.is_some_and(|n| w.searched >= n)
                };
                dead(&w)?;
                if hangs {
                    std::future::pending::<()>().await;
                }
                Ok(
                    if i["query"].as_str().unwrap_or("").contains("Steady heat") {
                        json!([])
                    } else {
                        json!([{ "ids": { "doi": "10.1/start" }, "title": i["query"] }])
                    },
                )
            }
        },
    )
    .unwrap();
    let w = Arc::clone(&world);
    reg(&bus, "knowledge.meanings", move |_| {
        w.lock().meanings += 1;
        Err(CommandError::failed("none", "none"))
    });
    let connections = Connections::new(tables, Arc::new(Library::new(packs)));
    connections.register(&bus).unwrap();
    (bus, connections)
}

async fn call<T: serde::de::DeserializeOwned>(
    bus: &Bus,
    name: &str,
    input: Value,
) -> Result<T, CommandError> {
    bus.call(Envelope::new(name, input))
        .await
        .map(|v| serde_json::from_value(v).expect("output matches the contract"))
}

fn kind(e: &CommandError) -> String {
    match e {
        CommandError::Failed { kind, .. } => kind.clone(),
        other => format!("{other:?}"),
    }
}

#[tokio::test]
async fn profiling_the_library_finds_bem_and_steady_heat_on_one_equation() {
    let d = tempfile::tempdir().unwrap();
    let bus = engine(Arc::new(Mutex::new(World::default())), d.path());
    let infos: Vec<ProfileInfo> = call(&bus, cmd::PROFILE_LIBRARY, json!({})).await.unwrap();
    assert_eq!(infos.len(), 2);
    assert!(
        infos.iter().all(|i| i.vectors == 0 && i.embedder.is_none()),
        "no embedding model: no vectors"
    );
    let g: Graph = call(&bus, cmd::GRAPH, json!({})).await.unwrap();
    assert_eq!(g.edges.len(), 1, "{g:?}");
    let e = &g.edges[0];
    assert!(
        matches!(
            e.kind,
            EdgeKind::SameEquation | EdgeKind::MethodAppliedToProblem
        ),
        "{e:?}"
    );
    assert!(
        e.evidence
            .iter()
            .any(|q| q.quote.contains("Laplace's equation"))
    );
    // The link says what it stands on.
    assert!(
        e.shared
            .iter()
            .any(|s| s.channel == Channel::Equation && s.name.contains("Laplace")),
        "{:?}",
        e.shared
    );
    let uses: Vec<MethodUse> = call(&bus, cmd::METHODS, json!({ "paper": BEM }))
        .await
        .unwrap();
    assert!(
        uses.iter().any(|u| u.node == "m:boundary element method"),
        "{uses:?}"
    );
    // Profiling again keeps what is current.
    let again: ProfileInfo = call(&bus, cmd::PROFILE_PAPER, json!({ "paper": BEM }))
        .await
        .unwrap();
    assert_eq!(
        again.made_ms,
        infos.iter().find(|i| i.paper == id(BEM)).unwrap().made_ms
    );
}

#[tokio::test]
async fn an_explanation_is_kept_only_with_its_quotes_and_cards_drop_made_up_lines() {
    let d = tempfile::tempdir().unwrap();
    let world = Arc::new(Mutex::new(World::default()));
    let bus = engine(Arc::clone(&world), d.path());
    let _: Vec<ProfileInfo> = call(&bus, cmd::PROFILE_LIBRARY, json!({})).await.unwrap();
    let g: Graph = call(&bus, cmd::GRAPH, json!({})).await.unwrap();
    let e: Edge = call(&bus, cmd::EXPLAIN, json!({ "id": g.edges[0].id }))
        .await
        .unwrap();
    assert!(
        e.explanation
            .as_deref()
            .unwrap()
            .starts_with("Both rest on Laplace's equation")
    );
    let asked = world.lock().asked.len();
    let again: Edge = call(&bus, cmd::EXPLAIN, json!({ "id": g.edges[0].id }))
        .await
        .unwrap();
    assert_eq!(again.explanation, e.explanation);
    assert_eq!(
        world.lock().asked.len(),
        asked,
        "a kept explanation asks the model nothing"
    );
    let kept: Edge = call(&bus, cmd::EDGE, json!({ "id": g.edges[0].id }))
        .await
        .unwrap();
    assert_eq!(
        kept.explanation, e.explanation,
        "the edge keeps its sentence"
    );

    let c: MethodCard = call(
        &bus,
        cmd::CARD,
        json!({ "of": { "kind": "paper", "paper": BEM } }),
    )
    .await
    .unwrap();
    assert_eq!(c.lines.len(), 1, "{c:?}");
    assert_eq!(
        c.lines[0].quote,
        "turns the problem into a boundary integral"
    );
    assert_eq!(c.dropped, 1);
    assert!(
        world
            .lock()
            .asked
            .iter()
            .any(|d| d.contains("boundary integral")),
        "the section went as data"
    );
}

#[tokio::test]
async fn sources_are_read_only_with_the_network_and_kept_when_they_name_the_method() {
    let d = tempfile::tempdir().unwrap();
    let world = Arc::new(Mutex::new(World::default()));
    let bus = engine(Arc::clone(&world), d.path());
    let _: Vec<ProfileInfo> = call(&bus, cmd::PROFILE_LIBRARY, json!({})).await.unwrap();
    let off = call::<Vec<SourceRead>>(
        &bus,
        cmd::TRACE,
        json!({ "paper": BEM, "mention": "boundary element method" }),
    )
    .await;
    assert_eq!(kind(&off.unwrap_err()), "network_off");
    world.lock().network = true;
    let read: Vec<SourceRead> = call(&bus, cmd::TRACE, json!({ "paper": BEM, "mention": "BEM" }))
        .await
        .unwrap();
    assert_eq!(read.len(), 1, "{read:?}");
    assert!(read[0].kept, "{}", read[0].why);
    assert_eq!(read[0].entry, 2);
    assert_eq!(read[0].doi.as_deref(), Some("10.1/bem"));
    let unknown = call::<Vec<SourceRead>>(
        &bus,
        cmd::TRACE,
        json!({ "paper": BEM, "mention": "kriging" }),
    )
    .await;
    assert_eq!(kind(&unknown.unwrap_err()), "not_found");
    let kept: Vec<SourceRead> = call(&bus, cmd::SOURCES, json!({ "paper": BEM }))
        .await
        .unwrap();
    assert_eq!(kept, read, "what was read is kept for the paper");
}

#[tokio::test]
async fn a_folder_that_is_no_pack_is_refused_and_near_pages_need_a_profile() {
    let d = tempfile::tempdir().unwrap();
    let bus = engine(
        Arc::new(Mutex::new(World::default())),
        &d.path().join("packs"),
    );
    let none = call::<Vec<PackNear>>(&bus, cmd::PACK_NEAR, json!({ "paper": BEM })).await;
    assert_eq!(kind(&none.unwrap_err()), "no_profile");
    let bad = call::<Value>(
        &bus,
        cmd::PACK_INSTALL,
        json!({ "folder": d.path().join("nothing").to_str().unwrap() }),
    )
    .await;
    assert_eq!(kind(&bad.unwrap_err()), "no_pack");
}

#[tokio::test]
async fn the_map_has_only_the_papers_asked_and_says_which_are_not_profiled() {
    let d = tempfile::tempdir().unwrap();
    let bus = engine(Arc::new(Mutex::new(World::default())), d.path());
    let _: Value = call(&bus, cmd::PROFILE_PAPER, json!({ "paper": BEM }))
        .await
        .unwrap();
    // One is not prepared, one is not in the library.
    let gone = "00000000-0000-0000-0000-000000000009";
    let one: LibraryMap = call(&bus, cmd::MAP, json!({ "papers": [BEM, HEAT, gone] }))
        .await
        .unwrap();
    assert_eq!(one.papers.len(), 1);
    assert_eq!(one.not_profiled, vec![id(HEAT)]);

    let _: Vec<ProfileInfo> = call(&bus, cmd::PROFILE_LIBRARY, json!({})).await.unwrap();
    let all: LibraryMap = call(&bus, cmd::MAP, json!({})).await.unwrap();
    assert_eq!(all.papers.len(), 2);
    assert_eq!(all.edges.len(), 1, "{all:?}");
    let one: LibraryMap = call(&bus, cmd::MAP, json!({ "papers": [BEM] }))
        .await
        .unwrap();
    assert_eq!(one.papers.len(), 1);
    assert_eq!(one.papers[0].paper, id(BEM));
    assert!(one.edges.is_empty(), "an edge needs both papers on the map");
    assert_eq!(one.not_profiled.len(), 0);
}

#[tokio::test]
async fn a_removed_paper_is_not_on_the_map() {
    let d = tempfile::tempdir().unwrap();
    let world = Arc::new(Mutex::new(World::default()));
    let bus = engine(Arc::clone(&world), d.path());
    let _: Vec<ProfileInfo> = call(&bus, cmd::PROFILE_LIBRARY, json!({})).await.unwrap();
    let before: Graph = call(&bus, cmd::GRAPH, json!({})).await.unwrap();
    assert_eq!(before.edges.len(), 1);

    world.lock().removed.push(HEAT.into());
    let m: LibraryMap = call(&bus, cmd::MAP, json!({})).await.unwrap();
    assert_eq!(m.papers.len(), 1);
    assert_eq!(m.papers[0].paper, id(BEM));
    assert_eq!(m.edges.len(), 0);
    let g: Graph = call(&bus, cmd::GRAPH, json!({})).await.unwrap();
    assert!(g.edges.is_empty() && g.papers.is_empty(), "{g:?}");
    let related: Value = call(&bus, cmd::RELATED, json!({ "paper": BEM }))
        .await
        .unwrap();
    assert!(!related.to_string().contains(HEAT), "{related}");
    assert_eq!(profiled(&bus).await, 1);

    // Restored: there at once, nothing is read again.
    let read = world.lock().read.len();
    world.lock().removed.clear();
    let m: LibraryMap = call(&bus, cmd::MAP, json!({})).await.unwrap();
    assert_eq!((m.papers.len(), m.edges.len()), (2, 1));
    assert_eq!(world.lock().read.len(), read);
}

#[tokio::test]
async fn discover_walks_as_many_levels_as_asked_and_keeps_the_walk() {
    let d = tempfile::tempdir().unwrap();
    let world = Arc::new(Mutex::new(World::default()));
    let bus = engine(Arc::clone(&world), d.path());
    let ask = |levels: u8| json!({ "paper": BEM, "levels": levels, "per_work": 5 });

    // Nothing kept yet: the view opens empty and asks nothing.
    let none = call::<Discovery>(
        &bus,
        cmd::DISCOVER,
        json!({ "paper": BEM, "levels": 1, "per_work": 10, "kept_only": true }),
    )
    .await;
    assert!(none.is_err());
    // The network off: an error before anything is asked.
    let e = call::<Discovery>(&bus, cmd::DISCOVER, ask(1))
        .await
        .unwrap_err();
    assert!(format!("{e:?}").contains("network_off"), "{e:?}");
    assert_eq!(world.lock().asked, Vec::<String>::new());
    world.lock().network = true;

    // One level: the paper's own bibliography, its references at the source and the works
    // citing it.
    let at = |d: &Discovery, doi: &str| {
        d.works
            .iter()
            .position(|w| w.work.ids.doi.as_deref() == Some(doi))
            .unwrap_or_else(|| panic!("{doi} is not kept"))
    };
    let one: Discovery = call(&bus, cmd::DISCOVER, ask(1)).await.unwrap();
    let mut dois: Vec<&str> = one
        .works
        .iter()
        .map(|w| w.work.ids.doi.as_deref().unwrap())
        .collect();
    assert_eq!(dois[0], "10.1/start", "the paper first");
    dois.sort_unstable();
    assert_eq!(
        dois,
        vec!["10.1/bem", "10.1/c1", "10.1/r1", "10.1/r2", "10.1/start"]
    );
    assert_eq!(one.bibliography, 1, "its bibliography was read");
    assert_eq!(one.works[0].reached, Reached::Start);
    assert_eq!(one.works[at(&one, "10.1/bem")].reached, Reached::Reference);
    assert_eq!(one.works[at(&one, "10.1/c1")].reached, Reached::Citing);
    let c1 = at(&one, "10.1/c1");
    assert!(
        one.links.iter().any(|l| l.from == c1 && l.to == 0),
        "c1 cites the paper"
    );
    assert_eq!(
        one.works[at(&one, "10.1/r2")].in_library,
        Some(id(HEAT)),
        "a work in the library is marked"
    );
    assert!(
        one.works
            .iter()
            .all(|w| w.at.iter().all(|x| x.abs() <= 1.0))
    );
    assert!(
        one.works
            .windows(2)
            .skip(1)
            .all(|p| p[0].similarity >= p[1].similarity),
        "the most alike first"
    );
    assert!(one.near.iter().all(|l| l.a < l.b && l.b < one.works.len()));
    // Its own bibliography read short, so the sources' whole list is asked (design §20.8).
    assert_eq!(
        world.lock().asked,
        vec![
            "knowledge.notices:10.1/start",
            "knowledge.work_references:10.1/start:50",
            "knowledge.citing:10.1/start:5"
        ]
    );

    // Two levels: the works of level 1 are walked too, and no further.
    world.lock().asked.clear();
    let two: Discovery = call(&bus, cmd::DISCOVER, ask(2)).await.unwrap();
    let dois: Vec<&str> = two
        .works
        .iter()
        .map(|w| w.work.ids.doi.as_deref().unwrap())
        .collect();
    assert!(
        dois.contains(&"10.1/r11") && dois.contains(&"10.1/c11"),
        "{dois:?}"
    );
    assert!(
        !dois.contains(&"10.1/r111"),
        "level 3 was not asked: {dois:?}"
    );
    assert_eq!(
        dois.iter().filter(|d| **d == "10.1/r1").count(),
        1,
        "one record per work"
    );
    let asked = world.lock().asked.clone();
    assert_eq!(
        asked.len(),
        11,
        "the paper and its four works, twice each, and what was said of it: {asked:?}"
    );
    assert!(asked.iter().all(|a| a.ends_with(":5")
        || a == "knowledge.work_references:10.1/start:50"
        || a == "knowledge.notices:10.1/start"));
    let (r1, r2) = (at(&two, "10.1/r1"), at(&two, "10.1/r2"));
    assert!(
        two.links.iter().any(|l| l.from == r2 && l.to == r1),
        "r2 cites r1"
    );

    // Asked again: the walk kept is read, nothing is asked.
    world.lock().asked.clear();
    let kept: Discovery = call(&bus, cmd::DISCOVER, ask(2)).await.unwrap();
    assert_eq!(kept, two);
    assert_eq!(world.lock().asked, Vec::<String>::new());
    // The view opening asks nothing and shows the newest walk kept.
    let shown: Discovery = call(
        &bus,
        cmd::DISCOVER,
        json!({ "paper": BEM, "levels": 1, "per_work": 10, "kept_only": true }),
    )
    .await
    .unwrap();
    assert_eq!(shown.levels, 2);
    assert_eq!(world.lock().asked, Vec::<String>::new());
    // Walk anew when asked to.
    let _: Discovery = call(
        &bus,
        cmd::DISCOVER,
        json!({ "paper": BEM, "levels": 2, "per_work": 5, "again": true }),
    )
    .await
    .unwrap();
    assert_eq!(world.lock().asked.len(), 11);
    // No DOI and no source knows the title: walked from its bibliography alone.
    world.lock().asked.clear();
    let own: Discovery = call(
        &bus,
        cmd::DISCOVER,
        json!({ "paper": NO_DOI, "levels": 2, "per_work": 5 }),
    )
    .await
    .unwrap();
    assert_eq!(own.bibliography, 1);
    assert_eq!(own.works[1].work.ids.doi.as_deref(), Some("10.1/bem"));
    assert_eq!(
        world.lock().asked,
        vec![
            "knowledge.work_references:10.1/bem:5",
            "knowledge.citing:10.1/bem:5"
        ],
        "the paper itself is not asked of the sources"
    );
    // Out of range.
    assert!(
        call::<Discovery>(
            &bus,
            cmd::DISCOVER,
            json!({ "paper": BEM, "levels": 4, "per_work": 5 })
        )
        .await
        .is_err()
    );
}

#[tokio::test]
async fn a_kept_walk_knows_the_library_of_now() {
    let d = tempfile::tempdir().unwrap();
    let world = Arc::new(Mutex::new(World {
        network: true,
        removed: vec![HEAT.into()],
        ..World::default()
    }));
    let bus = engine(Arc::clone(&world), d.path());
    let marked = async |kept_only: bool| -> Vec<Option<PaperId>> {
        let i = json!({ "paper": BEM, "levels": 1, "per_work": 5, "kept_only": kept_only });
        let found: Discovery = call(&bus, cmd::DISCOVER, i).await.unwrap();
        let mut dois = found.works.iter();
        let r2 = dois.find(|w| w.work.ids.doi.as_deref() == Some("10.1/r2"));
        let mut others = found
            .works
            .iter()
            .filter(|w| w.level > 0 && w.in_library.is_some());
        vec![
            r2.unwrap().in_library,
            others.next_back().and_then(|w| w.in_library),
        ]
    };
    assert_eq!(marked(false).await, vec![None, None], "it is not there yet");
    let asked = world.lock().asked.len();
    // The paper is added while the walk is kept, then removed again.
    world.lock().removed.clear();
    let there = vec![Some(id(HEAT)); 2];
    assert_eq!(marked(true).await, there);
    assert_eq!(marked(false).await, there);
    world.lock().removed.push(HEAT.into());
    assert_eq!(marked(true).await, vec![None, None]);
    // Added under a title of its file: no mark until its DOI comes.
    world.lock().removed.clear();
    world.lock().heat_title = Some("scan 12");
    assert_eq!(marked(true).await, vec![None, None]);
    world.lock().heat_doi = Some("https://doi.org/10.1/R2");
    assert_eq!(marked(true).await, there);
    assert_eq!(
        world.lock().asked.len(),
        asked,
        "no source was asked for it"
    );
}

#[tokio::test]
async fn a_critique_is_always_kept() {
    // Forty entries like the paper, and a critique that is like none of them.
    let (found, _, _) = walk_of_forty(|w| w.critique = true).await;
    let at = found.works.iter().position(|w| w.notice.is_some());
    let at = at.expect("the critique is kept");
    let critique = &found.works[at];
    assert_eq!(critique.notice, Some(NoticeKind::Comment));
    assert_eq!(critique.reached, Reached::Citing);
    assert!(found.links.iter().any(|l| (l.from, l.to) == (at, 0)));
    assert!(found.noticed);
}

#[tokio::test]
async fn a_walk_kept_before_gets_its_critique_and_loses_nothing() {
    let d = tempfile::tempdir().unwrap();
    let world = Arc::new(Mutex::new(World {
        network: true,
        ..World::default()
    }));
    let tables = Arc::new(MemoryTables::default());
    let (bus, _) = engines_over(Arc::clone(&world), d.path(), Arc::clone(&tables));
    let ask = json!({ "paper": BEM, "levels": 1, "per_work": 5 });
    let first: Discovery = call(&bus, cmd::DISCOVER, ask.clone()).await.unwrap();
    // As an earlier version kept it.
    let mut old = serde_json::to_value(&first).unwrap();
    old.as_object_mut().unwrap().remove("noticed");
    let key = format!("{BEM}:1:5");
    tables
        .put_memo("discovery-2", &key, &old.to_string())
        .unwrap();
    world.lock().critique = true;
    world.lock().asked.clear();
    let now: Discovery = call(&bus, cmd::DISCOVER, ask.clone()).await.unwrap();
    assert_eq!(world.lock().asked, vec!["knowledge.notices:10.1/start"]);
    assert_eq!(now.works.len(), first.works.len() + 1);
    for w in &first.works {
        assert!(now.works.iter().any(|n| n.work.title == w.work.title));
    }
    // Once is enough.
    let _: Discovery = call(&bus, cmd::DISCOVER, ask).await.unwrap();
    assert_eq!(world.lock().asked.len(), 1);
}

/// Events of a walk received so far.
fn told(sub: &mut ep_bus::Subscription) -> Vec<Value> {
    let mut all = Vec::new();
    while let Some(ep_bus::Recv::Event(e)) = futures::FutureExt::now_or_never(sub.recv()) {
        all.push(e.data);
    }
    all
}

/// A walk over a bibliography of 40 entries.
async fn walk_of_forty(
    change: impl FnOnce(&mut World),
) -> (Discovery, Arc<Mutex<World>>, Vec<Value>) {
    let d = tempfile::tempdir().unwrap();
    let world = Arc::new(Mutex::new(World {
        network: true,
        entries: 40,
        ..World::default()
    }));
    change(&mut world.lock());
    let bus = engine(Arc::clone(&world), d.path());
    let mut sub = bus.events().subscribe("connections.discovering");
    let found: Discovery = call(
        &bus,
        cmd::DISCOVER,
        json!({ "paper": BEM, "levels": 1, "per_work": 5 }),
    )
    .await
    .unwrap();
    let events = told(&mut sub);
    (found, world, events)
}

#[tokio::test]
async fn the_bibliography_is_matched_as_a_list() {
    let (found, world, _) = walk_of_forty(|w| w.matched = 30).await;
    assert_eq!(found.bibliography, 40);
    let w = world.lock();
    assert_eq!(w.matches, 1, "one question for the whole list");
    let mut alone = w.resolved.clone();
    alone.sort_unstable();
    assert_eq!(alone, (30..40).collect::<Vec<u64>>(), "only what it left");
}

#[tokio::test]
async fn works_come_one_by_one() {
    let (_, _, events) = walk_of_forty(|w| w.matched = 30).await;
    let found: Vec<usize> = events
        .iter()
        .map(|e| e["found"].as_array().map_or(0, Vec::len))
        .filter(|n| *n > 0)
        .collect();
    // The matched ones together, then one after another, then those around the paper.
    assert_eq!(found[0], 30, "{found:?}");
    assert_eq!(found[1..11], [1; 10], "{found:?}");
    let last = events.last().unwrap();
    assert_eq!(last["done"], json!(true));
    let first = &events.iter().find(|e| e["found"][0].is_object()).unwrap()["found"][0];
    assert_eq!(first["title"], json!("Entry 0 of the list"));
}

#[tokio::test]
async fn never_more_than_four_at_a_time() {
    let (_, world, _) = walk_of_forty(|_| {}).await;
    assert_eq!(world.lock().resolved.len(), 40);
    assert_eq!(world.lock().most_lookups, 4);

    // A source asks to wait: those out come back, then one at a time.
    let d = tempfile::tempdir().unwrap();
    let world = Arc::new(Mutex::new(World {
        network: true,
        entries: 40,
        waits_from: Some(0),
        ..World::default()
    }));
    let bus = engine(Arc::clone(&world), d.path());
    let asked = {
        let bus = Arc::clone(&bus);
        tokio::spawn(async move {
            call::<Discovery>(
                &bus,
                cmd::DISCOVER,
                json!({ "paper": BEM, "levels": 1, "per_work": 5 }),
            )
            .await
        })
    };
    assert!(until(async || world.lock().resolved.len() >= 10).await);
    world.lock().most_lookups = 0;
    // What the entries themselves say is walked on with.
    assert_eq!(asked.await.unwrap().unwrap().bibliography, 40);
    assert_eq!(world.lock().most_lookups, 1);
}

#[tokio::test]
async fn the_order_does_not_change_the_result() {
    let same = |mut d: Discovery| {
        d.made_ms = 0;
        d
    };
    let (even, _, _) = walk_of_forty(|_| {}).await;
    let (mixed, _, _) = walk_of_forty(|w| w.slow = true).await;
    assert_eq!(same(even), same(mixed));
}

#[tokio::test]
async fn more_is_walked_from_one_work_and_added_and_every_link_says_what_it_is_about() {
    let d = tempfile::tempdir().unwrap();
    let world = Arc::new(Mutex::new(World::default()));
    let bus = engine(Arc::clone(&world), d.path());
    world.lock().network = true;
    let kept = json!({ "paper": BEM, "levels": 1, "per_work": 5 });
    let one: Discovery = call(&bus, cmd::DISCOVER, kept.clone()).await.unwrap();
    let at = |d: &Discovery, doi: &str| {
        d.works
            .iter()
            .position(|w| w.work.ids.doi.as_deref() == Some(doi))
    };
    let r1 = at(&one, "10.1/r1").unwrap();
    assert!(at(&one, "10.1/r11").is_none());

    // Nothing kept for other choices: nothing to grow.
    let none = call::<Discovery>(
        &bus,
        cmd::DISCOVER_MORE,
        json!({ "paper": BEM, "levels": 2, "per_work": 5, "from": r1, "more_levels": 1, "more_per_work": 5 }),
    )
    .await;
    assert_eq!(kind(&none.unwrap_err()), "not_found");

    // Two levels from r1: its reference r11, then r11's reference r111.
    world.lock().asked.clear();
    let more: Discovery = call(
        &bus,
        cmd::DISCOVER_MORE,
        json!({ "paper": BEM, "levels": 1, "per_work": 5, "from": r1, "more_levels": 2, "more_per_work": 5 }),
    )
    .await
    .unwrap();
    assert_eq!(
        world.lock().asked,
        vec![
            "knowledge.work_references:10.1/r1:5",
            "knowledge.citing:10.1/r1:5",
            "knowledge.work_references:10.1/r11:5",
            "knowledge.citing:10.1/r11:5"
        ]
    );
    for w in &one.works {
        assert!(
            at(&more, w.work.ids.doi.as_deref().unwrap()).is_some(),
            "every work kept before stays"
        );
    }
    let (r1, r11, r111) = (
        at(&more, "10.1/r1").unwrap(),
        at(&more, "10.1/r11").expect("r11 added"),
        at(&more, "10.1/r111").expect("r111 added"),
    );
    assert!(more.works[r1].expanded);
    assert_eq!(more.works.iter().filter(|w| w.expanded).count(), 1);
    assert_eq!((more.works[r11].level, more.works[r111].level), (2, 3));
    assert_eq!(more.works[r111].via, Some(r11));
    assert_eq!(more.works[r111].reached, Reached::Reference);
    assert!(more.links.iter().any(|l| l.from == r1 && l.to == r11));
    assert_eq!(more.pool, one.pool + 2);
    assert_eq!(more.levels, 1, "it is the same walk, grown");
    // Kept: the walk read again is the grown one.
    let again: Discovery = call(&bus, cmd::DISCOVER, kept.clone()).await.unwrap();
    assert_eq!(again, more);

    // Out of range.
    let bad = call::<Discovery>(
        &bus,
        cmd::DISCOVER_MORE,
        json!({ "paper": BEM, "levels": 1, "per_work": 5, "from": 999, "more_levels": 1, "more_per_work": 5 }),
    )
    .await;
    assert_eq!(kind(&bad.unwrap_err()), "bad_input");

    // What the links are about: every citation and link of meaning once, asking nothing.
    world.lock().asked.clear();
    let topics: LinkTopics = call(&bus, cmd::DISCOVER_LINKS, kept).await.unwrap();
    assert_eq!(world.lock().asked, Vec::<String>::new());
    let n = more.works.len();
    assert!(
        topics
            .links
            .iter()
            .all(|l| l.a < n && l.b < n && l.a != l.b)
    );
    for c in &more.links {
        assert!(
            topics
                .links
                .iter()
                .any(|l| l.cites && l.a == c.from && l.b == c.to),
            "citation {c:?} is told"
        );
    }
    let told: usize = topics.topics.iter().map(|t| t.links).sum();
    assert_eq!(
        told,
        topics.links.iter().filter(|l| l.topic.is_some()).count()
    );
}

#[tokio::test]
async fn a_library_larger_than_one_page_of_papers_is_profiled_whole() {
    let d = tempfile::tempdir().unwrap();
    let world = Arc::new(Mutex::new(World::default()));
    world.lock().many = true;
    let bus = engine(world, d.path());
    let infos: Vec<ProfileInfo> = call(&bus, cmd::PROFILE_LIBRARY, json!({})).await.unwrap();
    assert_eq!(
        infos.iter().map(|i| i.paper).collect::<Vec<_>>(),
        [id(HEAT)],
        "the 201st paper is read too"
    );
}

/// The library profiled, its first link explained: the bus, the link before and after.
async fn explained(world: &Arc<Mutex<World>>, dir: &std::path::Path) -> (Arc<Bus>, Edge, Edge) {
    let bus = engine(Arc::clone(world), dir);
    let _: Vec<ProfileInfo> = call(&bus, cmd::PROFILE_LIBRARY, json!({})).await.unwrap();
    let g: Graph = call(&bus, cmd::GRAPH, json!({})).await.unwrap();
    let before = g.edges[0].clone();
    let after = call(&bus, cmd::EXPLAIN, json!({ "id": before.id }))
        .await
        .unwrap();
    (bus, before, after)
}

#[tokio::test]
async fn a_reason_the_model_doubts_makes_a_weak_link_also_after_the_links_are_made_again() {
    let d = tempfile::tempdir().unwrap();
    let world = Arc::new(Mutex::new(World::default()));
    world.lock().unrelated = true;
    world.lock().unsure = true;
    let (bus, before, said) = explained(&world, d.path()).await;
    assert!(said.explanation_dropped.is_some());
    assert_eq!(said.refused.len(), 1);
    assert_eq!(said.refused[0].said, "Not so.");
    assert!(!said.refused[0].sure);
    assert!(said.confidence <= 0.5 && before.confidence >= said.confidence);
    let asked = world.lock().asked.len();
    let _: ProfileInfo = call(&bus, cmd::PROFILE_PAPER, json!({ "paper": BEM }))
        .await
        .unwrap();
    let edge = json!({ "id": before.id });
    let kept: Edge = call(&bus, cmd::EDGE, edge.clone()).await.unwrap();
    assert_eq!(kept, said);
    let _: Edge = call(&bus, cmd::EXPLAIN, edge).await.unwrap();
    assert_eq!(world.lock().asked.len(), asked, "nothing is asked twice");

    // Asked anew, the model finds that it holds: the link is as it was.
    world.lock().unrelated = false;
    let anew = json!({ "id": before.id, "force": true });
    let now: Edge = call(&bus, cmd::EXPLAIN, anew).await.unwrap();
    assert!(now.refused.is_empty() && now.explanation.is_some());
    assert!((now.confidence - before.confidence).abs() < 1e-9);
}

#[tokio::test]
async fn a_reason_the_model_refuses_twice_leaves_the_link_and_stays_away() {
    let d = tempfile::tempdir().unwrap();
    let world = Arc::new(Mutex::new(World::default()));
    world.lock().unrelated = true;
    let (bus, before, said) = explained(&world, d.path()).await;
    assert_eq!(said.refused.len(), 1);
    assert!(said.refused[0].sure);
    for _ in 0..2 {
        let g: Graph = call(&bus, cmd::GRAPH, json!({})).await.unwrap();
        assert!(
            g.edges.iter().all(|e| e.evidence != before.evidence),
            "{:?}",
            g.edges
        );
        let _: Vec<ProfileInfo> = call(&bus, cmd::PROFILE_LIBRARY, json!({ "force": true }))
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn an_answer_of_another_model_is_asked_again() {
    let d = tempfile::tempdir().unwrap();
    let world = Arc::new(Mutex::new(World::default()));
    world.lock().order = vec!["small".into()];
    let bus = engine(Arc::clone(&world), d.path());
    let _: Vec<ProfileInfo> = call(&bus, cmd::PROFILE_LIBRARY, json!({})).await.unwrap();
    let of = json!({ "of": { "kind": "paper", "paper": BEM } });
    let g: Graph = call(&bus, cmd::GRAPH, json!({})).await.unwrap();
    let edge = json!({ "id": g.edges[0].id });
    let ask = async || {
        let _: MethodCard = call(&bus, cmd::CARD, of.clone()).await.unwrap();
        let _: Edge = call(&bus, cmd::EXPLAIN, edge.clone()).await.unwrap();
        world.lock().asked.len()
    };
    let first = ask().await;
    assert_eq!(ask().await, first, "kept for the same model");
    world.lock().order = vec!["large".into()];
    assert_eq!(ask().await, first + 2, "another model is asked anew");
    world.lock().order = vec![];
    assert_eq!(
        ask().await,
        first + 2,
        "with no model the last answers stay"
    );
}

#[tokio::test]
async fn a_model_request_goes_no_further_than_the_papers_allow() {
    for (open, to) in [(false, "local_only"), (true, "any")] {
        let d = tempfile::tempdir().unwrap();
        let world = Arc::new(Mutex::new(World::default()));
        world.lock().open = open;
        let bus = engine(Arc::clone(&world), d.path());
        let _: Vec<ProfileInfo> = call(&bus, cmd::PROFILE_LIBRARY, json!({})).await.unwrap();
        let of = json!({ "of": { "kind": "paper", "paper": BEM } });
        let _: MethodCard = call(&bus, cmd::CARD, of).await.unwrap();
        let g: Graph = call(&bus, cmd::GRAPH, json!({})).await.unwrap();
        let link = json!({ "id": g.edges[0].id });
        let _: Edge = call(&bus, cmd::EXPLAIN, link).await.unwrap();
        let went = world.lock().went.clone();
        assert!(went.len() >= 2, "{went:?}");
        assert!(went.iter().all(|s| s == to), "{went:?}");
    }
}

#[tokio::test]
async fn unproven_equations_are_left_out_and_a_later_proof_or_the_reader_s_word_is_taken_over() {
    let d = tempfile::tempdir().unwrap();
    let world = Arc::new(Mutex::new(World {
        equations: true,
        ..World::default()
    }));
    let (bus, connections) = engines(Arc::clone(&world), d.path());
    tokio::spawn(connections.prepare_ahead());
    tokio::task::yield_now().await;
    let info: ProfileInfo = call(&bus, cmd::PROFILE_PAPER, json!({ "paper": BEM }))
        .await
        .unwrap();
    assert_eq!((info.proven, info.left_out), (1, 1), "{info:?}");
    assert_eq!(world.lock().read.len(), 1, "they are read once");

    // The second one is proven later: the profile takes it without being made again.
    world.lock().mended = true;
    let file = paper_json(BEM, "a")["file"]["hash"].clone();
    bus.events().publish(
        "document.equation_checked",
        json!({ "file": file, "object": "p2-equation-1", "page": 2, "check": "sure" }),
        0,
    );
    let mut now = (0, 0);
    for _ in 0..150 {
        let map: LibraryMap = call(&bus, cmd::MAP, json!({ "papers": [BEM] }))
            .await
            .unwrap();
        now = (map.proven, map.left_out);
        if now == (2, 0) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert_eq!(now, (2, 0));
    assert_eq!(world.lock().read.len(), 1, "nothing was read again");

    // The person writes something else for it, and that is not proven: used, and counted apart,
    // without any model. Back at the app's own reading it is used no longer.
    world.lock().mended = false;
    let none = (1, 0, 0, 0, 1);
    for (edited, confirmed, counts) in [
        (true, false, (1, 0, 1, 0, 0)),
        (false, false, none),
        // The same with the app's own reading, once the person confirmed it.
        (false, true, (1, 0, 0, 1, 0)),
        (false, false, none),
    ] {
        world.lock().edited = edited;
        world.lock().confirmed = confirmed;
        bus.events().publish(
            "document.equation_checked",
            json!({ "file": file, "object": "p2-equation-1", "page": 2, "check": "compare", "by_hand": true }),
            0,
        );
        let there = until(async || {
            let map: LibraryMap = call(&bus, cmd::MAP, json!({ "papers": [BEM] }))
                .await
                .unwrap();
            let of = (map.proven, map.enhanced, map.edited);
            (of.0, of.1, of.2, map.confirmed, map.left_out) == counts
        });
        assert!(there.await, "{edited} {confirmed}");
    }
}

/// What was called on the bus while this long passed.
async fn called_in(bus: &Bus, ms: u64) -> Vec<String> {
    let mut sub = bus.events().subscribe("command.finished");
    let mut all = Vec::new();
    let end = tokio::time::Instant::now() + std::time::Duration::from_millis(ms);
    while let Ok(e) = tokio::time::timeout_at(end, sub.recv()).await {
        if let ep_bus::Recv::Event(e) = e {
            all.push(e.data["command"].as_str().unwrap_or_default().to_owned());
        }
    }
    all
}

#[tokio::test]
async fn a_burst_of_events_does_not_keep_the_work_ahead_busy_for_ever() {
    let d = tempfile::tempdir().unwrap();
    let (bus, connections) = engines(Arc::default(), d.path());
    reg(&bus, "knowledge.digest_status", |_| {
        Ok(serde_json::to_value(ep_knowledge_contract::DigestStatus::default()).unwrap())
    });
    tokio::spawn(connections.prepare_ahead());
    let _ = called_in(&bus, 200).await;
    // More than a listener keeps, at once: each of them is told that it missed some.
    for i in 0..5000 {
        bus.events().publish("x.tick", json!(i), 0);
    }
    let calls = called_in(&bus, 1000).await;
    assert!(calls.len() < 50, "{} calls", calls.len());
}

fn equations_model(fit: Option<&str>, keeps_meaning: bool, enhance: Option<bool>) -> Value {
    json!({ "model": "seer", "server": "A service", "here": false, "fit": fit,
            "keeps_meaning": keeps_meaning, "enhance": enhance })
}

/// One lock for both: two in one line would wait for each other.
fn sent_and_tried(world: &Mutex<World>) -> (usize, usize) {
    let w = world.lock();
    (w.sent.len(), w.trials)
}

async fn enhancing(bus: &Bus) -> Enhancing {
    call(bus, cmd::ENHANCING, json!(null)).await.unwrap()
}

/// A library of two papers with an equation left open in each, after the first round.
async fn enhanced(world: World) -> (Arc<Bus>, Arc<Mutex<World>>, tempfile::TempDir) {
    let d = tempfile::tempdir().unwrap();
    let world = Arc::new(Mutex::new(World {
        equations: true,
        open: true,
        ..world
    }));
    let (bus, connections) = engines(Arc::clone(&world), d.path());
    let _: Vec<ProfileInfo> = call(&bus, cmd::PROFILE_LIBRARY, json!({})).await.unwrap();
    tokio::spawn(connections.prepare_ahead());
    (bus, world, d)
}

#[tokio::test]
async fn nothing_is_sent_before_the_person_said_yes() {
    let (bus, world, _d) = enhanced(World {
        equations_model: Some(equations_model(None, false, None)),
        limit: 100_000,
        mends: true,
        ..World::default()
    })
    .await;
    assert!(until(async || enhancing(&bus).await.state == EnhanceState::Ask).await);
    let e = enhancing(&bus).await;
    assert_eq!((e.equations, e.papers, e.tokens), (2, 2, 22_400), "{e:?}");
    assert!(e.to_be_tried);
    assert_eq!(sent_and_tried(&world), (0, 0));

    // No: nothing is sent, and it is not asked again.
    world.lock().equations_model = Some(equations_model(None, false, Some(false)));
    bus.events()
        .publish("inference.models_changed", json!({}), 0);
    assert!(until(async || enhancing(&bus).await.state == EnhanceState::Off).await);
    assert_eq!(sent_and_tried(&world), (0, 0));

    // Yes: the model is tried first, then the equation is mended and the map takes it over.
    world.lock().equations_model = Some(equations_model(None, false, Some(true)));
    bus.events()
        .publish("inference.models_changed", json!({}), 0);
    assert!(until(async || enhancing(&bus).await.proven > 0).await);
    assert_eq!(world.lock().trials, 1);
    assert_eq!(world.lock().sent[0]["by_itself"], json!(true));
    let mut taken = false;
    for _ in 0..200 {
        let map: LibraryMap = call(&bus, cmd::MAP, json!({ "papers": [BEM] }))
            .await
            .unwrap();
        taken = (map.proven, map.left_out) == (2, 0);
        if taken {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(taken);
}

/// How the map counts the two equations of the BEM paper: proven, read by a model, left out.
async fn counted(bus: &Bus) -> (usize, usize, usize) {
    let map: LibraryMap = call(bus, cmd::MAP, json!({ "papers": [BEM] }))
        .await
        .unwrap();
    (map.proven, map.enhanced, map.left_out)
}

#[tokio::test]
async fn without_a_model_that_keeps_meaning_only_proven_equations_are_used() {
    // No model at all, and one that changed what an equation says in its trial.
    for model in [
        None,
        Some(equations_model(Some("mistakes"), false, Some(true))),
    ] {
        let (bus, world, _d) = enhanced(World {
            equations_model: model,
            limit: 100_000,
            ..World::default()
        })
        .await;
        tokio::time::sleep(std::time::Duration::from_secs(4)).await;
        assert_eq!(enhancing(&bus).await.state, EnhanceState::None);
        assert_eq!(sent_and_tried(&world), (0, 0));
        assert_eq!(counted(&bus).await, (1, 0, 1));
    }
}

#[tokio::test]
async fn what_a_model_that_keeps_meaning_looked_at_is_used_and_called_not_proven() {
    // Its small faults of style make it unfit for the list, not for the connections.
    let (bus, _world, _d) = enhanced(World {
        equations_model: Some(equations_model(Some("mistakes"), true, Some(true))),
        limit: 100_000,
        ..World::default()
    })
    .await;
    assert!(until(async || enhancing(&bus).await.done > 0).await);
    assert_eq!(enhancing(&bus).await.proven, 0);
    assert!(until(async || counted(&bus).await == (1, 1, 0)).await);
}

#[tokio::test]
async fn the_limit_of_a_paper_and_papers_kept_offline_hold() {
    // Room for one more equation only: 11,200 used means 22,400 after it.
    let (bus, world, _d) = enhanced(World {
        equations_model: Some(equations_model(Some("suitable"), true, Some(true))),
        limit: 20_000,
        ..World::default()
    })
    .await;
    assert!(until(async || enhancing(&bus).await.state == EnhanceState::Rests).await);
    assert_eq!(world.lock().sent.len(), 1);
    assert_eq!(enhancing(&bus).await.at_limit, 1);

    let (bus, world, _d) = enhanced(World {
        equations_model: Some(equations_model(Some("suitable"), true, Some(true))),
        limit: 100_000,
        ..World::default()
    })
    .await;
    world.lock().open = false;
    assert!(until(async || enhancing(&bus).await.state == EnhanceState::Rests).await);
    assert!(
        world.lock().sent.is_empty(),
        "papers kept offline send nothing"
    );
}

/// Wait until this holds, for two seconds at most.
async fn until(mut holds: impl AsyncFnMut() -> bool) -> bool {
    for _ in 0..750 {
        if holds().await {
            return true;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    false
}

async fn profiled(bus: &Bus) -> u64 {
    let s: Value = call(bus, cmd::STATUS, json!({})).await.unwrap();
    s["profiled"].as_u64().unwrap()
}

/// How the paper stands to a method named in it.
async fn usage(bus: &Bus, paper: &str, key: &str) -> Option<bool> {
    let g: Graph = call(bus, cmd::GRAPH, json!({})).await.unwrap();
    let uses: Vec<MethodUse> = call(bus, cmd::METHODS, json!({ "paper": paper }))
        .await
        .unwrap();
    let named = uses.iter().any(|u| u.node == format!("m:{key}"));
    let shared = g.edges.iter().flat_map(|e| &e.shared);
    named.then(|| shared.clone().any(|s| s.name == key && !s.unsure))
}

#[tokio::test]
async fn what_the_digest_read_of_the_methods_is_taken_without_a_question() {
    let d = tempfile::tempdir().unwrap();
    let world = Arc::new(Mutex::new(World::default()));
    let (bus, connections) = engines(Arc::clone(&world), d.path());
    let _: Vec<ProfileInfo> = call(&bus, cmd::PROFILE_LIBRARY, json!({})).await.unwrap();
    assert!(world.lock().asked.is_empty(), "profiling asks no model");
    assert_eq!(usage(&bus, BEM, "logarithmic kernel").await, None);

    // Its digest is there: a method it uses, one whose quote is not in the paper.
    let said = |name: &str, quote: &str| json!({ "name": name, "usage": "used", "quote": { "page": 2, "text": quote } });
    let digest = json!({ "version": 1, "paper": BEM, "pages": 9, "level": "full", "complete": true,
        "title": "t", "objects": [], "made_ms": 0, "sections": [
            { "id": "s1", "title": "1", "level": 1, "pages": [1, 9], "methods": [
                said("logarithmic kernel", "Laplace's equation has a logarithmic kernel."),
                said("panel clustering", "We use panel clustering."),
            ] },
        ] });
    reg(&bus, "knowledge.get_digest", move |i| {
        Ok(if i["paper"] == json!(BEM) {
            digest.clone()
        } else {
            Value::Null
        })
    });
    tokio::spawn(connections.prepare_ahead());
    tokio::task::yield_now().await;
    let read = json!({ "paper": BEM, "level": "full", "complete": true });
    bus.events().publish("knowledge.digested", read, 0);
    let there = until(async || usage(&bus, BEM, "logarithmic kernel").await.is_some()).await;
    assert!(there);
    assert_eq!(usage(&bus, BEM, "panel clustering").await, None);
    assert!(world.lock().asked.is_empty(), "still no question");
}

#[tokio::test]
async fn links_are_explained_ahead_by_a_server_only_and_once() {
    let d = tempfile::tempdir().unwrap();
    let world = Arc::new(Mutex::new(World {
        far: true,
        open: true,
        ..World::default()
    }));
    let bus = engine(Arc::clone(&world), d.path());
    let _: Vec<ProfileInfo> = call(&bus, cmd::PROFILE_LIBRARY, json!({})).await.unwrap();
    let explained = until(async || {
        let g: Graph = call(&bus, cmd::GRAPH, json!({})).await.unwrap();
        g.edges[0].explanation.is_some()
    })
    .await;
    assert!(explained, "nobody asked for it");
    let asked = world.lock().asked.len();
    let g: Graph = call(&bus, cmd::GRAPH, json!({})).await.unwrap();
    let _: Edge = call(&bus, cmd::EXPLAIN, json!({ "id": g.edges[0].id }))
        .await
        .unwrap();
    assert_eq!(world.lock().asked.len(), asked, "choosing it asks nothing");

    // Knowledge was told how much it takes. Without a yes nothing is sent, and a person who asks
    // for one gets it.
    assert!(world.lock().tokens.is_some_and(|n| n > 400));
    let other = tempfile::tempdir().unwrap();
    let world = Arc::new(Mutex::new(World {
        far: true,
        open: true,
        refused: true,
        ..World::default()
    }));
    let bus = engine(Arc::clone(&world), other.path());
    let _: Vec<ProfileInfo> = call(&bus, cmd::PROFILE_LIBRARY, json!({})).await.unwrap();
    assert!(until(async || world.lock().tokens.is_some()).await);
    let g: Graph = call(&bus, cmd::GRAPH, json!({})).await.unwrap();
    assert_eq!(g.edges[0].explanation, None);
    let e: Edge = call(&bus, cmd::EXPLAIN, json!({ "id": g.edges[0].id }))
        .await
        .unwrap();
    assert!(e.explanation.is_some());

    // On this computer nothing is explained before it is asked for.
    let world = Arc::new(Mutex::new(World::default()));
    let bus = engine(Arc::clone(&world), d.path());
    let _: Vec<ProfileInfo> = call(&bus, cmd::PROFILE_LIBRARY, json!({})).await.unwrap();
    let asked = world.lock().asked.len();
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert_eq!(world.lock().asked.len(), asked);
}

#[tokio::test]
async fn papers_are_prepared_for_the_map_while_they_are_read() {
    let d = tempfile::tempdir().unwrap();
    let world = Arc::new(Mutex::new(World {
        far: true,
        open: true,
        ..World::default()
    }));
    let (bus, connections) = engines(Arc::clone(&world), d.path());
    tokio::spawn(connections.prepare_ahead());
    tokio::task::yield_now().await;
    let reading = |papers: &[&str], more: Value| {
        let mut s = json!({ "running": true, "full": true, "done": 0, "total": 2,
            "at_work": papers.iter().map(|p| json!({ "paper": p, "title": "t", "section": 1, "sections": 9 })).collect::<Vec<_>>() });
        s.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        bus.events().publish("knowledge.digesting", s, 0);
    };

    // A server reads it: it is prepared at the same time.
    reading(&[BEM], json!({}));
    assert!(until(async || profiled(&bus).await == 1).await);

    // The local model reads the next one: nothing until it is read.
    world.lock().far = false;
    reading(&[HEAT], json!({}));
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    assert_eq!(profiled(&bus).await, 1);
    // Paused: the papers left are not prepared either.
    reading(
        &[],
        json!({ "running": false, "full": false, "stopped": true }),
    );
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    assert_eq!(profiled(&bus).await, 1);
    bus.events().publish(
        "knowledge.digested",
        json!({ "paper": HEAT, "level": "full" }),
        0,
    );
    assert!(until(async || profiled(&bus).await == 2).await);
    let linked = until(async || {
        let g: Graph = call(&bus, cmd::GRAPH, json!({})).await.unwrap();
        g.edges.len() == 1
    })
    .await;
    assert!(linked, "the links are there before the map is opened");
}

/// The app at work on papers whose text may leave this computer, sources allowed.
fn allowed() -> World {
    World {
        network: true,
        open: true,
        model: Some("embedder".to_owned()),
        ..World::default()
    }
}

/// The walk kept for a paper, asking nothing.
async fn walk_kept(bus: &Bus, paper: &str) -> Option<Discovery> {
    call(
        bus,
        cmd::DISCOVER,
        json!({ "paper": paper, "levels": 1, "per_work": 10, "kept_only": true }),
    )
    .await
    .ok()
}

async fn walks_kept(bus: &Bus) -> usize {
    let mut kept = 0;
    for n in 0..5 {
        kept += usize::from(walk_kept(bus, &five(n)).await.is_some());
    }
    kept
}

/// Requests to sources so far.
fn sent(world: &Mutex<World>) -> usize {
    let w = world.lock();
    w.searched + w.matches + w.resolved.len()
}

async fn profile(bus: &Bus, paper: &str) {
    let _: ProfileInfo = call(bus, cmd::PROFILE_PAPER, json!({ "paper": paper }))
        .await
        .unwrap();
}

#[tokio::test]
async fn a_walk_is_ready_before_it_is_asked() {
    let d = tempfile::tempdir().unwrap();
    let world = Arc::new(Mutex::new(allowed()));
    let (bus, connections) = engines(Arc::clone(&world), d.path());
    tokio::spawn(connections.prepare_ahead());
    tokio::task::yield_now().await;
    profile(&bus, BEM).await;
    assert!(until(async || walk_kept(&bus, BEM).await.is_some()).await);
    // What links them is read right after the walk.
    let meanings = world.lock().meanings;
    assert!(until(async || world.lock().meanings > meanings || meanings > 1).await);
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;

    let (asked, links) = (sent(&world), world.lock().meanings);
    let found: Discovery = call(
        &bus,
        cmd::DISCOVER,
        json!({ "paper": BEM, "levels": 1, "per_work": 10 }),
    )
    .await
    .unwrap();
    assert!(found.works.len() > 1);
    let _: LinkTopics = call(
        &bus,
        cmd::DISCOVER_LINKS,
        json!({ "paper": BEM, "levels": 1, "per_work": 10 }),
    )
    .await
    .unwrap();
    assert_eq!(sent(&world), asked, "opening it asks nothing");
    assert_eq!(world.lock().meanings, links, "its links are kept with it");
}

#[tokio::test]
async fn nothing_is_sent_without_permission() {
    for (network, open) in [(false, true), (true, false)] {
        let d = tempfile::tempdir().unwrap();
        let world = Arc::new(Mutex::new(World {
            network,
            open,
            ..allowed()
        }));
        let (bus, connections) = engines(Arc::clone(&world), d.path());
        tokio::spawn(connections.prepare_ahead());
        tokio::task::yield_now().await;
        profile(&bus, BEM).await;
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        assert_eq!(sent(&world), 0, "network {network}, open {open}");

        // Allowed later: it goes on by itself.
        {
            let mut w = world.lock();
            w.network = true;
            w.open = true;
        }
        bus.events()
            .publish("knowledge.network_changed", json!({ "allowed": true }), 0);
        assert!(until(async || walk_kept(&bus, BEM).await.is_some()).await);
    }
}

#[tokio::test]
async fn opening_joins_the_running_walk() {
    let d = tempfile::tempdir().unwrap();
    let world = Arc::new(Mutex::new(World {
        entries: 40,
        slow: true,
        ..allowed()
    }));
    let (bus, connections) = engines(Arc::clone(&world), d.path());
    tokio::spawn(connections.prepare_ahead());
    tokio::task::yield_now().await;
    profile(&bus, BEM).await;
    assert!(until(async || world.lock().resolved.len() > 4).await);
    let mut sub = bus.events().subscribe("connections.discovering");
    let found: Discovery = call(
        &bus,
        cmd::DISCOVER,
        json!({ "paper": BEM, "levels": 1, "per_work": 10 }),
    )
    .await
    .unwrap();
    assert_eq!(found.bibliography, 40);
    assert_eq!(world.lock().matches, 1, "one walk");
    assert_eq!(world.lock().resolved.len(), 40, "each entry once");
    let events = told(&mut sub);
    assert!(
        events
            .iter()
            .any(|e| e["paper"] == json!(BEM) && e["found"][0].is_object()),
        "its works are seen as they come"
    );
}

#[tokio::test]
async fn a_restart_goes_on_where_it_stopped() {
    let d = tempfile::tempdir().unwrap();
    let tables = Arc::new(MemoryTables::default());
    let world = Arc::new(Mutex::new(World {
        five: true,
        hangs_from: Some(3),
        ..allowed()
    }));
    let (bus, connections) = engines_over(Arc::clone(&world), d.path(), Arc::clone(&tables));
    let _: Vec<ProfileInfo> = call(&bus, cmd::PROFILE_LIBRARY, json!({})).await.unwrap();
    let running = tokio::spawn(Arc::clone(&connections).prepare_ahead());
    assert!(until(async || world.lock().searched == 3).await);
    assert_eq!(walks_kept(&bus).await, 2);
    // The app is closed in the middle of the third, and started again.
    running.abort();
    drop((bus, connections));

    let world = Arc::new(Mutex::new(World {
        five: true,
        ..allowed()
    }));
    let (bus, connections) = engines_over(Arc::clone(&world), d.path(), tables);
    tokio::spawn(connections.prepare_ahead());
    assert!(until(async || walks_kept(&bus).await == 5).await);
    assert_eq!(world.lock().searched, 3, "the two that were made are kept");
}

#[tokio::test]
async fn a_few_failures_end_the_run() {
    let d = tempfile::tempdir().unwrap();
    let world = Arc::new(Mutex::new(World {
        five: true,
        dead: true,
        ..allowed()
    }));
    let (bus, connections) = engines(Arc::clone(&world), d.path());
    let _: Vec<ProfileInfo> = call(&bus, cmd::PROFILE_LIBRARY, json!({})).await.unwrap();
    tokio::spawn(connections.prepare_ahead());
    assert!(until(async || world.lock().searched == 3).await);
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    bus.events().publish("connections.changed", json!({}), 0);
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert_eq!(world.lock().searched, 3, "three papers, and no more");
    assert_eq!(walks_kept(&bus).await, 0, "nothing poor is kept");
    // The person can still ask.
    world.lock().dead = false;
    let found: Discovery = call(
        &bus,
        cmd::DISCOVER,
        json!({ "paper": five(0), "levels": 1, "per_work": 10 }),
    )
    .await
    .unwrap();
    assert!(found.works.len() > 1);
}

#[tokio::test]
async fn a_low_battery_waits() {
    let d = tempfile::tempdir().unwrap();
    let world = Arc::new(Mutex::new(allowed()));
    let (bus, connections) = engines(Arc::clone(&world), d.path());
    let machine = Arc::new(ep_os::fake::FakeMachine::default());
    *machine.battery.lock() = Some(true);
    connections.use_machine(machine.clone());
    profile(&bus, BEM).await;
    tokio::spawn(connections.prepare_ahead());
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let asked = world.lock().settings;
    // Longer than one pause: only the battery is looked at, no engine is asked.
    tokio::time::sleep(std::time::Duration::from_millis(3500)).await;
    assert_eq!(world.lock().settings, asked);
    assert_eq!(sent(&world), 0);
    *machine.battery.lock() = Some(false);
    assert!(until(async || walk_kept(&bus, BEM).await.is_some()).await);
}

#[tokio::test]
async fn papers_read_earlier_are_prepared_when_a_round_of_reading_ends() {
    let d = tempfile::tempdir().unwrap();
    let (bus, connections) = engines(Arc::new(Mutex::new(World::default())), d.path());
    tokio::spawn(connections.prepare_ahead());
    tokio::task::yield_now().await;
    for running in [true, false] {
        bus.events().publish(
            "knowledge.digesting",
            json!({ "running": running, "full": running, "done": 2, "total": 2 }),
            0,
        );
    }
    assert!(until(async || profiled(&bus).await == 2).await);
}

/// A pack of one page for each title, each with one paragraph; `version` is its version.
fn built_pack(dir: &std::path::Path, id: &str, version: &str, titles: &[&str]) -> String {
    use ep_connections::contract::pack::{PackManifest, PackPage, PackParagraph};
    let manifest: PackManifest = serde_json::from_value(json!({
        "format": 1, "id": id, "name": id, "version": version, "scope": "", "pages": 0,
        "paragraphs": 0, "formulas": 0, "links": 0, "built_at": "", "source": "", "embedder": "m",
        "dims": 2, "signature_table": 1, "licence": "", "attribution": "", "files": {}
    }))
    .unwrap();
    let content = ep_connections_adapter_pack::PackContent {
        pages: titles
            .iter()
            .map(|t| {
                serde_json::from_value::<PackPage>(json!({ "title": t, "page_id": 1, "revision": 1,
                    "url": "https://example.org", "wikidata": null, "sections": [], "redirects": [],
                    "aliases": [], "reason": "" }))
                .unwrap()
            })
            .collect(),
        paragraphs: (0..titles.len())
            .map(|p| PackParagraph {
                page: u32::try_from(p).unwrap(),
                section: 0,
                order: 0,
                text: titles[p].to_owned(),
            })
            .collect(),
        vectors: titles.iter().flat_map(|_| [1.0, 0.5]).collect(),
        ..Default::default()
    };
    let folder = dir.join(format!("{id}-{version}-{}", titles.concat()));
    ep_connections_adapter_pack::write(&folder, manifest, &content).unwrap();
    folder.to_str().unwrap().to_owned()
}

/// A profile with one method paragraph and its vector.
fn near_profile(made_ms: i64) -> ep_connections::contract::profile::Profile {
    serde_json::from_value(json!({
        "paper": BEM, "version": 1, "made_ms": made_ms, "embedder": "m", "vectors": [[1.0, 0.0]],
        "paragraphs": [{ "n": 4, "role": "method", "section": "Method", "pages": [2, 2], "text": "t" }],
        "equations": [], "mentions": [], "terms": [], "sources": []
    }))
    .unwrap()
}

struct Panel {
    bus: Arc<Bus>,
    engine: Arc<Connections>,
    tables: Arc<MemoryTables>,
    dir: tempfile::TempDir,
}

impl Panel {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let tables = Arc::new(MemoryTables::default());
        tables.put_profile_data(&near_profile(1)).unwrap();
        let (bus, engine) = Self::started(&tables, dir.path());
        Self {
            bus,
            engine,
            tables,
            dir,
        }
    }
    fn started(tables: &Arc<MemoryTables>, dir: &std::path::Path) -> (Arc<Bus>, Arc<Connections>) {
        let bus = Arc::new(Bus::default());
        let packs = Arc::new(Library::new(dir.join("packs")));
        let engine = Connections::new(Arc::clone(tables) as Arc<dyn Tables>, packs);
        engine.register(&bus).unwrap();
        (bus, engine)
    }
    async fn install(&self, id: &str, version: &str, titles: &[&str]) {
        let folder = built_pack(self.dir.path(), id, version, titles);
        call::<Value>(&self.bus, cmd::PACK_INSTALL, json!({ "folder": folder }))
            .await
            .unwrap();
    }
    /// The panel is opened: the pages it shows, and how many packs were searched for them.
    async fn open(&self) -> (Vec<String>, usize) {
        let before = self.engine.packs_searched();
        let near: Vec<PackNear> = call(&self.bus, cmd::PACK_NEAR, json!({ "paper": BEM }))
            .await
            .unwrap();
        let mut titles: Vec<String> = near.into_iter().map(|n| n.title).collect();
        titles.sort();
        (titles, self.engine.packs_searched() - before)
    }
}

#[tokio::test]
async fn the_panel_opened_again_searches_nothing() {
    let mut p = Panel::new();
    p.install("one", "1", &["A", "B"]).await;
    let first = p.open().await;
    assert_eq!(first, (vec!["A".to_owned(), "B".into()], 1));
    assert_eq!(p.open().await, (first.0.clone(), 0));
    // Two that ask at the same time share one search; and what is kept outlives the app.
    p.tables.put_profile_data(&near_profile(2)).unwrap();
    let (a, b) = tokio::join!(p.open(), p.open());
    assert_eq!((&a.0, &b.0), (&first.0, &first.0));
    assert_eq!(
        p.engine.packs_searched(),
        2,
        "the paper was read anew: once"
    );
    (p.bus, p.engine) = Panel::started(&p.tables, p.dir.path());
    assert_eq!(p.open().await, (first.0, 0));
}

#[tokio::test]
async fn a_new_pack_is_searched() {
    let p = Panel::new();
    p.install("one", "1", &["A"]).await;
    assert_eq!(p.open().await, (vec!["A".into()], 1));
    p.install("two", "1", &["B"]).await;
    let both = vec!["A".to_owned(), "B".into()];
    assert_eq!(p.open().await, (both, 1), "only the new one");
    // Replaced, by a newer one and by another of the same version.
    p.install("two", "2", &["C"]).await;
    assert_eq!(p.open().await, (vec!["A".into(), "C".into()], 1));
    p.install("two", "2", &["D"]).await;
    assert_eq!(p.open().await, (vec!["A".into(), "D".into()], 1));
    // Removed: nothing of it is left, and nothing is searched.
    let mut remove = Envelope::new(cmd::PACK_REMOVE, json!({ "id": "two" }));
    if let Err(CommandError::NeedsApproval { rule, .. }) = p.bus.call(remove.clone()).await {
        remove = Envelope::new(cmd::PACK_REMOVE, json!({ "id": "two" }));
        remove.approved.insert(rule);
        p.bus.call(remove).await.unwrap();
    }
    assert_eq!(p.open().await, (vec!["A".into()], 0));
}
