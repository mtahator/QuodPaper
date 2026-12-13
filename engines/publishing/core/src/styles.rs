//! Seven citation styles, written by hand. Each item is made into text and the same text with
//! `<i>`/`<b>` (HTML-escaped otherwise).

use std::fmt::Write as _;

use ep_publishing_contract::{Entry, Item, Kind, Style};

use crate::names::{Name, parse};

/// Text and HTML built together.
#[derive(Default)]
struct Out {
    text: String,
    html: String,
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

impl Out {
    fn p(&mut self, s: &str) -> &mut Self {
        self.text.push_str(s);
        self.html.push_str(&escape(s));
        self
    }
    fn i(&mut self, s: &str) -> &mut Self {
        self.text.push_str(s);
        let _ = write!(self.html, "<i>{}</i>", escape(s));
        self
    }
    fn b(&mut self, s: &str) -> &mut Self {
        self.text.push_str(s);
        let _ = write!(self.html, "<b>{}</b>", escape(s));
        self
    }
    fn ends_with(&self, c: char) -> bool {
        self.text.ends_with(c)
    }
    /// End a part with `.` unless it already ends in a stop.
    fn stop(&mut self) -> &mut Self {
        if !(self.ends_with('.') || self.ends_with('?') || self.ends_with('!')) {
            self.p(".");
        }
        self
    }
    fn entry(self) -> Entry {
        Entry {
            text: self.text.trim().to_string(),
            html: self.html.trim().to_string(),
        }
    }
}

/// The parts of an item every style uses, tidied.
struct Parts {
    names: Vec<Name>,
    title: String,
    year: Option<String>,
    container: Option<String>,
    volume: Option<String>,
    issue: Option<String>,
    /// Pages with an en dash.
    pages: Option<String>,
    /// Pages with a hyphen (Vancouver).
    pages_hyphen: Option<String>,
    publisher: Option<String>,
    link: Option<String>,
    doi: Option<String>,
    book: bool,
}

fn tidy(s: Option<&String>) -> Option<String> {
    s.map(|v| v.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|v| !v.is_empty())
}

fn parts(item: &Item) -> Parts {
    let pages = tidy(item.pages.as_ref());
    let split = |dash: &str| {
        pages.as_ref().map(|p| {
            p.split(['-', '–', '—'])
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .collect::<Vec<_>>()
                .join(dash)
        })
    };
    let doi = tidy(item.doi.as_ref()).map(|d| {
        d.trim_start_matches("https://doi.org/")
            .trim_start_matches("http://dx.doi.org/")
            .trim_start_matches("doi:")
            .to_string()
    });
    Parts {
        names: item.authors.iter().filter_map(|a| parse(a)).collect(),
        title: item
            .title
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .trim_end_matches('.')
            .to_string(),
        year: tidy(item.year.as_ref()),
        container: tidy(item.container.as_ref()),
        volume: tidy(item.volume.as_ref()),
        issue: tidy(item.issue.as_ref()),
        pages: split("–"),
        pages_hyphen: split("-"),
        publisher: tidy(item.publisher.as_ref()),
        link: doi
            .as_ref()
            .map(|d| format!("https://doi.org/{d}"))
            .or_else(|| tidy(item.url.as_ref())),
        doi,
        book: item.kind == Kind::Book || (item.container.is_none() && item.publisher.is_some()),
    }
}

/// "a", "a and b", "a, b and c" — `last` is the word before the last name, `serial` the comma
/// before it with three or more.
fn join(names: &[String], last: &str, serial: bool) -> String {
    match names {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => format!("{a} {last} {b}"),
        [rest @ .., z] => format!(
            "{}{} {last} {z}",
            rest.join(", "),
            if serial { "," } else { "" }
        ),
    }
}

fn year_or_nd(p: &Parts) -> String {
    p.year.clone().unwrap_or_else(|| "n.d.".into())
}

fn apa(p: &Parts) -> Out {
    let mut o = Out::default();
    let names: Vec<String> = p.names.iter().map(|n| n.family_initials(true)).collect();
    let authors = match names.len() {
        0 => String::new(),
        1 => names[0].clone(),
        2 => format!("{}, & {}", names[0], names[1]),
        3..=20 => format!(
            "{}, & {}",
            names[..names.len() - 1].join(", "),
            names[names.len() - 1]
        ),
        _ => format!(
            "{}, . . . {}",
            names[..19].join(", "),
            names[names.len() - 1]
        ),
    };
    let year = format!("({}).", year_or_nd(p));
    if authors.is_empty() {
        title_part(&mut o, &p.title, p.book).p(" ").p(&year);
    } else {
        o.p(&authors).stop().p(" ").p(&year).p(" ");
        title_part(&mut o, &p.title, p.book);
    }
    if p.book {
        if let Some(pb) = &p.publisher {
            o.p(" ").p(pb).stop();
        }
    } else if let Some(c) = &p.container {
        o.p(" ").i(c);
        if let Some(v) = &p.volume {
            o.p(", ").i(v);
        }
        if let Some(i) = &p.issue {
            o.p(&format!("({i})"));
        }
        if let Some(pg) = &p.pages {
            o.p(", ").p(pg);
        }
        o.p(".");
    }
    if let Some(l) = &p.link {
        o.p(" ").p(l);
    }
    o
}

/// The title as a part of its own: italic for a book, plain otherwise, ending in a stop.
fn title_part<'a>(o: &'a mut Out, title: &str, book: bool) -> &'a mut Out {
    if book { o.i(title) } else { o.p(title) }.stop()
}

/// “Title,” / “Title.” — the mark goes inside the quotes unless the title ends in one.
fn quoted(o: &mut Out, title: &str, mark: &str) {
    if title.ends_with('?') || title.ends_with('!') {
        o.p(&format!("“{title}”"));
    } else {
        o.p(&format!("“{title}{mark}”"));
    }
}

fn ieee(p: &Parts, n: usize) -> Out {
    let mut o = Out::default();
    o.p(&format!("[{n}] "));
    let names: Vec<String> = p.names.iter().map(Name::initials_family).collect();
    let authors = if names.len() > 6 {
        format!("{} et al.", names[0])
    } else {
        join(&names, "and", true)
    };
    if !authors.is_empty() {
        o.p(&authors).p(", ");
    }
    if p.book {
        o.i(&p.title).p(". ");
        if let Some(pb) = &p.publisher {
            o.p(pb).p(", ");
        }
        o.p(&year_or_nd(p));
    } else {
        quoted(&mut o, &p.title, ",");
        if let Some(c) = &p.container {
            o.p(" ").i(c);
            if let Some(v) = &p.volume {
                o.p(&format!(", vol. {v}"));
            }
            if let Some(i) = &p.issue {
                o.p(&format!(", no. {i}"));
            }
            if let Some(pg) = &p.pages {
                o.p(if pg.contains('–') {
                    ", pp. "
                } else {
                    ", p. "
                })
                .p(pg);
            }
            o.p(", ");
        } else {
            o.p(" ");
        }
        o.p(&year_or_nd(p));
    }
    match &p.doi {
        Some(d) => o.p(&format!(", doi: {d}.")),
        None => o.stop(),
    };
    o
}

fn chicago(p: &Parts) -> Out {
    let mut o = Out::default();
    let mut names: Vec<String> = p
        .names
        .iter()
        .enumerate()
        .map(|(i, n)| {
            if i == 0 {
                n.family_given()
            } else {
                n.given_family()
            }
        })
        .collect();
    let authors = if names.len() > 10 {
        names.truncate(7);
        format!("{}, et al", names.join(", "))
    } else {
        join(&names, "and", true)
    };
    if !authors.is_empty() {
        o.p(&authors).stop().p(" ");
    }
    o.p(&year_or_nd(p)).stop().p(" ");
    if p.book {
        o.i(&p.title).stop();
        if let Some(pb) = &p.publisher {
            o.p(" ").p(pb).stop();
        }
    } else {
        quoted(&mut o, &p.title, ".");
        if let Some(c) = &p.container {
            o.p(" ").i(c);
            if let Some(v) = &p.volume {
                o.p(" ").p(v);
            }
            if let Some(i) = &p.issue {
                o.p(&format!(" ({i})"));
            }
            if let Some(pg) = &p.pages {
                o.p(": ").p(pg);
            }
            o.p(".");
        }
    }
    if let Some(l) = &p.link {
        o.p(" ").p(l).p(".");
    }
    o
}

fn mla(p: &Parts) -> Out {
    let mut o = Out::default();
    let authors = match p.names.as_slice() {
        [] => String::new(),
        [a] => a.family_given(),
        [a, b] => format!("{}, and {}", a.family_given(), b.given_family()),
        [a, ..] => format!("{}, et al", a.family_given()),
    };
    if !authors.is_empty() {
        o.p(&authors).stop().p(" ");
    }
    if p.book {
        o.i(&p.title).stop();
        if let Some(pb) = &p.publisher {
            o.p(" ").p(pb).p(",");
        }
        o.p(" ").p(&year_or_nd(p)).p(".");
    } else {
        quoted(&mut o, &p.title, ".");
        let mut bits: Vec<String> = vec![];
        if let Some(v) = &p.volume {
            bits.push(format!("vol. {v}"));
        }
        if let Some(i) = &p.issue {
            bits.push(format!("no. {i}"));
        }
        if let Some(y) = &p.year {
            bits.push(y.clone());
        }
        if let Some(pg) = &p.pages {
            bits.push(format!(
                "{} {pg}",
                if pg.contains('–') { "pp." } else { "p." }
            ));
        }
        if let Some(l) = &p.link {
            bits.push(l.clone());
        }
        if let Some(c) = &p.container {
            o.p(" ").i(c);
            if !bits.is_empty() {
                o.p(", ");
            }
        } else if !bits.is_empty() {
            o.p(" ");
        }
        o.p(&bits.join(", ")).stop();
    }
    o
}

fn harvard(p: &Parts) -> Out {
    let mut o = Out::default();
    let names: Vec<String> = p.names.iter().map(|n| n.family_initials(false)).collect();
    let authors = if names.len() > 3 {
        format!("{} et al.", names[0])
    } else {
        join(&names, "and", false)
    };
    if !authors.is_empty() {
        o.p(&authors).p(" ");
    }
    o.p(&format!("({}) ", year_or_nd(p)));
    if p.book {
        o.i(&p.title).stop();
        if let Some(pb) = &p.publisher {
            o.p(" ").p(pb).stop();
        }
    } else {
        o.p(&format!("‘{}’", p.title));
        if let Some(c) = &p.container {
            o.p(", ").i(c);
            if let Some(v) = &p.volume {
                o.p(", ").p(v);
                if let Some(i) = &p.issue {
                    o.p(&format!("({i})"));
                }
            }
            if let Some(pg) = &p.pages {
                o.p(if pg.contains('–') {
                    ", pp. "
                } else {
                    ", p. "
                })
                .p(pg);
            }
        }
        o.p(".");
    }
    if let Some(l) = &p.link {
        o.p(" Available at: ").p(l).p(".");
    }
    o
}

fn vancouver(p: &Parts, n: usize) -> Out {
    let mut o = Out::default();
    o.p(&format!("{n}. "));
    let names: Vec<String> = p.names.iter().map(Name::vancouver).collect();
    let authors = if names.len() > 6 {
        format!("{}, et al", names[..6].join(", "))
    } else {
        names.join(", ")
    };
    if !authors.is_empty() {
        o.p(&authors).stop().p(" ");
    }
    o.p(&p.title).stop();
    if p.book {
        if let Some(pb) = &p.publisher {
            o.p(" ").p(pb).p(";");
        }
        o.p(" ").p(&year_or_nd(p)).p(".");
    } else {
        if let Some(c) = &p.container {
            o.p(" ").p(c).stop();
        }
        o.p(" ").p(&year_or_nd(p));
        if let Some(v) = &p.volume {
            o.p(";").p(v);
        }
        if let Some(i) = &p.issue {
            o.p(&format!("({i})"));
        }
        if let Some(pg) = &p.pages_hyphen {
            o.p(":").p(pg);
        }
        o.stop();
    }
    if let Some(d) = &p.doi {
        o.p(&format!(" doi:{d}"));
    } else if let Some(l) = &p.link {
        o.p(&format!(" Available from: {l}"));
    }
    o
}

fn acs(p: &Parts, n: usize) -> Out {
    let mut o = Out::default();
    o.p(&format!("({n}) "));
    let names: Vec<String> = p.names.iter().map(|n| n.family_initials(true)).collect();
    if !names.is_empty() {
        o.p(&names.join("; ")).stop().p(" ");
    }
    if p.book {
        o.i(&p.title).p("; ");
        if let Some(pb) = &p.publisher {
            o.p(pb).p(", ");
        }
        o.p(&year_or_nd(p)).p(".");
    } else {
        o.p(&p.title).stop();
        if let Some(c) = &p.container {
            o.p(" ").i(c).p(" ");
        } else {
            o.p(" ");
        }
        o.b(&year_or_nd(p));
        if let Some(v) = &p.volume {
            o.p(", ").i(v);
        }
        if let Some(i) = &p.issue {
            o.p(&format!(" ({i})"));
        }
        if let Some(pg) = &p.pages {
            o.p(", ").p(pg);
        }
        o.stop();
    }
    if let Some(l) = &p.link {
        o.p(" ").p(l).p(".");
    }
    o
}

/// The sort key of author-date styles: first author's family name (or the title), then year.
fn sort_key(item: &Item) -> (String, String) {
    let p = parts(item);
    let who = p
        .names
        .first()
        .map_or_else(|| p.title.clone(), |n| n.family.clone());
    (who.to_lowercase(), p.year.unwrap_or_default())
}

/// The entries of `items` in `style`, in the style's order.
#[must_use]
pub fn cite(items: &[Item], style: Style) -> Vec<Entry> {
    let mut order: Vec<&Item> = items.iter().collect();
    if matches!(
        style,
        Style::Apa | Style::Chicago | Style::Harvard | Style::Mla
    ) {
        order.sort_by_cached_key(|i| sort_key(i));
    }
    order
        .into_iter()
        .enumerate()
        .map(|(i, item)| {
            let p = parts(item);
            let n = i + 1;
            match style {
                Style::Apa => apa(&p),
                Style::Ieee => ieee(&p, n),
                Style::Chicago => chicago(&p),
                Style::Acs => acs(&p, n),
                Style::Vancouver => vancouver(&p, n),
                Style::Harvard => harvard(&p),
                Style::Mla => mla(&p),
            }
            .entry()
        })
        .collect()
}
