#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use ep_connections_adapter_pack::Pack;
use ep_connections_contract::Relation;

use super::api::{Api, Reply, Transport, enc, retry_after_of, status_of};
use super::source::{Folder, Source};
use super::*;

fn sample_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../fixtures/packs/sample")
}

fn sample_scope() -> Scope {
    Scope::load(&sample_dir().join("scope.toml")).unwrap()
}

fn sample(scope: &Scope, limit: Option<usize>) -> select::Selection {
    let mut src = Folder::open(&sample_dir()).unwrap();
    select::select(&mut src, scope, limit, &mut |_| {}).unwrap()
}

#[test]
fn the_core_scope_reads() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let s = Scope::load(&root.join("engines/connections/packs/core.toml")).unwrap();
    assert_eq!((s.id.as_str(), s.depth, s.target_pages), ("core", 3, 5000));
    assert_eq!(s.categories.len(), 18);
    assert!(s.class_words.iter().any(|w| w == "algorithm"));
}

#[test]
fn wiki_pack_keeps_method_pages_and_says_why() {
    let sel = sample(&sample_scope(), None);
    let kept: Vec<(&str, &str)> = sel
        .kept
        .iter()
        .map(|c| (c.page.title.as_str(), c.reason.as_str()))
        .collect();
    assert_eq!(
        kept,
        [
            ("Boundary element method", "formulas: 3, title: method"),
            (
                "Heat equation",
                "class: parabolic partial differential equation"
            ),
            ("Kriging", "class: interpolation method"),
            (
                "Laplace's equation",
                "class: elliptic partial differential equation"
            ),
            ("Principal component analysis", "class: statistical method"),
            (
                "Proper orthogonal decomposition",
                "formulas: 3, title: decomposition"
            ),
        ]
    );
    let dropped: Vec<&str> = sel.dropped.iter().map(|d| d.0.as_str()).collect();
    assert_eq!(
        dropped,
        [
            "History of sample computing",
            "List of sample methods",
            "Sample conditioning"
        ]
    );
    assert!(
        sel.dropped[2]
            .1
            .starts_with("stage A: no method class (mathematical concept)")
    );
    // "Heat equation" sits in two categories and is met once; "Too deep method" is below the depth.
    assert_eq!((sel.categories, sel.titles, sel.candidates), (4, 9, 6));
    assert_eq!(sel.trees.get("Sample methods"), Some(&9));
    assert_eq!(sel.kept[1].category, "Sample methods");
}

#[test]
fn wiki_pack_rules_follow_the_scope() {
    let mut scope = sample_scope();
    scope.depth = 0;
    let sel = sample(&scope, None);
    assert_eq!(
        sel.kept
            .iter()
            .map(|c| c.page.title.as_str())
            .collect::<Vec<_>>(),
        ["Heat equation", "Laplace's equation"]
    );

    let mut scope = sample_scope();
    scope.min_formulas = 4;
    scope.class_words = vec!["statistical".into()];
    let sel = sample(&scope, None);
    let kept: Vec<&str> = sel.kept.iter().map(|c| c.page.title.as_str()).collect();
    assert_eq!(
        kept,
        ["Principal component analysis"],
        "no other page has 4 formulas"
    );
    let why = &sel.dropped.iter().find(|d| d.0 == "Kriging").unwrap().1;
    assert_eq!(why, "no method class (interpolation method), 0 formulas");

    let sel = sample(&sample_scope(), Some(3));
    let fetched = sel.kept.len() + sel.dropped.iter().filter(|d| d.1 != "title").count();
    assert_eq!(fetched, 3, "a trial run stops the walk at the limit");
}

#[test]
fn wiki_pack_builds_the_sample_pack() {
    let d = tempfile::tempdir().unwrap();
    let scope = sample_scope();
    let sel = sample(&scope, None);
    let (m, r) = build::build(
        &sel,
        &scope,
        "sample",
        &mut embed::Fake,
        d.path(),
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(
        (m.pages, m.dims, m.embedder.as_str()),
        (6, 64, "fake-words-64")
    );
    assert_eq!(m.licence, "CC BY-SA 4.0");
    assert!(r.paragraphs >= 15, "{r:?}");
    assert!(
        r.families.get("Laplace").copied().unwrap_or(0) >= 2,
        "{:?}",
        r.families
    );
    assert_eq!(r.families.get("Diffusion"), Some(&1), "{:?}", r.families);

    let pack = Pack::open(d.path()).unwrap();
    let page =
        |t: &str| u32::try_from(pack.pages.iter().position(|p| p.title == t).unwrap()).unwrap();
    let (heat, laplace, pca, pod) = (
        page("Heat equation"),
        page("Laplace's equation"),
        page("Principal component analysis"),
        page("Proper orthogonal decomposition"),
    );
    // Through the redirect "Laplace equation".
    let l = pack
        .links
        .iter()
        .find(|l| l.from == heat && l.to_page == Some(laplace))
        .unwrap();
    assert_eq!(l.relation, Some(Relation::GeneralisationOf));
    let l = pack
        .links
        .iter()
        .find(|l| l.from == pca && l.to_page == Some(pod))
        .unwrap();
    assert_eq!(l.relation, Some(Relation::Equivalent));
    let quote = l.sentence.as_deref().unwrap();
    assert!(
        pack.paragraphs
            .iter()
            .any(|p| p.page == pca && p.text.contains(quote)),
        "quotes exist word for word"
    );

    assert!(
        pack.paragraphs
            .iter()
            .all(|p| !p.text.contains("skipped section") && !p.text.contains("cell text"))
    );
    let lap = &pack.pages[laplace as usize];
    assert_eq!(lap.url, "https://en.wikipedia.org/wiki/Laplace's_equation");
    assert_eq!(
        (lap.redirects.clone(), lap.aliases.clone()),
        (
            vec!["Laplace equation".to_owned()],
            vec!["potential equation".to_owned()]
        )
    );
    assert!(
        pack.formulas
            .iter()
            .any(|f| f.page == heat && f.family.as_deref() == Some("Diffusion"))
    );
    check(d.path()).unwrap();
}

type Shared<T> = Rc<RefCell<Vec<T>>>;
type Answer = Box<dyn FnMut(&str, usize) -> Reply>;

/// Answers from a script, keeping every URL asked.
struct Script {
    asked: Shared<String>,
    answer: Answer,
}

impl Transport for Script {
    fn get(&mut self, url: &str) -> anyhow::Result<Reply> {
        let n = self.asked.borrow().len();
        self.asked.borrow_mut().push(url.to_owned());
        Ok((self.answer)(url, n))
    }
}

fn ok(body: &str) -> Reply {
    Reply {
        status: 200,
        retry_after: None,
        body: body.into(),
    }
}

fn api(
    dir: &std::path::Path,
    network: bool,
    answer: impl FnMut(&str, usize) -> Reply + 'static,
) -> (Api, Shared<String>, Shared<Duration>) {
    let asked = Rc::new(RefCell::new(Vec::new()));
    let waits = Rc::new(RefCell::new(Vec::new()));
    let w = waits.clone();
    let t = Script {
        asked: asked.clone(),
        answer: Box::new(answer),
    };
    let api = Api::new(Box::new(t), &dir.join("cache"), network, Duration::ZERO)
        .with_sleep(Box::new(move |d| w.borrow_mut().push(d)));
    (api, asked, waits)
}

#[test]
fn wiki_pack_api_follows_continue_and_reads_members() {
    let d = tempfile::tempdir().unwrap();
    let (mut a, asked, _) = api(d.path(), true, |url, _| {
        if url.contains("cmcontinue") {
            ok(r#"{"query":{"categorymembers":[{"ns":14,"title":"Category:Sub"}]}}"#)
        } else {
            ok(
                r#"{"continue":{"cmcontinue":"page|X","continue":"-||"},"query":{"categorymembers":[{"ns":0,"title":"Heat equation"},{"ns":2,"title":"User:x"}]}}"#,
            )
        }
    });
    let m = a.members("Heat transfer").unwrap();
    assert_eq!(
        (m.pages, m.subcats),
        (vec!["Heat equation".to_owned()], vec!["Sub".to_owned()])
    );
    let asked = asked.borrow();
    assert_eq!(asked.len(), 2);
    assert!(asked[0].starts_with("https://en.wikipedia.org/w/api.php?action=query"));
    assert!(
        asked[0].contains("cmtitle=Category%3AHeat%20transfer") && asked[0].contains("maxlag=5")
    );
    assert!(asked[1].contains("cmcontinue=page%7CX"));
}

#[test]
fn wiki_pack_api_merges_pages_and_reads_items() {
    let d = tempfile::tempdir().unwrap();
    let (mut a, _, _) = api(d.path(), true, |url, _| {
        if url.contains("wikidata") && url.contains("labels") {
            ok(
                r#"{"entities":{"Q1":{"labels":{"en":{"value":"partial differential equation"}}},"Q2":{"labels":{}}}}"#,
            )
        } else if url.contains("wikidata") {
            ok(
                r#"{"entities":{"Q9":{"claims":{"P31":[{"mainsnak":{"datavalue":{"value":{"id":"Q1"}}}},{"mainsnak":{"datavalue":{"value":{"id":"Q2"}}}}]},"aliases":{"en":[{"value":"diffusion equation"}]}}}}"#,
            )
        } else if url.contains("rdcontinue") {
            ok(
                r#"{"query":{"pages":[{"pageid":5,"title":"Heat equation","redirects":[{"title":"Heat diffusion"}]}]}}"#,
            )
        } else {
            ok(
                r#"{"continue":{"rdcontinue":"5|1"},"query":{"pages":[{"pageid":5,"title":"Heat equation","revisions":[{"revid":77,"slots":{"main":{"content":"Text."}}}],"pageprops":{"wikibase_item":"Q9"},"redirects":[{"title":"Heat eq"}]},{"title":"Nothing","missing":true}]}}"#,
            )
        }
    });
    let pages = a
        .pages(&["Heat equation".into(), "Nothing".into()])
        .unwrap();
    assert_eq!(pages.len(), 1);
    let p = &pages[0];
    assert_eq!(
        (
            p.page_id,
            p.revision,
            p.wikitext.as_str(),
            p.wikidata.as_deref()
        ),
        (5, 77, "Text.", Some("Q9"))
    );
    assert_eq!(p.redirects, ["Heat eq", "Heat diffusion"]);
    let items = a.items(&["Q9".into()]).unwrap();
    assert_eq!(items["Q9"].classes, ["partial differential equation", "Q2"]);
    assert_eq!(items["Q9"].aliases, ["diffusion equation"]);
}

#[test]
fn wiki_pack_api_waits_when_asked_and_caches_answers() {
    let d = tempfile::tempdir().unwrap();
    let (mut a, asked, waits) = api(d.path(), true, |_, n| match n {
        0 => Reply {
            status: 429,
            retry_after: Some(7),
            body: String::new(),
        },
        1 => Reply {
            status: 429,
            retry_after: None,
            body: String::new(),
        },
        2 => ok(r#"{"error":{"code":"maxlag","info":"lagged"}}"#),
        _ => ok(r#"{"query":{}}"#),
    });
    a.get("https://en.wikipedia.org/w/api.php?x=1").unwrap();
    assert_eq!(
        *waits.borrow(),
        [
            Duration::from_secs(7),
            Duration::from_secs(60),
            Duration::from_secs(120)
        ]
    );
    assert_eq!(asked.borrow().len(), 4);
    // The second time comes from the cache.
    a.get("https://en.wikipedia.org/w/api.php?x=1").unwrap();
    assert_eq!(asked.borrow().len(), 4);
    assert_eq!(a.cached(), 1);

    let (mut a, _, _) = api(d.path(), true, |_, _| Reply {
        status: 404,
        retry_after: None,
        body: String::new(),
    });
    assert!(
        a.get("https://en.wikipedia.org/w/api.php?x=2")
            .unwrap_err()
            .to_string()
            .contains("HTTP 404")
    );
    let (mut a, _, _) = api(d.path(), true, |_, _| {
        ok(r#"{"error":{"code":"badvalue","info":"no"}}"#)
    });
    assert!(a.get("https://en.wikipedia.org/w/api.php?x=3").is_err());
    assert_eq!(a.cached(), 1, "errors are not cached");
}

#[test]
fn wiki_pack_never_downloads_without_the_flag() {
    let d = tempfile::tempdir().unwrap();
    let (mut a, asked, _) = api(d.path(), false, |_, _| ok("{}"));
    let e = a.members("Heat transfer").unwrap_err().to_string();
    assert!(
        e.contains("not in the cache") && e.contains("--network"),
        "{e}"
    );
    assert!(asked.borrow().is_empty());
}

#[test]
fn wiki_pack_reads_http_heads_and_encodes_values() {
    let head = "HTTP/1.1 301 Moved\r\nLocation: x\r\n\r\nHTTP/2 429\r\nretry-after: 12\r\n\r\n";
    assert_eq!(
        (status_of(head), retry_after_of(head)),
        (Some(429), Some(12))
    );
    assert_eq!(
        retry_after_of("HTTP/2 429\r\nRetry-After: Wed, 21 Oct 2026 07:28:00 GMT\r\n"),
        None
    );
    assert_eq!(
        enc("Category:Heat transfer|Kármán"),
        "Category%3AHeat%20transfer%7CK%C3%A1rm%C3%A1n"
    );
    assert_eq!(
        build::page_url("Karhunen–Loève theorem"),
        "https://en.wikipedia.org/wiki/Karhunen%E2%80%93Lo%C3%A8ve_theorem"
    );
    let now = build::now_utc();
    assert!(
        now.len() == 20 && now.ends_with('Z') && now.as_bytes()[10] == b'T',
        "{now}"
    );
}

#[test]
fn wiki_pack_cuts_a_too_long_paragraph_on_a_word() {
    let text = "one two three four five six seven eight nine ten";
    assert_eq!(embed::shorten(text, 0.5), "one two three four five");
    assert_eq!(embed::shorten(text, 1.0), text);
    assert_eq!(embed::shorten(text, 0.0), "");
    assert_eq!(
        embed::shorten("abcdefghij", 0.5),
        "abcde",
        "no space: cut in the word"
    );
}

/// A page as the rule sees it: its first sentence and how many formulas it has.
fn page_cut(first: &str, formulas: usize) -> ep_connections_core::pack::Cut {
    use ep_connections_core::pack::{Cut, CutFormula, CutParagraph};
    Cut {
        paragraphs: vec![CutParagraph {
            section: 0,
            order: 0,
            text: first.into(),
        }],
        formulas: vec![
            CutFormula {
                section: 0,
                latex: "x = 1".into()
            };
            formulas
        ],
        first_sentence: Some(first.into()),
        ..Cut::default()
    }
}

#[test]
fn wiki_pack_rules_keep_what_a_person_keeps() {
    // Cases from the first trial (design §9.8), in words written for this test.
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let scope = Scope::load(&root.join("engines/connections/packs/core.toml")).unwrap();
    let none = source::Item::default();
    let judge = |title: &str, first: &str, n: usize| {
        select::rule(&scope, title, &none, &page_cut(first, n))
    };
    let keep = [
        (
            "Differential-algebraic system of equations",
            "A DAE is a system of equations that mixes derivatives and constraints.",
            42,
            "formulas: 42, title: equation",
        ),
        (
            "Adaptive step size",
            "In numerical analysis, adaptive step size is used in some methods for differential equations.",
            37,
            "formulas: 37, defined as: method",
        ),
        (
            "Boole's rule",
            "Boole's rule is a way to integrate a function from five values.",
            6,
            "formulas: 6, title: rule",
        ),
        (
            "Chebyshev nodes",
            "Chebyshev nodes are points used for polynomial interpolation.",
            26,
            "formulas: 26, defined as: interpolation",
        ),
    ];
    for (title, first, n, why) in keep {
        assert_eq!(judge(title, first, n).as_deref(), Ok(why), "{title}");
    }
    let drop = [
        (
            "Numerical analysis",
            "Numerical analysis is the study of algorithms for continuous problems.",
            7,
        ),
        (
            "Approximation theory",
            "In mathematics, approximation theory is concerned with how functions are best approximated by methods.",
            43,
        ),
        (
            "Catastrophic cancellation",
            "In numerical analysis, catastrophic cancellation is the phenomenon that subtracting close numbers loses digits.",
            102,
        ),
        (
            "Bernstein's constant",
            "Bernstein's constant is a mathematical constant from approximation.",
            3,
        ),
        (
            "Gradient method",
            "A gradient method is a method that follows the slope.",
            2,
        ),
    ];
    for (title, first, n) in drop {
        assert!(
            judge(title, first, n).is_err(),
            "{title}: {:?}",
            judge(title, first, n)
        );
    }
    // A class keeps a page whatever its first sentence; classes are words too.
    let class = source::Item {
        classes: vec!["Newton–Cotes formula".into()],
        aliases: vec![],
    };
    assert_eq!(
        select::rule(&scope, "X", &class, &page_cut("X is a thing.", 0)).as_deref(),
        Ok("class: Newton–Cotes formula")
    );
    let class = source::Item {
        classes: vec!["methodology".into()],
        aliases: vec![],
    };
    assert!(
        select::rule(&scope, "X", &class, &page_cut("X is a thing.", 0)).is_err(),
        "a word, not a part of one"
    );
}

#[test]
fn wiki_pack_reads_what_a_page_says_it_is() {
    assert_eq!(
        select::defined_as("In numerical analysis, a Bernstein polynomial is a polynomial."),
        "a polynomial."
    );
    assert_eq!(
        select::defined_as("Composite methods are an approach."),
        "an approach."
    );
    assert_eq!(select::defined_as("No verb here."), "No verb here.");
}

/// A source that remembers which titles had their full text asked for.
struct Counting {
    inner: Folder,
    texts: Vec<String>,
}

impl Source for Counting {
    fn members(&mut self, category: &str) -> anyhow::Result<source::Members> {
        self.inner.members(category)
    }
    fn heads(&mut self, titles: &[String]) -> anyhow::Result<Vec<source::Head>> {
        self.inner.heads(titles)
    }
    fn pages(&mut self, titles: &[String]) -> anyhow::Result<Vec<source::RawPage>> {
        self.texts.extend(titles.iter().cloned());
        self.inner.pages(titles)
    }
    fn items(
        &mut self,
        ids: &[String],
    ) -> anyhow::Result<std::collections::BTreeMap<String, source::Item>> {
        self.inner.items(ids)
    }
}

#[test]
fn wiki_pack_fetches_text_only_for_stage_a_candidates() {
    let mut src = Counting {
        inner: Folder::open(&sample_dir()).unwrap(),
        texts: Vec::new(),
    };
    let sel = select::select(&mut src, &sample_scope(), None, &mut |_| {}).unwrap();
    src.texts.sort();
    assert_eq!(
        src.texts,
        [
            "Boundary element method",
            "Heat equation",
            "Kriging",
            "Laplace's equation",
            "Principal component analysis",
            "Proper orthogonal decomposition",
        ],
        "no text for titles left out by title or in stage A"
    );
    assert_eq!(sel.kept.len(), 6);
}

#[test]
fn wiki_pack_stage_a_reads_classes_titles_and_descriptions() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let scope = Scope::load(&root.join("engines/connections/packs/core.toml")).unwrap();
    let head = |title: &str, desc: Option<&str>| source::Head {
        title: title.into(),
        description: desc.map(Into::into),
        ..source::Head::default()
    };
    let none = source::Item::default();
    let class = source::Item {
        classes: vec!["iterative method".into()],
        aliases: vec![],
    };
    assert!(select::candidate(&scope, &head("Anything", None), &class).is_ok());
    assert!(select::candidate(&scope, &head("Boole's rule", None), &none).is_ok());
    assert!(
        select::candidate(
            &scope,
            &head("Adaptive step size", Some("Numerical method for ODEs")),
            &none
        )
        .is_ok()
    );
    let field = select::candidate(
        &scope,
        &head(
            "Numerical analysis",
            Some("Study of algorithms for continuous mathematics"),
        ),
        &none,
    );
    assert!(
        field.unwrap_err().contains("a field"),
        "the study of, without its article"
    );
    let concept = select::candidate(
        &scope,
        &head("Condition number", Some("Measure of sensitivity")),
        &none,
    );
    assert!(
        concept
            .unwrap_err()
            .starts_with("stage A: no method class (none)")
    );
}

#[test]
fn wiki_pack_broad_trees_go_less_deep() {
    let mut scope = sample_scope();
    scope.broad = vec!["Sample methods".into()];
    scope.broad_depth = Some(0);
    let sel = sample(&scope, None);
    assert_eq!(sel.categories, 1);
    assert_eq!(sel.trees.get("Sample methods"), Some(&4));
}

#[test]
fn wiki_pack_api_reads_heads_without_text() {
    let d = tempfile::tempdir().unwrap();
    let (mut a, asked, _) = api(d.path(), true, |_, _| {
        ok(
            r#"{"query":{"pages":[{"pageid":7,"title":"Kriging","pageprops":{"wikibase_item":"Q904","wikibase-shortdesc":"Method of interpolation"},"redirects":[{"title":"Gaussian process regression"}]},{"title":"Nothing","missing":true}]}}"#,
        )
    });
    let h = a.heads(&["Kriging".into(), "Nothing".into()]).unwrap();
    assert_eq!(h.len(), 1);
    assert_eq!(
        (
            h[0].page_id,
            h[0].wikidata.as_deref(),
            h[0].description.as_deref()
        ),
        (7, Some("Q904"), Some("Method of interpolation"))
    );
    assert_eq!(h[0].redirects, ["Gaussian process regression"]);
    let url = &asked.borrow()[0];
    assert!(
        url.contains("ppprop=wikibase_item%7Cwikibase-shortdesc") && !url.contains("rvprop"),
        "{url}"
    );
}
