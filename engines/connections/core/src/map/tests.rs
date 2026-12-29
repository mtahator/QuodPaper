#![allow(clippy::unwrap_used, clippy::cast_precision_loss)]

use ep_connections_contract::profile::{PaperText, ParagraphRole, Profile, TextParagraph};
use ep_connections_contract::work::MarkKind;

use super::*;
use crate::fuse::edges;
use crate::profile::{self, paper};
use crate::registry::Registry;

/// A paper whose method paragraph is `text`, with a meaning vector near `topic` (an axis).
#[allow(clippy::many_single_char_names)] // short names of a test's parts
fn prof(n: u128, text: &str, topic: usize, wobble: f32, reg: &Registry) -> Profile {
    let t = PaperText {
        paper: paper(n),
        title: Some(format!("Paper number {n}")),
        doi: None,
        paragraphs: vec![TextParagraph {
            n: 0,
            role: ParagraphRole::Method,
            section: "Method".into(),
            pages: [1, 1],
            text: text.into(),
        }],
        formulas: vec![],
        markers: vec![],
        references: vec![],
        meanings: vec![],
    };
    let mut p = profile::profile(&t, &reg.known(), 0);
    let mut v = vec![0.0f32; 8];
    v[topic] = 1.0;
    v[(topic + 1) % 8] = wobble;
    let l = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    p.vectors = vec![v.into_iter().map(|x| x / l).collect()];
    p.embedder = Some("e5".into());
    p
}

fn library() -> (Vec<Profile>, Registry) {
    let mut reg = Registry::new();
    let pinn = "Physics-informed neural networks (PINNs) solve the flow. The PINN loss holds the residual.";
    let lap = "We solve Laplace's equation on the disk. Laplace's equation has a logarithmic kernel. Laplace's equation again.";
    let ps = vec![
        prof(1, pinn, 0, 0.1, &reg),
        prof(2, pinn, 0, 0.2, &reg),
        prof(3, pinn, 0, 0.15, &reg),
        prof(4, lap, 4, 0.1, &reg),
        prof(5, lap, 4, 0.2, &reg),
        prof(
            6,
            "Nothing shared here at all, only words of its own.",
            6,
            0.0,
            &reg,
        ),
    ];
    for p in &ps {
        for m in &p.mentions {
            reg.add_mention(p.paper, m);
        }
    }
    (ps, reg)
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.iter()
        .zip(&b)
        .map(|(x, y)| (x - y) * (x - y))
        .sum::<f32>()
        .sqrt()
}

#[test]
fn the_same_papers_give_the_same_map_inside_the_unit_ball() {
    let (ps, reg) = library();
    let e = edges(&ps, &reg);
    let one = library_map(&ps, &ps, &reg, &e);
    let two = library_map(&ps, &ps, &reg, &e);
    assert_eq!(one, two);
    assert_eq!(one.papers.len(), 6);
    for p in &one.papers {
        assert!(dist(p.at, [0.0; 3]) <= 0.901, "{p:?}");
        assert!(p.placed_by_meaning);
    }
}

#[test]
fn papers_of_one_topic_sit_nearer_than_papers_of_two() {
    let (ps, reg) = library();
    let m = library_map(&ps, &ps, &reg, &edges(&ps, &reg));
    let at = |i: usize| m.papers[i].at;
    let same = dist(at(0), at(1))
        .max(dist(at(1), at(2)))
        .max(dist(at(3), at(4)));
    let other = dist(at(0), at(3))
        .min(dist(at(2), at(4)))
        .min(dist(at(0), at(5)));
    assert!(same < other, "{same} vs {other}: {:?}", m.papers);
}

#[test]
fn a_field_needs_two_papers_and_is_named_by_what_they_share() {
    let (ps, reg) = library();
    let m = library_map(&ps, &ps, &reg, &edges(&ps, &reg));
    assert!(
        m.fields.iter().all(|f| f.papers.len() >= 2),
        "{:?}",
        m.fields
    );
    let pinn = m.fields.iter().find(|f| f.papers.contains(&0)).unwrap();
    assert_eq!(pinn.papers, vec![0, 1, 2]);
    assert_eq!(pinn.named_by, "method");
    assert!(
        pinn.name.to_lowercase().contains("physics"),
        "{}",
        pinn.name
    );
    let lap = m.fields.iter().find(|f| f.papers.contains(&3)).unwrap();
    assert_eq!(lap.named_by, "equation");
    assert!(lap.name.starts_with("Laplace"), "{}", lap.name);
    assert!(m.papers[5].field.is_none(), "a paper alone joins no cloud");
}

#[test]
fn shared_methods_and_equations_are_marks_with_every_use() {
    let (ps, reg) = library();
    let m = library_map(&ps, &ps, &reg, &edges(&ps, &reg));
    let method = m.marks.iter().find(|k| k.kind == MarkKind::Method).unwrap();
    assert_eq!(
        method.uses.iter().map(|u| u.paper).collect::<Vec<_>>(),
        vec![0, 1, 2]
    );
    assert!(method.uses[0].quote.contains("Physics-informed"));
    let eq = m
        .marks
        .iter()
        .find(|k| k.kind == MarkKind::Equation)
        .unwrap();
    assert_eq!(eq.uses.len(), 2);
    assert!(m.marks.len() <= MAX_MARKS);
}

#[test]
fn only_the_papers_asked_and_the_edges_between_them() {
    let (ps, reg) = library();
    let all = edges(&ps, &reg);
    assert!(all.iter().any(|e| e.a == ps[3].paper || e.b == ps[3].paper));
    let some = &ps[..3];
    let m = library_map(some, &ps, &reg, &all);
    assert_eq!(m.papers.len(), 3);
    assert_ne!(m.edges.len(), 0);
    assert!(
        m.edges
            .iter()
            .all(|e| some.iter().any(|p| p.paper == e.a) && some.iter().any(|p| p.paper == e.b))
    );
}

/// A paper with a title, an abstract and a method paragraph, its meaning the same as every
/// other's: only its words can tell it apart.
fn written(n: u128, title: &str, abstract_text: &str, method: &str, reg: &Registry) -> Profile {
    let para = |k: u32, role, text: &str| TextParagraph {
        n: k,
        role,
        section: String::new(),
        pages: [1, 1],
        text: text.into(),
    };
    let t = PaperText {
        paper: paper(n),
        title: Some(title.into()),
        doi: None,
        paragraphs: vec![
            para(0, ParagraphRole::Abstract, abstract_text),
            para(1, ParagraphRole::Method, method),
        ],
        formulas: vec![],
        markers: vec![],
        references: vec![],
        meanings: vec![],
    };
    let mut p = profile::profile(&t, &reg.known(), 0);
    p.vectors = vec![vec![1.0, 0.0, 0.0, 0.0]];
    p.embedder = Some("e5".into());
    p
}

fn add_mentions(ps: &[Profile], reg: &mut Registry) {
    for p in ps {
        for m in &p.mentions {
            reg.add_mention(p.paper, m);
        }
    }
}

/// Three papers on finite elements, three on language models, one on neither; all train
/// something, and their meaning is the same.
fn topics() -> (Vec<Profile>, Registry) {
    let mut reg = Registry::new();
    let train = "The training process takes an hour. The training process is stopped early. \
                 We repeat the training process.";
    let fem = [
        "A priori error bounds for the finite element method",
        "Finite element approximation of an obstacle problem",
        "Adaptive finite element methods on curved meshes",
    ];
    let llm = [
        "Large language models as annotators of survey answers",
        "Prompting large language models for code review",
        "Large language models forget what they read",
    ];
    let mut ps = Vec::new();
    for (k, t) in fem.iter().enumerate() {
        ps.push(written(
            k as u128 + 1,
            t,
            "We study the finite element method for elliptic problems on a mesh. The finite \
             element method converges with the mesh size.",
            train,
            &reg,
        ));
    }
    for (k, t) in llm.iter().enumerate() {
        ps.push(written(
            k as u128 + 4,
            t,
            "Large language models answer questions from a prompt. We ask large language \
             models about text written by people.",
            train,
            &reg,
        ));
    }
    ps.push(written(
        7,
        "Bird song in the city at dawn",
        "Birds sing earlier where streets are loud.",
        train,
        &reg,
    ));
    add_mentions(&ps, &mut reg);
    (ps, reg)
}

#[test]
fn papers_are_grouped_by_what_their_titles_and_openings_say() {
    let (ps, reg) = topics();
    let m = library_map(&ps, &ps, &reg, &edges(&ps, &reg));
    let groups: Vec<Vec<usize>> = m.fields.iter().map(|f| f.papers.clone()).collect();
    assert_eq!(groups, vec![vec![0, 1, 2], vec![3, 4, 5]], "{:?}", m.fields);
    assert!(m.papers[6].field.is_none());
    let at = |i: usize| m.papers[i].at;
    assert!(dist(at(0), at(1)) < dist(at(0), at(3)), "{:?}", m.papers);
}

#[test]
fn a_field_is_named_by_what_its_papers_present_never_by_a_generic_method() {
    let (ps, reg) = topics();
    let m = library_map(&ps, &ps, &reg, &edges(&ps, &reg));
    let names: Vec<&str> = m.fields.iter().map(|f| f.name.as_str()).collect();
    assert!(
        names[0].to_lowercase().contains("finite element"),
        "{names:?}"
    );
    assert!(
        names[1].to_lowercase().contains("language model"),
        "{names:?}"
    );
    assert!(
        m.marks
            .iter()
            .all(|k| !k.name.to_lowercase().contains("training")),
        "{:?}",
        m.marks.iter().map(|k| &k.name).collect::<Vec<_>>()
    );
}

#[test]
fn a_method_written_two_ways_is_one_mark() {
    let mut reg = Registry::new();
    let once = |n: u128, name: &str, reg: &Registry| {
        written(
            n,
            &format!("Paper number {n}"),
            "Nothing of note.",
            &format!("{name} (PINNs) solve the flow. The PINN loss holds the residual."),
            reg,
        )
    };
    let ps = vec![
        once(1, "Physics-Informed Neural Networks", &reg),
        once(2, "Physics\u{ad}Informed Neural Networks", &reg),
        once(3, "Physics-Informed Neural Networks", &reg),
    ];
    add_mentions(&ps, &mut reg);
    let m = library_map(&ps, &ps, &reg, &edges(&ps, &reg));
    let pinn: Vec<_> = m
        .marks
        .iter()
        .filter(|k| k.name.to_lowercase().contains("neural"))
        .collect();
    assert_eq!(pinn.len(), 1, "{:?}", m.marks);
    assert_eq!(pinn[0].uses.len(), 3);
}

#[test]
fn a_paper_far_from_the_rest_does_not_shrink_them_into_a_knot() {
    // Eight papers close together, and one far from them all.
    let n = 9;
    let d: Vec<Vec<f64>> = (0..n)
        .map(|i| {
            (0..n)
                .map(|j| match (i, j) {
                    _ if i == j => 0.0,
                    (8, _) | (_, 8) => 1.0,
                    _ => 0.1 + 0.02 * f64::from(u8::try_from((i + j) % 3).unwrap()),
                })
                .collect()
        })
        .collect();
    let at = place(&d, &HashMap::new());
    assert!(at.iter().all(|p| len(*p) <= 0.9 + 1e-9), "{at:?}");
    let spread = (0..8)
        .flat_map(|i| (i + 1..8).map(move |j| (i, j)))
        .map(|(i, j)| len(sub(at[i], at[j])))
        .fold(0.0f64, f64::max);
    assert!(spread > 0.5, "the eight sit in a knot: {spread}, {at:?}");
}

#[test]
fn the_flat_map_keeps_each_field_together_and_apart_from_the_others() {
    // Six topics of three papers: four around a square, and two that differ from each other
    // only along a third axis. Seen from one side, those two lie on each other.
    let centres: [[f64; 3]; 6] = [
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 0.6],
        [0.0, 0.0, -0.6],
    ];
    let offsets: [[f64; 3]; 3] = [[0.05, 0.0, 0.0], [0.0, 0.05, 0.0], [0.0, 0.0, 0.05]];
    let n = 18;
    let group = |i: usize| i / 3;
    let spot = |i: usize| {
        let (c, o) = (centres[group(i)], offsets[i % 3]);
        [c[0] + o[0], c[1] + o[1], c[2] + o[2]]
    };
    let d: Vec<Vec<f64>> = (0..n)
        .map(|i| (0..n).map(|j| len(sub(spot(i), spot(j)))).collect())
        .collect();
    let fields: Vec<Option<usize>> = (0..n).map(|i| Some(group(i))).collect();
    let apart = |at: &[[f64; 2]]| {
        let centre = |g: usize| {
            let ps: Vec<[f64; 2]> = (0..n).filter(|&i| group(i) == g).map(|i| at[i]).collect();
            [
                ps.iter().map(|p| p[0]).sum::<f64>() / 3.0,
                ps.iter().map(|p| p[1]).sum::<f64>() / 3.0,
            ]
        };
        (0..n).all(|i| {
            let to = |g: usize| (at[i][0] - centre(g)[0]).hypot(at[i][1] - centre(g)[1]);
            (0..6)
                .filter(|&g| g != group(i))
                .all(|g| to(group(i)) * 2.0 < to(g))
        })
    };
    let at = place_flat(&d, &fields);
    assert_eq!(at, place_flat(&d, &fields), "the same papers, the same map");
    assert!(at.iter().all(|p| p[0].hypot(p[1]) <= 0.9 + 1e-9), "{at:?}");
    assert!(apart(&at), "a paper is not with its topic: {at:?}");
    let side: Vec<[f64; 2]> = place(&d, &HashMap::new())
        .iter()
        .map(|p| [p[0], p[1]])
        .collect();
    assert!(
        !apart(&side),
        "the case is too easy: seen from one side, the topics are apart too"
    );
}

#[test]
fn a_name_on_the_map_is_the_name_without_its_bracket() {
    assert_eq!(
        readable("Neural network (machine learning)"),
        "Neural network"
    );
    assert_eq!(readable("PINNS (2019)"), "Pinns");
    assert_eq!(readable("Finite element method"), "Finite element method");
}

#[test]
fn names_of_any_study_tell_nothing_and_names_of_methods_do() {
    for n in [
        "narrative review",
        "Systematic literature review",
        "search strategy",
        "literature search",
        "animal models",
        "Supplementary Methods",
        "experimental procedures",
        "qualitative study",
        "statistical analysis",
        "statistical methods",
        "inclusion criteria",
        "study selection",
        "data curation",
        "formal analysis",
        "experimental design",
    ] {
        assert!(generic(n), "{n}");
    }
    for n in [
        "design of experiments",
        "optimal experimental design",
        "local search",
        "tabu search",
        "statistical learning theory",
        "reinforcement learning",
        "risk analysis",
        "formal concept analysis",
        "thematic analysis",
        "importance sampling",
        "feature selection",
        "survival analysis",
        "optimal control",
        "peer review",
        "grounded theory",
    ] {
        assert!(!generic(n), "{n}");
    }
}

/// Numbers that look random and are the same each time.
struct Dice(u64);

impl Dice {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from((self.0 >> 33) % below as u64).unwrap()
    }

    fn near(&mut self) -> f32 {
        self.next(2001) as f32 / 1000.0 - 1.0
    }
}

/// A made-up word, the same for the same number, in the letters of its kind.
fn coined(kind: usize, n: usize) -> String {
    const A: [&str; 10] = [
        "bar", "cel", "dor", "fen", "gul", "hom", "jat", "kir", "lom", "mur",
    ];
    const B: [&str; 10] = ["ab", "en", "ic", "ol", "um", "ar", "et", "in", "ov", "uk"];
    format!(
        "{}{}{}{}",
        A[kind % 10],
        B[n % 10],
        A[(n / 10 + kind / 10) % 10],
        "ent"
    )
}

/// A library on one subject: every paper has the subject's words, those of its own part of it
/// (`sizes` papers each) and some of a pool all parts draw from; the last `odd` ones are about
/// something else. With each paper's part.
///
/// With `inner`, the papers of a part are again of so many kinds, in turn, each with words and a
/// direction of its own: a paper's kind is its place among the papers of its part, modulo that.
fn one_subject(
    sizes: &[usize],
    odd: usize,
    inner: usize,
    seed: u64,
) -> (Vec<Profile>, Vec<Option<usize>>) {
    let mut dice = Dice(seed);
    let reg = Registry::new();
    let mut part: Vec<Option<usize>> = Vec::new();
    for (k, n) in sizes.iter().enumerate() {
        part.extend(std::iter::repeat_n(Some(k), *n));
    }
    part.extend(std::iter::repeat_n(None, odd));
    // Mixed, as a library is.
    for i in (1..part.len()).rev() {
        part.swap(i, dice.next(i + 1));
    }
    let mut ps = Vec::new();
    let kinds = kinds(&part, inner);
    for (i, k) in part.iter().enumerate() {
        let mut words: Vec<String> = Vec::new();
        let mut title: Vec<String> = Vec::new();
        if let Some(k) = k {
            for s in 0..5 {
                words.push(coined(90, s));
            }
            title.push(coined(90, 0));
            title.push(coined(*k, dice.next(4)));
            title.push(coined(*k, 4 + dice.next(8)));
            for _ in 0..9 {
                words.push(coined(*k, dice.next(12)));
            }
            if let Some(kind) = kinds[i] {
                for _ in 0..7 {
                    words.push(coined(20 + k * inner + kind, dice.next(9)));
                }
            }
            // Something of a neighbouring part.
            for _ in 0..2 {
                words.push(coined((*k + 1) % sizes.len(), dice.next(12)));
            }
        } else {
            for w in 0..8 {
                words.push(coined(60 + i, w));
            }
            title.push(coined(60 + i, 1));
        }
        for _ in 0..14 {
            words.push(coined(50 + dice.next(3), dice.next(40)));
        }
        for j in (1..words.len()).rev() {
            words.swap(j, dice.next(j + 1));
        }
        let mut p = written(
            i as u128 + 1,
            &title.join(" of "),
            &words.join(" "),
            "Nothing.",
            &reg,
        );
        // One model's vectors for one subject: nearly one direction, a little of the part in it.
        let mut v = vec![0.0f32; 48];
        v[0] = if k.is_some() { 1.0 } else { 0.7 };
        v[1 + k.unwrap_or(20 + i % 20)] = if k.is_some() { 0.22 } else { 0.6 };
        if let (Some(k), Some(kind)) = (k, kinds[i]) {
            v[1 + sizes.len() + (k * inner + kind) % (47 - sizes.len())] += 0.18;
        }
        for x in &mut v {
            *x += 0.03 * dice.near();
        }
        let l = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        p.vectors = vec![v.into_iter().map(|x| x / l).collect()];
        ps.push(p);
    }
    (ps, part)
}

/// The kind of each paper inside its part, in turn; none without kinds.
fn kinds(part: &[Option<usize>], inner: usize) -> Vec<Option<usize>> {
    (0..part.len())
        .map(|i| {
            let before = part[..i].iter().filter(|p| **p == part[i]).count();
            (inner > 0 && part[i].is_some()).then(|| before % inner)
        })
        .collect()
}

/// Links by references most of them share: any two papers of one subject.
fn by_references(ps: &[Profile], part: &[Option<usize>], seed: u64) -> Vec<Edge> {
    let mut dice = Dice(seed);
    let mut out = Vec::new();
    for i in 0..ps.len() {
        for j in i + 1..ps.len() {
            if part[i].is_some() && part[j].is_some() && dice.next(100) < 12 {
                out.push(Edge {
                    id: fuse::edge_id(ps[i].paper, ps[j].paper),
                    a: ps[i].paper,
                    b: ps[j].paper,
                    kind: ep_connections_contract::EdgeKind::SharedSource,
                    confidence: 0.4 + dice.next(35) as f64 / 100.0,
                    channels: vec![],
                    explanation: None,
                    explanation_dropped: None,
                    evidence: vec![],
                    shared: vec![],
                    refused: vec![],
                });
            }
        }
    }
    out
}

/// How well groups match the parts: the adjusted Rand index over the papers of a part, those in
/// no group each alone (1: the same, 0: by chance).
fn agreement(m: &LibraryMap, part: &[Option<usize>]) -> f64 {
    let of: Vec<Option<usize>> = m.papers.iter().map(|p| p.field).collect();
    alike(&of, part)
}

/// The groups of papers by a level's fields.
fn of_level(fields: &[MapField], n: usize) -> Vec<Option<usize>> {
    (0..n)
        .map(|i| fields.iter().position(|f| f.papers.contains(&i)))
        .collect()
}

fn alike(of: &[Option<usize>], part: &[Option<usize>]) -> f64 {
    let label = |i: usize| of[i].unwrap_or(10_000 + i);
    let (mut both, mut a, mut b, mut all) = (0.0, 0.0, 0.0, 0.0);
    for i in 0..part.len() {
        for j in i + 1..part.len() {
            if part[i].is_none() || part[j].is_none() {
                continue;
            }
            let (x, y) = (label(i) == label(j), part[i] == part[j]);
            all += 1.0;
            a += f64::from(u8::from(x));
            b += f64::from(u8::from(y));
            both += f64::from(u8::from(x && y));
        }
    }
    let chance = a * b / all;
    (both - chance) / (f64::midpoint(a, b) - chance)
}

const PARTS_OF_200: &[usize] = &[45, 36, 30, 24, 20, 15, 12, 10];

/// Every finer field lies wholly inside the one it says it does.
fn nested(m: &LibraryMap) {
    let mut above = &m.fields;
    for l in &m.finer {
        assert_ne!(&l.fields, above, "a level that changes nothing");
        for f in &l.fields {
            let within = &above[f.within.unwrap()].papers;
            assert!(f.papers.iter().all(|p| within.contains(p)), "{f:?}");
        }
        above = &l.fields;
    }
}

/// Names a person can tell apart: none empty, none twice on one level.
fn named(fields: &[MapField]) {
    let names: BTreeSet<&str> = fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names.len(), fields.len(), "{fields:?}");
    assert!(!names.contains("—"), "{names:?}");
}

#[test]
fn a_large_library_on_one_subject_falls_into_its_parts_and_they_into_theirs() {
    let (ps, part) = one_subject(PARTS_OF_200, 8, 3, 2);
    // Most of the links are only references most papers share: they hide no part.
    let links = by_references(&ps, &part, 2);
    let m = library_map(&ps, &ps, &Registry::new(), &links);
    assert!((6..=12).contains(&m.fields.len()), "{}", m.fields.len());
    assert!(agreement(&m, &part) > 0.95, "{}", agreement(&m, &part));
    let largest = m.fields.iter().map(|f| f.papers.len()).max().unwrap();
    assert!(largest < 50, "one group holds {largest}");
    let odd_in = (0..ps.len()).filter(|&i| part[i].is_none() && m.papers[i].field.is_some());
    assert!(
        odd_in.count() <= 2,
        "papers on something else stay in no group"
    );
    let fine: Vec<Option<usize>> = (part.iter().zip(kinds(&part, 3)))
        .map(|(p, k)| Some(p.as_ref()? * 10 + k?))
        .collect();
    assert_ne!(m.finer.len(), 0);
    for l in &m.finer {
        let got = alike(&of_level(&l.fields, ps.len()), &fine);
        assert!(got > 0.9, "{:?}: {got}", l.name);
        named(&l.fields);
    }
    named(&m.fields);
    nested(&m);
}

#[test]
fn smaller_libraries_fall_into_their_parts_too() {
    for (sizes, odd, seed) in [
        (&[14, 12, 10, 9, 8][..], 3, 4),
        (&[5, 4, 4, 3, 3, 3], 0, 5),
        (&[5, 4, 4, 3, 3, 3], 0, 6),
        (&[3, 3, 3], 0, 7),
        (&[3, 3], 0, 7),
    ] {
        let (ps, part) = one_subject(sizes, odd, 0, seed);
        let m = library_map(&ps, &ps, &Registry::new(), &[]);
        assert!(
            agreement(&m, &part) > 0.95,
            "{sizes:?}: {}",
            agreement(&m, &part)
        );
        named(&m.fields);
        nested(&m);
    }
}

#[test]
fn papers_on_one_topic_are_not_divided_for_the_sake_of_it() {
    for (n, seed) in [(60, 8), (30, 9), (12, 10), (6, 11)] {
        let (ps, _) = one_subject(&[n], 0, 0, seed);
        let m = library_map(&ps, &ps, &Registry::new(), &[]);
        assert_eq!(m.fields.len(), 0, "{n} papers: {:?}", m.fields);
        assert_eq!(m.finer, []);
    }
}

#[test]
fn a_few_new_papers_leave_the_groups_and_their_names_as_they_were() {
    let (ps, _) = one_subject(&[22, 19, 16, 14, 12], 4, 0, 12);
    let before = library_map(&ps[..ps.len() - 5], &ps, &Registry::new(), &[]);
    let after = library_map(&ps, &ps, &Registry::new(), &[]);
    let of = |m: &LibraryMap| -> Vec<Option<usize>> {
        m.papers[..ps.len() - 5].iter().map(|p| p.field).collect()
    };
    let same = alike(&of(&after), &of(&before));
    assert!(same > 0.95, "{same}");
    // The name may change a word when two tell as much; it stays the same topic's name.
    let words = |f: &MapField| -> BTreeSet<String> {
        let words = f.name.split([' ', '·']).filter(|w| !w.is_empty());
        words.map(str::to_lowercase).collect()
    };
    for f in before.fields.iter().filter(|f| f.papers.len() > 4) {
        let most = |g: &&MapField| g.papers.iter().filter(|i| f.papers.contains(i)).count();
        let now = after.fields.iter().max_by_key(most).unwrap();
        assert!(
            !words(f).is_disjoint(&words(now)),
            "{} became {}",
            f.name,
            now.name
        );
    }
}
