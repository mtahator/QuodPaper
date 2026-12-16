#![allow(clippy::unwrap_used)]

use ep_connections_contract::Relation;
use ep_connections_contract::pack::SectionRole;

use super::*;

/// A page written for these tests, with the markup a real page has.
const PAGE: &str = r#"{{Short description|Equation of steady potentials}}
{{Infobox equation
| name = Example
| image = {{nested|x}}
}}
In mathematics, the '''Example equation''' is a [[Partial differential equation|second-order partial differential equation]] for an unknown function {{mvar|u}} that is used for steady fields.<ref>{{cite book |title=A book}}</ref> It is a special case of [[Poisson's equation]] with no source term, and it describes many steady problems.

Short line.

== Definition ==
In two dimensions, the unknown function satisfies the equation below on a bounded domain, together with conditions given on the whole boundary of that domain.
:<math>\frac{\partial^2 u}{\partial x^2} + \frac{\partial^2 u}{\partial y^2} = 0</math>
where the second derivatives are taken in the two directions of the plane, and their sum is called the [[Laplace operator|Laplacian]] of the function.

* A list item that is not prose and is long enough to pass the length rule if it were kept.
{| class="wikitable"
|-
| A table cell with enough words in it to pass the length rule if it were kept by mistake.
|}

=== Solution by series ===
For a rectangle, separating the variables gives a series of sines and hyperbolic sines, and each term solves the equation <math>\nabla^2 u = 0</math> on its own.<ref name="b" />

== History ==
The equation was studied by many people over a long time, and this paragraph is long enough to be kept if history were kept.

=== Early work ===
A subsection of the history section, also long enough to be kept, which must be skipped with its parent.

== See also ==
* [[Heat equation]]

== References ==
{{reflist}}
[[Category:Equations]]
"#;

#[test]
fn a_page_is_cut_into_roles_paragraphs_and_formulas() {
    let c = cut(PAGE, MIN_PARAGRAPH_CHARS);
    let roles: Vec<(&str, SectionRole, bool)> = c
        .sections
        .iter()
        .map(|s| (s.title.as_str(), s.role, s.kept))
        .collect();
    assert_eq!(
        roles,
        [
            ("", SectionRole::Lead, true),
            ("Definition", SectionRole::Formulation, true),
            ("Solution by series", SectionRole::Algorithm, true),
            ("History", SectionRole::Skipped, false),
            ("Early work", SectionRole::Skipped, false),
            ("See also", SectionRole::Skipped, false),
            ("References", SectionRole::Skipped, false),
        ]
    );
    assert!(c.has_method_section());
    assert_eq!(
        c.first_sentence.as_deref(),
        Some(
            "In mathematics, the Example equation is a second-order partial differential equation for an unknown function u that is used for steady fields."
        )
    );

    let texts: Vec<&str> = c.paragraphs.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(texts.len(), 4, "{texts:#?}");
    assert!(texts[0].starts_with("In mathematics, the Example equation is a second-order partial"));
    assert!(
        texts[0].contains("unknown function u that"),
        "mvar keeps its letter"
    );
    assert!(
        !texts[0].contains("cite") && !texts[0].contains("Infobox") && !texts[0].contains("<ref")
    );
    assert!(texts[2].starts_with("where the second derivatives"));
    assert!(texts[3].contains("each term solves the equation \\nabla^2 u = 0 on its own."));
    assert!(
        texts
            .iter()
            .all(|t| !t.contains("list item") && !t.contains("table cell"))
    );
    assert!(
        texts
            .iter()
            .all(|t| !t.contains("history") && !t.contains("Short line"))
    );
    assert_eq!((c.paragraphs[2].section, c.paragraphs[2].order), (1, 1));

    let formulas: Vec<(u16, &str)> = c
        .formulas
        .iter()
        .map(|f| (f.section, f.latex.as_str()))
        .collect();
    assert_eq!(
        formulas,
        [
            (
                1,
                r"\frac{\partial^2 u}{\partial x^2} + \frac{\partial^2 u}{\partial y^2} = 0"
            ),
            (2, r"\nabla^2 u = 0"),
        ]
    );
}

#[test]
fn links_come_once_with_the_relation_a_sentence_states() {
    let c = cut(PAGE, MIN_PARAGRAPH_CHARS);
    let to: Vec<&str> = c.links.iter().map(|l| l.to.as_str()).collect();
    assert_eq!(
        to,
        [
            "Poisson's equation",
            "Partial differential equation",
            "Laplace operator"
        ]
    );
    let poisson = &c.links[0];
    assert_eq!(poisson.relation, Some(Relation::SpecialCaseOf));
    assert_eq!(
        poisson.sentence.as_deref(),
        Some(
            "It is a special case of Poisson's equation with no source term, and it describes many steady problems."
        )
    );
    // The quote exists word for word in a paragraph.
    assert!(
        c.paragraphs[0]
            .text
            .contains(poisson.sentence.as_deref().unwrap())
    );
    assert!(c.links[1].relation.is_none());
    assert!(
        !to.contains(&"Heat equation"),
        "links of skipped sections are not kept"
    );
}

#[test]
fn relation_phrases_need_the_page_as_their_subject() {
    let l = |v: &[(&str, usize)]| {
        v.iter()
            .map(|(t, i)| ((*t).to_owned(), *i))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        relation_in(
            "It is also known as the Karhunen expansion.",
            &l(&[("Karhunen expansion", 25)])
        ),
        Some((Relation::Equivalent, "Karhunen expansion".into()))
    );
    assert_eq!(
        relation_in(
            "The method is a generalization of the Metropolis algorithm.",
            &l(&[("Metropolis algorithm", 38)])
        ),
        Some((Relation::GeneralisationOf, "Metropolis algorithm".into()))
    );
    assert_eq!(
        relation_in(
            "It is a variant of Newton's method.",
            &l(&[("Newton's method", 19)])
        ),
        Some((Relation::VariantOf, "Newton's method".into()))
    );
    // Another page is the subject: no relation for this page.
    assert_eq!(
        relation_in(
            "Laplace's equation is a special case of Poisson's equation.",
            &l(&[("Laplace's equation", 0), ("Poisson's equation", 40)])
        ),
        None
    );
    // No link after the phrase.
    assert_eq!(
        relation_in("It is a special case of many things.", &[]),
        None
    );
}

#[test]
fn headings_map_to_roles() {
    for (h, r) in [
        ("Formulation", SectionRole::Formulation),
        ("Mathematical description", SectionRole::Formulation),
        ("Algorithm", SectionRole::Algorithm),
        ("Numerical methods", SectionRole::Algorithm),
        ("Applications", SectionRole::Uses),
        ("Relation to other methods", SectionRole::Relations),
        ("Generalizations", SectionRole::Relations),
        ("External links", SectionRole::Skipped),
        ("Software implementations", SectionRole::Skipped),
        ("Notes", SectionRole::Skipped),
        ("Properties", SectionRole::Other),
    ] {
        assert_eq!(role_of(h), r, "{h}");
    }
}

#[test]
fn markup_becomes_plain_text() {
    let page = "The '''method''' uses [[Matrix (mathematics)|matrices]] and [[vector]]s, see [https://example.org the site] &ndash; with <sub>indices</sub> and a [[File:x.png|thumb|picture]] in between, which is long enough.";
    let c = cut(page, 10);
    assert_eq!(
        c.paragraphs[0].text,
        "The method uses matrices and vectors, see the site – with indices and a in between, which is long enough."
    );
    let to: Vec<&str> = c.links.iter().map(|l| l.to.as_str()).collect();
    assert_eq!(to, ["Matrix (mathematics)", "Vector"]);
    assert_eq!(title("finite_element method"), "Finite element method");
}

#[test]
fn broken_markup_does_not_stop_the_cut() {
    let c = cut(
        "Text with an {{unclosed template and <math>x = 1 and [[a link",
        1,
    );
    assert_eq!(c.paragraphs.len(), 1);
    assert!(c.paragraphs[0].text.starts_with("Text with an"));
    let c = cut("", MIN_PARAGRAPH_CHARS);
    assert!(c.paragraphs.is_empty() && c.formulas.is_empty() && c.sections.len() == 1);
}

#[test]
fn bold_and_italic_marks_never_stay_in_the_text() {
    let page = "In numerical mathematics, the '''boundary knot method (BKM)''' is proposed as an alternative to [[affine combination]]s ('''affine forms''') of the pair (''X'',''Y'') in a long enough sentence.";
    let c = cut(page, 10);
    assert_eq!(
        c.paragraphs[0].text,
        "In numerical mathematics, the boundary knot method (BKM) is proposed as an alternative to affine combinations (affine forms) of the pair (X,Y) in a long enough sentence."
    );
}
