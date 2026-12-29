#![allow(clippy::unwrap_used)]

use ep_connections_contract::profile::{PaperText, ParagraphRole, TextParagraph};
use ep_connections_contract::work::MapPaper;

use super::*;
use crate::profile::{self, paper};
use crate::registry::Registry;

fn prof(n: u128, title: &str, text: &str) -> Profile {
    let t = PaperText {
        paper: paper(n),
        title: Some(title.into()),
        doi: None,
        paragraphs: vec![TextParagraph {
            n: 0,
            role: ParagraphRole::Abstract,
            section: "Abstract".into(),
            pages: [1, 1],
            text: text.into(),
        }],
        formulas: vec![],
        markers: vec![],
        references: vec![],
        meanings: vec![],
    };
    profile::profile(&t, &Registry::new().known(), 0)
}

fn field(name: &str, papers: &[usize], x: f32) -> MapField {
    MapField {
        name: name.into(),
        named_by: "terms".into(),
        about: None,
        papers: papers.to_vec(),
        within: None,
        centre: [x, 0.0, 0.0],
        radius: 0.1,
    }
}

/// Six papers on a line in two groups; the finer level cuts the first one.
fn map() -> LibraryMap {
    let at = |i: u8| f32::from(i) / 10.0;
    let papers = (0..6u8).map(|i| MapPaper {
        paper: paper(u128::from(i) + 1),
        at: [at(i), 0.0, 0.0],
        flat: [0.0; 2],
        field: None,
        placed_by_meaning: true,
    });
    let mut m = crate::map::library_map(&[], &[], &Registry::new(), &[]);
    m.papers = papers.collect();
    let last = field("Sea ice", &[4, 5], 0.45);
    m.fields = vec![field("Wind", &[0, 1, 2, 3], 0.14), last.clone()];
    m.finer = vec![ep_connections_contract::work::MapLevel {
        name: ep_connections_contract::work::LevelName::Detailed,
        fields: vec![
            field("Rotors", &[0, 1], 0.08),
            field("Towers", &[2, 3], 0.25),
            last,
        ],
    }];
    m
}

#[test]
fn a_group_is_asked_about_once_with_the_papers_at_its_centre_and_the_names_beside_it() {
    let t = topics(&map());
    assert_eq!(t.len(), 4, "the one on both levels once");
    assert_eq!(t[0].told, [paper(2), paper(3), paper(1)]);
    let beside: Vec<&str> = t[3].beside.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(beside, ["Rotors", "Sea ice"], "the nearest first");

    let long = "Blades bend in gusts. ".repeat(200);
    let (one, two) = (
        prof(1, "Blades in gusts", &long),
        prof(2, "Noise", "Rotors are loud."),
    );
    let (user, data) = prompt(&[&one, &two], &beside);
    assert!(user.contains("Rotors; Sea ice"));
    assert!(data.starts_with("[paper 1] Blades in gusts\n") && data.contains("[paper 2] Noise"));
    assert!(data.chars().count() < 1100, "a long opening is cut");
}

#[test]
fn a_name_is_made_of_the_words_of_the_papers() {
    let one = prof(
        1,
        "Fatigue of wind turbine blades",
        "We measure the loads of 12 blades in gusts.",
    );
    let two = prof(
        2,
        "Blade noise at night",
        "Wind turbine noise is recorded near houses.",
    );
    let of = |name, about| checked(name, about, &[&one, &two], &["Sea ice"]);
    let n = of(
        "wind turbine blades.",
        "Loads and noise of wind turbine blades.",
    )
    .unwrap();
    assert_eq!(n.name, "Wind turbine blades");
    assert_eq!(
        n.about.as_deref(),
        Some("Loads and noise of wind turbine blades.")
    );
    // A line with other words or numbers is left out; the name stays.
    for about in [
        "Economics of offshore energy markets.",
        "Loads of 40 blades in gusts.",
        "",
    ] {
        assert_eq!(of("Blade noise", about).unwrap().about, None, "{about}");
    }
    for name in [
        "Offshore energy",
        "Wind turbine economics",
        "Methods",
        "sea ice",
        "",
        "Fatigue loads noise gusts blades wind turbine houses night",
    ] {
        assert_eq!(of(name, "Blades."), None, "{name}");
    }
}

#[test]
fn names_are_put_on_every_level_and_two_groups_never_get_one_name() {
    let mut m = map();
    let called = |name: &str| Named {
        name: name.into(),
        about: Some("A line.".into()),
    };
    let key = |papers: &[u128]| papers.iter().map(|n| paper(*n)).collect::<Vec<_>>();
    let names = BTreeMap::from([
        (key(&[5, 6]), called("Polar ice")),
        (key(&[1, 2]), called("Towers")),
        (key(&[1, 9]), called("Not on this map")),
    ]);
    put(&mut m, &names);
    let of = |f: &MapField| (f.name.clone(), f.named_by.clone(), f.about.is_some());
    let ice = ("Polar ice".to_owned(), "model".to_owned(), true);
    assert_eq!(of(&m.fields[1]), ice);
    assert_eq!(of(&m.finer[0].fields[2]), ice);
    assert_eq!(m.fields[0].name, "Wind");
    assert_eq!(
        of(&m.finer[0].fields[0]).0,
        "Rotors",
        "another group has that name"
    );
}
