//! One entry of a reference list read into its parts: who wrote it, what it is called, and when.
//!
//! Lists are printed in many styles, but every style is the same three steps: names, then
//! (perhaps) a year, then a title that ends where the journal, publisher or numbers begin. The
//! names are read one after another by the shape the first of them has; what stands between them
//! and the title (a comma, or a stop) says how the title ends.

use std::sync::LazyLock;

use regex::Regex;

fn re(s: &str) -> Regex {
    Regex::new(s).unwrap_or_else(|_| unreachable!())
}

/// What an entry says of its work.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Parts {
    pub authors: Vec<String>,
    pub title: Option<String>,
    pub year: Option<String>,
    pub year_suffix: Option<String>,
}

/// Small words inside a name: "G. van den Driessche", "J. M. da Silva", "Leonardo da Vinci".
const PARTICLE: &str = r"(?:(?:van|von|der|den|de|da|di|du|del|della|dos|das|la|le|ter|ten|zu|zur|af|al|el|bin|ibn|Van|Von|De|Du|Di|Da|Del|La|Le|El|Al|St\.)\s+|d['’]|al-|el-)";
/// A surname, or a given name printed in full.
const WORD: &str =
    r"(?:\p{Lu}['’])?\p{Lu}[\p{L}\p{M}'’]*[\p{L}\p{M}]['’]?(?:[-‐–]\p{L}[\p{L}\p{M}'’]*)*";
/// Initials with stops: "A.", "J.-F.", "C. K. I.", "Yu.".
const DOTTED: &str = r"(?:(?:\p{Lu}|Ya|Ch|Th|Ph|Zh|Kh|Sz|Gy|Cz|Md)\.(?:\s?[-‐–]\s?(?:\p{Ll}\.)?)?\s?)+(?:\p{Lu}\s+)?";
const JUNIOR: &str = r"(?:,?\s+(?:[Jj]r|[Ss]r)\b\.?|,?\s+I{2,3}\b)?";

/// The shapes a name is printed in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Shape {
    /// "A. B. Smith".
    InitialsFirst,
    /// "A B Smith".
    NoStops,
    /// "Smith, A. B."
    Comma,
    /// "Smith AB", "Smith A.B."
    Bare,
    /// "Anna Smith", "Philip S. Yu"
    Full,
    /// "Pope, Stephen B."
    Given,
}

struct Shapes {
    initials_first: Regex,
    no_stops: Regex,
    comma: Regex,
    bare: Regex,
    full: Regex,
    given: Regex,
    broken: Regex,
}

static SHAPES: LazyLock<Shapes> = LazyLock::new(|| Shapes {
    initials_first: re(&format!(
        r"^{DOTTED}\s*{PARTICLE}*{WORD}(?:\s+{WORD}){{0,2}}{JUNIOR}"
    )),
    no_stops: re(&format!(
        r"^(?:\p{{Lu}}(?:[-‐–]\p{{Lu}})?\s+)+{PARTICLE}*{WORD}(?:\s+{WORD})?{JUNIOR}"
    )),
    comma: re(&format!(
        r"^{PARTICLE}*{WORD}(?:\s+(?:{PARTICLE})*{WORD}){{0,2}}{JUNIOR},\s*(?:{DOTTED}|\p{{Lu}}(?:\s?\p{{Lu}}){{0,2}}\b)(?:\s*{PARTICLE}*\b)?"
    )),
    bare: re(&format!(
        r"^{PARTICLE}*{WORD}(?:\s+{WORD})?\s+(?:\p{{Lu}}\.(?:[-‐–\s]?\p{{Lu}}\.)*|\p{{Lu}}(?:-?\p{{Lu}}){{0,2}}\b)"
    )),
    full: re(&format!(
        r"^{WORD}(?:\s+(?:\p{{Lu}}\.(?:-?\p{{Lu}}\.)*|\p{{Lu}}\b|{WORD}|{PARTICLE}+{WORD})){{1,4}}{JUNIOR}"
    )),
    given: re(&format!(
        r"^{PARTICLE}*{WORD}(?:\s+{WORD})?,\s+{WORD}(?:\s+(?:\p{{Lu}}\.?|{WORD}))*"
    )),
    // A surname the text layer broke: "Her aj arvi, H.".
    broken: re(&format!(r"^\p{{Lu}}[\p{{L}}\s'’-]{{1,40}},\s*{DOTTED}")),
});

/// A year where a list puts it: "(2020)", "(2020a).", "2020.", ", 2020,", "(May 2020)".
static YEAR_NEXT: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"^[\s,.;:]*(?:\(\s*(?:[\p{L}.,\s\d]{0,16}?\s)?((?:1[6-9]|20)\d{2})([a-z])?(?:[^)\d][^)]{0,24})?\)|\[((?:1[6-9]|20)\d{2})([a-z])?\]|((?:1[6-9]|20)\d{2})([a-z])?\b)",
    )
});
static YEAR: LazyLock<Regex> = LazyLock::new(|| re(r"\b((?:1[6-9]|20)\d{2})([a-z])?\b"));
static EDITORS: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^[\s,]*(?:\((?i:eds?|editors?)\.?\)|(?:Eds?|eds?|Editors?|editors?)\b\.?)")
});
static ET_AL: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^[\s,;]*(?:and\s+)?(?:et\.?\s*al\b\.?|and\s+others\b\.?|others\b\.?|\.\.\.|…)")
});
/// Between two names.
static BETWEEN: LazyLock<Regex> =
    LazyLock::new(|| re(r"^\s*(?:[,;]\s*(?:and\s+|AND\s+|&\s*)?|(?:and|AND|und|et|y)\s+|&\s*)"));
/// A group among the authors: "The `PyTorch` Lightning team".
static GROUP: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"^(?:[Tt]he\s+)?\p{Lu}[\p{L}\d\-.]*(?:\s+[\p{L}\d\-&.]+){0,5}?\s+(?i:team|consortium|collaboration|group|contributors|community|network|initiative)\b",
    )
});
/// Words an organisation's name is made with.
static ORGANISATION: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)\b(?:universit\w*|institut\w*|agency|commission|ministry|department|dept|association|council|office|organi[sz]ation|committee|cent(?:er|re)|bank|company|corporation|corp|ltd|inc|llc|gmbh|plc|authority|society|foundation|bureau|board|federation|union|government|nations|laborator\w+|administration|programme|service|services|consortium|team|group|network|networks|electricity|energy agency|parliament|secretariat|statistics|standards|partnership|panel|alliance|forum|initiative)\b",
    )
});
/// Who prints a work, not who wrote it.
static PUBLISHER: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"\b(?:Press|Springer|Wiley|Elsevier|Birkh[äa]user|Dover|SIAM|McGraw|Prentice|Pearson|Publish\w*|Publications?|Verlag|Academic|Routledge|CRC|Addison|Butterworth|Pergamon)\b",
    )
});
/// What comes after a title, whatever the style: where it was printed, or an address.
static VENUE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"^(?:[Ii]n\s*:|[Ii]n\s+(?:\p{Lu}|\d|[‘“]|the\s+(?:\p{Lu}|proceedings))|IN\s|(?i:vol(?:ume)?s?|pp?|no|nos|num|number|issue|chap(?:ter)?|ch|ed|eds|edn|edition|edited|art|pages?|doi|url|isbn|issn|technical\s+report|tech\.?\s+rep|ph\.?\s?d|master['’]?s?|m\.?sc|thesis|dissertation|available|accessed|retrieved|online|preprint|submitted|to\s+appear|proc(?:eedings)?)\b|\d+(?:st|nd|rd|th)\s+ed|(?i:arxiv|https?:|www\.|biorxiv|medrxiv|corr\b)|\[|\d)",
    )
});
/// An abbreviated or named journal, series or publisher.
static JOURNAL: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"^(?:(?:The\s+)?(?:Journal|J|Annals|Ann|Annual|Annu|Proceedings|Proc|Transactions|Trans|IEEE|ACM|SIAM|ASHRAE|ASME|AIAA|Phys|Physical|Physica|Int|International\s+Journal|Appl|Math|Adv|Advances\s+in|Comput|Commun|Communications|Eur|European\s+Journal|Nature|Science|Lecture|Notes|Archive|Arch|Bull|Rev|Reviews?|Lett|Letters)\b|\p{Lu}\p{L}*\.\s+(?:\p{Lu}[\p{L}]*\.?\s+)*(?:\p{Lu}\p{L}*\.|\d))",
    )
});
/// "Phys. Rev. E 80", "Physical Review Letters 86", "Astrophys. J. 131": a journal and its volume.
static ONLY_JOURNAL: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"^(?:\p{Lu}[\p{L}&]*\.?\s*|of\s+|and\s+|for\s+|in\s+|the\s+|&\s+|\(\p{L}+\)\s*)+(?:\d+[A-Z]?(?:\s*\(\d+\))?)?$",
    )
});
/// "Phys. Rev. Lett. 102": a journal's name cut short.
static SHORTENED: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(?:\p{Lu}\p{L}*\.\s*)+(?:\p{Lu}\p{L}*\s*|of\s+|the\s+|The\s+)*\d"));
/// Pages, volumes and years at the end of a title that no stop parts from them.
static TAIL: LazyLock<Regex> = LazyLock::new(|| {
    const YEAR: &str = r"(?:(?:Jan|Feb|Mar|Apr|May|June?|July?|Aug|Sept?|Oct|Nov|Dec)\w*\.?\s+)?(?:19|20)\d{2}[a-z]?";
    re(&format!(
        r"(?:[,\s]+(?i:vol(?:ume)?|no|pp?|pages?)\.?\s*[\dIVX]+(?:\s*[-–—]\s*\d+)?|[,\s]+\d+(?:st|nd|rd|th)\s+(?i:ed(?:n|ition)?)\.?|,\s*{YEAR}|\s*\({YEAR}\)|\s+\d+\s+\d+\s?[-–—]\s?\d+)+$"
    ))
});
/// A journal that follows a title with only a space before it: "… components Journal of X 24".
static RUN_ON: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"\s(?:Journal\s+of|International\s+Journal|IEEE\s+Trans|Proceedings\s+of|Annals\s+of|Physical\s+Review|SIAM\s+J|J\.\s|Phys\.\s|Proc\.\s|Ann\.\s|Int\.\s|arXiv)",
    )
});
/// Short forms whose stop ends no sentence.
const SHORT: &[&str] = &[
    "vs", "e.g", "i.e", "cf", "al", "no", "vol", "pp", "ed", "eds", "st", "dr", "fig", "eq", "pt",
    "ser", "approx", "resp", "incl",
];

/// Read an entry (its printed label already taken off).
#[must_use]
pub fn parts(text: &str) -> Parts {
    let text = text.trim();
    let mut out = Parts::default();
    let (authors, after) = names(text);
    out.authors = authors;
    // "J. Grun et al. “Title”": "al" is nobody.
    out.authors
        .retain(|a| !matches!(a.trim_end_matches('.'), "al" | "et al" | "others"));
    let mut rest = &text[after..];
    if let Some(m) = EDITORS.find(rest) {
        rest = &rest[m.end()..];
    }
    let mut year = None;
    if let Some(c) = YEAR_NEXT.captures(rest)
        && after > 0
    {
        let one = |n: usize| c.get(n).map(|m| m.as_str().to_string());
        year = one(1).or_else(|| one(3)).or_else(|| one(5));
        out.year_suffix = one(2).or_else(|| one(4)).or_else(|| one(6));
        rest = &rest[c[0].len()..];
        // "2017, Title, Journal": the comma tells how the title ends, so it stays in `rest`.
    }
    out.title = title(rest, after > 0);
    // "Deep Learning. MIT Press, 2016": what looked like one name is the title.
    if out.title.is_none()
        && let [one] = out.authors.as_slice()
        && !one.contains(',')
        && one.split_whitespace().all(|w| w.chars().count() > 1)
        && one.contains(' ')
    {
        out.title = out.authors.pop();
    }
    if year.is_none() {
        (year, out.year_suffix) = year_in(text);
    }
    out.year = year;
    out
}

/// The year of an entry when it does not stand after the names: in brackets if one does, else
/// the last that is no page number, web address or day of access.
fn year_in(text: &str) -> (Option<String>, Option<String>) {
    static NOT_YEARS: LazyLock<Regex> = LazyLock::new(|| {
        re(
            r"(?i)https?://\S+|\b10\.\d{4,9}/\S+|arxiv[:\s]*(?:abs/)?\d{4}[.:]\d{4,5}(?:v\d+)?|\bpp?\.?\s*\d+(?:\s*[-–—]\s*\d+)?|\d+\s?[-–—]\s?\d+|\b\d{4}-\d{2}-\d{2}\b|(?:accessed|visited|retrieved)\b[^.;\]]{0,40}|\d+\(\d+\):\d+",
        )
    });
    static IN_BRACKETS: LazyLock<Regex> =
        LazyLock::new(|| re(r"\((?:[^()]{0,40}[\s,])?((?:19|20)\d{2})([a-z])?\)"));
    let last = |t: &str| {
        IN_BRACKETS
            .captures_iter(t)
            .last()
            .or_else(|| YEAR.captures_iter(t).last())
            .map(|c| (c[1].to_string(), c.get(2).map(|m| m.as_str().to_string())))
    };
    let plain = NOT_YEARS.replace_all(text, " ");
    // Only a day of access or a dated address: that year is better than none.
    match last(&plain).or_else(|| last(text)) {
        Some((y, s)) => (Some(y), s),
        None => (None, None),
    }
}

/// The names at the start of an entry, and where they end.
fn names(text: &str) -> (Vec<String>, usize) {
    if let Some(found) = inverted_in_full(text) {
        return found;
    }
    let shapes = &*SHAPES;
    // A quoted title ends the names wherever it starts.
    let end = quoted(text).map_or(text.len(), |(from, _, _)| from);
    let head = &text[..end];
    let first: [(Shape, &Regex); 7] = [
        (Shape::InitialsFirst, &shapes.initials_first),
        (Shape::NoStops, &shapes.no_stops),
        (Shape::Comma, &shapes.comma),
        (Shape::Bare, &shapes.bare),
        (Shape::Full, &shapes.full),
        (Shape::Comma, &shapes.broken),
        (Shape::Given, &shapes.given),
    ];
    // The shape that reads the most names is the one the list is printed in.
    let mut best: Option<(Vec<String>, usize)> = None;
    for (shape, r) in first {
        if let Some(found) = run(head, shape, r)
            && best.as_ref().is_none_or(|b| found.0.len() > b.0.len())
        {
            best = Some(found);
        }
    }
    if let Some(found) = best {
        return found;
    }
    organisation(text, end)
}

/// The name this text starts with: how long it is, and its shape.
fn one(text: &str, shape: Shape, r: &Regex, later: bool) -> Option<(usize, Shape)> {
    let whole = |r: &Regex, s: Shape| {
        r.find(text)
            .map(|m| fit(text, m.end(), s))
            .filter(|n| *n > 0 && boundary(&text[*n..], s))
            .map(|n| (n, s))
    };
    whole(r, shape).or_else(|| {
        // "Smith, A., B. Lee, and C. Doe": only the first name is turned round.
        if later && matches!(shape, Shape::Comma | Shape::Given) {
            whole(&SHAPES.initials_first, Shape::InitialsFirst).or_else(|| {
                (shape == Shape::Given)
                    .then(|| whole(&SHAPES.full, Shape::Full))
                    .flatten()
            })
        } else {
            None
        }
    })
}

/// The names read one after another when the first has this shape.
fn run(text: &str, shape: Shape, r: &Regex) -> Option<(Vec<String>, usize)> {
    static INITIALS: LazyLock<Regex> =
        LazyLock::new(|| re(&format!(r"^\s*,\s*{DOTTED}\s*(?:,|$)")));
    let mut out = Vec::new();
    let mut at = 0;
    while let Some((n, s)) = one(&text[at..], shape, r, !out.is_empty()) {
        out.push(tidy(&text[at..at + n], s));
        at += n;
        // "S. Liska, C. T., A fast…": initials printed twice.
        if s == Shape::InitialsFirst
            && let Some(m) = INITIALS.find(&text[at..])
        {
            at += m.as_str().trim_end_matches([',', ' ']).len();
        }
        // The next name, if one follows; a separator before anything else stays with the title.
        while let Some((name, n)) = odd(&text[at..], shape, r) {
            out.push(name);
            at += n;
        }
        if let Some(m) = ET_AL.find(&text[at..]) {
            at += m.end();
            break;
        }
        match BETWEEN.find(&text[at..]) {
            Some(b) if one(&text[at + b.end()..], shape, r, true).is_some() => at += b.end(),
            _ => break,
        }
    }
    // One "full name" alone may as well be an organisation: "Energy Agency. World outlook".
    if out.is_empty()
        || out.len() == 1 && (ORGANISATION.is_match(&out[0]) || out[0].starts_with("The "))
    {
        return None;
    }
    Some((out, at))
}

/// A name of no known shape among the others: a group ("The `PyTorch` Lightning team"), or a few
/// words that more names follow, or that "and" makes the last ("… and patrick gallinari.").
fn odd(rest: &str, shape: Shape, r: &Regex) -> Option<(String, usize)> {
    static LETTER: LazyLock<Regex> = LazyLock::new(|| re(r"^\p{Lu}\. \p{Lu}\. "));
    let b = BETWEEN.find(rest)?;
    let next = &rest[b.end()..];
    if ET_AL.is_match(next) || one(next, shape, r, true).is_some() {
        return None;
    }
    if let Some(m) = GROUP
        .find(next)
        .filter(|m| boundary(&next[m.end()..], Shape::Full))
    {
        return Some((m.as_str().to_string(), b.end() + m.end()));
    }
    // "…, and W. E. Solving…": a surname of one letter.
    if let Some(m) = LETTER.find(next) {
        return Some((
            m.as_str().trim_end_matches(['.', ' ']).replace('.', ""),
            b.end() + m.end() - 2,
        ));
    }
    let last = b.as_str().trim_start_matches([',', ';', ' ']).len() > 1;
    let end = next.find([',', ';', '“', '"']).unwrap_or(next.len());
    let end = next[..end].find(" and ").unwrap_or(end);
    let end = if last {
        next[..end].find(". ").unwrap_or(end)
    } else {
        end
    };
    let name = next[..end].trim();
    let words = name.split_whitespace().count();
    let after = &next[end..];
    let more = BETWEEN.find(after).is_some_and(|b| {
        let t = &after[b.end()..];
        one(t, shape, r, true).is_some()
    });
    let closes = last
        && words <= 3
        && (after.starts_with(". ") && matches!(shape, Shape::Full | Shape::InitialsFirst)
            || after.trim_start_matches([',', ' ']).is_empty());
    let plain = (1..=4).contains(&words) && !name.contains(|c: char| c.is_ascii_digit());
    (plain && (more || closes)).then(|| (name.to_string(), b.end() + end))
}

/// How much of a match is the name: a shape of whole words may have run into the title.
fn fit(rest: &str, end: usize, shape: Shape) -> usize {
    let mut end = end;
    if shape == Shape::Comma {
        end = rest[..end].trim_end().len();
    }
    // "J. S. HESTHAVEN" is a name, "K. DURAISAMY, A paradigm" ends at the comma anyway.
    if boundary(&rest[end..], shape) {
        return end;
    }
    // "Yotov I. Coupling multipoint…": the last stop is the end of the names.
    if matches!(shape, Shape::Bare | Shape::Full | Shape::Given) && rest[..end].ends_with('.') {
        return end - 1;
    }
    // Fewer words, until something that may stand after a name follows.
    let mut cut = end;
    while let Some(i) = rest[..cut].rfind(char::is_whitespace) {
        cut = rest[..i].trim_end().len();
        if cut == 0 || !rest[..cut].contains(char::is_whitespace) {
            return 0;
        }
        if boundary(&rest[cut..], shape) {
            return cut;
        }
        // "Pope, Stephen B. Turbulent flows": the stop after the initial ends the names.
        let last = rest[..cut].rsplit(char::is_whitespace).next().unwrap_or("");
        if shape == Shape::Given && last.ends_with('.') && last.chars().count() == 2 {
            return cut - 1;
        }
    }
    0
}

/// Whether a name can end here.
fn boundary(after: &str, shape: Shape) -> bool {
    static ENDS: LazyLock<Regex> = LazyLock::new(|| {
        re(r#"^\s*(?:$|[,;:.(\[“”"‘]|and\s|AND\s|&|und\s|et\s|(?:19|20)\d{2}\b|[Ee]ds?\b)"#)
    });
    ENDS.is_match(after)
        // "Shell, M. Cumulative global…": the stop of the initials is the only mark.
        || shape == Shape::Comma && after.starts_with(char::is_whitespace)
}

/// "A. B. Smith" → "A B Smith"; other shapes as printed.
fn tidy(s: &str, shape: Shape) -> String {
    let s = s.trim().trim_end_matches(',');
    if matches!(shape, Shape::InitialsFirst | Shape::NoStops | Shape::Full) {
        ep_text::squash(&s.replace(".-", "-").replace('.', " "))
    } else {
        s.to_string()
    }
}

/// "Barri, Mustafa, El Khoury, George K. and Pettersen, Bjørnar. “Title”": surnames first with
/// given names in full. Only before a quoted title, where nothing else can be meant.
fn inverted_in_full(text: &str) -> Option<(Vec<String>, usize)> {
    static GIVEN: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            r"^{WORD}(?:[\s-]+(?:\p{{Lu}}\.?|{WORD}))*\.?$|^(?:\p{{Lu}}\p{{Ll}}?\.?[\s-]*)+$"
        ))
    });
    static SURNAME: LazyLock<Regex> =
        LazyLock::new(|| re(&format!(r"^{PARTICLE}*{WORD}(?:\s+{WORD})?$")));
    let (from, _, _) = quoted(text)?;
    let head = text[..from].trim().trim_end_matches(['.', ',', ' ']);
    let head = ET_AL_END.replace(head, "");
    let parts: Vec<&str> = head
        .split([',', ';'])
        .flat_map(|p| p.split(" and "))
        .map(|p| p.trim().trim_start_matches("and ").trim())
        .filter(|p| !p.is_empty())
        .collect();
    if parts.len() < 2 || !parts.len().is_multiple_of(2) {
        return None;
    }
    let pairs: Vec<(&str, &str)> = parts.chunks(2).map(|c| (c[0], c[1])).collect();
    let fits = pairs
        .iter()
        .all(|(s, g)| SURNAME.is_match(s) && GIVEN.is_match(g));
    // "Anna Smith, Bob Lee" is two people, not one: a surname first is mostly one word.
    let one_word = pairs
        .iter()
        .filter(|(s, _)| !s.contains(char::is_whitespace))
        .count();
    (fits && one_word * 2 >= pairs.len()).then(|| {
        (
            pairs.iter().map(|(s, g)| format!("{s}, {g}")).collect(),
            from,
        )
    })
}
static ET_AL_END: LazyLock<Regex> = LazyLock::new(|| re(r"[\s,]*(?:et\s+al\.?|and\s+others)$"));

/// An organisation as author: "Electricity North West and the University of Manchester. LV Network
/// Solutions…", "Swedish Forest Agency, 2022. …", "ISO 7730 (2005). …" is none.
fn organisation(text: &str, end: usize) -> (Vec<String>, usize) {
    static BEFORE_YEAR: LazyLock<Regex> = LazyLock::new(|| {
        re(
            r"^(\p{Lu}[^.\d()“”]{1,170}?(?:\s*\(\p{Lu}[\p{L}\-/ ]{1,14}\))?)\s*[,.]?\s*\(?(?:19|20)\d{2}[a-z]?\b",
        )
    });
    let none = (Vec::new(), 0);
    if end < text.len() {
        // Before a quoted title: whoever is named there.
        let head = text[..end].trim().trim_end_matches([',', '.', ':', ' ']);
        return if head.chars().count() > 1 && head.split_whitespace().count() <= 12 {
            (vec![head.to_string()], end)
        } else {
            none
        };
    }
    let stop = sentence_end(text);
    let head = text[..stop].trim();
    if let Some(c) = BEFORE_YEAR.captures(text) {
        let name = c[1].trim();
        let after = text[c[0].len()..].trim_start_matches([')', '.', ',', ' ', ':']);
        if name.split_whitespace().count() <= 18
            && capitalised(name)
            && after.split_whitespace().count() >= 2
        {
            return (vec![name.to_string()], c.get(1).map_or(0, |m| m.end()));
        }
    }
    // "University of Kassel, DHWcalc, …", "Bundesnetzagentur, Remuneration for electricity…".
    if let Some(c) = text.find(", ") {
        let (name, after) = (&text[..c], &text[c + 2..]);
        let long = after
            .split([',', '.'])
            .next()
            .is_some_and(|n| n.split_whitespace().count() >= 3);
        let organisation = ORGANISATION.is_match(name) && name.split_whitespace().count() >= 2;
        let single = !name.contains(' ') && name.chars().count() >= 8 && long;
        if (organisation || single)
            && c < 90
            && capitalised(name)
            && !name.contains(". ")
            && !name.contains(':')
            && after.starts_with(|c: char| c.is_uppercase())
        {
            return (vec![name.to_string()], c);
        }
    }
    if stop >= text.len() || head.split_whitespace().count() > 14 || !capitalised(head) {
        return none;
    }
    let after = text[stop..].trim_start_matches(['.', ' ']);
    let next = &after[..sentence_end(after)];
    let next = IMPRINT.find(next).map_or(next, |m| &next[..m.start()]);
    let words = next.split_whitespace().count();
    // What follows must be able to be the title: words, and no journal, publisher or address.
    let titled = words >= 2 && !VENUE.is_match(next) && !PUBLISHER.is_match(next);
    let named = ORGANISATION.is_match(head)
        || head.split_whitespace().count() <= 2
            && head.chars().filter(|c| c.is_uppercase()).count() >= 2;
    if titled && named && !head.contains(':') {
        (vec![head.to_string()], stop)
    } else {
        none
    }
}

/// Every word of weight starts large, as in a name.
fn capitalised(s: &str) -> bool {
    const SMALL: &[&str] = &[
        "of", "the", "and", "for", "in", "on", "de", "la", "des", "du", "für", "und", "di", "et",
        "to", "&", "del", "der", "a",
    ];
    s.split_whitespace().all(|w| {
        SMALL.contains(&w)
            || w.trim_start_matches(['(', '\''])
                .starts_with(|c: char| c.is_uppercase() || c.is_ascii_digit())
            // "aWATTar"
            || w.chars().filter(|c| c.is_uppercase()).count() >= 2
    })
}

/// A title in quotation marks: where the marks start, where they end, and what is between.
fn quoted(text: &str) -> Option<(usize, usize, &str)> {
    static DOUBLE: LazyLock<Regex> =
        LazyLock::new(|| re(r#"(?:“|"|``|„|«)\s*([^”"»]{4,}?)\s*(?:”|"|''|“|»)"#));
    static SINGLE: LazyLock<Regex> =
        LazyLock::new(|| re(r"(?:^|[\s(.,])([‘']([^‘]{12,}?)[’'])(?:[,.;\s]|$)"));
    if let Some(c) = DOUBLE.captures(text) {
        let whole = c.get(0)?;
        // Marks late in an entry quote a word of the title, or name a part.
        let words = c[1].split_whitespace().count();
        let title_like = words >= 3 || before_is_short(&text[..whole.start()]);
        return title_like.then(|| {
            (
                whole.start(),
                whole.end(),
                c.get(1).map_or("", |m| m.as_str()),
            )
        });
    }
    let c = SINGLE.captures(text)?;
    let (outer, inner) = (c.get(1)?, c.get(2)?);
    (inner.as_str().split_whitespace().count() >= 3 && before_is_short(&text[..outer.start()]))
        .then(|| (outer.start(), outer.end(), inner.as_str()))
}

/// Only names (and a year) before a quotation: it ends in a stop, comma, colon, bracket or "al".
fn before_is_short(before: &str) -> bool {
    let b = before.trim_end();
    b.is_empty() || b.ends_with([',', '.', ')', ':', ';']) || b.ends_with("al")
}

/// Where the first sentence ends (the place of its stop), or the end of the text.
fn sentence_end(text: &str) -> usize {
    static STOP: LazyLock<Regex> = LazyLock::new(|| {
        re(
            r"[.?!][”’)\]]?\s+(?:[\p{Lu}\d“‘\[(<]|in\s|in:|arxiv|https?:|doi|vol|pp|pages|url|tech|preprint|nd\b)|\.\s*$|\.(?:In|Springer|Journal|Proceedings|arXiv|In:)\b",
        )
    });
    for m in STOP.find_iter(text) {
        let at = m.start();
        let mark = text[at..].chars().next().unwrap_or('.');
        if mark == '.' {
            let last = text[..at]
                .rsplit(|c: char| c.is_whitespace() || c == '(')
                .next()
                .unwrap_or("");
            let low = last.to_lowercase();
            // An initial ("by J. Smith") or a short form ends nothing.
            let one = last.chars().count() == 1 && last.chars().all(char::is_uppercase);
            let next_capital = text[at + 1..]
                .trim_start()
                .starts_with(|c: char| c.is_uppercase());
            let vitamin = one && at > 1 && next_capital && !initial_before_name(text, at);
            if (one && !vitamin)
                || SHORT.contains(&low.as_str())
                || last.contains('.') && low.len() < 5
            {
                continue;
            }
            return at;
        }
        // "… or for grid balancing? Energy Policy 148": the question is the title; but
        // "What is a model? A survey of control. Journal 3" goes on.
        let after = text[at + mark.len_utf8()..].trim_start();
        let next = &after[..after.find(". ").unwrap_or(after.len())];
        if VENUE.is_match(after)
            || JOURNAL.is_match(after)
            || next.contains(|c: char| c.is_ascii_digit())
            || next.len() == after.len()
        {
            return at + mark.len_utf8();
        }
    }
    text.len()
}

/// "by J. Smith" against "in dimension N. Journal": an initial has a short word or another
/// initial after it and no lower-case word before.
fn initial_before_name(text: &str, at: usize) -> bool {
    let before = text[..at - 1].trim_end();
    let word = before.rsplit(char::is_whitespace).next().unwrap_or("");
    matches!(word, "by" | "and" | "&" | "of") || word.ends_with(['.', ',']) || word.is_empty()
}

/// The title: what stands after the names (and year).
fn title(rest: &str, named: bool) -> Option<String> {
    /// An address or a day of access ends a title wherever it stands.
    static ADDRESS: LazyLock<Regex> = LazyLock::new(|| {
        re(
            r"[\s,.;(]+(?:https?://|www\.|URL\b|(?:[Ll]ast\s+)?[Aa]ccessed\b|Available\b|\[Online\]|doi:|DOI\b|ISBN\b|arXiv:|\d+(?:st|nd|rd|th)\s+[Ee]d(?:ition|n)?\b)",
        )
    });
    if let Some((from, _, q)) = quoted(rest)
        && (named || rest[..from].split_whitespace().count() <= 6)
    {
        return clean(q);
    }
    let lead = rest.trim_start();
    // After "A. Smith, B. Lee," or "(2008)," the title ends at a comma; after a stop, at a stop.
    let comma = lead.starts_with(',');
    let body = lead.trim_start_matches([',', '.', ':', ';', ')', ']', ' ', '–', '-', '—']);
    if body.is_empty() {
        return None;
    }
    let stop = sentence_end(body);
    let mut t = &body[..stop];
    if let Some(m) = ADDRESS.find(t).filter(|m| m.start() > 0) {
        t = &t[..m.start()];
    }
    if let Some(i) = t.find("; ") {
        t = &t[..i];
    }
    if let Some(m) = IMPRINT.find(t).filter(|m| m.start() > 0) {
        t = &t[..m.start()];
    }
    if comma {
        t = &t[..comma_end(t, body)];
        // "A. Smith, Phys. Rev. E 80, 026304 (2009)": a journal and no title.
        let after = body[t.len()..].trim_start_matches([',', '.', ' ']);
        let piece = &body[..body.find(',').unwrap_or(body.len())];
        let numbered = piece.ends_with(|c: char| c.is_ascii_digit() || c == ')')
            && body[piece.len()..]
                .trim_start_matches([',', ' '])
                .starts_with(|c: char| c.is_ascii_digit());
        let short = SHORTENED.is_match(piece) && piece.contains(|c: char| c.is_ascii_digit());
        if short
            || ONLY_JOURNAL.is_match(piece) && numbered
            || ONLY_JOURNAL.is_match(t)
                && JOURNAL.is_match(t)
                && after.starts_with(|c: char| c.is_ascii_digit())
        {
            return None;
        }
    } else if !named && t.split_whitespace().count() < 2 {
        // "ParaView. https://…": a name alone is all the title there is.
        return clean(t);
    }
    if NO_TITLE.is_match(t) {
        return None;
    }
    let t = RUN_ON
        .find(t)
        .filter(|m| m.start() > 12 && t[m.end()..].contains(|c: char| c.is_ascii_digit()))
        .map_or(t, |m| &t[..m.start()]);
    clean(t)
}

/// A journal's short name after the last comma of a title.
static ABBREVIATED: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r",\s+(?:J|Int|Proc|Trans|Ann|Adv|Phys|Appl|Comput|Rev|Math|Eng|Mech|Sci|Nat|Commun|Acta|Arch)\.[^,:]*$|,\s+(?:IEEE|SIAM|ACM|ASME|AIAA)\s+(?:J|Trans)\b[^,:]*$",
    )
});
/// An address, a page or a volume where a title should be.
static NO_TITLE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(?:https?:|www\.|(?i:arxiv|doi)\b|(?:[Vv]ol|pp?|[Nn]o)\.|[Ii]n\s*:)"));
/// Publisher, place and year in brackets: "(Academic Press, New York, 1977) pp. viii+305".
static IMPRINT: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"\s\([^()]*(?:Press|Springer|Wiley|Elsevier|Birkh[äa]user|Dover|SIAM|Publish\w*|Publications?|Verlag|\b(?:19|20)\d{2})\b[^()]*\)",
    )
});

/// Where a title between commas ends: at the first comma that a venue, a number or an address
/// follows, or before the last piece that looks like a journal's or publisher's name.
fn comma_end(t: &str, whole: &str) -> usize {
    let mut depth = 0i32;
    let mut commas = Vec::new();
    for (i, c) in t.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            ',' if depth <= 0 && t[i + 1..].starts_with(char::is_whitespace) => commas.push(i),
            _ => {}
        }
    }
    if commas.is_empty() {
        return t.len();
    }
    // The pieces between commas.
    let mut from = 0;
    let mut pieces: Vec<(usize, usize)> = Vec::new();
    for c in &commas {
        pieces.push((from, *c));
        from = c + 1;
    }
    pieces.push((from, t.len()));
    let piece = |k: usize| t[pieces[k].0..pieces[k].1].trim();
    // Pieces before the first that can only come after a title.
    let mut n = 1;
    while n < pieces.len()
        && !VENUE.is_match(piece(n))
        && !JOURNAL.is_match(whole[pieces[n].0..].trim_start())
        && !PUBLISHER.is_match(piece(n))
    {
        // A journal with its volume: "Applied energy 88 (2011) 3079".
        if piece(n).contains(|c: char| c.is_ascii_digit())
            && piece(n).starts_with(char::is_uppercase)
            && !piece(n).starts_with("and ")
        {
            break;
        }
        n += 1;
    }
    // Of those, the title goes on to the last that starts small ("comparison, and convergence").
    let last = (1..n)
        .rev()
        .find(|k| piece(*k).starts_with(char::is_lowercase))
        .unwrap_or(0);
    pieces[last].1
}

/// A title as it is shown: no numbers of the journal, no marks at its ends.
fn clean(t: &str) -> Option<String> {
    let t = t.trim();
    let cut = TAIL
        .find(t)
        .filter(|m| m.start() > 0)
        .map_or(t, |m| &t[..m.start()]);
    // "…: A neural tangent kernel perspective, J. Comput".
    let cut = ABBREVIATED
        .find(cut)
        .filter(|m| m.start() > 12)
        .map_or(cut, |m| &cut[..m.start()]);
    // "Matrix Analysis, Cambridge University Press".
    let cut = match cut.rfind(", ") {
        Some(i) if PUBLISHER.is_match(&cut[i..]) && capitalised(&cut[i + 2..]) => &cut[..i],
        _ => cut,
    };
    let t = cut
        .trim()
        .trim_matches(['“', '”', '"', '‘', '«', '»', ',', ' ', ';'])
        .trim_end_matches(['.', ':', ',', ' '])
        .trim_start_matches([':', '.', ',', ' ']);
    let letters = t.chars().filter(|c| c.is_alphabetic()).count();
    (letters >= 3 && !t.starts_with("http")).then(|| ep_text::squash(t))
}

#[cfg(test)]
mod tests {
    use super::parts;

    /// An entry, its authors joined by " / ", its title and its year.
    #[test]
    fn every_way_of_printing_an_entry_is_read() {
        for (entry, authors, title, year) in [
            (
                "Electricity North West and the University of Manchester. LV Network Solutions, Deliverable 3.7: Characterisation of LV Networks. Project report.",
                "Electricity North West and the University of Manchester",
                "LV Network Solutions, Deliverable 3.7: Characterisation of LV Networks",
                "",
            ),
            (
                "M. Raissi, P. Perdikaris, and G. E. Karniadakis. Physics-informed neural networks. J. Comput. Phys., 378:686–707, 2019.",
                "M Raissi / P Perdikaris / G E Karniadakis",
                "Physics-informed neural networks",
                "2019",
            ),
            (
                "Wang S, Yu X, Perdikaris P. When and why PINNs fail to train: A neural tangent kernel perspective, J. Comput. Phys. 2022: 449; 110768.",
                "Wang S / Yu X / Perdikaris P",
                "When and why PINNs fail to train: A neural tangent kernel perspective",
                "2022",
            ),
            (
                "Fino and Algazi, “Unified matrix treatment of the fast Walsh–Hadamard transform,” IEEE Transactions on Computers, vol. 100, no. 11, pp. 1142–1146, 1976.",
                "Fino, Algazi",
                "Unified matrix treatment of the fast Walsh–Hadamard transform",
                "1976",
            ),
            (
                "J. Grun et al. “Instability of Taylor-Sedov blast waves”. In: Phys. Rev. Lett. 66 (21 May 1991), p. 2738.",
                "J Grun",
                "Instability of Taylor-Sedov blast waves",
                "1991",
            ),
            (
                "Pope, Stephen B. Turbulent flows. Cambridge University Press, 2000.",
                "Pope, Stephen B",
                "Turbulent flows",
                "2000",
            ),
            (
                "R. Horn, and C. Johnson. Matrix Analysis, Cambridge University Press, 1985",
                "R Horn / C Johnson",
                "Matrix Analysis",
                "1985",
            ),
            (
                "IPCC. Global Warming of 1.5 °C (Cambridge University Press, 2018).",
                "IPCC",
                "Global Warming of 1.5 °C",
                "2018",
            ),
        ] {
            let p = parts(entry);
            assert_eq!(p.title.as_deref(), Some(title), "{entry}");
            assert_eq!(p.authors.join(" / "), authors, "{entry}");
            assert_eq!(p.year.unwrap_or_default(), year, "{entry}");
        }
    }
}
