//! The source ladder's rules (design §8.2, §16.6, E7): which entries a mention's sources are,
//! and whether a source read is kept. The reading itself is the facade's.

use ep_connections_contract::profile::{Mention, TextReference};

use crate::names::{key, spaced, title_similarity};

/// Sources read per mention, at most (design §8.2).
pub const PER_MENTION: usize = 3;

/// The entries cited at a mention, at most [`PER_MENTION`], in the order cited.
#[must_use]
pub fn entries(m: &Mention) -> Vec<u32> {
    m.cites.iter().copied().take(PER_MENTION).collect()
}

/// Is a source read for a method kept (design §8.2 Checks)? One of the method's names must be in
/// its title or abstract, and when the entry has a title, the work's title must be like it
/// (similarity ≥ 0.8). Returns (kept, why, the names found).
#[must_use]
pub fn judge(
    names: &[String],
    entry: &TextReference,
    title: &str,
    r#abstract: Option<&str>,
) -> (bool, String, Vec<String>) {
    if let Some(t) = entry
        .title
        .as_deref()
        .filter(|t| t.split_whitespace().count() >= 3)
    {
        let s = title_similarity(t, title);
        if s < 0.8 {
            return (
                false,
                format!("the work found is another one (title similarity {s:.2})"),
                Vec::new(),
            );
        }
    }
    let text = spaced(&format!("{title} {}", r#abstract.unwrap_or("")));
    let found: Vec<String> = names
        .iter()
        .filter(|n| {
            let k = spaced(&key(n));
            !k.trim().is_empty() && text.contains(&k)
        })
        .cloned()
        .collect();
    if found.is_empty() {
        let why = if r#abstract.is_none() {
            "no abstract, and the title does not name the method"
        } else {
            "neither the title nor the abstract names the method"
        };
        return (false, why.into(), found);
    }
    (true, format!("names it: {}", found.join(", ")), found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(title: Option<&str>) -> TextReference {
        TextReference {
            index: 3,
            text: String::new(),
            title: title.map(str::to_owned),
            ..TextReference::default()
        }
    }

    #[test]
    fn a_source_is_kept_when_it_names_the_method_and_is_the_cited_work() {
        let names = vec![
            "proper orthogonal decomposition".to_owned(),
            "POD".to_owned(),
        ];
        let (kept, why, found) = judge(
            &names,
            &entry(Some(
                "Turbulence, coherent structures, dynamical systems and symmetry",
            )),
            "Turbulence, Coherent Structures, Dynamical Systems and Symmetry",
            Some("The proper orthogonal decomposition gives optimal modes."),
        );
        assert!(kept, "{why}");
        assert_eq!(found, ["proper orthogonal decomposition"]);
    }

    #[test]
    fn a_source_that_names_the_method_in_the_plural_names_it() {
        let names = vec!["Gaussian process".to_owned()];
        let (kept, why, _) = judge(
            &names,
            &entry(None),
            "Gaussian processes for machine learning",
            Some("A book."),
        );
        assert!(kept, "{why}");
    }

    #[test]
    fn another_work_or_one_that_does_not_name_the_method_is_dropped() {
        let names = vec!["kriging".to_owned()];
        assert!(
            !judge(
                &names,
                &entry(Some("Kriging in geostatistics today")),
                "Deep residual learning for image recognition",
                Some("kriging")
            )
            .0
        );
        let (kept, why, _) = judge(
            &names,
            &entry(None),
            "A study of soils",
            Some("We measure soils."),
        );
        assert!(!kept);
        assert!(why.contains("abstract"));
    }
}
