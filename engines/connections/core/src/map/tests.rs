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
    };
    let mut p = profile::profile(&t, &[], &reg.known(), 0);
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
