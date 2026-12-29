#![allow(clippy::unwrap_used)]

use ep_connections_contract::profile::{
    EquationFrom, PaperText, ParagraphRole, TextFormula, TextMarker, TextParagraph, TextReference,
};

use super::*;
use crate::signature::{How, compare, sign};

fn para(n: u32, role: ParagraphRole, section: &str, page: u32, text: &str) -> TextParagraph {
    TextParagraph {
        n,
        role,
        section: section.into(),
        pages: [page, page],
        text: text.into(),
    }
}

fn text(paragraphs: Vec<TextParagraph>) -> PaperText {
    PaperText {
        paper: paper(1),
        title: Some("Boundary elements for the Dirichlet problem on a disk".into()),
        doi: Some("https://doi.org/10.1000/ABC.1".into()),
        paragraphs,
        formulas: vec![],
        markers: vec![],
        references: vec![],
        meanings: vec![],
    }
}

#[test]
fn sentences_do_not_end_at_abbreviations() {
    let t = "We follow Smith et al. [3] here. See Eq. (4) and Fig. 2 for details. The end.";
    let s: Vec<&str> = sentences(t).into_iter().map(|r| &t[r]).collect();
    assert_eq!(
        s,
        [
            "We follow Smith et al. [3] here.",
            "See Eq. (4) and Fig. 2 for details.",
            "The end."
        ]
    );
}

#[test]
fn method_names_are_found_by_their_shape_with_their_abbreviation() {
    let t = text(vec![
        para(
            0,
            ParagraphRole::Method,
            "2 Method",
            3,
            "We use the proper orthogonal decomposition (POD) of the wake. A novel numerical method is not a name. POD modes are sorted by energy.",
        ),
        para(
            1,
            ParagraphRole::Introduction,
            "1 Introduction",
            1,
            "Earlier work applied the boundary element method to such flows. The boundary element method needs the boundary only.",
        ),
    ]);
    let m = mentions(&t, &KnownNames::default());
    let pod = m
        .iter()
        .find(|m| m.key == "proper orthogonal decomposition")
        .unwrap();
    assert_eq!(pod.short.as_deref(), Some("POD"));
    assert_eq!(
        pod.count, 2,
        "the abbreviation later counts as the same method"
    );
    assert_eq!(pod.role, ParagraphRole::Method);
    assert_eq!(pod.page, 3);
    assert_eq!(
        pod.quote,
        "We use the proper orthogonal decomposition (POD) of the wake."
    );
    assert!(m.iter().any(|m| m.key == "boundary element method"));
    assert!(
        m.iter().all(|m| !m.key.contains("numerical method")),
        "generic words make no name: {m:?}"
    );
}

#[test]
fn a_shape_named_once_is_no_mention_and_soft_hyphens_join_words() {
    let t = text(vec![para(
        0,
        ParagraphRole::Method,
        "Method",
        1,
        "Several solution techniques exist. The finite dif\u{ad}ference method is used. The finite dif\u{ad}ference method converges.",
    )]);
    let keys: Vec<String> = mentions(&t, &KnownNames::default())
        .into_iter()
        .map(|m| m.key)
        .collect();
    assert_eq!(keys, ["finite difference method"]);
}

#[test]
fn known_names_are_found_whatever_their_spelling() {
    let known = KnownNames::new(["Kriging", "Gaussian process regression", "Kalman filter"]);
    let t = text(vec![para(
        0,
        ParagraphRole::Method,
        "Method",
        2,
        "The field is interpolated by kriging, and a Kalman-filter tracks the state.",
    )]);
    let m = mentions(&t, &known);
    let keys: Vec<&str> = m.iter().map(|m| m.key.as_str()).collect();
    assert!(keys.contains(&"kriging"), "{keys:?}");
    assert!(keys.contains(&"kalman filter"), "{keys:?}");
}

#[test]
fn a_mention_carries_the_citations_of_its_sentence() {
    let mut t = text(vec![para(
        0,
        ParagraphRole::Method,
        "Method",
        4,
        "The boundary element method [12] reduces the problem to the boundary. Nothing cited here for the boundary element method.",
    )]);
    t.markers = vec![
        TextMarker {
            page: 4,
            text: "[12]".into(),
            entries: vec![11],
        },
        TextMarker {
            page: 9,
            text: "[12]".into(),
            entries: vec![99],
        },
    ];
    let m = mentions(&t, &KnownNames::default());
    let bem = m
        .iter()
        .find(|m| m.key == "boundary element method")
        .unwrap();
    assert_eq!(bem.cites, vec![11], "only markers of the same page count");
}

#[test]
fn named_equations_sign_and_steady_heat_meets_laplace() {
    let t = text(vec![
        para(
            0,
            ParagraphRole::Method,
            "Method",
            1,
            "We solve Laplace's equation on the unit disk.",
        ),
        para(
            1,
            ParagraphRole::Method,
            "Model",
            2,
            "Temperature obeys the heat equation in the plate.",
        ),
    ]);
    let eq = equations(&t);
    assert_eq!(eq.len(), 2, "{eq:?}");
    assert!(eq.iter().all(|e| e.from == EquationFrom::Named));
    let lap = eq.iter().find(|e| e.family == "laplace").unwrap();
    let heat = eq.iter().find(|e| e.family == "diffusion").unwrap();
    assert_eq!(lap.quote, "We solve Laplace's equation on the unit disk.");
    let m = compare(&sign(&heat.latex).unwrap(), &sign(&lap.latex).unwrap()).unwrap();
    assert!(matches!(m.how, How::Reduced { .. }), "{m:?}");
}

#[test]
fn every_named_form_signs_to_its_family() {
    // Equations of design §20.8 have no family of their own: they meet by their exact form.
    let by_form = [
        "allen cahn equation",
        "cahn hilliard equation",
        "oberbeck boussinesq equation",
        "boussinesq approximation",
        "boussinesq equation of convection",
        "hamilton jacobi bellman equation",
        "hjb equation",
        "fokker planck equation",
        "kolmogorov forward equation",
        "smoluchowski equation",
        "korteweg de vries equation",
        "kdv equation",
        "compressible euler equation",
        "incompressible euler equation",
        "maxwell equation",
        "maxwell s equation",
    ];
    for (name, latex) in named_forms() {
        let s = sign(latex).unwrap_or_else(|e| panic!("{name}: {latex}: {e}"));
        if !by_form.contains(&name) {
            assert_ne!(s.family, Family::Unknown, "{name}: {}", s.normal);
        }
    }
}

#[test]
fn a_line_that_only_looks_like_an_equation_is_none() {
    let mut t = two_paragraphs();
    t.paragraphs[1].text.push_str("\n−∆u = g in Ω, (1)\n");
    assert!(equations(&t).is_empty(), "{:?}", equations(&t));
}

#[test]
fn formulas_kept_before_they_were_checked_are_not_used() {
    let mut t = two_paragraphs();
    t.formulas = vec![TextFormula {
        page: 3,
        latex: r"-\Delta u = g".into(),
        enhanced: false,
        edited: false,
        confirmed: false,
    }];
    let known = KnownNames::default();
    let mut p = profile(&t, &known, 0);
    relearn(&mut p, &known);
    assert_eq!(
        (p.equations.len(), p.info().proven),
        (1, 1),
        "{:?}",
        p.equations
    );
    p.version = 5;
    relearn(&mut p, &known);
    assert!(p.equations.is_empty(), "{:?}", p.equations);
    assert_eq!((p.info().proven, p.info().left_out), (0, 1));
}

#[test]
fn references_become_source_keys() {
    let mut t = text(vec![]);
    t.references = vec![
        TextReference {
            index: 0,
            text: "A".into(),
            doi: Some("10.1016/J.JCP.2020.1".into()),
            ..TextReference::default()
        },
        TextReference {
            index: 1,
            text: "B".into(),
            arxiv: Some("2112.12067v1".into()),
            ..TextReference::default()
        },
        TextReference {
            index: 2,
            text: "C".into(),
            title: Some("A tutorial on principal component analysis".into()),
            ..TextReference::default()
        },
        TextReference {
            index: 3,
            text: "D".into(),
            title: Some("Notes".into()),
            ..TextReference::default()
        },
    ];
    let k: Vec<String> = sources(&t).into_iter().map(|s| s.key).collect();
    assert_eq!(
        k,
        [
            "arxiv:2112.12067",
            "doi:10.1016/j.jcp.2020.1",
            "title:tutorial principal component analysis"
        ]
    );
    let p = profile(&t, &KnownNames::default(), 5);
    assert_eq!(p.own_keys[0], "doi:10.1000/abc.1");
    assert_eq!(p.made_ms, 5);
}

#[test]
fn terms_count_words_and_pairs_without_stop_words() {
    let t = text(vec![para(
        0,
        ParagraphRole::Method,
        "Method",
        1,
        "The boundary integral is evaluated. The boundary integral is singular at the node.",
    )]);
    let terms = terms(&t);
    assert!(
        terms.contains(&("boundary integral".to_owned(), 2)),
        "{terms:?}"
    );
    assert!(terms.iter().all(|(w, _)| w != "the"));
}

#[test]
fn section_roles_come_from_knowledge_and_headings() {
    assert_eq!(role_of("method", "2 Method", 4), ParagraphRole::Method);
    assert_eq!(
        role_of("other", "3 Governing equations", 9),
        ParagraphRole::Method
    );
    assert_eq!(role_of("other", "Abstract", 0), ParagraphRole::Abstract);
    assert_eq!(
        role_of("other", "Related work", 3),
        ParagraphRole::Background
    );
}

#[test]
fn the_longest_equation_name_wins_and_plurals_read_as_one() {
    let n = named_in("The incompressible Navier-Stokes equations are solved.");
    assert_eq!(n.len(), 1, "{n:?}");
    assert!(n[0].0.contains("navier"), "{n:?}");
    assert_eq!(
        named_in("A reaction diffusion equation models the front."),
        Vec::new()
    );
}

#[test]
fn one_equation_named_by_two_fields_has_one_form() {
    let form = |s: &str| named_in(s).first().map(|x| x.1);
    assert!(form("Darcy flow in the aquifer.").is_some());
    assert_eq!(
        form("We solve the screened Poisson equation."),
        form("The Debye-Huckel equation gives the potential.")
    );
    assert_eq!(
        form("Fick's second law describes the species."),
        form("The heat equation describes the temperature.")
    );
}

#[test]
fn equation_families_and_surnames_are_shown_as_a_reader_writes_them() {
    assert_eq!(equation_title("poisson"), "Poisson's equation");
    assert_eq!(equation_title("navier_stokes"), "Navier–Stokes equations");
    assert!(shown_name("navier-stokes equations").starts_with("Navier"));
}

#[test]
fn a_bibliography_reads_as_one_and_a_citing_paragraph_does_not() {
    use super::bibliography_like;
    assert!(bibliography_like(
        "[12] M. Raissi, P. Perdikaris, G. E. Karniadakis, Physics-informed neural networks, J. Comput. Phys. 378 (2019) 686–707. [13] C. Johnson, Numerical Solution of PDEs by the Finite Element Method, Computer Methods in Applied Mechanics, vol. 4, pp. 11–20, 1987."
    ));
    assert!(!bibliography_like(
        "Following Raissi et al. (2019), we train a physics-informed neural network on the residual of Burgers' equation and compare it with a finite element solution on a uniform mesh of the unit square, refined until the error stops changing."
    ));
}

#[test]
fn a_journal_in_the_reference_list_is_no_method() {
    let t = PaperText {
        paper: paper(9),
        title: None,
        doi: None,
        paragraphs: vec![
            TextParagraph {
                n: 0,
                role: ParagraphRole::Method,
                section: "Method".into(),
                pages: [1, 1],
                text: "We use the boundary element method. The boundary element method needs only the boundary.".into(),
            },
            TextParagraph {
                n: 1,
                role: ParagraphRole::Other,
                section: "Bibliography".into(),
                pages: [9, 9],
                text: "[1] A. Smith, Galerkin approximations, Computer Methods in Applied Mechanics and Engineering 12 (1990) 1–20. [2] B. Jones, On the Computer Methods in Applied Mechanics and Engineering, vol. 3, pp. 5–9, 1991. [3] C. Lee, Computer Methods in Applied Mechanics and Engineering 7 (1999) 2–4.".into(),
            },
        ],
        formulas: vec![],
        markers: vec![],
        references: vec![],
        meanings: vec![],
    };
    let p = profile(&t, &KnownNames::default(), 0);
    assert!(
        p.mentions
            .iter()
            .any(|m| m.key == "boundary element method")
    );
    assert!(
        p.mentions
            .iter()
            .all(|m| !m.key.contains("computer method")),
        "{:?}",
        p.mentions
    );
    assert_eq!(p.paragraphs.len(), 1);
}

#[test]
fn the_equations_the_evaluation_missed_are_named() {
    for (sentence, name) in [
        (
            "We consider the Schr\u{fffd}odinger equation with periodic boundaries.",
            "schrodinger equation",
        ),
        (
            "The Allen-Cahn equation is a reaction-diffusion problem.",
            "allen cahn equation",
        ),
        (
            "Convection follows the Oberbeck-Boussinesq equations.",
            "oberbeck boussinesq equation",
        ),
        (
            "It solves the Hamilton-Jacobi-Bellman equation in high dimension.",
            "hamilton jacobi bellman equation",
        ),
        (
            "The density obeys the Fokker-Planck equation.",
            "fokker planck equation",
        ),
    ] {
        assert!(
            named_in(sentence).iter().any(|(n, _)| *n == name),
            "{sentence}: {:?}",
            named_in(sentence)
        );
    }
}

#[test]
fn a_method_is_quoted_from_the_text_not_from_the_title_and_authors() {
    let mut t = text(vec![
        para(
            0,
            ParagraphRole::Abstract,
            "",
            1,
            "Boundary elements for the Dirichlet problem on a disk Jane Roe1, John Doe2 We study the boundary element method here.",
        ),
        para(
            1,
            ParagraphRole::Method,
            "Method",
            2,
            "The boundary element method reduces the problem to the boundary of the disk.",
        ),
    ]);
    t.title = Some("Boundary elements for the Dirichlet problem on a disk".into());
    let p = profile(&t, &KnownNames::default(), 0);
    let bem = p
        .mentions
        .iter()
        .find(|m| m.key == "boundary element method")
        .unwrap();
    assert_eq!(bem.paragraph, 1, "{}", bem.quote);
}

#[test]
fn a_name_that_goes_on_past_its_head_is_not_cut_there() {
    let t = text(vec![para(
        0,
        ParagraphRole::Abstract,
        "",
        1,
        "The essential tools of scientific machine learning are new. A support vector machine is trained.",
    )]);
    let p = profile(&t, &KnownNames::default(), 0);
    assert!(
        !p.mentions.iter().any(|m| m.key == "scientific machine"),
        "{:?}",
        p.mentions
    );
}

#[test]
fn learning_the_names_again_keeps_the_methods_the_paper_calls_its_own() {
    let mut p = profile(&two_paragraphs(), &KnownNames::default(), 0);
    let said = crate::own::Said {
        name: "boundary element method".into(),
        quote: "Others have used the boundary element method for this.".into(),
    };
    assert_eq!(crate::own::merge(&mut p, &[said]), 1);
    relearn(&mut p, &KnownNames::default());
    let m = p
        .mentions
        .iter()
        .find(|m| m.key == "boundary element method")
        .expect("kept");
    assert_eq!(m.role, ParagraphRole::Abstract);
}

fn two_paragraphs() -> PaperText {
    let para = |n, role, text: &str| TextParagraph {
        n,
        role,
        section: String::new(),
        pages: [1, 1],
        text: text.into(),
    };
    PaperText {
        paper: paper(1),
        title: Some("Heat in a thin plate".into()),
        doi: None,
        paragraphs: vec![
            para(
                0,
                ParagraphRole::Introduction,
                "Others have used the boundary element method for this.",
            ),
            para(1, ParagraphRole::Method, "The plate is meshed."),
        ],
        formulas: vec![],
        markers: vec![],
        references: vec![],
        meanings: vec![],
    }
}

#[test]
fn old_arxiv_ids_and_every_doi_address_give_one_key_each() {
    let entry = |index, doi: Option<&str>, arxiv: Option<&str>| {
        ep_connections_contract::profile::TextReference {
            index,
            doi: doi.map(str::to_owned),
            arxiv: arxiv.map(str::to_owned),
            ..Default::default()
        }
    };
    let text = PaperText {
        references: vec![
            entry(1, None, Some("solv-int/9701001")),
            entry(2, None, Some("solv-int/9701002v3")),
            entry(3, Some("http://doi.org/10.1000/A"), None),
            entry(4, Some("https://dx.doi.org/10.1000/b,"), None),
        ],
        ..two_paragraphs()
    };
    let keys: Vec<String> = sources(&text).into_iter().map(|s| s.key).collect();
    assert_eq!(
        keys,
        [
            "arxiv:solv-int/9701001",
            "arxiv:solv-int/9701002",
            "doi:10.1000/a",
            "doi:10.1000/b",
        ]
    );
}

#[test]
fn a_method_is_found_by_its_abbreviation_alone_when_the_paper_means_it() {
    let mut t = text(vec![TextParagraph {
        n: 0,
        role: ParagraphRole::Method,
        section: "Method".into(),
        pages: [2, 2],
        text: "The MPC controller runs every minute. We tune the MPC by hand.".into(),
    }]);
    let known = KnownNames::new(["model predictive control"]);
    assert!(mentions(&t, &known).is_empty(), "nothing tells it");
    t.meanings = vec![("MPC".into(), "multi-party computation".into())];
    assert!(mentions(&t, &known).is_empty(), "another meaning");
    t.meanings = vec![("MPC".into(), "Model Predictive Control".into())];
    let m = mentions(&t, &known);
    assert_eq!(m.len(), 1, "{m:?}");
    assert_eq!(
        (m[0].key.as_str(), m[0].count),
        ("model predictive control", 2)
    );
}

/// The search as it was: every stretch of the sentence from the longest down, each with its key
/// made anew.
fn longest_at_once(
    known: &KnownNames,
    sentence: &str,
    toks: &[Token<'_>],
    i: usize,
) -> Option<(usize, String)> {
    (1..=known.longest.min(toks.len() - i)).rev().find_map(|n| {
        let k = key(&sentence[toks[i].start..toks[i + n - 1].end]);
        known.get(&k).is_some().then_some((n, k))
    })
}

/// Pieces of names, and what stands between them, to throw together.
const WORDS: &[&str] = &[
    "a",
    "the",
    "A",
    "finite",
    "nite",
    "element",
    "elements",
    "method",
    "methods",
    "Kalman",
    "ensemble",
    "filter",
    "lter",
    "Laplace",
    "Laplace's",
    "Burgers'",
    "equation",
    "search",
    "Gauss",
    "Seidel",
    "of",
    "an",
    "average",
    "with",
    "small",
    "sample",
    "Schr",
    "odinger",
    "solver",
    "kriging",
    "ˆ",
    "ux",
    "eld",
    "steepest",
    "descent",
    "extended",
    "ͅ",
];
const BETWEEN: &[&str] = &[
    " ", " ", " ", "-", "–", "¨", " ¨", "¨ ", "\u{ad}", "*", "* ", ", ", "' ", "’s ", " ´", "ˇ",
    "\u{301}", " (", "'",
];

#[test]
fn the_quick_search_finds_the_same_names() {
    let known = KnownNames::new([
        "A* search algorithm",
        "A* search",
        "finite element",
        "finite element method",
        "extended finite element method",
        "Schrödinger equation solver",
        "The Laplace transform",
        "Laplace's method of steepest descent",
        "Burgers' equation",
        "Kalman filter",
        "ensemble Kalman filter",
        "ensemble Kalman filter with a small sample",
        "Gauss–Seidel method",
        "analysis of variance",
        "Kriging",
        "fast Fourier transforms",
        "flux field filter",
        "a method of an average",
    ]);
    let check = |sentence: &str| {
        let toks = tokens(sentence);
        let mut found = 0;
        for i in 0..toks.len() {
            let quick = known.longest_at(sentence, &toks, i);
            assert_eq!(
                quick,
                longest_at_once(&known, sentence, &toks, i),
                "{sentence:?} from {i}"
            );
            found += usize::from(quick.is_some());
        }
        found
    };
    for sentence in [
        "The A* search algorithms find a way; A * search does not.",
        "We use the nite element method, a fi-nite element method and ﬁnite elements.",
        "Finite ele\u{ad}ment meth\u{ad}ods and the extended Finite-Element Method",
        "A Schr¨odinger equation solver and a Schr\u{fffd} odinger ˆ equation solver",
        "Laplace’s method of steepest descent, the Laplace transforms, Burgers' equations",
        "the ensemble Kalman filter with a small, sample; an Ensemble Kalman lter",
        "Gauss-Seidel methods – Gauss Seidel ' method, analyses of variance",
        "ux eld lters and a method of an average",
    ] {
        assert!(check(sentence) >= 1, "{sentence}");
    }
    // Pieces thrown together, the same way each time.
    let mut dice = 9_u64;
    let mut throw = |n: usize| {
        dice = dice
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(dice >> 33).unwrap() % n
    };
    let mut found = 0;
    for _ in 0..3000 {
        let mut sentence = String::new();
        for _ in 0..12 {
            sentence.push_str(WORDS[throw(WORDS.len())]);
            sentence.push_str(BETWEEN[throw(BETWEEN.len())]);
        }
        found += check(&sentence);
    }
    assert!(found > 500, "{found}");
}

#[test]
fn an_equation_that_counts_by_a_formula_that_is_not_proven_says_so() {
    let mut t = two_paragraphs();
    let f = |page, enhanced| TextFormula {
        page,
        latex: r"-\Delta u = g".into(),
        enhanced,
        edited: false,
        confirmed: false,
    };
    let mine = |page| TextFormula {
        edited: true,
        confirmed: false,
        ..f(page, false)
    };
    let mut kept = |formulas| {
        t.formulas = formulas;
        let p = profile(&t, &KnownNames::default(), 0);
        let e = p.equations.iter().find(|e| e.from == EquationFrom::Formula);
        let e = e.map(|e| (e.page, e.count, e.enhanced)).unwrap();
        (e, p.info().proven, p.info().enhanced)
    };
    // Given twice with the one a model read: a link would rest on it.
    assert_eq!(kept(vec![f(2, true), f(3, false)]), ((2, 2, true), 1, 1));
    // Proven twice: it needs no other.
    let three = vec![f(2, true), f(3, false), f(4, false)];
    assert_eq!(kept(three), ((3, 3, false), 2, 1));
    // One a model read and one the person wrote: it rests on both.
    t.formulas = vec![mine(2), f(3, true)];
    let p = profile(&t, &KnownNames::default(), 0);
    let e = p.equations.iter().find(|e| e.from == EquationFrom::Formula);
    assert!(e.is_some_and(|e| e.count == 2 && e.enhanced && e.edited));
    assert_eq!((p.proven(), p.enhanced(), p.edited()), (0, 1, 1));
    // One the person confirmed is not proven by that either.
    let word = TextFormula {
        confirmed: true,
        ..f(2, false)
    };
    t.formulas = vec![word, f(3, false)];
    let p = profile(&t, &KnownNames::default(), 0);
    let e = p.equations.iter().find(|e| e.from == EquationFrom::Formula);
    assert!(e.is_some_and(|e| e.count == 2 && e.confirmed && !e.edited));
    assert_eq!((p.proven(), p.confirmed()), (1, 1));
}

#[test]
fn what_a_journal_prints_around_a_paper_is_not_its_text() {
    let body = "Sand is moved by rivers in flood. We use the boundary element method for the bed. The boundary element method needs the boundary only.";
    let t = text(vec![
        para(0, ParagraphRole::Introduction, "1. Introduction", 1, body),
        para(1, ParagraphRole::Method, "2. Methods", 2, body),
        // Statements in one run after the conclusion, with no heading of their own.
        para(
            2,
            ParagraphRole::Conclusion,
            "3. Conclusions",
            8,
            "Rivers carry less sand than before. Author Contributions: Conceptualization, A.B.; methodology, A.B.; formal risk analysis, C.D.; writing—review and editing, C.D. Funding: Paid by the river risk analysis fund.",
        ),
        para(
            3,
            ParagraphRole::Other,
            "Funding",
            8,
            "The river risk analysis fund paid. The risk analysis fund had no part in the work.",
        ),
    ]);
    let p = profile(&t, &KnownNames::default(), 0);
    let all: Vec<&str> = p.paragraphs.iter().map(|x| x.text.as_str()).collect();
    assert_eq!(all, [body, body, "Rivers carry less sand than before."]);
    assert!(
        p.mentions
            .iter()
            .any(|m| m.key == "boundary element method")
    );
    assert!(
        p.mentions.iter().all(|m| !m.key.contains("risk")),
        "{:?}",
        p.mentions
    );
    assert!(p.terms.iter().all(|(t, _)| !t.contains("risk")));
}
