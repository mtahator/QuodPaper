use super::*;

fn w(title: &str, v: Option<[f32; 2]>) -> Walked {
    Walked {
        title: title.into(),
        vector: v.map(|v| {
            let n = (v[0] * v[0] + v[1] * v[1]).sqrt();
            vec![v[0] / n, v[1] / n]
        }),
    }
}

fn link(from: usize, to: usize) -> CiteLink {
    CiteLink { from, to }
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

#[test]
fn shared_neighbours_pull_two_works_together() {
    // 1 and 2 are both cited by 0 and both cite 5; 3 and 4 share nothing with them.
    let works: Vec<Walked> = (0..6).map(|i| w(&format!("Work {i}"), None)).collect();
    let links = [
        link(0, 1),
        link(0, 2),
        link(1, 5),
        link(2, 5),
        link(0, 3),
        link(4, 0),
    ];
    let near = neighbours(6, &links);
    let shared = similarity(&works[1], &works[2], &near[1], &near[2]);
    let apart = similarity(&works[3], &works[4], &near[3], &near[4]);
    assert!(shared > apart + 0.05, "{shared} vs {apart}");
    let l = layout(&works, &links);
    assert!(
        dist(l.at[1], l.at[2]) < dist(l.at[3], l.at[4]),
        "{:?}",
        l.at
    );
}

#[test]
fn close_in_meaning_is_close_in_space() {
    let works = vec![
        w("Start", Some([1.0, 0.0])),
        w("Fluid flow A", Some([0.0, 1.0])),
        w("Fluid flow B", Some([0.05, 1.0])),
        w("Graph theory", Some([1.0, -0.2])),
        w("Graph colouring", Some([1.0, -0.25])),
    ];
    let links = [link(0, 1), link(0, 2), link(0, 3), link(0, 4)];
    let l = layout(&works, &links);
    assert!(dist(l.at[1], l.at[2]) < dist(l.at[1], l.at[3]));
    assert!(dist(l.at[3], l.at[4]) < dist(l.at[2], l.at[4]));
}

#[test]
fn the_same_walk_gives_the_same_places_inside_the_ball() {
    let works: Vec<Walked> = (0..9)
        .map(|i| {
            w(
                &format!("Work {i}"),
                Some([1.0, f32::from(u8::try_from(i).unwrap()) * 0.3]),
            )
        })
        .collect();
    let links: Vec<CiteLink> = (1..9).map(|i| link(0, i)).collect();
    let a = layout(&works, &links);
    let b = layout(&works, &links);
    assert_eq!(a.at, b.at);
    assert!(a.at.iter().all(|p| dist(*p, [0.0; 3]) <= 0.91));
}

#[test]
fn groups_are_named_by_the_words_their_titles_share() {
    let mut works = vec![w("Start", Some([1.0, 1.0]))];
    for t in [
        "Physics-informed neural networks for flow",
        "Neural networks informed by physics",
        "Physics-informed networks for heat transfer",
    ] {
        works.push(w(t, Some([0.0, 1.0])));
    }
    for t in [
        "Boundary element method for acoustics",
        "A fast boundary element method",
        "Boundary element solvers on GPUs",
    ] {
        works.push(w(t, Some([1.0, 0.0])));
    }
    let links: Vec<CiteLink> = (1..7).map(|i| link(0, i)).collect();
    let l = layout(&works, &links);
    let names: Vec<&str> = l.clusters.iter().map(|c| c.name.as_str()).collect();
    assert!(
        names
            .iter()
            .any(|n| n.contains("Boundary") || n.contains("Element")),
        "{names:?}"
    );
    assert!(
        names
            .iter()
            .any(|n| n.contains("Physic") || n.contains("Network") || n.contains("Informed")),
        "{names:?}"
    );
    for c in &l.clusters {
        assert!(c.works.len() >= 3);
        for &i in &c.works {
            assert_eq!(
                l.cluster[i],
                Some(l.clusters.iter().position(|x| x == c).unwrap())
            );
        }
    }
}

#[test]
fn one_work_has_one_key_whatever_record_it_came_from() {
    assert_eq!(
        work_key(Some("10.1/ABC "), None, Some("W1"), "x"),
        work_key(Some("10.1/abc"), Some("2101.1"), None, "y")
    );
    assert_eq!(
        work_key(None, Some("2101.00001v2"), None, ""),
        work_key(None, Some("2101.00001"), None, "z")
    );
    assert_eq!(
        work_key(None, None, None, "Deep  Learning!"),
        "title:deep learning"
    );
}
