//! Channels, fusion and edge types (design §10, §16.7, E8). Pure: profiles and the registry in,
//! typed edges with evidence out.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use ep_connections_contract::profile::{
    EquationFrom, Mention, ParagraphRole, Profile, ProfileEquation, Usage,
};
use ep_connections_contract::{
    Channel, ChannelScore, Edge, EdgeKind, Evidence, EvidenceSource, PaperId, Refusal, Relation,
    Shared, Side,
};

use crate::names;
use crate::profile::comparable;
use crate::registry::{Registry, Stated, strength};
use crate::signature::{self, How, Signature};

/// Papers kept per paper by meaning (mutual top-k, design §10.2).
pub const TOP_K: usize = 10;
/// The version of the fusion rules (edges are made again when it changes).
pub const FUSE_VERSION: u32 = 14;

/// The equation channel between two papers: the best match and its two equations.
#[derive(Clone, Debug)]
struct EquationHit<'a> {
    /// 0–1.
    score: f64,
    /// How they match.
    how: How,
    /// The family they meet in.
    family: &'static str,
    /// A's equation.
    a: &'a ProfileEquation,
    /// B's equation.
    b: &'a ProfileEquation,
}

/// One equation of a paper, signed.
struct Signed<'a> {
    equation: &'a ProfileEquation,
    /// Its signature, among [`Signatures::all`].
    signature: usize,
    /// How much it is the paper's own ([`central`]).
    central: f64,
}

/// The signatures of the library: a text is signed once, and equal signatures are one.
#[derive(Default)]
struct Signatures {
    all: Vec<Signature>,
    /// The forms of each (its own and the reduced ones), as numbers, sorted.
    forms: Vec<Vec<usize>>,
    by_text: HashMap<String, Option<usize>>,
    by_hash: HashMap<String, Vec<usize>>,
    /// The number of each form's hash.
    form: HashMap<String, usize>,
}

impl Signatures {
    fn of(&mut self, text: &str) -> Option<usize> {
        if let Some(known) = self.by_text.get(text) {
            return *known;
        }
        let made = signature::sign(text).ok().map(|s| self.add(s));
        self.by_text.insert(text.to_owned(), made);
        made
    }

    fn add(&mut self, s: Signature) -> usize {
        let same = self.by_hash.entry(s.hash.clone()).or_default();
        if let Some(&i) = same.iter().find(|&&i| self.all[i] == s) {
            return i;
        }
        let i = self.all.len();
        same.push(i);
        let mut forms: Vec<usize> = std::iter::once(&s.hash)
            .chain(s.reduced.iter().map(|r| &r.hash))
            .map(|h| {
                let next = self.form.len();
                *self.form.entry(h.clone()).or_insert(next)
            })
            .collect();
        forms.sort_unstable();
        self.forms.push(forms);
        self.all.push(s);
        i
    }

    /// May the two match? Quick; `false` only when [`signature::meet`] finds nothing.
    fn may_meet(&self, a: usize, b: usize) -> bool {
        let (x, y) = (&self.all[a], &self.all[b]);
        a == b
            || (x.family == y.family && x.family != signature::Family::Unknown)
            || meet_in_order(&self.forms[a], &self.forms[b], |f| *f)
                .next()
                .is_some()
    }
}

/// The items two sorted lists share, by a key.
fn meet_in_order<'x, T, K: Ord>(
    a: &'x [T],
    b: &'x [T],
    key: impl Fn(&'x T) -> K,
) -> impl Iterator<Item = (&'x T, &'x T)> {
    let (mut i, mut j) = (0, 0);
    std::iter::from_fn(move || {
        while let (Some(x), Some(y)) = (a.get(i), b.get(j)) {
            match key(x).cmp(&key(y)) {
                std::cmp::Ordering::Less => i += 1,
                std::cmp::Ordering::Greater => j += 1,
                std::cmp::Ordering::Equal => {
                    i += 1;
                    j += 1;
                    return Some((x, y));
                }
            }
        }
        None
    })
}

/// What a language model said against the reasons of links, by the link's id ([`edge_id`]).
pub type Refusals = BTreeMap<String, Vec<Refusal>>;

/// The most a link counts that rests on a doubted reason: it reads weak.
const DOUBTED: f64 = 0.5;

/// What was said against the reason these two quotes give, when anything was.
fn against<'r>(refused: &'r [Refusal], channel: Channel, a: &str, b: &str) -> Option<&'r Refusal> {
    refused.iter().find(|r| {
        r.channel == channel
            && matches!(r.quotes.as_slice(), [x, y] if (x == a && y == b) || (x == b && y == a))
    })
}

/// Whether the reason was refused for sure: it counts no more.
fn set_aside(refused: &[Refusal], channel: Channel, a: &str, b: &str) -> bool {
    against(refused, channel, a, b).is_some_and(|r| r.sure)
}

/// A formula the app itself read and proved: a model's word may make it doubted, no more.
fn proven(e: &ProfileEquation) -> bool {
    e.from == EquationFrom::Formula && !e.enhanced && !e.edited && !e.confirmed
}

/// The reason an edge's kind rests on, as a model is asked about it: its channel, what is shared
/// and the quote of each paper. None for shared sources: they are counted, not read.
#[must_use]
pub fn judged(e: &Edge) -> Option<(Channel, String, [String; 2])> {
    let channel = match e.kind {
        EdgeKind::SameMethod
        | EdgeKind::SameMethodOtherNames
        | EdgeKind::SpecialCase
        | EdgeKind::CrossFieldAnalogy => Channel::Method,
        EdgeKind::SameEquation | EdgeKind::MethodAppliedToProblem => Channel::Equation,
        EdgeKind::Related => Channel::Meaning,
        EdgeKind::SameProblem | EdgeKind::SharedData | EdgeKind::SharedSource => return None,
    };
    let of = |side| e.evidence.iter().filter(move |x| x.side == side);
    // The equation's quotes come after those of a method.
    let (a, b) = if channel == Channel::Equation {
        (of(Side::A).next_back()?, of(Side::B).next_back()?)
    } else {
        (of(Side::A).next()?, of(Side::B).next()?)
    };
    let name = e
        .shared
        .iter()
        .find(|s| s.channel == channel)
        .map_or_else(String::new, |s| s.name.clone());
    Some((channel, name, [a.quote.clone(), b.quote.clone()]))
}

/// The best equation match of two papers (design §16.7): exact 1, reduction 0.8, family 0.6;
/// a named equation counts 0.8 of that (on each side).
fn equation<'a>(
    a: &Read<'a>,
    b: &Read<'a>,
    signatures: &Signatures,
    refused: &[Refusal],
) -> Option<EquationHit<'a>> {
    let mut best: Option<EquationHit<'a>> = None;
    for x in &a.equations {
        for y in &b.equations {
            let weighed = |match_score: f64| {
                let mut score = match_score;
                for e in [x.equation, y.equation] {
                    if e.from == EquationFrom::Named {
                        score *= 0.8;
                    }
                }
                score * x.central.min(y.central)
            };
            // Even as the same equation the two would not beat the best.
            if best.as_ref().is_some_and(|b| weighed(1.0) <= b.score)
                || !signatures.may_meet(x.signature, y.signature)
            {
                continue;
            }
            let (ex, ey) = (x.equation, y.equation);
            if set_aside(refused, Channel::Equation, &ex.quote, &ey.quote)
                && !(proven(ex) && proven(ey))
            {
                continue;
            }
            let Some((how, family)) =
                signature::meet(&signatures.all[x.signature], &signatures.all[y.signature])
            else {
                continue;
            };
            let mut score = weighed(match &how {
                How::Exact => 1.0,
                // Each special case taken makes the match weaker: through enough of them,
                // every elliptic equation meets Laplace's.
                How::Reduced { a: ra, b: rb } => match ra.len() + rb.len() {
                    0 | 1 => 0.8,
                    2 => 0.6,
                    _ => 0.4,
                },
                How::Family => 0.5,
            });
            if matches!(family, signature::Family::Unknown) {
                score *= 0.5;
            }
            if best.as_ref().is_none_or(|b| score > b.score) {
                best = Some(EquationHit {
                    score,
                    how,
                    family: crate::profile::family_name(family),
                    a: x.equation,
                    b: y.equation,
                });
            }
        }
    }
    best
}

/// How much an equation is the paper's own problem (design §16.7): named or given again,
/// in the method or the abstract; a paper that lists many equations (a benchmark of
/// several PDEs) holds each one less.
pub(crate) fn central(p: &Profile, e: &ProfileEquation) -> f64 {
    let role = match e.role {
        ParagraphRole::Method | ParagraphRole::Abstract => 1.0,
        ParagraphRole::Data | ParagraphRole::Results | ParagraphRole::Conclusion => 0.8,
        ParagraphRole::Introduction | ParagraphRole::Discussion | ParagraphRole::Other => 0.7,
        ParagraphRole::Background => 0.4,
    };
    let times = (f64::from(e.count.min(3)) / 3.0).max(0.34);
    let families: BTreeSet<&str> = p
        .equations
        .iter()
        .map(|x| x.family.as_str())
        .filter(|f| *f != "unknown")
        .collect();
    let many = if families.len() >= 4 { 0.6 } else { 1.0 };
    (role * times * many).min(1.0)
}

/// A paper's method nodes, each with its strongest mention ([`weight`]; design §20.2).
fn nodes_of<'a>(p: &'a Profile, reg: &Registry) -> BTreeMap<usize, &'a Mention> {
    let mut out: BTreeMap<usize, &'a Mention> = BTreeMap::new();
    for m in &p.mentions {
        if let Some(i) = reg.find(&m.name) {
            out.entry(i)
                .and_modify(|e| {
                    if weight(m) > weight(e) {
                        *e = m;
                    }
                })
                .or_insert(m);
        }
    }
    out
}

/// A shared (or related) node of two papers.
#[derive(Clone, Debug)]
struct MethodHit<'a> {
    /// 0–1.
    score: f64,
    /// The node in A, and in B (the same, or related).
    nodes: (usize, usize),
    /// How B's node stands to A's.
    relation: Relation,
    /// The mentions.
    a: &'a Mention,
    /// B's mention.
    b: &'a Mention,
    /// The sentence that relates the nodes, when they are two.
    stated: Option<&'a Stated>,
}

/// How much a mention is the paper's own method (method sections and repeated names count more).
fn weight(m: &Mention) -> f64 {
    let role = match m.role {
        ParagraphRole::Method | ParagraphRole::Abstract => 1.0,
        ParagraphRole::Data | ParagraphRole::Results | ParagraphRole::Conclusion => 0.8,
        ParagraphRole::Discussion | ParagraphRole::Other => 0.6,
        ParagraphRole::Introduction => 0.5,
        ParagraphRole::Background => 0.3,
    };
    // Said to be used in an introduction, it is used no less.
    let role = if m.usage == Usage::Used {
        f64::max(role, 0.8)
    } else {
        role
    };
    let times = (f64::from(m.count.min(10)) / 10.0).mul_add(0.5, 0.5);
    role * times
}

/// How much the method is the paper's own (design §20.2): its title names it, or else its
/// abstract does, or its method part names it eight times and more.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Own {
    No,
    Said,
    Titled,
}

/// Whether an abbreviation stands in a text in its own capitals, one or several of it. Its letters
/// alone are not enough: "les" and "des" are common words of a French abstract.
fn stands_as_written(text: &str, short: &str) -> bool {
    let one = short.strip_suffix('s').unwrap_or(short);
    !one.is_empty()
        && text.match_indices(one).any(|(at, _)| {
            let after = &text[at + one.len()..];
            let after = after.strip_prefix('s').unwrap_or(after);
            !text[..at].ends_with(char::is_alphanumeric)
                && !after.starts_with(char::is_alphanumeric)
        })
}

/// The words of a text for [`Own`]: every word singular on both sides ("physics" stays comparable
/// however it is cut).
fn flat(t: &str) -> String {
    let w: Vec<String> = names::words(t).iter().map(|w| names::singular(w)).collect();
    format!(" {} ", w.join(" "))
}

/// A paper's title and abstract, read once for all its methods.
struct Front<'a> {
    title: Option<(&'a str, String)>,
    abstracts: Vec<(&'a str, String)>,
}

impl<'a> Front<'a> {
    fn of(p: &'a Profile) -> Self {
        let read = |t: &'a str| (t, flat(t));
        Self {
            title: p.title.as_deref().map(read),
            abstracts: p
                .paragraphs
                .iter()
                .filter(|x| x.role == ParagraphRole::Abstract)
                .map(|x| read(&x.text))
                .collect(),
        }
    }

    /// See [`Own`].
    fn own(&self, m: &Mention) -> Own {
        if m.key.is_empty() {
            return Own::No;
        }
        let name = flat(&m.key);
        let says = |(text, flat): &(&str, String)| {
            flat.contains(&name)
                || m.short
                    .as_deref()
                    .is_some_and(|s| stands_as_written(text, s))
        };
        if self.title.as_ref().is_some_and(says) {
            Own::Titled
        } else if self.abstracts.iter().any(says)
            || (m.count >= 8 && m.role == ParagraphRole::Method)
        {
            Own::Said
        } else {
            Own::No
        }
    }

    /// How much a mention is the paper's own method: 2 for its title, 1 for its abstract or method
    /// part, plus its [`weight`].
    fn ownness(&self, m: &Mention) -> f64 {
        let level = match self.own(m) {
            Own::Titled => 2.0,
            Own::Said => 1.0,
            Own::No => 0.0,
        };
        level + weight(m)
    }
}

/// How much a method each paper calls its own still links them, by how much of the library uses
/// it (design §20.2): fully up to three papers in ten, down to 0.3 from half of them (with five
/// papers or more; fewer say nothing of how common it is).
fn common(d: usize, papers: usize) -> f64 {
    if papers < 5 {
        return 1.0;
    }
    #[allow(clippy::cast_precision_loss)] // paper counts
    let share = d as f64 / papers as f64;
    (1.0 - (share - 0.3) / 0.2 * 0.7).clamp(0.3, 1.0)
}

/// One method node of a paper.
struct Uses<'a> {
    node: usize,
    /// Its strongest mention.
    mention: &'a Mention,
    own: Own,
    weight: f64,
    /// How many papers of the library use it.
    df: usize,
    /// How rare it is among them (0.2–1).
    idf: f64,
    /// One word with no abbreviation.
    plain: bool,
}

/// How a paper's methods meet a node: which method, how it stands to the node, and the sentence
/// that says so.
type Meetings<'a> = Vec<(usize, Relation, Option<&'a Stated>)>;

/// What the channels need of a paper, worked out once for all its pairs.
struct Read<'a> {
    p: &'a Profile,
    /// Its equations that have a signature.
    equations: Vec<Signed<'a>>,
    /// Its method nodes, in the order of the nodes.
    methods: Vec<Uses<'a>>,
    /// Each node its methods meet (themselves too).
    meets: HashMap<usize, Meetings<'a>>,
    /// Nodes its method part names three times and more.
    busy: BTreeSet<usize>,
    /// See [`telling`].
    telling: Vec<usize>,
    /// The longest of its telling vectors (1 for a model that gives unit vectors).
    longest: f64,
    /// Its whole meaning ([`crate::map::meaning_vector`]).
    whole: Option<Vec<f64>>,
    /// Its terms another paper has too: number in the alphabet, times, IDF; sorted.
    terms: Vec<(usize, u32, f64)>,
    /// The keys of its references, sorted, each once, with how much sharing it says
    /// ([`source_weight`]).
    sources: Vec<(&'a str, f64)>,
}

/// The library as the channels read it.
struct Library<'a> {
    papers: Vec<Read<'a>>,
    signatures: Signatures,
    /// The terms two papers or more have, sorted.
    terms: Vec<&'a str>,
    /// The highest IDF of a term.
    rarest: f64,
}

impl<'a> Library<'a> {
    fn read(profiles: &'a [Profile], reg: &'a Registry) -> Self {
        let mut nodes: Vec<BTreeMap<usize, &Mention>> =
            profiles.iter().map(|p| nodes_of(p, reg)).collect();
        // What tells no method apart joins no papers, whatever else it is counted for.
        let parts = parts_of_papers(profiles);
        for of in &mut nodes {
            of.retain(|i, m| {
                tells(reg, *i, &m.name) && (!parts.contains(m.key.as_str()) || known(reg, *i))
            });
        }
        let mut df: HashMap<usize, usize> = HashMap::new();
        for i in nodes.iter().flat_map(BTreeMap::keys) {
            *df.entry(*i).or_insert(0) += 1;
        }
        let cited = citing(profiles);
        let idf = term_idf(profiles);
        let mut terms: Vec<&str> = idf.keys().copied().collect();
        terms.sort_unstable();
        let mut signatures = Signatures::default();
        let papers = profiles
            .iter()
            .zip(nodes)
            .map(|(p, nodes)| {
                let front = Front::of(p);
                let methods = nodes
                    .into_iter()
                    .map(|(node, m)| {
                        let df = df.get(&node).copied().unwrap_or(1).max(1);
                        Uses {
                            node,
                            mention: m,
                            own: front.own(m),
                            weight: weight(m),
                            df,
                            idf: node_idf(df, profiles.len()),
                            plain: !m.key.contains(' ') && m.short.is_none(),
                        }
                    })
                    .collect::<Vec<_>>();
                let telling = telling(p);
                let mut its_terms: Vec<(usize, u32, f64)> = p
                    .terms
                    .iter()
                    .filter_map(|(t, n)| {
                        let w = *idf.get(t.as_str())?;
                        Some((terms.binary_search(&t.as_str()).ok()?, *n, w))
                    })
                    .filter(|(_, _, w)| *w > 0.0)
                    .collect();
                its_terms.sort_unstable_by_key(|x| x.0);
                let mut sources: Vec<&str> = p.sources.iter().map(|s| s.key.as_str()).collect();
                sources.sort_unstable();
                sources.dedup();
                let sources = sources
                    .into_iter()
                    .map(|k| {
                        let cited = cited.get(k).copied().unwrap_or(1);
                        (k, source_weight(cited, profiles.len()))
                    })
                    .collect();
                Read {
                    p,
                    equations: p
                        .equations
                        .iter()
                        .filter_map(|e| {
                            Some(Signed {
                                equation: e,
                                signature: signatures.of(&e.latex)?,
                                central: central(p, e),
                            })
                        })
                        .collect(),
                    meets: meets(&methods, reg),
                    methods,
                    busy: p
                        .mentions
                        .iter()
                        .filter(|m| m.role == ParagraphRole::Method && m.count >= 3)
                        .filter(|m| m.usage != Usage::Mentioned)
                        .filter_map(|m| reg.find(&m.name))
                        .collect(),
                    longest: telling
                        .iter()
                        .map(|&i| dot(&p.vectors[i], &p.vectors[i]).sqrt())
                        .fold(0.0, f64::max),
                    whole: crate::map::mean_of(p, &telling),
                    telling,
                    terms: its_terms,
                    sources,
                }
            })
            .collect();
        Self {
            papers,
            signatures,
            terms,
            rarest: idf.values().copied().fold(0.0_f64, f64::max).max(1e-9),
        }
    }
}

/// Names three papers or more, and a fifth of them all, give one of their sections: "search
/// strategy", "study area".
fn parts_of_papers(profiles: &[Profile]) -> BTreeSet<String> {
    let mut of: BTreeMap<String, usize> = BTreeMap::new();
    for p in profiles {
        let sections: BTreeSet<String> = p
            .paragraphs
            .iter()
            .flat_map(|x| x.section.split(" · "))
            .map(|s| names::key(s.trim_start_matches(|c: char| !c.is_alphabetic())))
            .collect();
        for s in sections {
            *of.entry(s).or_default() += 1;
        }
    }
    of.into_iter()
        .filter(|(k, n)| *n >= 3 && *n * 5 >= profiles.len() && k.contains(' '))
        .map(|(k, _)| k)
        .collect()
}

/// Whether a node is known to be a method by more than its shape: a pack or the names known
/// without one hold it, or a paper gives it an abbreviation.
fn known(reg: &Registry, node: usize) -> bool {
    let n = reg.node(node);
    n.page.is_some()
        || !n.shorts.is_empty()
        || n.names
            .iter()
            .any(|x| x.seen_in.as_deref() == Some(crate::seed::SEEN_IN))
}

/// Whether a name joins papers and is told: [`telling_method`], or a known method whose name only
/// begins like none ("large eddy simulation", "small-angle scattering").
fn tells(reg: &Registry, node: usize, name: &str) -> bool {
    telling_method(name) || (known(reg, node) && !crate::map::generic(name))
}

/// How rare a node is that `d` of the papers use.
fn node_idf(d: usize, papers: usize) -> f64 {
    #[allow(clippy::cast_precision_loss)] // paper counts
    let x = ((papers.max(2) as f64) / d as f64).ln() / (papers.max(2) as f64).ln();
    x.clamp(0.2, 1.0)
}

/// See [`Read::meets`]; the strongest relation two nodes have ([`Registry::between`]).
fn meets<'a>(methods: &[Uses<'a>], reg: &'a Registry) -> HashMap<usize, Meetings<'a>> {
    let mut out: HashMap<usize, Vec<_>> = HashMap::new();
    for (at, u) in methods.iter().enumerate() {
        let mut near: BTreeMap<usize, &Stated> = BTreeMap::new();
        for (other, r) in reg.related(u.node) {
            near.entry(other)
                .and_modify(|x| {
                    if strength(r.relation) < strength(x.relation) {
                        *x = r;
                    }
                })
                .or_insert(r);
        }
        near.remove(&u.node);
        out.entry(u.node)
            .or_default()
            .push((at, Relation::Equivalent, None));
        for (other, r) in near {
            out.entry(other)
                .or_default()
                .push((at, r.relation, Some(r)));
        }
    }
    out
}

/// The method channel (design §16.7): shared nodes (or related ones), weighted by how rare the
/// node is among the papers and how much each paper uses it; in no order.
fn hits<'a>(
    a: &Read<'a>,
    b: &Read<'a>,
    papers: usize,
    refused: &[Refusal],
) -> impl Iterator<Item = MethodHit<'a>> {
    let all = b.methods.iter().flat_map(move |y| {
        let met = a.meets.get(&y.node).map_or(&[][..], Vec::as_slice);
        met.iter().map(move |&(x, relation, stated)| {
            let x = &a.methods[x];
            MethodHit {
                score: method_score(x, y, relation, papers),
                nodes: (x.node, y.node),
                relation,
                a: x.mention,
                b: y.mention,
                stated,
            }
        })
    });
    // What one of them only names, they do not share.
    let all = all.filter(|h| h.a.usage != Usage::Mentioned && h.b.usage != Usage::Mentioned);
    all.filter(|h| !set_aside(refused, Channel::Method, &h.a.quote, &h.b.quote))
}

fn method_score(x: &Uses<'_>, y: &Uses<'_>, relation: Relation, papers: usize) -> f64 {
    let rel = match relation {
        Relation::Equivalent => 1.0,
        Relation::SpecialCaseOf | Relation::GeneralisationOf => 0.8,
        Relation::VariantOf => 0.7,
        Relation::SameFamily => 0.4,
    };
    // A method that is each paper's own (in its title, or named again and again) joins
    // them however common it is in the library; otherwise rare methods count more.
    // Both titles name it: it joins them however common it is. Said in both abstracts
    // (or again and again): it joins them by how rare it is in the library.
    let mut score = if x.own == Own::Titled && y.own == Own::Titled {
        rel * 0.75
    } else if x.own != Own::No && y.own != Own::No {
        rel * 0.75 * common(x.df.max(y.df), papers)
    } else {
        rel * x.idf.min(y.idf) * x.weight.min(y.weight)
    };
    // One word with no abbreviation ("combustion", "regression") is more often a topic
    // than a method: it counts half.
    if x.plain && y.plain {
        score *= 0.5;
    }
    if unsure(x.mention, y.mention) {
        score *= UNSURE;
    }
    score
}

/// How much less a method counts when the words of one paper do not tell whether it uses it.
const UNSURE: f64 = 0.6;

/// Whether the words of one of the two do not tell that it uses the method.
fn unsure(x: &Mention, y: &Mention) -> bool {
    x.usage != Usage::Used || y.usage != Usage::Used
}

/// The [`hits`], the strongest first; among equals the earlier nodes.
fn methods<'a>(
    a: &Read<'a>,
    b: &Read<'a>,
    papers: usize,
    refused: &[Refusal],
) -> Vec<MethodHit<'a>> {
    let mut hits: Vec<_> = hits(a, b, papers, refused).collect();
    hits.sort_by(|x, y| {
        y.score
            .total_cmp(&x.score)
            .then_with(|| x.nodes.cmp(&y.nodes))
    });
    hits
}

/// How an equation reads on one side of a link: the name the paper gives it, else the
/// equation as written (cut to a line).
fn equation_as_written(e: &ProfileEquation) -> String {
    if e.from == EquationFrom::Named
        && let Some((name, _)) = crate::profile::named_in(&e.quote)
            .into_iter()
            .find(|(_, latex)| *latex == e.latex)
    {
        return crate::profile::shown_name(name);
    }
    let text = ep_text::squash(&e.latex);
    if text.chars().count() > 90 {
        format!("{}…", ep_text::head(&text, 89))
    } else {
        text
    }
}

/// At most this many shared methods and this many shared terms are told on one edge.
const MOST_SHARED: usize = 6;

/// What two papers share (design §19.1): the equation they meet in, their shared methods, a
/// citation or shared references, the rare terms of both texts, and their closest sections.
/// Equations and methods come first, the strongest first.
#[allow(clippy::too_many_arguments)] // one edge's channels, each computed by the caller
#[allow(clippy::too_many_lines)] // one list, channel by channel
fn shared_of(
    a: &Profile,
    b: &Profile,
    reg: &Registry,
    eq: Option<&EquationHit<'_>>,
    hits: &[MethodHit<'_>],
    terms: &[(f64, String)],
    src: &(f64, Vec<&str>, bool),
    close: Option<(f64, usize, usize)>,
) -> Vec<Shared> {
    let round = |x: f64| (x * 1000.0).round() / 1000.0;
    let blank = |channel, name: String, score: f64| Shared {
        channel,
        name,
        a: None,
        b: None,
        relation: None,
        steps: Vec::new(),
        unsure: false,
        cites: false,
        count: 0,
        score: round(score),
        enhanced: false,
        edited: false,
        confirmed: false,
    };
    let mut out = Vec::new();
    // Two forms that meet only after two special cases are told only when the papers dwell on
    // them.
    let far = |e: &&EquationHit<'_>| match &e.how {
        How::Reduced { a, b } => a.len() + b.len() >= 2,
        _ => false,
    };
    if let Some(e) = eq.filter(|e| e.score >= if far(e) { 0.32 } else { 0.25 }) {
        let (relation, steps) = match &e.how {
            How::Exact => (None, Vec::new()),
            How::Reduced { a: ra, b: rb } => {
                let mut steps: Vec<String> = Vec::new();
                for r in ra.iter().chain(rb) {
                    let w = r.words().to_owned();
                    if !steps.contains(&w) {
                        steps.push(w);
                    }
                }
                // How A's equation stands to B's: the one that must be reduced is the general one.
                let rel = match (ra.is_empty(), rb.is_empty()) {
                    (false, true) => Relation::GeneralisationOf,
                    (true, false) => Relation::SpecialCaseOf,
                    _ => Relation::VariantOf,
                };
                (Some(rel), steps)
            }
            How::Family => (Some(Relation::SameFamily), Vec::new()),
        };
        let name = crate::profile::equation_title(e.family);
        // A paper that only names the equation by its usual name adds nothing to say.
        let said = |x: &ProfileEquation| {
            Some(equation_as_written(x)).filter(|w| names::key(w) != names::key(&name))
        };
        out.push(Shared {
            a: said(e.a),
            b: said(e.b),
            relation,
            steps,
            enhanced: e.a.enhanced || e.b.enhanced,
            edited: e.a.edited || e.b.edited,
            confirmed: e.a.confirmed || e.b.confirmed,
            ..blank(Channel::Equation, name, e.score)
        });
    }
    let mut seen = BTreeSet::new();
    for h in hits.iter().filter(|h| h.score >= 0.12) {
        if seen.len() >= MOST_SHARED {
            break;
        }
        let node = reg.node(h.nodes.0);
        let two = h.nodes.0 != h.nodes.1;
        let name = shown(&node.name);
        if !tells(reg, h.nodes.0, &name)
            || (two && !tells(reg, h.nodes.1, &h.b.name))
            || !seen.insert(names::key(&name))
        {
            continue;
        }
        // Each paper's own name is told when the two differ, or differ from the node's.
        let differ = two
            || h.a.key != h.b.key
            || names::key(&h.a.name) != names::key(&name)
            || names::key(&h.b.name) != names::key(&name);
        out.push(Shared {
            a: differ.then(|| shown(&h.a.name)),
            b: differ.then(|| shown(&h.b.name)),
            relation: two.then_some(h.relation),
            unsure: unsure(h.a, h.b),
            ..blank(Channel::Method, name, h.score)
        });
    }
    // Equations and methods together, the strongest first.
    out.sort_by(|x, y| y.score.total_cmp(&x.score));
    let (s, both, cites) = src;
    if *s > 0.0 {
        out.push(Shared {
            cites: *cites,
            count: u32::try_from(both.len()).unwrap_or(u32::MAX),
            ..blank(Channel::Sources, String::new(), *s)
        });
    }
    // Terms a method or equation already told are not told again; phrases before single words.
    // Nor is a piece of a method either paper names ("eddy simulation" of "large eddy
    // simulation"): the method is the thing, told or not.
    let told: Vec<String> = out
        .iter()
        .map(|x| names::key(&x.name))
        .chain(a.mentions.iter().chain(&b.mentions).map(|m| m.key.clone()))
        .filter(|k| !k.is_empty())
        .collect();
    let mut words: Vec<&(f64, String)> = terms
        .iter()
        .filter(|(_, t)| {
            !told
                .iter()
                .any(|k| piece_of(t, k) || t.contains(k.as_str()))
        })
        .collect();
    words.sort_by(|x, y| {
        y.1.contains(' ')
            .cmp(&x.1.contains(' '))
            .then_with(|| y.0.total_cmp(&x.0))
            .then_with(|| x.1.cmp(&y.1))
    });
    for (w, t) in words.into_iter().take(4) {
        out.push(blank(Channel::Words, t.clone(), *w));
    }
    if let Some((c, x, y)) = close {
        out.push(Shared {
            a: Some(a.paragraphs[x].section.clone()).filter(|s| !s.is_empty()),
            b: Some(b.paragraphs[y].section.clone()).filter(|s| !s.is_empty()),
            ..blank(Channel::Meaning, String::new(), c)
        });
    }
    out
}

/// Cosine of two unit vectors.
fn dot(a: &[f32], b: &[f32]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(x, y)| f64::from(*x) * f64::from(*y))
        .sum()
}

/// The same, quick and nearly right: in lanes the processor adds side by side.
fn quick_dot(a: &[f32], b: &[f32]) -> f32 {
    const LANES: usize = 16;
    let n = a.len().min(b.len());
    let (a, b) = (a[..n].as_chunks::<LANES>(), b[..n].as_chunks::<LANES>());
    let mut sums = [0.0_f32; LANES];
    for (x, y) in a.0.iter().zip(b.0) {
        for ((s, u), v) in sums.iter_mut().zip(x).zip(y) {
            *s += u * v;
        }
    }
    let rest: f32 = a.1.iter().zip(b.1).map(|(u, v)| u * v).sum();
    sums.iter().sum::<f32>() + rest
}

#[cfg(test)]
thread_local! {
    /// How often [`telling`] was worked out.
    static CHOSEN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Paragraphs that speak for a paper by meaning: its abstract and method paragraphs (the first
/// eight paragraphs when it has neither).
pub(crate) fn telling(p: &Profile) -> Vec<usize> {
    #[cfg(test)]
    CHOSEN.with(|c| c.set(c.get() + 1));
    let v: Vec<usize> = p
        .paragraphs
        .iter()
        .enumerate()
        .filter(|(i, x)| {
            // A paragraph the model would not embed has an empty vector (design §20.5).
            p.vectors.get(*i).is_some_and(|v| !v.is_empty())
                && !mostly_numbers(&x.text)
                && matches!(
                    x.role,
                    ParagraphRole::Abstract | ParagraphRole::Method | ParagraphRole::Introduction
                )
        })
        .map(|(i, _)| i)
        .take(40)
        .collect();
    if v.is_empty() {
        (0..p.vectors.len())
            .filter(|&i| {
                !p.vectors[i].is_empty()
                    && p.paragraphs.get(i).is_none_or(|x| !mostly_numbers(&x.text))
            })
            .take(8)
            .collect()
    } else {
        v
    }
}

/// A paragraph that is mostly numbers (a plot's axes, a table read as text) tells nothing of
/// what a paper is about (design §20.8): a fifth of its words or more are numbers.
#[must_use]
pub fn mostly_numbers(text: &str) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    let numbers = words
        .iter()
        .filter(|w| {
            let w = w.trim_matches(|c: char| !c.is_alphanumeric());
            !w.is_empty()
                && w.chars()
                    .all(|c| c.is_ascii_digit() || c == '.' || c == ',')
        })
        .count();
    words.len() >= 8 && numbers * 5 >= words.len()
}

/// How far [`quick_dot`] may be from [`dot`] for unit vectors, with much room.
const QUICK_IS_OFF: f64 = 1e-4;

/// The meaning channel: the highest cosine between the telling paragraphs, and the two.
fn meaning(a: &Read<'_>, b: &Read<'_>) -> Option<(f64, usize, usize)> {
    if !comparable(a.p, b.p) {
        return None;
    }
    // Every pair quickly; then exactly those that may be the best.
    let mut quick: Vec<f32> = Vec::with_capacity(a.telling.len() * b.telling.len());
    for &i in &a.telling {
        for &j in &b.telling {
            quick.push(quick_dot(&a.p.vectors[i], &b.p.vectors[j]));
        }
    }
    let most = quick.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let least = f64::from(most) - QUICK_IS_OFF * (a.longest * b.longest).max(1.0);
    let mut best: Option<(f64, usize, usize)> = None;
    let mut at = quick.iter();
    for &i in &a.telling {
        for &j in &b.telling {
            if at.next().is_some_and(|q| f64::from(*q) < least) {
                continue;
            }
            let c = dot(&a.p.vectors[i], &b.p.vectors[j]);
            if best.is_none_or(|(s, _, _)| c > s) {
                best = Some((c, i, j));
            }
        }
    }
    best
}

/// The words channel: shared rare terms by IDF (0–1).
fn words(a: &Read<'_>, b: &Read<'_>, rarest: f64) -> f64 {
    let mut shared: Vec<f64> = meet_in_order(&a.terms, &b.terms, |t| t.0)
        .map(|(x, _)| x.2)
        .collect();
    shared.sort_unstable_by(|x, y| y.total_cmp(x));
    let top: f64 = shared.iter().take(10).sum();
    (top / (10.0 * rarest)).min(1.0)
}

/// Words that make a phrase say nothing about what a paper is about: sizes and orders, and
/// what journals and publishers are called (a reference list read as text gives "fluid mech").
const NOT_TELLING: &[&str] = &[
    "entire",
    "higher",
    "lower",
    "larger",
    "smaller",
    "largest",
    "smallest",
    "various",
    "different",
    "several",
    "previous",
    "present",
    "following",
    "recent",
    "general",
    "main",
    "total",
    "given",
    "first",
    "second",
    "third",
    "last",
    "next",
    "same",
    "other",
    "many",
    "most",
    "more",
    "less",
    "good",
    "better",
    "best",
    "well",
    "large",
    "small",
    "high",
    "wide",
    "simplified",
    "proposed",
    "novel",
    "typical",
    "certain",
    "whole",
    "full",
    "above",
    "below",
    "journal",
    "mech",
    "phys",
    "math",
    "appl",
    "comput",
    "numer",
    "anal",
    "proc",
    "conf",
    "trans",
    "lett",
    "siam",
    "ieee",
    "aiaa",
    "arxiv",
    "preprint",
    "press",
    "springer",
    "elsevier",
    "wiley",
    "university",
    "vol",
    "volume",
    "page",
    "figure",
    "table",
    "section",
    "equation",
    "chapter",
    "appendix",
];

/// Is a term of two words or more that names something: no word of [`NOT_TELLING`], no stop
/// word, every word of four letters or more.
fn telling_phrase(t: &str) -> bool {
    let words: Vec<&str> = t.split(' ').collect();
    words.len() >= 2
        && !PLAIN_PHRASES.iter().any(|p| piece_of(p, t))
        && words
            .iter()
            .all(|w| w.len() >= 4 && !names::is_stop(w) && !NOT_TELLING.contains(w))
}

/// Phrases every paper of a field writes: they tell nothing of what two papers share.
const PLAIN_PHRASES: &[&str] = &[
    "partial differential",
    "differential equation",
    "numerical simulation",
    "numerical experiment",
    "numerical result",
    "numerical method",
    "numerical solution",
    "approximate solution",
    "exact solution",
    "change sign",
    "mean square",
    "future work",
    "state art",
    "wide range",
    "good agreement",
    "previous work",
    "test case",
    "even though",
    "right hand",
    "hand side",
    "accurate solution",
    "computational cost",
    "ground truth",
    "loss function",
    "training data",
];

/// Is `term` a run of the words of `name`, a word read as the same when one begins the other
/// ("physic informed" in "physics informed neural network")?
fn piece_of(term: &str, name: &str) -> bool {
    let t: Vec<&str> = term.split(' ').collect();
    let n: Vec<&str> = name.split(' ').collect();
    if t.is_empty() || t.len() > n.len() {
        return false;
    }
    let same = |x: &str, y: &str| {
        x == y || (x.len().min(y.len()) >= 4 && (x.starts_with(y) || y.starts_with(x)))
    };
    (0..=n.len() - t.len()).any(|at| t.iter().zip(&n[at..]).all(|(x, y)| same(x, y)))
}

/// A method name worth telling: not generic, and its first word is not one of
/// [`NOT_TELLING`] ("simplified model" is no method's name).
fn telling_method(name: &str) -> bool {
    let words = names::words(name);
    !crate::map::generic(name)
        && words
            .first()
            .is_some_and(|w| !NOT_TELLING.contains(&w.as_str()))
}

/// A name without a leading article, as it is shown.
fn shown(name: &str) -> String {
    // A soft hyphen of the print is no part of a name.
    let n = crate::map::readable(name).replace('\u{ad}', "");
    for article in ["a ", "an ", "the ", "A ", "An ", "The "] {
        if let Some(rest) = n.strip_prefix(article) {
            return rest.to_owned();
        }
    }
    n
}

/// The rare terms two papers share, each with its weight (0–1 of the rarest term's), the
/// rarest first; at most twelve. Words every second paper uses say nothing and are left out.
fn shared_terms(a: &Read<'_>, b: &Read<'_>, library: &Library<'_>) -> Vec<(f64, String)> {
    let mut v: Vec<(f64, String)> = meet_in_order(&a.terms, &b.terms, |t| t.0)
        .filter_map(|(x, y)| {
            let t = library.terms[x.0];
            let w = x.2 / library.rarest;
            // Named once in passing on one side is not what the two are about; a single
            // word ("largest", "derived") is rarely a concept, so only phrases are told.
            (w >= 0.5 && x.1.min(y.1) >= 2 && telling_phrase(t)).then(|| (w, t.to_owned()))
        })
        .collect();
    v.sort_by(|x, y| y.0.total_cmp(&x.0).then_with(|| x.1.cmp(&y.1)));
    v.truncate(12);
    v
}

/// IDF of every term over the papers (terms in one paper only count nothing: they meet no one).
fn term_idf(profiles: &[Profile]) -> HashMap<&str, f64> {
    let mut df: HashMap<&str, usize> = HashMap::new();
    for p in profiles {
        for (t, _) in &p.terms {
            *df.entry(t.as_str()).or_insert(0) += 1;
        }
    }
    #[allow(clippy::cast_precision_loss)] // paper counts
    let n = profiles.len().max(2) as f64;
    df.into_iter()
        .filter(|(_, d)| *d >= 2)
        .map(|(t, d)| {
            #[allow(clippy::cast_precision_loss)]
            let x = (n / d as f64).ln();
            (t, x)
        })
        .collect()
}

/// How many of the papers cite each reference.
fn citing(profiles: &[Profile]) -> HashMap<&str, usize> {
    let mut cited = HashMap::new();
    for p in profiles {
        let keys: BTreeSet<&str> = p.sources.iter().map(|s| s.key.as_str()).collect();
        for k in keys {
            *cited.entry(k).or_insert(0) += 1;
        }
    }
    cited
}

/// How much it says that two papers share a reference which `cited` of the library's papers cite:
/// 1 for one that few do, down to nothing for the standard work all of them cite. A library of a
/// few papers cannot tell the two apart.
fn source_weight(cited: usize, papers: usize) -> f64 {
    if papers < 8 {
        return 1.0;
    }
    #[allow(clippy::cast_precision_loss)] // paper counts
    let (cited, papers) = (cited as f64, papers as f64);
    let few = (papers / 20.0).max(3.0);
    ((papers / cited).ln() / (papers / few).ln()).clamp(0.0, 1.0)
}

/// The sources channel: how much the shared references say, their keys, the most telling first,
/// and whether one cites the other.
fn sources<'a>(a: &Read<'a>, b: &Read<'a>) -> (f64, Vec<&'a str>, bool) {
    let mut shared: Vec<(&str, f64)> = meet_in_order(&a.sources, &b.sources, |s| s.0)
        .map(|(s, _)| *s)
        .collect();
    shared.sort_by(|x, y| y.1.total_cmp(&x.1).then_with(|| x.0.cmp(y.0)));
    let lists = |x: &Read<'_>, y: &Read<'_>| {
        let has = |k: &String| y.sources.binary_search_by(|s| s.0.cmp(k.as_str())).is_ok();
        x.p.own_keys.iter().any(has)
    };
    let cites = lists(a, b) || lists(b, a);
    let s = (shared.iter().map(|x| x.1).sum::<f64>() / 5.0)
        .min(1.0)
        .max(if cites { 0.8 } else { 0.0 });
    (s, shared.into_iter().map(|x| x.0).collect(), cites)
}

/// All channels of one pair.
#[derive(Clone, Debug, Default)]
struct Pair {
    equation: f64,
    method: f64,
    meaning: f64,
    words: f64,
    sources: f64,
    /// The closest paragraphs, and how close.
    close: Option<(f64, usize, usize)>,
    /// What a model said against their reasons.
    refused: Vec<Refusal>,
}

/// Mean and spread of a paper's scores in one channel, for z-scores.
struct Spread {
    mean: f64,
    sd: f64,
}

impl Spread {
    /// `None` when they are too few or all alike.
    fn of(all: impl ExactSizeIterator<Item = f64> + Clone) -> Option<Self> {
        if all.len() < 3 {
            return None;
        }
        #[allow(clippy::cast_precision_loss)] // candidate counts
        let n = all.len() as f64;
        let mean = all.clone().sum::<f64>() / n;
        let sd = (all.map(|v| (v - mean).powi(2)).sum::<f64>() / n).sqrt();
        (sd >= 1e-9).then_some(Self { mean, sd })
    }

    fn z(&self, x: f64) -> f64 {
        (x - self.mean) / self.sd
    }
}

/// What was said against these two papers' reasons, as far as both still hold the words it was
/// said about.
fn still_refused(a: &Profile, b: &Profile, refused: &Refusals) -> Vec<Refusal> {
    let holds = |p: &Profile, q: &String| {
        p.mentions.iter().any(|m| m.quote == *q)
            || p.equations.iter().any(|e| e.quote == *q)
            || p.paragraphs.iter().any(|x| x.text == *q)
    };
    // Most libraries have none.
    let said = if refused.is_empty() {
        None
    } else {
        refused.get(&edge_id(a.paper, b.paper))
    };
    said.into_iter()
        .flatten()
        .filter(|r| match r.quotes.as_slice() {
            [x, y] => (holds(a, x) && holds(b, y)) || (holds(a, y) && holds(b, x)),
            _ => false,
        })
        .cloned()
        .collect()
}

/// [`edges_but`] with nothing said against any.
#[must_use]
pub fn edges(profiles: &[Profile], reg: &Registry) -> Vec<Edge> {
    edges_but(profiles, reg, &Refusals::new())
}

/// Edges between the papers (design §16.7): every channel, fused, typed, with evidence, but for
/// the reasons a model refused.
#[must_use]
#[allow(clippy::too_many_lines)] // one pass that builds the edge and its evidence together
pub fn edges_but(profiles: &[Profile], reg: &Registry, refused: &Refusals) -> Vec<Edge> {
    let n = profiles.len();
    let library = Library::read(profiles, reg);
    let papers = &library.papers;
    // The pairs in a row: (0,1), (0,2) … (1,2) …
    let at = |i: usize, j: usize| {
        let (i, j) = (i.min(j), i.max(j));
        i * (2 * n - i - 1) / 2 + j - i - 1
    };
    let mut pairs: Vec<Pair> = Vec::with_capacity(n * n.saturating_sub(1) / 2);
    for (i, a) in papers.iter().enumerate() {
        for b in &papers[i + 1..] {
            let close = meaning(a, b);
            let said = still_refused(a.p, b.p, refused);
            pairs.push(Pair {
                equation: equation(a, b, &library.signatures, &said).map_or(0.0, |h| h.score),
                method: hits(a, b, n, &said)
                    .map(|h| h.score)
                    .max_by(f64::total_cmp)
                    .unwrap_or(0.0),
                meaning: close.map_or(0.0, |best| {
                    // The best pair of paragraphs and the whole papers, half each: one pair of
                    // results paragraphs ("Table 3 shows…") is no likeness of two papers
                    // (design §20.8).
                    match (&a.whole, &b.whole) {
                        (Some(wa), Some(wb)) => f64::midpoint(
                            best.0,
                            wa.iter().zip(wb).map(|(u, v)| u * v).sum::<f64>(),
                        ),
                        _ => best.0,
                    }
                }),
                words: words(a, b, library.rarest),
                sources: sources(a, b).0,
                close,
                refused: said,
            });
        }
    }
    // Meaning as a rank: each paper's top-k by meaning (mutual).
    let mut top: Vec<BTreeSet<usize>> = Vec::with_capacity(n);
    let mut zm: Vec<f64> = vec![f64::NEG_INFINITY; pairs.len()];
    for i in 0..n {
        let mut others: Vec<(f64, usize)> = (0..n)
            .filter(|&j| j != i)
            .map(|j| (pairs[at(i, j)].meaning, j))
            .collect();
        let spread = Spread::of(others.iter().map(|x| x.0));
        for (m, j) in &others {
            let e = &mut zm[at(i, *j)];
            *e = e.max(spread.as_ref().map_or(0.0, |s| s.z(*m)));
        }
        others.sort_by(|x, y| y.0.total_cmp(&x.0).then_with(|| x.1.cmp(&y.1)));
        top.push(
            others
                .iter()
                .filter(|x| x.0 > 0.0)
                .take(TOP_K)
                .map(|x| x.1)
                .collect(),
        );
    }
    let mut out = Vec::new();
    for i in 0..n {
        for j in i + 1..n {
            let (a, b) = (&profiles[i], &profiles[j]);
            let (ra, rb) = (&papers[i], &papers[j]);
            let p = &pairs[at(i, j)];
            let mutual = top[i].contains(&j) && top[j].contains(&i);
            let zmean = zm[at(i, j)];
            let said = p.refused.as_slice();
            let unlike = p.close.is_some_and(|(_, of_a, of_b)| {
                let (one, other) = (&a.paragraphs[of_a].text, &b.paragraphs[of_b].text);
                set_aside(said, Channel::Meaning, one, other)
            });
            let strong_meaning = mutual && zmean >= 1.0 && !unlike;
            let strong = p.equation >= 0.4 || p.method >= 0.3 || p.sources >= 0.4;
            if !strong && !strong_meaning {
                continue;
            }
            let mut channels = Vec::new();
            for (c, sc) in [
                (Channel::Equation, p.equation),
                (Channel::Method, p.method),
                (Channel::Meaning, p.meaning),
                (Channel::Words, p.words),
                (Channel::Sources, p.sources),
            ] {
                if sc > 0.0 {
                    channels.push(ChannelScore {
                        channel: c,
                        score: (sc * 1000.0).round() / 1000.0,
                    });
                }
            }
            let mut evidence = Vec::new();
            let quote = |side, paper: &Profile, page, q: &str| Evidence {
                side,
                source: EvidenceSource::Paper,
                paper: Some(paper.paper),
                page: Some(page),
                quote: q.to_owned(),
                enhanced: false,
                edited: false,
                confirmed: false,
            };
            let formula = |side, paper: &Profile, e: &ProfileEquation| Evidence {
                enhanced: e.enhanced,
                edited: e.edited,
                confirmed: e.confirmed,
                ..quote(side, paper, e.page, &e.quote)
            };
            let eq_any = equation(ra, rb, &library.signatures, said);
            let eq = eq_any.clone().filter(|h| h.score >= 0.4);
            let hits = methods(ra, rb, n, said);
            let me = hits.first().cloned().filter(|h| h.score >= 0.3);
            // The same equation says more than a method both only name: it decides the kind
            // when it is clearly the stronger of the two.
            let me = me.filter(|m| eq.as_ref().is_none_or(|e| e.score < m.score + 0.15));
            let kind = if let Some(m) = &me {
                evidence.push(quote(Side::A, a, m.a.page, &m.a.quote));
                evidence.push(quote(Side::B, b, m.b.page, &m.b.quote));
                if let Some(s) = m.stated {
                    evidence.push(Evidence {
                        side: Side::Node,
                        source: if s.seen_in == crate::seed::SEEN_IN {
                            EvidenceSource::Known
                        } else {
                            EvidenceSource::Pack
                        },
                        paper: None,
                        page: None,
                        quote: s.quote.clone(),
                        enhanced: false,
                        edited: false,
                        confirmed: false,
                    });
                }
                match m.relation {
                    Relation::Equivalent if one_name(&m.a.key, &m.b.key) => EdgeKind::SameMethod,
                    Relation::Equivalent => EdgeKind::SameMethodOtherNames,
                    Relation::SpecialCaseOf | Relation::GeneralisationOf => EdgeKind::SpecialCase,
                    Relation::VariantOf | Relation::SameFamily => {
                        if eq.is_some() {
                            EdgeKind::SameEquation
                        } else if fields_differ(reg, m.nodes) {
                            EdgeKind::CrossFieldAnalogy
                        } else {
                            EdgeKind::SameMethod
                        }
                    }
                }
            } else if let Some(e) = &eq {
                evidence.push(formula(Side::A, a, e.a));
                evidence.push(formula(Side::B, b, e.b));
                EdgeKind::SameEquation
            } else if p.sources >= 0.4 {
                let (_, shared, _) = sources(ra, rb);
                if let Some(k) = shared.first() {
                    evidence.push(Evidence {
                        side: Side::Node,
                        source: EvidenceSource::Source,
                        paper: None,
                        page: None,
                        quote: (*k).to_owned(),
                        enhanced: false,
                        edited: false,
                        confirmed: false,
                    });
                }
                EdgeKind::SharedSource
            } else {
                if let Some((_, x, y)) = p.close {
                    evidence.push(quote(
                        Side::A,
                        a,
                        a.paragraphs[x].pages[0],
                        &a.paragraphs[x].text,
                    ));
                    evidence.push(quote(
                        Side::B,
                        b,
                        b.paragraphs[y].pages[0],
                        &b.paragraphs[y].text,
                    ));
                }
                EdgeKind::Related
            };
            // A method paper and a paper whose equation that method solves (design §10.3).
            let kind = if kind == EdgeKind::SameEquation && applied(ra, rb) {
                EdgeKind::MethodAppliedToProblem
            } else {
                kind
            };
            if let Some(e) = &eq
                && me.is_some()
            {
                evidence.push(formula(Side::A, a, e.a));
                evidence.push(formula(Side::B, b, e.b));
            }
            let meaning_part = if strong_meaning {
                (zmean / 3.0).min(0.4)
            } else {
                0.0
            };
            let taken = |equation: f64, method: f64| {
                together(&[
                    (equation, 0.95),
                    (method, 0.9),
                    (p.sources, 0.75),
                    (meaning_part, 0.6),
                    (if p.words >= 0.3 { p.words } else { 0.0 }, 0.4),
                ])
            };
            let mut confidence = taken(p.equation, p.method);
            if !said.is_empty() {
                // A doubted reason makes no link more than weak: only the others may.
                let sound = eq_any
                    .as_ref()
                    .filter(|h| against(said, Channel::Equation, &h.a.quote, &h.b.quote).is_none());
                let method = hits
                    .iter()
                    .find(|h| against(said, Channel::Method, &h.a.quote, &h.b.quote).is_none())
                    .map_or(0.0, |h| h.score);
                let without = taken(sound.map_or(0.0, |h| h.score), method);
                confidence = confidence.min(without.max(DOUBTED));
            }
            // Nor does a method that one of them may only name.
            if me.as_ref().is_some_and(|m| unsure(m.a, m.b)) {
                let sure = hits
                    .iter()
                    .find(|h| !unsure(h.a, h.b))
                    .map_or(0.0, |h| h.score);
                confidence = confidence.min(taken(p.equation, sure).max(DOUBTED));
            }
            if kind == EdgeKind::Related {
                confidence = confidence.min(0.5);
            }
            let id = edge_id(a.paper, b.paper);
            out.push(Edge {
                id,
                a: a.paper,
                b: b.paper,
                kind,
                confidence: (confidence * 1000.0).round() / 1000.0,
                channels,
                explanation: None,
                explanation_dropped: None,
                evidence,
                shared: shared_of(
                    a,
                    b,
                    reg,
                    eq_any.as_ref(),
                    &hits,
                    &shared_terms(ra, rb, &library),
                    &sources(ra, rb),
                    p.close
                        .filter(|_| strong_meaning || kind == EdgeKind::Related),
                ),
                refused: p.refused.clone(),
            });
        }
    }
    out.sort_by(|x, y| {
        y.confidence
            .total_cmp(&x.confidence)
            .then_with(|| x.id.cmp(&y.id))
    });
    out
}

/// A paper's methods in the order of how much they are its own (design §20.4): named in its
/// title, then in its abstract or again and again in its method part, then by the weight of
/// their strongest mention; a name the profile does not know goes last, by page.
#[must_use]
pub fn ranked_uses(
    p: &Profile,
    uses: Vec<ep_connections_contract::MethodUse>,
) -> Vec<ep_connections_contract::MethodUse> {
    let front = Front::of(p);
    // By key: the list may give a name as a heading wrote it ("FOURIER NEURAL OPERATOR").
    let score = |name: &str| {
        let key = names::key(name);
        p.mentions
            .iter()
            .filter(|m| m.key == key)
            .map(|m| front.ownness(m))
            .fold(-1.0_f64, f64::max)
    };
    let mut scored: Vec<_> = uses.into_iter().map(|u| (score(&u.name_here), u)).collect();
    scored.sort_by(|(s, x), (t, y)| {
        t.total_cmp(s)
            .then_with(|| x.page.cmp(&y.page))
            .then_with(|| x.name_here.cmp(&y.name_here))
    });
    scored.into_iter().map(|(_, u)| u).collect()
}

/// A paper's methods, its own first (design §20.4, §20.7).
#[must_use]
pub fn own_methods(p: &Profile) -> Vec<&Mention> {
    let front = Front::of(p);
    let mut v: Vec<_> = p.mentions.iter().map(|m| (front.ownness(m), m)).collect();
    v.sort_by(|(s, x), (t, y)| t.total_cmp(s).then_with(|| x.key.cmp(&y.key)));
    v.into_iter().map(|(_, m)| m).collect()
}

/// The channels taken together (design §20.3): each score weighed by what its channel is worth,
/// as independent signs (`1 − Π(1 − w·s)`).
fn together(scores: &[(f64, f64)]) -> f64 {
    1.0 - scores
        .iter()
        .map(|(s, w)| 1.0 - (s.clamp(0.0, 1.0) * w))
        .product::<f64>()
}

/// Are two keys one name (design §20.3): one's words of content are all the other's ("finite
/// element" and "finite element method").
fn one_name(a: &str, b: &str) -> bool {
    let set = |k: &str| -> BTreeSet<String> {
        names::words(k)
            .into_iter()
            .filter(|w| !names::is_stop(w) && w != "method" && w != "methods")
            .map(|w| names::singular(&w))
            .collect()
    };
    let (x, y) = (set(a), set(b));
    x.is_subset(&y) || y.is_subset(&x)
}

/// Do the two nodes' names come from different fields (the fields the registry gives their names).
fn fields_differ(reg: &Registry, (a, b): (usize, usize)) -> bool {
    let field = |i: usize| reg.node(i).names.iter().find_map(|n| n.field.clone());
    matches!((field(a), field(b)), (Some(x), Some(y)) if x != y)
}

/// Does one paper develop a method for a problem the other states: one paper's equation is met
/// and only one of them names a method node the other does not.
fn applied(a: &Read<'_>, b: &Read<'_>) -> bool {
    let alone = |x: &Read<'_>, y: &Read<'_>| {
        let has = |i: &usize| y.methods.binary_search_by_key(i, |u| u.node).is_ok();
        x.busy.iter().any(|i| !has(i))
    };
    alone(a, b) != alone(b, a)
}

/// An edge's id: the two papers in order.
#[must_use]
pub fn edge_id(a: PaperId, b: PaperId) -> String {
    let (x, y) = if a <= b { (a, b) } else { (b, a) };
    format!("{x}~{y}")
}

#[cfg(test)]
mod tests;
