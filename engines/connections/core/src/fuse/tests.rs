#![allow(clippy::unwrap_used)]

use ep_connections_contract::pack::PackPage;
use ep_connections_contract::profile::{
    Mention, PaperText, ParagraphRole, Profile, TextFormula, TextParagraph, TextReference,
};
use ep_connections_contract::{Channel, EdgeKind, Relation, Side};

use super::*;
use crate::profile::{self, KnownNames, paper};
use crate::registry::Registry;

fn prof(n: u128, paras: &[(ParagraphRole, &str)], refs: &[&str], reg: &Registry) -> Profile {
    let t = PaperText {
        paper: paper(n),
        title: Some(format!("Paper number {n} about things")),
        doi: None,
        paragraphs: paras
            .iter()
            .enumerate()
            .map(|(i, (role, text))| TextParagraph {
                n: u32::try_from(i).unwrap(),
                role: *role,
                section: "S".into(),
                pages: [1, 1],
                text: (*text).into(),
            })
            .collect(),
        formulas: vec![],
        markers: vec![],
        references: refs
            .iter()
            .enumerate()
            .map(|(i, d)| TextReference {
                index: u32::try_from(i).unwrap(),
                text: String::new(),
                doi: Some((*d).into()),
                ..TextReference::default()
            })
            .collect(),
        meanings: vec![],
    };
    profile::profile(&t, &reg.known(), 0)
}

fn page(title: &str, id: u64) -> PackPage {
    PackPage {
        title: title.into(),
        page_id: id,
        revision: 1,
        url: String::new(),
        wikidata: None,
        sections: vec![],
        redirects: vec![],
        aliases: vec![],
        reason: String::new(),
    }
}

fn library(reg: &mut Registry) -> Vec<Profile> {
    let m = ParagraphRole::Method;
    let ps = vec![
        prof(
            1,
            &[(
                m,
                "We solve Laplace's equation with the boundary element method. The boundary element method needs the boundary only. Laplace's equation has a known fundamental solution. The boundary element method is fast. For Laplace's equation the kernel is a logarithm.",
            )],
            &[],
            reg,
        ),
        prof(
            2,
            &[(
                m,
                "Steady temperature fields follow the heat equation in the steady state. The heat equation is discretised. Mesh refinement of the heat equation is studied.",
            )],
            &[],
            reg,
        ),
        prof(
            3,
            &[(
                m,
                "We apply the proper orthogonal decomposition to the wake. The proper orthogonal decomposition gives modes.",
            )],
            &[],
            reg,
        ),
        prof(
            4,
            &[(
                m,
                "A tutorial on principal component analysis. Principal component analysis reduces dimension.",
            )],
            &[],
            reg,
        ),
        prof(
            5,
            &[(m, "Graph colouring of planar maps with four colours.")],
            &["10.1/x", "10.1/y"],
            reg,
        ),
        prof(
            6,
            &[(m, "Colour classes of planar graphs again.")],
            &["10.1/x", "10.1/y", "10.1/z"],
            reg,
        ),
    ];
    for p in &ps {
        for mm in &p.mentions {
            reg.add_mention(p.paper, mm);
        }
    }
    ps
}

#[test]
fn bem_for_laplace_meets_steady_heat_conduction_by_its_equation() {
    let mut reg = Registry::new();
    let ps = library(&mut reg);
    let e = edges(&ps, &reg);
    let bem_heat = e
        .iter()
        .find(|e| e.id == edge_id(paper(1), paper(2)))
        .unwrap();
    assert!(
        matches!(
            bem_heat.kind,
            EdgeKind::SameEquation | EdgeKind::MethodAppliedToProblem
        ),
        "{bem_heat:?}"
    );
    assert!(
        bem_heat
            .evidence
            .iter()
            .any(|q| q.quote.contains("Laplace's equation"))
    );
    assert!(
        bem_heat
            .evidence
            .iter()
            .any(|q| q.quote.contains("heat equation"))
    );
}

#[test]
fn pca_and_pod_are_the_same_method_by_other_names_once_the_registry_relates_them() {
    let mut reg = Registry::new();
    reg.add_pack(
        "core",
        &[
            page("Principal component analysis", 1),
            page("Proper orthogonal decomposition", 2),
        ],
    );
    reg.add_pack_relation(
        "Proper orthogonal decomposition",
        "Principal component analysis",
        Relation::Equivalent,
        "POD is equivalent to principal component analysis.",
    );
    let ps = library(&mut reg);
    let e = edges(&ps, &reg);
    let pod_pca = e
        .iter()
        .find(|e| e.id == edge_id(paper(3), paper(4)))
        .unwrap();
    assert_eq!(pod_pca.kind, EdgeKind::SameMethodOtherNames, "{pod_pca:?}");
    assert!(
        pod_pca
            .evidence
            .iter()
            .any(|q| q.quote.starts_with("POD is equivalent"))
    );
}

#[test]
fn without_the_relation_pca_and_pod_do_not_connect() {
    let mut reg = Registry::new();
    let ps = library(&mut reg);
    let e = edges(&ps, &reg);
    assert!(
        e.iter().all(|e| e.id != edge_id(paper(3), paper(4))),
        "{e:?}"
    );
}

#[test]
fn shared_references_give_a_shared_source_edge_and_unrelated_papers_none() {
    let mut reg = Registry::new();
    let ps = library(&mut reg);
    let e = edges(&ps, &reg);
    let s = e
        .iter()
        .find(|e| e.id == edge_id(paper(5), paper(6)))
        .unwrap();
    assert_eq!(s.kind, EdgeKind::SharedSource);
    assert!(e.iter().all(|e| e.id != edge_id(paper(1), paper(5))));
}

#[test]
fn meaning_alone_gives_at_most_related() {
    let mut reg = Registry::new();
    let mut ps = library(&mut reg);
    // Unit vectors: papers 5 and 6 close, the others spread.
    let dims = 8;
    for (i, p) in ps.iter_mut().enumerate() {
        let mut v = vec![0.0f32; dims];
        v[i] = 1.0;
        if i == 5 {
            v = vec![0.0; dims];
            v[4] = 0.995;
            v[5] = 0.0999;
        }
        p.vectors = vec![v];
        p.embedder = Some("e".into());
        p.sources.clear();
    }
    let e = edges(&ps, &reg);
    let r = e
        .iter()
        .find(|e| e.id == edge_id(paper(5), paper(6)))
        .unwrap();
    assert_eq!(r.kind, EdgeKind::Related);
    assert!(r.confidence <= 0.5);
    let _ = KnownNames::default();
}

#[test]
fn an_equation_named_once_in_passing_connects_nothing() {
    let mut reg = Registry::new();
    let m = ParagraphRole::Method;
    let ps = vec![
        prof(
            1,
            &[(
                m,
                "We solve Laplace's equation with boundary elements. Laplace's equation has a known kernel. Laplace's equation is linear.",
            )],
            &[],
            &reg,
        ),
        prof(
            2,
            &[(
                ParagraphRole::Introduction,
                "Benchmarks include the heat equation, the wave equation, Poisson's equation and Helmholtz equation.",
            )],
            &[],
            &reg,
        ),
    ];
    for p in &ps {
        for mm in &p.mentions {
            reg.add_mention(p.paper, mm);
        }
    }
    let e = edges(&ps, &reg);
    assert!(e.is_empty(), "{e:?}");
}

#[test]
fn edges_come_strongest_first_with_stable_ids() {
    let mut reg = Registry::new();
    let ps = library(&mut reg);
    let e = edges(&ps, &reg);
    assert!(e.windows(2).all(|w| w[0].confidence >= w[1].confidence));
    assert_eq!(edge_id(paper(2), paper(1)), edge_id(paper(1), paper(2)));
}

#[test]
fn a_common_method_that_is_each_papers_own_still_joins_them() {
    let mut reg = Registry::new();
    let m = ParagraphRole::Other;
    let pinn = "Physics-informed neural networks (PINNs) solve the flow.";
    let mut ps: Vec<Profile> = (1..=6)
        .map(|i| {
            prof(
                i,
                &[
                    (m, pinn),
                    (m, "Other work used physics-informed neural networks too."),
                ],
                &[],
                &reg,
            )
        })
        .collect();
    ps[0].title = Some("Hybrid physics-informed neural networks for flow".into());
    ps[1].title = Some("Constrained physics-informed neural networks for waves".into());
    for p in &ps {
        for mm in &p.mentions {
            reg.add_mention(p.paper, mm);
        }
    }
    let e = edges(&ps, &reg);
    let first = e.iter().find(|x| {
        (x.a == ps[0].paper && x.b == ps[1].paper) || (x.a == ps[1].paper && x.b == ps[0].paper)
    });
    assert!(
        first.is_some_and(|x| x.kind == EdgeKind::SameMethod),
        "{e:?}"
    );
    assert!(
        !e.iter().any(|x| x.a == ps[2].paper && x.b == ps[3].paper
            || x.a == ps[3].paper && x.b == ps[2].paper),
        "named in passing in every paper, it joins none"
    );
}

#[test]
fn one_shared_topic_word_is_not_a_shared_method() {
    let mut reg = Registry::new();
    reg.add_pack(
        "core",
        &[ep_connections_contract::pack::PackPage {
            title: "Combustion".into(),
            page_id: 7,
            revision: 1,
            url: String::new(),
            wikidata: None,
            sections: vec![],
            redirects: vec![],
            aliases: vec![],
            reason: String::new(),
        }],
    );
    let m = ParagraphRole::Method;
    let ps = vec![
        prof(
            1,
            &[(
                m,
                "We model combustion of propane. Combustion is fast. Combustion heats the gas.",
            )],
            &[],
            &reg,
        ),
        prof(
            2,
            &[(
                m,
                "Biomass combustion emits carbon. Combustion in power plants is slow. Combustion is studied.",
            )],
            &[],
            &reg,
        ),
        prof(3, &[(m, "Nothing in common here at all.")], &[], &reg),
    ];
    for p in &ps {
        for mm in &p.mentions {
            reg.add_mention(p.paper, mm);
        }
    }
    let e = edges(&ps, &reg);
    assert!(e.iter().all(|x| x.kind != EdgeKind::SameMethod), "{e:?}");
}

fn seeded(texts: &[(u128, &str)]) -> (Registry, Vec<Profile>) {
    let mut reg = Registry::new();
    reg.add_seed();
    // Papers on other things, so that what the two share is not what every paper has.
    let others = [
        (91, "Graph colouring of planar maps with four colours."),
        (92, "A survey of medieval trade routes across the Alps."),
        (93, "Protein folding pathways studied by mass spectrometry."),
        (
            94,
            "Voting behaviour in municipal elections of small towns.",
        ),
    ];
    let ps: Vec<Profile> = texts
        .iter()
        .chain(others.iter())
        .map(|(n, t)| prof(*n, &[(ParagraphRole::Method, t)], &[], &reg))
        .collect();
    for p in &ps {
        for mm in &p.mentions {
            reg.add_mention(p.paper, mm);
        }
    }
    (reg, ps)
}

#[test]
fn one_method_under_two_names_links_with_no_pack_and_says_each_papers_name() {
    let (reg, ps) = seeded(&[
        (
            1,
            "We apply the proper orthogonal decomposition to the wake. The proper orthogonal decomposition gives modes. The proper orthogonal decomposition ranks them by energy.",
        ),
        (
            2,
            "A tutorial on principal component analysis. Principal component analysis reduces dimension. Principal component analysis keeps the variance.",
        ),
    ]);
    let e = edges(&ps, &reg);
    let e = e
        .iter()
        .find(|e| e.id == edge_id(paper(1), paper(2)))
        .unwrap();
    assert_eq!(e.kind, EdgeKind::SameMethodOtherNames, "{e:?}");
    let m = e
        .shared
        .iter()
        .find(|s| s.channel == Channel::Method)
        .unwrap();
    let (a, b) = (m.a.clone().unwrap(), m.b.clone().unwrap());
    let both = format!("{a} | {b}").to_lowercase();
    assert!(both.contains("proper orthogonal decomposition"), "{m:?}");
    assert!(both.contains("principal component analysis"), "{m:?}");
}

#[test]
fn one_equation_under_two_fields_names_is_told_with_the_step_between_the_forms() {
    let (reg, ps) = seeded(&[
        (
            1,
            "The electrostatic potential obeys Laplace's equation. Laplace's equation is solved on the disk. The solution of Laplace's equation is smooth.",
        ),
        (
            2,
            "Temperature follows the heat equation. The heat equation is discretised in time. Mesh refinement of the heat equation is studied.",
        ),
    ]);
    let e = edges(&ps, &reg);
    let e = e
        .iter()
        .find(|e| e.id == edge_id(paper(1), paper(2)))
        .unwrap();
    let q = e
        .shared
        .iter()
        .find(|s| s.channel == Channel::Equation)
        .unwrap();
    assert!(!q.name.is_empty(), "{q:?}");
    assert!(
        !q.steps.is_empty(),
        "the heat equation meets Laplace's in the steady state: {q:?}"
    );
    // The other paper's own name of it is kept.
    assert!(
        q.b.as_deref()
            .is_some_and(|b| b.to_lowercase().contains("heat")),
        "{q:?}"
    );
}

#[test]
fn shared_terms_are_phrases_never_single_words_or_plain_talk() {
    let text = "The thermal boundary layer grows along the plate. The thermal boundary layer is thin. \
                The largest value is found near the wall. The largest value falls downstream. \
                We use the finite volume method. The finite volume method is conservative.";
    let (reg, ps) = seeded(&[(1, text), (2, text)]);
    let e = edges(&ps, &reg);
    let e = e
        .iter()
        .find(|e| e.id == edge_id(paper(1), paper(2)))
        .unwrap();
    let words: Vec<&str> = e
        .shared
        .iter()
        .filter(|s| s.channel == Channel::Words)
        .map(|s| s.name.as_str())
        .collect();
    assert!(words.iter().all(|w| w.contains(' ')), "{words:?}");
    assert!(words.iter().all(|w| !w.contains("largest")), "{words:?}");
    assert!(
        e.shared.iter().any(
            |s| s.channel == Channel::Method && s.name.to_lowercase().contains("finite volume")
        ),
        "{:?}",
        e.shared
    );
}

#[test]
fn a_method_most_of_the_library_says_links_no_pair_by_itself() {
    let mut reg = Registry::new();
    let ab = ParagraphRole::Abstract;
    let ps: Vec<Profile> = (1..=8)
        .map(|i| {
            prof(
                i,
                &[
                    (ab, "We train a neural network (NN) on the data."),
                    (
                        ParagraphRole::Method,
                        "The neural network has four layers. The neural network is trained.",
                    ),
                ],
                &[],
                &reg,
            )
        })
        .collect();
    for p in &ps {
        for mm in &p.mentions {
            reg.add_mention(p.paper, mm);
        }
    }
    let e = edges(&ps, &reg);
    assert!(
        e.iter().all(|x| x.kind != EdgeKind::SameMethod),
        "said in every abstract, it links none: {e:?}"
    );
}

#[test]
fn inflected_names_are_one_name_and_two_names_are_two() {
    assert!(one_name("finite element", "finite element method"));
    assert!(one_name("finite element method", "finite element"));
    assert!(!one_name(
        "proper orthogonal decomposition",
        "principal component analysis"
    ));
}

#[test]
fn one_weak_channel_reads_weak_and_agreeing_channels_add_up() {
    let weak = together(&[(0.3, 0.9)]);
    assert!(weak < 0.3, "{weak}");
    let two = together(&[(0.3, 0.9), (0.5, 0.95)]);
    assert!(two > 0.5 && two < 0.75, "{two}");
    assert!(together(&[(1.0, 0.95), (1.0, 0.9)]) <= 1.0);
}

#[test]
fn a_paragraph_of_plot_numbers_tells_nothing() {
    assert!(mostly_numbers(
        "Profiles at three times are shown. 0 4 8 12 16 0 1 2 3 4 5 6 Parameter value Iterations"
    ));
    assert!(!mostly_numbers(
        "We train for 100 epochs on 8 GPUs and keep the model with the lowest validation error."
    ));
}

#[test]
fn the_papers_own_method_leads_its_list_however_the_list_writes_it() {
    let reg = Registry::default();
    let mut p = prof(
        1,
        &[(
            ParagraphRole::Method,
            "We compare with the finite element method on a mesh.",
        )],
        &[],
        &reg,
    );
    crate::own::merge(
        &mut p,
        &[crate::own::Said {
            name: "finite element method".into(),
            quote: "We compare with the finite element method on a mesh.".into(),
        }],
    );
    let other = |name: &str| ep_connections_contract::MethodUse {
        node: format!("m:{}", names::key(name)),
        name_here: name.into(),
        page: 1,
        quote: String::new(),
    };
    let ranked = ranked_uses(
        &p,
        vec![other("spectral method"), other("FINITE ELEMENT METHOD")],
    );
    assert_eq!(ranked[0].name_here, "FINITE ELEMENT METHOD");
}

#[test]
fn one_embedding_model_is_one_whatever_its_path() {
    let reg = Registry::new();
    let paras = [(ParagraphRole::Method, "The plate is meshed and solved.")];
    let mut two = [prof(1, &paras, &[], &reg), prof(2, &paras, &[], &reg)];
    for (p, model) in two
        .iter_mut()
        .zip(["C:\\models\\Bge-Small.gguf", "bge-small"])
    {
        p.vectors = vec![vec![1.0, 0.0]];
        p.embedder = Some(model.into());
    }
    let close = |two: &[Profile]| {
        let read = Library::read(two, &reg).papers;
        meaning(&read[0], &read[1])
    };
    assert!(close(&two).is_some());
    two[1].embedder = Some("another".into());
    assert!(close(&two).is_none());
}

#[test]
fn an_abbreviation_is_not_a_word_of_another_language() {
    let les = |text: &str| {
        let p = prof(1, &[(ParagraphRole::Abstract, text)], &[], &Registry::new());
        let m = Mention {
            name: "large eddy simulation".into(),
            key: "large eddy simulation".into(),
            short: Some("LES".into()),
            page: 9,
            paragraph: 9,
            role: ParagraphRole::Discussion,
            quote: String::new(),
            cites: vec![],
            count: 1,
            usage: Usage::Unclear,
            own: false,
        };
        Front::of(&p).own(&m) == Own::Said
    };
    // A French abstract is full of "les"; it says nothing of large eddy simulation.
    assert!(!les(
        "Nous étudions les ondes et les chocs dans les étoiles."
    ));
    assert!(les("We run a wall-modelled LES of the flow."));
    assert!(les("We compare two LESs of the flow."));
    assert!(les("This is a large-eddy simulation of the flow."));
    assert!(!les("We read the FILES of the flow."));
}

#[test]
fn telling_paragraphs_are_chosen_once() {
    let mut reg = Registry::new();
    let mut profiles = library(&mut reg);
    for (n, p) in profiles.iter_mut().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let x = n as f32 / 10.0;
        p.vectors = vec![vec![x.cos(), x.sin()]; p.paragraphs.len()];
    }
    let before = CHOSEN.with(std::cell::Cell::get);
    let _ = edges(&profiles, &reg);
    let chosen = CHOSEN.with(std::cell::Cell::get) - before;
    assert_eq!(
        chosen,
        profiles.len(),
        "once for each paper, not for each pair"
    );
}

#[test]
fn the_quick_product_is_near_the_exact_one() {
    let vector = |seed: u32| -> Vec<f32> {
        let mut x = seed;
        let v: Vec<f32> = (0..387)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                #[allow(clippy::cast_precision_loss)]
                let y = (x >> 8) as f32;
                y / 8_388_608.0 - 1.0
            })
            .collect();
        let n = dot(&v, &v).sqrt();
        #[allow(clippy::cast_possible_truncation)]
        v.iter().map(|y| (f64::from(*y) / n) as f32).collect()
    };
    for i in 0..60 {
        let (a, b) = (vector(i), vector(i / 2 + 7));
        let off = (dot(&a, &b) - f64::from(quick_dot(&a, &b))).abs();
        assert!(off < QUICK_IS_OFF / 10.0, "{off}");
    }
}

#[test]
fn a_link_on_a_formula_that_is_not_proven_says_so() {
    let mut reg = Registry::new();
    let link = |reg: &mut Registry, enhanced: bool, edited: bool, confirmed: bool| {
        let mut ps = library(reg);
        for (i, on) in [(4, false), (5, true)] {
            // Bold in one paper and upright in the other; given twice, so it is the paper's own.
            let latex = [
                r"\partial_t u = \kappa \nabla^2 u",
                r"\partial_t \mathbf{u} = \kappa \nabla^2 \mathbf{u}",
            ][i - 4];
            ps[i].formulas = [2, 3]
                .map(|page| TextFormula {
                    page,
                    latex: latex.into(),
                    enhanced: on && enhanced,
                    edited: on && edited,
                    confirmed: on && confirmed,
                })
                .into();
            profile::relearn(&mut ps[i], &reg.known());
        }
        let e = edges(&ps, reg)
            .into_iter()
            .find(|e| e.id == edge_id(paper(5), paper(6)))
            .unwrap();
        let shared = e
            .shared
            .iter()
            .find(|s| s.channel == Channel::Equation)
            .map(|s| (s.enhanced, s.edited, s.confirmed));
        let sides: Vec<Side> = e
            .evidence
            .iter()
            .filter(|q| (q.enhanced, q.edited, q.confirmed) == (enhanced, edited, confirmed))
            .map(|q| q.side)
            .collect();
        (shared, sides)
    };
    let b = vec![Side::B];
    for says in [
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        let got = link(&mut reg, says.0, says.1, says.2);
        assert_eq!(got, (Some(says), b.clone()));
    }
    let none = (false, false, false);
    assert_eq!(link(&mut reg, false, false, false).0, Some(none));
}

/// Three papers of three fields that name one section of theirs alike, and twelve others.
fn alike_in_a_section(section: &str) -> (Registry, Vec<Profile>) {
    let m = ParagraphRole::Method;
    let mut reg = Registry::new();
    let mut ps: Vec<Profile> = [
        "Bridges bend under lorries. We test the steel using the rank reversal method. The rank reversal method orders the loads.",
        "Wheat grows in dry soil. We change the rain using the rank reversal method. The rank reversal method orders the fields.",
        "Loans fail in bad years. We change the rates using the rank reversal method. The rank reversal method orders the banks.",
        "Planar graphs are coloured with four colours.",
        "Old coins are dated by their edges.",
        "Whales sing at night in winter.",
        "Glass flows slowly near its melting point.",
    ]
    .iter()
    .zip(1..)
    .map(|(t, n)| prof(n, &[(m, t)], &[], &reg))
    .collect();
    // Enough papers that a method of three of them is rare.
    ps.extend((8..16).map(|n| prof(n, &[(m, &format!("Village{n} keeps bees{n}."))], &[], &reg)));
    for p in &mut ps[..3] {
        p.paragraphs[0].section = section.into();
    }
    for p in &ps {
        for mm in &p.mentions {
            reg.add_mention(p.paper, mm);
        }
    }
    (reg, ps)
}

#[test]
fn a_section_many_papers_have_joins_none_of_them() {
    let (reg, ps) = alike_in_a_section("2.3. Rank reversal method");
    assert!(
        ps[0]
            .mentions
            .iter()
            .any(|m| m.key == "rank reversal method")
    );
    assert_eq!(edges(&ps, &reg), vec![]);
    // The same name where no section is called so stays a reason.
    let (reg, ps) = alike_in_a_section("2.3. Loads");
    assert_ne!(edges(&ps, &reg), vec![]);
}

#[test]
fn a_paper_read_before_names_of_any_study_were_dropped_joins_nothing_by_them() {
    let (reg, mut ps) = alike_in_a_section("2.3. Loads");
    for p in &mut ps {
        for m in &mut p.mentions {
            m.name = "search strategy".into();
            m.key = "search strategy".into();
        }
    }
    let mut again = Registry::new();
    for p in &ps {
        for m in &p.mentions {
            again.add_mention(p.paper, m);
        }
    }
    drop(reg);
    assert!(
        edges(&ps, &again).iter().all(
            |e| e.shared.is_empty() && !e.channels.iter().any(|w| w.channel == Channel::Method)
        )
    );
}

/// What a model said against the reason an edge rests on.
#[test]
fn a_known_method_joins_papers_though_its_name_begins_with_a_plain_word() {
    let of = |name: &str| {
        let first = format!("We compute wakes behind towers by {name}. The {name} runs long.");
        let second = format!("We use {name} for smoke in tunnels. The {name} needs fine grids.");
        let (reg, ps) = seeded(&[(1, &first), (2, &second)]);
        edges(&ps, &reg)
            .iter()
            .flat_map(|e| e.shared.iter().map(|s| (s.channel, s.name.to_lowercase())))
            .any(|(c, n)| c == Channel::Method && n == name)
    };
    assert!(of("large eddy simulation"));
    // Nothing knows this one: it is a plain word before a shape.
    assert!(!of("large tower simulation"));
}

fn refusal(e: &Edge, sure: bool) -> Refusals {
    let (channel, name, quotes) = judged(e).unwrap();
    let said = Refusal {
        channel,
        name,
        quotes: quotes.to_vec(),
        said: "They only share the word.".into(),
        sure,
    };
    Refusals::from([(e.id.clone(), vec![said])])
}

#[test]
fn a_doubted_reason_is_weak_and_one_refused_twice_is_gone() {
    let (reg, ps) = alike_in_a_section("2.3. Loads");
    let before = edges(&ps, &reg);
    let id = edge_id(paper(1), paper(2));
    let of = |all: &[Edge]| all.iter().find(|e| e.id == id).cloned();
    let e = of(&before).unwrap();
    assert_eq!(e.kind, EdgeKind::SameMethod);

    let doubted = of(&edges_but(&ps, &reg, &refusal(&e, false))).unwrap();
    assert!(doubted.confidence <= 0.5 && doubted.confidence <= e.confidence);
    assert_eq!((doubted.kind, &doubted.evidence), (e.kind, &e.evidence));
    assert_eq!(doubted.refused.len(), 1, "a person can see why");

    let after = edges_but(&ps, &reg, &refusal(&e, true));
    assert!(of(&after).is_none(), "it had no other reason: {after:?}");
    assert_eq!(
        after.len(),
        before.len() - 1,
        "the others stay as they were"
    );

    // The paper reads otherwise now: what was said is not about it.
    let mut changed = ps.clone();
    for m in &mut changed[0].mentions {
        m.quote.push_str(" Twice.");
    }
    let again = of(&edges_but(&changed, &reg, &refusal(&e, true))).unwrap();
    assert_eq!(again.refused, vec![]);
    assert!((again.confidence - e.confidence).abs() < 1e-9);
}

#[test]
fn a_link_with_other_reasons_stays_without_the_refused_one() {
    let m = ParagraphRole::Method;
    let mut reg = Registry::new();
    let refs = ["10.1/a", "10.1/b", "10.1/c", "10.1/d", "10.1/e"];
    let one =
        "Bridges bend. We use the rank reversal method. The rank reversal method orders the loads.";
    let two =
        "Wheat grows. We use the rank reversal method. The rank reversal method orders the fields.";
    let ps = vec![
        prof(1, &[(m, one)], &refs, &reg),
        prof(2, &[(m, two)], &refs, &reg),
        prof(3, &[(m, "Whales sing at night in winter.")], &[], &reg),
        prof(4, &[(m, "Old coins are dated by their edges.")], &[], &reg),
    ];
    for p in &ps {
        for mm in &p.mentions {
            reg.add_mention(p.paper, mm);
        }
    }
    let e = edges(&ps, &reg).remove(0);
    assert_eq!(e.kind, EdgeKind::SameMethod);
    let left = edges_but(&ps, &reg, &refusal(&e, true)).remove(0);
    assert_eq!(left.kind, EdgeKind::SharedSource);
    assert!(left.shared.iter().all(|s| s.channel != Channel::Method));
    assert!(left.channels.iter().all(|c| c.channel != Channel::Method));
    assert!(judged(&left).is_none(), "sources are counted, not read");
    // Doubted only: as strong as the sources alone make it.
    let doubted = edges_but(&ps, &reg, &refusal(&e, false)).remove(0);
    assert!((doubted.confidence - left.confidence).abs() < 1e-9);
}

#[test]
fn an_equation_the_app_proved_is_doubted_never_taken_away() {
    let mut reg = Registry::new();
    let mut ps = library(&mut reg);
    let id = edge_id(paper(1), paper(2));
    let of =
        |ps: &[Profile], no: &Refusals| edges_but(ps, &reg, no).into_iter().find(|e| e.id == id);
    let e = of(&ps, &Refusals::new()).unwrap();
    assert_eq!(judged(&e).unwrap().0, Channel::Equation);
    let no = refusal(&e, true);
    assert!(
        of(&ps, &no).is_none_or(|x| x.evidence != e.evidence),
        "equations the texts only name can be taken away"
    );
    for p in &mut ps {
        for q in &mut p.equations {
            q.from = EquationFrom::Formula;
        }
    }
    let before = of(&ps, &Refusals::new()).unwrap();
    let after = of(&ps, &refusal(&before, true)).unwrap();
    assert_eq!(after.evidence, before.evidence);
    assert!(after.confidence <= 0.5);
}

#[test]
fn a_reference_most_of_the_library_cites_joins_no_two_papers() {
    let reg = Registry::new();
    let standard = [
        "10.1/standard-a",
        "10.1/standard-b",
        "10.1/standard-c",
        "10.1/standard-d",
    ];
    let rare = ["10.2/rare-a", "10.2/rare-b"];
    let ps: Vec<Profile> = (1..=20)
        .map(|n| {
            let mut refs = standard.to_vec();
            if n <= 2 {
                refs.extend(rare);
            }
            let text = format!("Paper {n} is about its own subject number {n}.");
            prof(n, &[(ParagraphRole::Introduction, &text)], &refs, &reg)
        })
        .collect();
    let of: Vec<Edge> = edges(&ps, &reg)
        .into_iter()
        .filter(|e| e.kind == EdgeKind::SharedSource)
        .collect();
    assert_eq!(of.len(), 1, "only the two with references of their own");
    assert_eq!((of[0].a, of[0].b), (ps[0].paper, ps[1].paper));
    assert!(
        rare.iter().any(|r| of[0].evidence[0].quote.contains(r)),
        "the telling reference is the one shown: {:?}",
        of[0].evidence
    );
    // In a library of a few papers there is nothing to tell a standard work by.
    assert_eq!(edges(&ps[2..5], &reg).len(), 3);
}

#[test]
fn a_method_joins_two_papers_only_when_both_use_it() {
    // One of the two uses it; the other says this of it.
    let of = |says: &str, role, refs: &[&str]| {
        let mut reg = Registry::new();
        let m = ParagraphRole::Method;
        let one =
            "We use the rank reversal method for the loads. The rank reversal method is quick.";
        let mut ps = vec![
            prof(1, &[(m, one)], refs, &reg),
            prof(2, &[(role, says)], refs, &reg),
        ];
        ps.extend(
            (8..16).map(|n| prof(n, &[(m, &format!("Village{n} keeps bees{n}."))], &[], &reg)),
        );
        for p in &ps {
            for mm in &p.mentions {
                reg.add_mention(p.paper, mm);
            }
        }
        edges(&ps, &reg).pop()
    };
    let intro = ParagraphRole::Introduction;
    let sure = of(
        "We use the rank reversal method for wheat. The rank reversal method is good.",
        intro,
        &[],
    )
    .unwrap();
    assert_eq!(sure.kind, EdgeKind::SameMethod);
    assert!(!sure.shared[0].unsure);
    for named in [
        "Farmers used the rank reversal method before. The rank reversal method is slow.",
        "Unlike the rank reversal method, ours is quick. We compared it with the rank reversal method.",
    ] {
        assert_eq!(of(named, intro, &[]), None, "{named}");
    }
    // The words leave it open: it joins them by itself no more than weakly, and says so.
    let open = "The rank reversal method orders fields. The rank reversal method is slow.";
    let alone = of(open, ParagraphRole::Method, &[]);
    assert!(alone.is_none_or(|e| e.confidence <= 0.5));
    let refs = ["10.1/a", "10.1/b", "10.1/c", "10.1/d", "10.1/e"];
    let cited = of(open, ParagraphRole::Method, &refs).unwrap();
    assert_ne!(cited.kind, EdgeKind::SameMethod);
    assert!(cited.shared.iter().any(|s| s.unsure), "{cited:?}");
}
