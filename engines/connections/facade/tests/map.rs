//! The library map and what it is made from (docs/design/faster-map-2026-12-24.md): the links of a
//! made-up library are the ones they were, a map is made once and again after each change, and
//! vectors that are there are taken.
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)] // tests stop loudly

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ep_bus::{Bus, CommandError, Envelope, Permission, Spec, Stability};
use ep_connections::Connections;
use ep_connections::contract::pack::PackPage;
use ep_connections::contract::profile::{
    PaperText, ParagraphRole, Profile, TextFormula, TextMarker, TextParagraph, TextReference,
};
use ep_connections::contract::work::LibraryMap;
use ep_connections::contract::{Edge, Graph, PackInfo, PaperId};
use ep_connections_core::fake::MemoryTables;
use ep_connections_core::ports::{PackShelf, PortError, PortResult, Tables};
use ep_connections_core::profile::{self, KnownNames, paper};
use parking_lot::Mutex;
use serde_json::{Value, json};

/// Numbers that look thrown and are the same on every computer.
struct Dice(u64);

impl Dice {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(self.0 >> 33).unwrap() % below
    }

    fn of<'a>(&mut self, list: &[&'a str]) -> &'a str {
        list[self.next(list.len())]
    }
}

/// A field: its methods, its equations (LaTeX), the names of its equations, and its words.
struct Field {
    methods: &'static [&'static str],
    equations: &'static [&'static str],
    named: &'static [&'static str],
    words: &'static [&'static str],
}

const FIELDS: &[Field] = &[
    Field {
        methods: &[
            "finite element method",
            "boundary element method",
            "discontinuous Galerkin method",
            "Galerkin method",
        ],
        equations: &[
            r"\nabla^2 u = 0",
            r"-\nabla^2 u = f",
            r"\nabla^2 u + k^2 u = 0",
        ],
        named: &[
            "Laplace's equation",
            "Poisson equation",
            "Helmholtz equation",
        ],
        words: &[
            "thermal plate",
            "potential field",
            "mesh refinement",
            "boundary layer",
            "curved domain",
        ],
    },
    Field {
        methods: &[
            "large eddy simulation",
            "proper orthogonal decomposition",
            "dynamic mode decomposition",
            "principal component analysis",
        ],
        equations: &[
            r"\frac{\partial u}{\partial t} + u \cdot \nabla u = -\nabla p + \nu \nabla^2 u",
            r"\frac{\partial u}{\partial t} + u \frac{\partial u}{\partial x} = \nu \frac{\partial^2 u}{\partial x^2}",
        ],
        named: &[
            "Navier-Stokes equations",
            "Burgers' equation",
            "Euler equations",
        ],
        words: &[
            "turbulent wake",
            "vortex shedding",
            "coherent structure",
            "channel flow",
            "energy spectrum",
        ],
    },
    Field {
        methods: &[
            "Kalman filter",
            "ensemble Kalman filter",
            "particle filter",
            "Gaussian process regression",
        ],
        equations: &[
            r"\frac{\partial u}{\partial t} = \alpha \nabla^2 u",
            r"\frac{\partial^2 u}{\partial t^2} = c^2 \nabla^2 u",
        ],
        named: &["heat equation", "wave equation", "Fokker-Planck equation"],
        words: &[
            "sensor network",
            "state estimate",
            "noise covariance",
            "weather station",
            "sampling error",
        ],
    },
    Field {
        methods: &[
            "physics-informed neural network",
            "Fourier neural operator",
            "gradient descent",
            "Monte Carlo method",
        ],
        equations: &[
            r"\frac{\partial u}{\partial t} = D \frac{\partial^2 u}{\partial x^2} + u (1 - u)",
            r"i \frac{\partial \psi}{\partial t} = -\frac{1}{2} \nabla^2 \psi + V \psi",
        ],
        named: &[
            "Schrödinger equation",
            "Allen-Cahn equation",
            "advection equation",
        ],
        words: &[
            "residual loss",
            "hidden layer",
            "learned surrogate",
            "random feature",
            "latent space",
        ],
    },
];

const TOLD: &[&str] = &[
    "Proper orthogonal decomposition, also known as principal component analysis, orders the modes by energy.",
    "The Galerkin method is a special case of the method of weighted residuals method.",
    "Kriging, also called Gaussian process regression, gives a mean and a variance.",
    "The ensemble Kalman filter is a variant of the Kalman filter for large states.",
];

const ROLES: &[(ParagraphRole, &str)] = &[
    (ParagraphRole::Abstract, "Abstract"),
    (ParagraphRole::Introduction, "Introduction"),
    (ParagraphRole::Background, "Related work"),
    (ParagraphRole::Method, "Method"),
    (ParagraphRole::Method, "Formulation"),
    (ParagraphRole::Results, "Results"),
    (ParagraphRole::Discussion, "Discussion"),
    (ParagraphRole::Conclusion, "Conclusion"),
];

fn sentence(dice: &mut Dice, own: &Field, other: &Field) -> String {
    let (m, w, v, e) = (
        dice.of(own.methods),
        dice.of(own.words),
        dice.of(own.words),
        dice.of(own.named),
    );
    match dice.next(9) {
        0 => format!("We apply the {m} to the {w} of a {v}."),
        1 => format!("The {e} describes the {w} near the {v}."),
        2 => format!(
            "The {w} was compared with the {v} at {} points.",
            dice.next(90)
        ),
        3 => format!(
            "Unlike the {}, the {m} keeps the {w} stable.",
            dice.of(other.methods)
        ),
        4 => format!(
            "Results show that the {w} follows the {v} [{}].",
            1 + dice.next(6)
        ),
        5 => format!("The {m}s solve the {e} for the {w}."),
        6 => format!("A {w} and a {v} change with the {}.", dice.of(other.words)),
        7 => dice.of(TOLD).to_owned(),
        _ => format!("In this study the {v} is given by the {m} and the {w}."),
    }
}

/// A paper of a made-up library; the same number gives the same paper. `size` paragraphs.
fn made_up(n: u128, size: u32) -> PaperText {
    let mut d = Dice(u64::try_from(n).unwrap() * 7919 + 17);
    let own = &FIELDS[usize::try_from(n).unwrap() % FIELDS.len()];
    let other = &FIELDS[d.next(FIELDS.len())];
    let title = format!(
        "{} for the {} of a {}",
        d.of(own.methods),
        d.of(own.words),
        d.of(own.words)
    );
    let paragraphs = (0..size)
        .map(|i| {
            let at = usize::try_from(i).unwrap() * ROLES.len() / usize::try_from(size).unwrap();
            let mut text = String::new();
            for _ in 0..4 + d.next(4) {
                let _ = write!(text, "{} ", sentence(&mut d, own, other));
            }
            TextParagraph {
                n: i,
                role: ROLES[at].0,
                section: ROLES[at].1.to_owned(),
                pages: [1 + i / 5, 1 + i / 5],
                text: text.trim().to_owned(),
            }
        })
        .collect();
    let reference = |index: u32, k: usize| TextReference {
        index,
        text: format!("Reference {k}"),
        title: Some(format!("A made up work number {k} on something")),
        ..TextReference::default()
    };
    PaperText {
        paper: paper(n),
        title: Some(title),
        doi: None,
        paragraphs,
        formulas: (0..2 + d.next(3))
            .map(|i| TextFormula {
                page: 1 + u32::try_from(i).unwrap(),
                latex: d.of(own.equations).to_owned(),
                enhanced: false,
                edited: false,
                confirmed: false,
            })
            .collect(),
        markers: (1..6)
            .map(|i| TextMarker {
                page: 1 + i,
                text: format!("[{i}]"),
                entries: vec![i - 1],
            })
            .collect(),
        references: (0..6).map(|i| reference(i, d.next(60))).collect(),
        meanings: vec![("POD".into(), "proper orthogonal decomposition".into())],
    }
}

/// A made-up vector of a text, unit length: texts with the same words lie near each other.
fn vector(text: &str) -> Vec<f32> {
    let mut v = vec![0.0_f32; 384];
    for w in text.split_whitespace() {
        let h = w.bytes().fold(5381_usize, |h, b| {
            h.wrapping_mul(33).wrapping_add(usize::from(b))
        });
        v[h % 384] += 1.0;
        v[(h / 384) % 384] -= 0.5;
    }
    let long = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6);
    v.iter().map(|x| x / long).collect()
}

fn profile_of(n: u128, size: u32) -> Profile {
    let mut p = profile::profile(&made_up(n, size), &KnownNames::default(), 0);
    p.vectors = p
        .paragraphs
        .iter()
        // The model refuses one paragraph here and there.
        .map(|x| {
            if x.n % 11 == 7 {
                Vec::new()
            } else {
                vector(&x.text)
            }
        })
        .collect();
    p.embedder = Some("made-up".into());
    p
}

/// A shelf that holds one pack of made-up pages, or none.
struct Shelf(Mutex<Vec<PackPage>>);

/// `n` pages: the methods of the fields under two names each, then names of two to nine words.
fn pages(n: usize) -> Vec<PackPage> {
    let mut d = Dice(5);
    let known = FIELDS.iter().flat_map(|f| f.methods).map(|m| {
        let short: String = m.split(' ').filter_map(|w| w.chars().next()).collect();
        (
            format!("The {m}"),
            vec![format!("{m} ({short})"), m.replace(' ', "-")],
        )
    });
    let made = std::iter::repeat_with(|| {
        let mut words: Vec<&str> = Vec::new();
        for _ in 0..=d.next(4) {
            let own = &FIELDS[d.next(FIELDS.len())];
            words.push(d.of(own.words));
        }
        words.push(["method", "algorithm", "filter"][d.next(3)]);
        (words.join(" "), Vec::new())
    });
    known
        .chain(made)
        .take(n)
        .enumerate()
        .map(|(i, (title, redirects))| PackPage {
            title,
            page_id: u64::try_from(i).unwrap(),
            revision: 1,
            url: String::new(),
            wikidata: None,
            sections: Vec::new(),
            redirects,
            aliases: Vec::new(),
            reason: "class: numerical method".into(),
        })
        .collect()
}

impl Shelf {
    fn of(n: usize) -> Arc<Self> {
        Arc::new(Self(Mutex::new(pages(n))))
    }

    fn info(&self) -> PackInfo {
        PackInfo {
            id: "made-up".into(),
            name: "Made up".into(),
            version: "1".into(),
            pages: u64::try_from(self.0.lock().len()).unwrap(),
            paragraphs: 0,
            bytes: 1,
        }
    }
}

impl PackShelf for Shelf {
    fn packs(&self) -> PortResult<Vec<PackInfo>> {
        Ok(if self.0.lock().is_empty() {
            Vec::new()
        } else {
            vec![self.info()]
        })
    }

    fn pages(&self, _id: &str) -> PortResult<Vec<PackPage>> {
        Ok(self.0.lock().clone())
    }

    /// The folder is a number of pages.
    fn install(&self, folder: &str) -> PortResult<PackInfo> {
        *self.0.lock() = pages(folder.parse().map_err(|_| PortError("no pack".into()))?);
        Ok(self.info())
    }

    fn remove(&self, _id: &str) -> PortResult<()> {
        self.0.lock().clear();
        Ok(())
    }
}

/// What a service was asked about groups, and how it stands.
#[derive(Default)]
struct Service {
    far: bool,
    refused: bool,
    reading: bool,
    /// A paper kept offline.
    offline: Option<PaperId>,
    /// The questions, with how far each might go.
    asked: Vec<(String, Value)>,
    tokens: Vec<u64>,
}

/// What the fake engines around it answer, and what they were asked.
#[derive(Default)]
struct World {
    papers: Vec<PaperId>,
    /// The folder of the open library.
    folder: String,
    /// The embedding model.
    embedder: Option<String>,
    /// The vectors Knowledge has, and the model that made them.
    there: (Option<String>, HashMap<String, Vec<f32>>),
    /// The texts Inference was asked to embed.
    embedded: Vec<String>,
    /// What the abbreviation "MM" stands for in every paper; none: Knowledge cannot tell.
    meaning: Option<String>,
    /// That is only a guess from the words around it.
    guessed: bool,
    /// The service for language models.
    service: Service,
    /// Happens at this many more lists of the library.
    meanwhile: Option<(usize, Meanwhile)>,
}

type Meanwhile = Box<dyn FnOnce(&mut World) + Send>;

/// Paragraphs of a paper the fake engines give.
const SIZE: u32 = 8;

fn number(paper: &Value) -> u128 {
    let id = paper.as_str().unwrap().replace('-', "");
    u128::from_str_radix(&id, 16).unwrap()
}

/// The paragraphs of a paper as Knowledge gives them.
fn passages(paper: &Value) -> Value {
    let text = made_up(number(paper), SIZE);
    let all = text.paragraphs.iter().map(|x| {
        json!({ "id": format!("{}/{}", paper.as_str().unwrap(), x.n), "paper": paper, "n": x.n,
            "section": "s", "section_title": x.section, "role": "method", "kind": "text",
            "pages": x.pages, "text": x.text, "quads": [] })
    });
    json!(all.collect::<Vec<_>>())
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

fn paper_json(id: PaperId) -> Value {
    json!({ "added_ms": 0, "air_gapped": false, "authors": [], "doi": null, "external": [],
        "file": { "hash": "7bd2fecb5c47bb46cdb16f962579ea18da8481e6290f7d20773178104b081c4a", "media_type": "application/pdf", "size": 1 },
        "id": id, "metadata_source": null, "opened_ms": null, "original_name": "x.pdf", "original_path": null,
        "pages": 1, "source_url": null, "tags": [], "title": format!("Paper {id}") })
}

/// The engine over these tables, on a bus with the other engines made up.
fn engine(
    world: &Arc<Mutex<World>>,
    tables: Arc<dyn Tables>,
    packs: Arc<Shelf>,
) -> (Arc<Bus>, Arc<Connections>) {
    on_a_bus(world, Connections::new(tables, packs))
}

fn on_a_bus(world: &Arc<Mutex<World>>, engine: Arc<Connections>) -> (Arc<Bus>, Arc<Connections>) {
    let bus = Arc::new(Bus::default());
    let w = Arc::clone(world);
    reg(&bus, "workspace.list_papers", move |_| {
        let mut w = w.lock();
        match w.meanwhile.take() {
            Some((1, happens)) => happens(&mut w),
            Some((n, happens)) => w.meanwhile = Some((n - 1, happens)),
            None => {}
        }
        Ok(json!(
            w.papers.iter().map(|p| paper_json(*p)).collect::<Vec<_>>()
        ))
    });
    let w = Arc::clone(world);
    reg(&bus, "workspace.current", move |_| {
        Ok(
            json!({ "id": paper(99), "name": "Library", "kind": "library",
            "folder": w.lock().folder, "format": 1, "created_ms": 0, "papers": 0 }),
        )
    });
    reg(&bus, "workspace.get_paper", |i| {
        Ok(paper_json(serde_json::from_value(i["id"].clone()).unwrap()))
    });
    reg(&bus, "knowledge.index_paper", |_| Ok(json!({})));
    reg(&bus, "knowledge.passages", |i| Ok(passages(&i["paper"])));
    let w = Arc::clone(world);
    reg(&bus, "knowledge.passage_vectors", move |_| {
        let w = w.lock();
        let of = |(text, vector): (&String, &Vec<f32>)| json!({ "text": text, "vector": vector });
        let vectors: Vec<Value> = w.there.1.iter().map(of).collect();
        Ok(json!({ "model": w.there.0, "vectors": vectors }))
    });
    let w = Arc::clone(world);
    reg(&bus, "knowledge.meanings", move |_| {
        let (long, from) = {
            let w = w.lock();
            (w.meaning.clone(), if w.guessed { "cues" } else { "person" })
        };
        let long = long.ok_or_else(|| CommandError::failed("not_indexed", "none"))?;
        Ok(json!([{ "short": "MM", "long": long, "from": from, "page": 1 }]))
    });
    let w = Arc::clone(world);
    reg(&bus, "inference.embedder", move |_| {
        Ok(w.lock()
            .embedder
            .clone()
            .map_or(Value::Null, |m| json!({ "model": m })))
    });
    let w = Arc::clone(world);
    reg(&bus, "inference.embed", move |i| {
        let mut w = w.lock();
        let texts: Vec<String> = serde_json::from_value(i["texts"].clone()).unwrap();
        let vectors: Vec<Vec<f32>> = texts.iter().map(|t| vector(t)).collect();
        w.embedded.extend(texts);
        let model = w.embedder.clone();
        let model = model.ok_or_else(|| CommandError::failed("no_embedding_model", "none"))?;
        Ok(json!({ "model": model, "dims": 384, "vectors": vectors }))
    });
    reg(&bus, "inference.models", |_| {
        Ok(
            json!({ "models": [], "folders": [], "order": ["replay"], "own_order": false,
            "keep_ready": false, "runtime": { "backend": "cpu" }, "runs": "local" }),
        )
    });
    language_models(&bus, world);
    engine.register(&bus).unwrap();
    (bus, engine)
}

/// The language models, and what Knowledge says about asking them.
fn language_models(bus: &Bus, world: &Arc<Mutex<World>>) {
    let w = Arc::clone(world);
    reg(bus, "knowledge.sensitivity", move |i| {
        let s = &w.lock().service;
        let here = s.offline.is_some_and(|p| {
            let papers = i["papers"].as_array().unwrap();
            papers.contains(&json!(p))
        });
        Ok(json!({ "local_only": !s.far || here }))
    });
    let w = Arc::clone(world);
    reg(bus, "inference.at_once", move |i| {
        let far = w.lock().service.far && i["sensitivity"] == json!("any");
        Ok(json!({ "most": if far { 60 } else { 1 } }))
    });
    let w = Arc::clone(world);
    reg(bus, "knowledge.digest_status", move |_| {
        let status = ep_knowledge_contract::DigestStatus {
            running: w.lock().service.reading,
            ..Default::default()
        };
        Ok(serde_json::to_value(status).unwrap())
    });
    let w = Arc::clone(world);
    reg(bus, "knowledge.may_read", move |i| {
        let s = &mut w.lock().service;
        s.tokens.push(i["tokens"].as_u64().unwrap());
        Ok(json!(!s.refused))
    });
    let w = Arc::clone(world);
    reg(bus, "inference.complete", move |i| {
        let data = i["data"].as_str().unwrap().to_owned();
        let content = if data.starts_with("[paper 1]") {
            let question = format!("{}\n{data}", i["messages"]);
            let s = &mut w.lock().service;
            s.asked.push((question, i["sensitivity"].clone()));
            let title = data
                .lines()
                .next()
                .unwrap()
                .trim_start_matches("[paper 1] ");
            json!({ "name": title.split(" for ").next(), "about": format!("{title}.") })
        } else {
            json!({ "explanation": "Both papers use the same method for the same problem.",
                "quotes": [1, 2], "shown": true })
        };
        Ok(
            json!({ "content": content.to_string(), "model": "replay", "route_reason": "replay",
            "usage": { "prompt_tokens": 1, "completion_tokens": 1, "first_token_ms": 1, "total_ms": 1 } }),
        )
    });
}

async fn call<T: serde::de::DeserializeOwned>(bus: &Bus, name: &str, input: Value) -> T {
    let mut asked = bus.call(Envelope::new(name, input.clone())).await;
    // The person agrees to what needs a yes.
    if let Err(CommandError::NeedsApproval { rule, .. }) = asked {
        let mut agreed = Envelope::new(name, input);
        agreed.approved.insert(rule);
        asked = bus.call(agreed).await;
    }
    let v = asked.unwrap();
    serde_json::from_value(v).expect("output matches the contract")
}

/// A library of `n` made-up papers, profiled.
fn library(n: u128, size: u32) -> (Arc<Mutex<World>>, Arc<MemoryTables>) {
    let tables = Arc::new(MemoryTables::default());
    let papers = (1..=n)
        .map(|i| {
            tables.put_profile_data(&profile_of(i, size)).unwrap();
            paper(i)
        })
        .collect();
    let world = World {
        papers,
        ..World::default()
    };
    (Arc::new(Mutex::new(world)), tables)
}

fn golden(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../fixtures/golden/connections")
        .join(name)
}

/// A link in one line: what a person sees of it, and a hash of its quotes.
fn line(e: &Edge) -> String {
    let short = |p: PaperId| p.to_string().trim_start_matches(['0', '-']).to_owned();
    let channels: Vec<String> = e
        .channels
        .iter()
        .map(|c| format!("{:?} {:.3}", c.channel, c.score))
        .collect();
    let shared: Vec<String> = e
        .shared
        .iter()
        .map(|s| {
            let sides = [&s.a, &s.b].map(|x| x.clone().unwrap_or_default());
            format!(
                "{:?}/{}/{}/{}/{:?}/{}/{:.3}",
                s.channel, s.name, sides[0], sides[1], s.relation, s.count, s.score
            )
        })
        .collect();
    let quotes = serde_json::to_string(&e.evidence).unwrap();
    let hash = quotes.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!(
        "{} {} {:?} {:.3} | {} | {} | {hash:016x}",
        short(e.a),
        short(e.b),
        e.kind,
        e.confidence,
        channels.join(", "),
        shared.join("; ")
    )
}

#[tokio::test]
async fn the_links_are_the_same() {
    // Recorded by the engine as it was before its work was made less (0.2.1).
    let (world, tables) = library(18, 16);
    let (bus, _) = engine(&world, tables, Shelf::of(300));
    let g: Graph = call(&bus, "connections.graph", json!({})).await;
    let now: Vec<String> = g.edges.iter().map(line).collect();
    let file = golden("links.txt");
    if std::env::var_os("EP_WRITE_GOLDEN").is_some() {
        std::fs::write(&file, now.join("\n") + "\n").unwrap();
    }
    let then = std::fs::read_to_string(&file).unwrap();
    let then: Vec<&str> = then.lines().collect();
    for (a, b) in then.iter().zip(&now) {
        assert_eq!(a, b);
    }
    assert_eq!(then.len(), now.len());
}

async fn map_of(bus: &Bus, papers: Option<&[PaperId]>) -> LibraryMap {
    call(bus, "connections.map", json!({ "papers": papers })).await
}

#[tokio::test]
async fn a_second_opening_makes_nothing() {
    let (world, tables) = library(6, 8);
    let packs = Shelf::of(30);
    let (bus, engine) = engine(&world, tables.clone(), packs.clone());
    let one = map_of(&bus, None).await;
    assert_eq!(engine.maps_made(), 1);
    assert_eq!(map_of(&bus, None).await, one);
    assert_eq!(engine.maps_made(), 1, "opened again it is read");
    // Another folder is another map; both stay.
    let some = [paper(1), paper(2), paper(5)];
    let folder = map_of(&bus, Some(&some)).await;
    assert_eq!(folder.papers.len(), 3);
    assert_eq!(map_of(&bus, None).await, one);
    assert_eq!(map_of(&bus, Some(&some)).await, folder);
    assert_eq!(engine.maps_made(), 2);
    // The library read again with nothing new in it, as at each start of the app.
    let all = json!({ "papers": null, "force": false });
    call::<Value>(&bus, "connections.profile_library", all).await;
    assert_eq!(map_of(&bus, None).await, one);
    assert_eq!(engine.maps_made(), 2, "nothing changed");
    // Two who ask at once get one map.
    call::<Value>(&bus, "connections.pack_install", json!({ "folder": "40" })).await;
    let (a, b) = tokio::join!(map_of(&bus, None), map_of(&bus, None));
    assert_eq!(a, b);
    assert_eq!(engine.maps_made(), 3);
    // A new engine over the same tables: the app was started again.
    let (bus, engine) = self::engine(&world, tables, packs);
    let after = map_of(&bus, None).await;
    assert_eq!(
        (after.papers, after.fields.len()),
        (a.papers, a.fields.len())
    );
    assert_eq!(engine.maps_made(), 0, "kept over a restart");
}

#[tokio::test]
async fn each_change_makes_a_new_map() {
    let (world, tables) = library(6, 8);
    let packs = Shelf::of(30);
    let (bus, engine) = engine(&world, tables.clone(), packs.clone());
    let mut made = 0;
    // The map is made anew once, and then kept.
    let mut anew = async |what: &str| {
        let m = map_of(&bus, None).await;
        made += 1;
        assert_eq!(engine.maps_made(), made, "{what} makes a new map");
        assert_eq!(map_of(&bus, None).await, m, "{what}");
        assert_eq!(engine.maps_made(), made, "{what}: once");
        m
    };
    assert_eq!(anew("the first opening").await.papers.len(), 6);
    let profile = json!({ "paper": paper(2), "force": true });
    call::<Value>(&bus, "connections.profile_paper", profile).await;
    anew("a profile").await;
    world.lock().papers.push(paper(7));
    call::<Value>(
        &bus,
        "connections.profile_paper",
        json!({ "paper": paper(7) }),
    )
    .await;
    assert_eq!(anew("a paper added").await.papers.len(), 7);
    let gone = world.lock().papers.remove(0);
    let m = anew("a paper removed").await;
    assert!(m.papers.iter().all(|p| p.paper != gone));
    world.lock().papers.insert(0, gone);
    let m = anew("a paper restored").await;
    assert!(m.papers.iter().any(|p| p.paper == gone));
    call::<Value>(&bus, "connections.pack_install", json!({ "folder": "60" })).await;
    anew("a pack put in").await;
    call::<Value>(&bus, "connections.pack_remove", json!({ "id": "made-up" })).await;
    let m = anew("a pack taken out").await;
    let link = m.edges.first().expect("a link on the map").id.clone();
    let told: Value = call(&bus, "connections.explain", json!({ "id": link })).await;
    assert!(told["explanation"].is_string(), "{told}");
    let m = anew("a link explained").await;
    let told = m.edges.iter().find(|e| e.id == link).unwrap();
    assert!(told.explanation.is_some());

    // Made by other rules: of the profiles, of the links, of the map.
    let kept = tables.memo("map", "kept").unwrap().unwrap();
    let mut kept: Value = serde_json::from_str(&kept).unwrap();
    for n in 0..3 {
        let version = &mut kept[0]["from"]["versions"][n];
        let now = version.as_u64().unwrap();
        *version = json!(now - 1);
        tables.put_memo("map", "kept", &kept.to_string()).unwrap();
        let (bus, engine) = self::engine(&world, tables.clone(), packs.clone());
        map_of(&bus, None).await;
        assert_eq!(engine.maps_made(), 1, "version {n}");
        kept[0]["from"]["versions"][n] = json!(now);
    }
}

/// The app closed and opened again, with the library's files on the disk.
#[tokio::test]
async fn the_kept_map_is_read_from_the_disk_after_a_restart() {
    let (folder, packs) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let world = Arc::new(Mutex::new(World {
        papers: (1..=6).map(paper).collect(),
        folder: folder.path().to_string_lossy().into_owned(),
        embedder: Some("models/e5-small.gguf".into()),
        ..World::default()
    }));
    let all = json!({ "papers": null, "force": false });
    let before = {
        let (bus, engine) = on_a_bus(&world, Connections::for_projects(packs.path()));
        call::<Value>(&bus, "connections.profile_library", all.clone()).await;
        let map = map_of(&bus, None).await;
        assert_eq!((map.papers.len(), engine.maps_made()), (6, 1));
        assert!(map.edges.len() > 1);
        map
    };
    let (bus, engine) = on_a_bus(&world, Connections::for_projects(packs.path()));
    assert_eq!(
        map_of(&bus, None).await,
        before,
        "the same to the last digit"
    );
    // The library is looked through at each start: nothing in it is new.
    call::<Value>(&bus, "connections.profile_library", all).await;
    assert_eq!(map_of(&bus, None).await, before);
    assert_eq!(engine.maps_made(), 0);
}

/// What makes a profile another one without being asked for: another embedding model, and a
/// person's correction of what an abbreviation stands for.
#[tokio::test]
async fn a_paper_read_anew_makes_a_new_map() {
    let (world, tables) = library(6, 8);
    world.lock().embedder = Some("models/e5-small.gguf".into());
    let (bus, engine) = engine(&world, tables.clone(), Shelf::of(30));
    let all = json!({ "papers": null, "force": false });
    // Reads the library again: the papers whose profile was made anew, and whether the map was.
    let mut made = 0;
    let mut again = async || {
        let old = tables.profiles().unwrap();
        call::<Value>(&bus, "connections.profile_library", all.clone()).await;
        let new = tables.profiles().unwrap();
        let other = old.iter().zip(&new).filter(|(a, b)| a != b).count();
        map_of(&bus, None).await;
        let anew = engine.maps_made() - made;
        made = engine.maps_made();
        (other, anew)
    };
    again().await;
    assert_eq!(again().await, (0, 0), "nothing changed");
    world.lock().embedder = Some("models/bge-small.gguf".into());
    assert_eq!(again().await, (6, 1), "another model");
    assert_eq!(again().await, (0, 0));
    world.lock().meaning = Some("finite element method".into());
    assert_eq!(again().await, (6, 1), "a method where nothing was known");
    assert_eq!(again().await, (0, 0));
    world.lock().meaning = Some("spectral method".into());
    assert_eq!(again().await, (6, 1), "the meaning corrected");
    assert_eq!(again().await, (0, 0));
    world.lock().guessed = true;
    assert_eq!(again().await, (6, 1), "a guess is no meaning");
    assert_eq!(again().await, (0, 0));
    for p in tables.profiles().unwrap() {
        assert_eq!(p.meanings, [], "a guess names no method");
        assert!(!p.mentions.iter().any(|m| m.key == "spectral method"));
    }
}

#[tokio::test]
async fn another_library_has_its_own_map() {
    let folders = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
    let packs = tempfile::tempdir().unwrap();
    let world = Arc::new(Mutex::new(World::default()));
    let open = |n: usize, papers: &[u128]| {
        let mut w = world.lock();
        w.folder = folders[n].path().to_string_lossy().into_owned();
        w.papers = papers.iter().map(|p| paper(*p)).collect();
    };
    let (bus, engine) = on_a_bus(&world, Connections::for_projects(packs.path()));
    let all = json!({ "papers": null, "force": false });
    open(0, &[1, 2, 3]);
    call::<Value>(&bus, "connections.profile_library", all.clone()).await;
    let one = map_of(&bus, None).await;
    assert_eq!((one.papers.len(), engine.maps_made()), (3, 1));
    open(1, &[1, 2, 3]);
    assert_eq!(
        map_of(&bus, None).await.papers.len(),
        0,
        "nothing profiled here"
    );
    call::<Value>(&bus, "connections.profile_library", all).await;
    map_of(&bus, None).await;
    let made = engine.maps_made();
    // Back in the first one, its own map is still there.
    open(0, &[1, 2, 3]);
    assert_eq!(map_of(&bus, None).await.papers, one.papers);
    assert_eq!(engine.maps_made(), made);
}

#[tokio::test]
async fn a_map_overtaken_by_a_change_is_not_kept() {
    let (world, tables) = library(6, 8);
    let (bus, engine) = engine(&world, tables.clone(), Shelf::of(30));
    call::<Value>(&bus, "connections.graph", json!({})).await;
    // The second list is asked for while the map is made: a profile is written just then.
    let t = tables.clone();
    let write: Meanwhile = Box::new(move |_| {
        t.put_memo("map", "changes", "1000").unwrap();
    });
    world.lock().meanwhile = Some((2, write));
    map_of(&bus, None).await;
    assert!(world.lock().meanwhile.is_none());
    map_of(&bus, None).await;
    assert_eq!(engine.maps_made(), 2, "the first was overtaken");
    map_of(&bus, None).await;
    assert_eq!(engine.maps_made(), 2);
    // A paper removed after its place was worked out.
    call::<Value>(&bus, "connections.pack_remove", json!({ "id": "made-up" })).await;
    world.lock().meanwhile = Some((3, Box::new(|w| w.papers.truncate(5))));
    assert_eq!(map_of(&bus, None).await.papers.len(), 6);
    assert_eq!(map_of(&bus, None).await.papers.len(), 5);
    assert_eq!(engine.maps_made(), 4);
}

/// Profiles paper 1 where Knowledge has these vectors: the profile, and the texts embedded.
async fn profiled(model: &str, there: HashMap<String, Vec<f32>>) -> (Profile, Vec<String>) {
    let tables = Arc::new(MemoryTables::default());
    let world = Arc::new(Mutex::new(World {
        papers: vec![paper(1)],
        embedder: Some("models/e5-small.gguf".into()),
        there: (Some(model.into()), there),
        ..World::default()
    }));
    let (bus, _) = engine(&world, tables.clone(), Shelf::of(0));
    call::<Value>(
        &bus,
        "connections.profile_paper",
        json!({ "paper": paper(1) }),
    )
    .await;
    let p = tables.profile_data(paper(1)).unwrap().unwrap();
    assert_eq!(p.vectors.len(), p.paragraphs.len());
    let embedded = world.lock().embedded.clone();
    (p, embedded)
}

/// The paragraphs of paper 1, each with a vector no model would make.
fn marked() -> Vec<(String, Vec<f32>)> {
    let texts = made_up(1, SIZE).paragraphs.into_iter().map(|x| x.text);
    let mark = |n: usize| (0..384).map(|i| f32::from(u8::from(i == n))).collect();
    texts.enumerate().map(|(n, t)| (t, mark(n))).collect()
}

#[tokio::test]
async fn vectors_that_are_there_are_taken() {
    let all = marked();
    let (p, embedded) = profiled("E5-small", all.iter().cloned().collect()).await;
    assert_eq!(embedded, Vec::<String>::new(), "nothing is embedded twice");
    assert_eq!(p.embedder.as_deref(), Some("models/e5-small.gguf"));
    for (n, (_, v)) in all.iter().enumerate() {
        assert_eq!(&p.vectors[n], v);
    }
    // Only what is not there is made, and each stands at its paragraph.
    let some = all
        .iter()
        .filter(|(t, _)| *t != all[2].0)
        .cloned()
        .collect();
    let (p, embedded) = profiled("e5-small.gguf", some).await;
    assert_eq!(embedded, [all[2].0.clone()]);
    assert_eq!(p.vectors[2], vector(&all[2].0));
    assert_eq!(p.vectors[3], all[3].1);
}

#[tokio::test]
async fn another_model_embeds_everything() {
    let all = marked();
    let (p, embedded) = profiled("bge-small", all.iter().cloned().collect()).await;
    assert_eq!(embedded.len(), all.len());
    assert_eq!(p.vectors[0], vector(&all[0].0));
}

#[tokio::test]
async fn a_text_with_a_lead_is_not_the_same() {
    let all = marked();
    let led = |(t, v): (String, Vec<f32>)| (format!("Table 1. Results. {t}"), v);
    let (p, embedded) = profiled("e5-small", all.iter().cloned().map(led).collect()).await;
    assert_eq!(embedded.len(), all.len());
    assert_eq!(p.vectors[0], vector(&all[0].0));
}

/// By hand: how long the links and the map of a large library take, and a hash of both.
#[tokio::test]
#[ignore = "measures; run by hand"]
async fn a_large_library_in_numbers() {
    let n = std::env::var("EP_PAPERS").map_or(150, |x| x.parse().unwrap());
    let (world, tables) = library(n, 60);
    let (bus, _) = engine(&world, tables, Shelf::of(3000));
    let t = std::time::Instant::now();
    let g: Graph = call(&bus, "connections.graph", json!({})).await;
    let links = t.elapsed();
    let t = std::time::Instant::now();
    let m: LibraryMap = call(&bus, "connections.map", json!({})).await;
    let map = t.elapsed();
    let t = std::time::Instant::now();
    let asked = Envelope::new("connections.map", json!({}));
    let answer = bus.call(asked).await.unwrap();
    let again = t.elapsed();
    let bytes = answer.to_string().len();
    let hash = |s: String| {
        s.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        })
    };
    println!(
        "{n} papers: links {links:?} ({}, {:016x}), map {map:?} ({:016x}), again {again:?}, {bytes} bytes, {} groups",
        g.edges.len(),
        hash(serde_json::to_string(&g.edges).unwrap()),
        hash(serde_json::to_string(&m).unwrap()),
        ep_connections_core::topic::topics(&m).len()
    );
}

fn by_a_model(m: &LibraryMap) -> usize {
    let all = m
        .fields
        .iter()
        .chain(m.finer.iter().flat_map(|l| &l.fields));
    all.filter(|f| f.named_by == "model").count()
}

/// The map again and again until this holds, for three seconds at most.
async fn map_until(bus: &Bus, holds: impl Fn(&LibraryMap) -> bool) -> LibraryMap {
    for _ in 0..150 {
        let m = map_of(bus, None).await;
        if holds(&m) {
            return m;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("it did not come");
}

#[tokio::test]
async fn a_service_names_the_groups_of_an_open_map_once() {
    let (world, tables) = library(24, 8);
    let (bus, engine) = engine(&world, tables.clone(), Shelf::of(30));
    world.lock().service.far = true;
    let pause = || tokio::time::sleep(std::time::Duration::from_millis(150));

    // While papers are read, on this computer, or without a yes: the simple names stay.
    world.lock().service.reading = true;
    let simple = map_of(&bus, None).await;
    pause().await;
    (world.lock().service.reading, world.lock().service.far) = (false, false);
    map_of(&bus, None).await;
    pause().await;
    assert_eq!(world.lock().service.tokens, [0; 0]);
    (world.lock().service.far, world.lock().service.refused) = (true, true);
    map_of(&bus, None).await;
    for _ in 0..150 {
        if !world.lock().service.tokens.is_empty() {
            break;
        }
        pause().await;
    }
    let first = world.lock().service.tokens.clone();
    assert_eq!(first.len(), 1, "the person is asked first");
    assert_eq!(map_of(&bus, None).await, simple);
    assert_eq!(world.lock().service.asked, []);
    pause().await;

    // With a yes each group is asked about once; which papers are in it stays as it was.
    let mut named = bus.events().subscribe("connections.named");
    world.lock().service.refused = false;
    let m = map_until(&bus, |m| by_a_model(m) > 0).await;
    assert!(matches!(named.recv().await, ep_bus::Recv::Event(_)));
    pause().await;
    let asked = world.lock().service.asked.len();
    let groups = |m: &LibraryMap| {
        m.fields
            .iter()
            .map(|f| f.papers.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(groups(&m), groups(&simple));
    let of_model = m.fields.iter().find(|f| f.named_by == "model").unwrap();
    assert!(of_model.about.is_some());
    map_of(&bus, None).await;
    pause().await;
    assert_eq!(world.lock().service.asked.len(), asked, "kept");
    assert_eq!(engine.maps_made(), 1, "a name makes no new map");

    // One paper more: only the groups that changed are asked about.
    tables.put_profile_data(&profile_of(25, 8)).unwrap();
    world.lock().papers.push(paper(25));
    let more = map_until(&bus, |m| m.papers.len() == 25).await;
    pause().await;
    let all = 1 + more.fields.len() + more.finer.iter().map(|l| l.fields.len()).sum::<usize>();
    assert!(world.lock().service.asked.len() < asked + all);
}

#[tokio::test]
async fn nothing_of_a_paper_kept_offline_goes_into_the_name_of_a_group() {
    let (world, tables) = library(24, 8);
    let (bus, _engine) = engine(&world, tables, Shelf::of(30));
    world.lock().service.far = true;
    world.lock().service.reading = true;
    let simple = map_of(&bus, None).await;
    // The broad group of the first paper, whose name comes from its papers too.
    let of_first = simple
        .fields
        .iter()
        .find(|f| f.papers.contains(&0))
        .unwrap();
    (world.lock().service.reading, world.lock().service.offline) =
        (false, Some(simple.papers[0].paper));
    map_until(&bus, |m| by_a_model(m) > 0).await;
    let w = world.lock();
    let s = &w.service;
    let title = made_up(1, 8).title.unwrap();
    for (question, reach) in &s.asked {
        assert_eq!(reach, "any");
        assert!(!question.contains(&title), "{question}");
        let beside = question.split("[paper 1]").next().unwrap();
        assert!(!beside.contains(&of_first.name), "{beside}");
    }
}
