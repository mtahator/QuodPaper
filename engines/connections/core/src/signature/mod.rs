//! Equation signatures (design `connections-2026-12-16.md` §5): the normal form of an equation
//! without names or constants, its class, its family and the reduced forms it also matches.
//!
//! **Normal form.** The equation is moved to one side (`… = 0`) and read as a sum of terms:
//! 1. *Names out.* The field that is differentiated is `f` (a second one `g`, a third `h`; the one
//!    with a time derivative first); what it is differentiated by are coordinates (`t` is time);
//!    every other symbol is a constant. `T`, `u`, `φ`, `ψ` in the same role give the same form.
//! 2. *Operators named* (table [`TABLE_VERSION`]): `∂²/∂x² + ∂²/∂y² (+ ∂²/∂z²)`, `∇²` and `Δ` are
//!    `Lap`; `∇·` is `Div` (`∇·(k∇T)` is `Lap`), `∇` is `Grad` (a lone first derivative in space
//!    too), `∂/∂t` and `∂²/∂t²` are `Dt` and `Dtt`, `(u·∇)u` and `u ∂u/∂x` are `Adv(f,f)`, a matrix
//!    on the unknown is `M*f`, `min ‖·‖²` is `LeastSq`; other derivatives are `D(x1,x2)`.
//! 3. *Constants folded.* A term's constant factors (also 1) are `c`; the first term keeps none and
//!    is made positive; terms without the unknown are one source `s`; `i` stays as `I`.
//! 4. *Special cases recorded.* Steady (no `Dt`), no source (`s = 0`) and no zeroth-order term
//!    (`k = 0` in Helmholtz) each give a reduced form, kept with its reason.

mod latex;
mod tree;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

pub use latex::ReadError;
use latex::{Ex, Reader};

/// Version of the table of operator forms; a change rebuilds the signatures (design §10.5).
pub const TABLE_VERSION: u32 = 1;

/// The PDE type of a second-order equation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdeType {
    /// Like Laplace's equation.
    Elliptic,
    /// Like the heat equation.
    Parabolic,
    /// Like the wave equation (also first-order transport).
    Hyperbolic,
    /// None of the three, or not a PDE.
    None,
}

/// Order, linearity, type and time of an equation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Class {
    /// The highest order of derivative.
    pub order: u8,
    /// No product or function of the unknown.
    pub linear: bool,
    /// Elliptic, parabolic, hyperbolic.
    pub kind: PdeType,
    /// It has a time derivative.
    pub transient: bool,
    /// Space dimensions written out (`∂²/∂x² + ∂²/∂y²` is 2); 0 when not written (`∇²`).
    pub dims: u8,
}

/// The family of an equation (versioned with [`TABLE_VERSION`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Family {
    /// `Lap f = 0`.
    Laplace,
    /// `Lap f + s = 0`.
    Poisson,
    /// `Lap f ± c f (+ s) = 0`.
    Helmholtz,
    /// `Dt f - c Lap f (+ s) = 0`: heat conduction, diffusion.
    Diffusion,
    /// `Dtt f - c Lap f (+ s) = 0`.
    Wave,
    /// `Dt f + c Grad f - c Lap f (+ s) = 0`.
    AdvectionDiffusion,
    /// `Dt f + c Adv(f,f) - c Lap f = 0`.
    Burgers,
    /// `Dt f + c Adv(f,f) + c Grad g - c Lap f (+ s) = 0`.
    NavierStokes,
    /// `Grad g - c Lap f (+ s) = 0`.
    Stokes,
    /// `I Dt f + c Lap f (± c f) = 0`, also with a nonlinear term.
    Schrodinger,
    /// Only time derivatives: an initial value problem.
    OdeIvp,
    /// `M f - c f = 0`.
    Eigenproblem,
    /// `M f + s = 0`.
    LinearSystem,
    /// `min ‖M f + s‖²`.
    LeastSquares,
    /// None of the above; the unknown stays unknown.
    Unknown,
}

/// A special case that gives a reduced form.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Reduction {
    /// No time derivative: the steady state.
    Steady,
    /// The source is zero (`s = 0`).
    NoSource,
    /// The zeroth-order coefficient is zero (`k = 0` in Helmholtz).
    NoZerothOrder,
}

impl Reduction {
    /// In words, for the explanation of a match.
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::Steady => "steady state",
            Self::NoSource => "no source (s = 0)",
            Self::NoZerothOrder => "no zeroth-order term (k = 0)",
        }
    }
}

/// One term of a normal form.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Term {
    /// What it is, without its constant: `Lap(f)`, `Adv(f,f)`, `f^2`.
    key: String,
    neg: bool,
    imag: bool,
    /// Factors of the unknown (2 for `f*Grad(f)`): above 1 the equation is nonlinear.
    degree: u8,
}

/// A form: its terms and whether it has a source.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Form {
    terms: Vec<Term>,
    source: bool,
    least_squares: bool,
}

/// A reduced form of an equation, with how it was reached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reduced {
    /// The normal form, as text.
    pub normal: String,
    /// Hash of the normal form.
    pub hash: String,
    /// Its family.
    pub family: Family,
    /// The special cases taken.
    pub by: Vec<Reduction>,
}

/// The signature of an equation.
#[derive(Clone, Debug, PartialEq)]
pub struct Signature {
    /// The normal form, as text (`Dt(f) - c*Lap(f) + s = 0`).
    pub normal: String,
    /// Hash of the normal form, for an index lookup.
    pub hash: String,
    /// Order, linearity, type, time.
    pub class: Class,
    /// The family.
    pub family: Family,
    /// The reduced forms, fewest reductions first.
    pub reduced: Vec<Reduced>,
}

/// Why a formula has no signature.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SignError {
    /// It could not be read.
    #[error(transparent)]
    Read(#[from] ReadError),
    /// It is no equation with an unknown (a definition, a number, an inequality).
    #[error("no equation with an unknown")]
    NoUnknown,
}

// ── Roles ────────────────────────────────────────────────────────────────────────────────

/// Who is who in an equation.
struct Roles {
    /// Unknowns in order: `f`, `g`, `h`.
    unknowns: Vec<String>,
    /// Space coordinates in order of first use (time is apart).
    coords: Vec<String>,
    /// Symbols written with coordinate subscripts that are derivatives (`u_x`, `u_{xx}`).
    sub_derivs: BTreeSet<String>,
    /// No derivative at all: matrices are read on the unknown.
    algebraic: bool,
}

fn sym_name(base: &str, sub: Option<&String>) -> String {
    match sub {
        Some(s) => format!("{base}_{s}"),
        None => base.to_owned(),
    }
}

fn is_time(v: &str) -> bool {
    v == "t" || v == "tau"
}

#[derive(Default)]
struct Seen {
    /// Symbols in the operand of an innermost derivative, whether it is in time, and the
    /// order of the derivative in space.
    targets: Vec<(String, bool, u8)>,
    wrt: Vec<String>,
    /// Every symbol, in order, and how often it is used.
    count: BTreeMap<String, usize>,
    order: Vec<String>,
    /// Bases with coordinate-only subscripts (`u` of `u_x`), by full name.
    coord_subs: Vec<(String, String)>,
}

fn has_op(e: &Ex) -> bool {
    match e {
        Ex::Deriv { .. } | Ex::Lap(_) | Ex::Grad(_) | Ex::Div(_) | Ex::Curl(_) | Ex::Adv(..) => {
            true
        }
        Ex::Sum(v) => v.iter().any(|(_, x)| has_op(x)),
        Ex::Prod(v) | Ex::Tuple(v) => v.iter().any(has_op),
        Ex::Frac(a, b) | Ex::Pow(a, b) => has_op(a) || has_op(b),
        Ex::Abs(a) | Ex::Group(a) => has_op(a),
        Ex::Func { args, .. } => args.iter().any(has_op),
        Ex::Min { body, .. } => has_op(body),
        _ => false,
    }
}

fn symbols(e: &Ex, out: &mut Vec<String>) {
    match e {
        Ex::Sym { base, sub, .. } => out.push(sym_name(base, sub.as_ref())),
        Ex::Sum(v) => v.iter().for_each(|(_, x)| symbols(x, out)),
        Ex::Prod(v) | Ex::Tuple(v) => v.iter().for_each(|x| symbols(x, out)),
        Ex::Frac(a, b) | Ex::Pow(a, b) | Ex::Adv(a, b) => {
            symbols(a, out);
            symbols(b, out);
        }
        Ex::Abs(a) | Ex::Group(a) | Ex::Lap(a) | Ex::Grad(a) | Ex::Div(a) | Ex::Curl(a) => {
            symbols(a, out);
        }
        Ex::Deriv { f, .. } => symbols(f, out),
        Ex::Func { args, .. } => args.iter().for_each(|x| symbols(x, out)),
        Ex::Min { body, .. } => symbols(body, out),
        _ => {}
    }
}

fn look(e: &Ex, s: &mut Seen) {
    let target = |operand: &Ex, time: bool, order: usize, s: &mut Seen| {
        if !has_op(operand) {
            let mut names = Vec::new();
            symbols(operand, &mut names);
            for n in names {
                s.targets
                    .push((n, time, u8::try_from(order).unwrap_or(u8::MAX)));
            }
        }
        look(operand, s);
    };
    match e {
        Ex::Sym { base, sub, .. } => {
            let n = sym_name(base, sub.as_ref());
            if !s.count.contains_key(&n) {
                s.order.push(n.clone());
            }
            *s.count.entry(n).or_default() += 1;
            if let Some(sub) = sub
                && !sub.is_empty()
                && sub.chars().all(|c| matches!(c, 't' | 'x' | 'y' | 'z'))
            {
                s.coord_subs.push((base.clone(), sub.clone()));
            }
        }
        Ex::Deriv { f, wrt } => {
            s.wrt.extend(wrt.iter().cloned());
            let space = wrt.iter().filter(|v| !is_time(v)).count();
            target(f, wrt.iter().any(|v| is_time(v)), space, s);
        }
        Ex::Lap(a) => target(a, false, 2, s),
        Ex::Grad(a) | Ex::Div(a) | Ex::Curl(a) => target(a, false, 1, s),
        Ex::Adv(x, y) => {
            look(x, s);
            target(y, false, 1, s);
        }
        Ex::Sum(v) => v.iter().for_each(|(_, x)| look(x, s)),
        Ex::Prod(v) | Ex::Tuple(v) => v.iter().for_each(|x| look(x, s)),
        Ex::Frac(a, b) | Ex::Pow(a, b) => {
            look(a, s);
            look(b, s);
        }
        Ex::Abs(a) | Ex::Group(a) => look(a, s),
        Ex::Func { args, .. } => args.iter().for_each(|x| look(x, s)),
        Ex::Min { body, .. } => look(body, s),
        _ => {}
    }
}

/// The unknown of an algebraic equation: the symbol right after a matrix (`A x`, `\mathbf{K} u`).
fn algebraic_unknown(e: &Ex, out: &mut Vec<String>) {
    match e {
        Ex::Prod(v) => {
            for w in v.windows(2) {
                if let (
                    Ex::Sym {
                        base: m, bold: mb, ..
                    },
                    Ex::Sym { base, sub, .. },
                ) = (&w[0], &w[1])
                    && is_matrix(m, *mb)
                    && !is_matrix(base, false)
                {
                    out.push(sym_name(base, sub.as_ref()));
                }
            }
            for x in v {
                algebraic_unknown(x, out);
            }
        }
        Ex::Sum(v) => v.iter().for_each(|(_, x)| algebraic_unknown(x, out)),
        Ex::Abs(a) | Ex::Group(a) | Ex::Pow(a, _) => algebraic_unknown(a, out),
        Ex::Min { body, .. } => algebraic_unknown(body, out),
        _ => {}
    }
}

fn is_matrix(base: &str, bold: bool) -> bool {
    let mut c = base.chars();
    let one_capital = matches!((c.next(), c.next()), (Some(x), None) if x.is_ascii_uppercase());
    one_capital || (bold && base.chars().next().is_some_and(|x| x.is_ascii_uppercase()))
}

fn roles(e: &Ex) -> Roles {
    let mut s = Seen::default();
    look(e, &mut s);
    // u_x is a derivative when u is used at least twice in the equation.
    let mut uses: BTreeMap<&str, usize> = BTreeMap::new();
    for (n, c) in &s.count {
        let base = n.split('_').next().unwrap_or(n);
        *uses.entry(base).or_default() += c;
    }
    let mut sub_derivs = BTreeSet::new();
    for (base, sub) in &s.coord_subs {
        if uses.get(base.as_str()).copied().unwrap_or(0) >= 2 {
            sub_derivs.insert(format!("{base}_{sub}"));
            let space = sub.chars().filter(|c| *c != 't').count();
            s.targets.push((
                base.clone(),
                sub.contains('t'),
                u8::try_from(space).unwrap_or(u8::MAX),
            ));
            s.wrt.extend(sub.chars().map(|c| c.to_string()));
        }
    }
    let mut coords = Vec::new();
    for v in &s.wrt {
        if !is_time(v) && !coords.contains(v) {
            coords.push(v.clone());
        }
    }
    // A coordinate is what something is differentiated by (x in ẋ = −a x is the unknown).
    let coordinate = |n: &str| s.wrt.iter().any(|v| v == n);
    // (with a time derivative, highest order in space, uses, first written, name)
    let mut candidates: Vec<(bool, u8, usize, usize, String)> = Vec::new();
    for (n, time, order) in &s.targets {
        if coordinate(n) || n == "i" {
            continue;
        }
        let first = s.order.iter().position(|x| x == n).unwrap_or(usize::MAX);
        let count = s.count.get(n).copied().unwrap_or(0);
        match candidates.iter_mut().find(|c| &c.4 == n) {
            Some(c) => {
                c.0 |= *time;
                c.1 = c.1.max(*order);
            }
            None => candidates.push((*time, *order, count, first, n.clone())),
        }
    }
    // With time first, then the highest order in space, then the most used, then the first written.
    candidates.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then(b.1.cmp(&a.1))
            .then(b.2.cmp(&a.2))
            .then(a.3.cmp(&b.3))
    });
    let mut unknowns: Vec<String> = candidates.into_iter().map(|c| c.4).collect();
    let algebraic = unknowns.is_empty();
    if algebraic {
        if let Ex::Min { var: Some(v), .. } = e {
            unknowns.push(v.clone());
        }
        let mut found = Vec::new();
        algebraic_unknown(e, &mut found);
        for f in found {
            if !unknowns.contains(&f) {
                unknowns.push(f);
            }
        }
    }
    unknowns.truncate(3);
    Roles {
        unknowns,
        coords,
        sub_derivs,
        algebraic,
    }
}

// ── Lowering: a sum of monomials ─────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Fac {
    U(usize),
    Mat,
    Op(String, Vec<Fac>),
    Adv(Vec<Fac>, Vec<Fac>),
}

#[derive(Clone, Debug, Default)]
struct Mono {
    neg: bool,
    imag: bool,
    facs: Vec<Fac>,
}

fn times(a: &Mono, b: &Mono) -> Mono {
    let mut facs = a.facs.clone();
    facs.extend(b.facs.iter().cloned());
    Mono {
        neg: a.neg ^ b.neg ^ (a.imag && b.imag),
        imag: a.imag ^ b.imag,
        facs,
    }
}

fn has_unknown(facs: &[Fac]) -> bool {
    facs.iter().any(|f| match f {
        Fac::U(_) => true,
        Fac::Mat => false,
        Fac::Op(_, v) => has_unknown(v),
        Fac::Adv(a, b) => has_unknown(a) || has_unknown(b),
    })
}

fn degree(facs: &[Fac]) -> u8 {
    facs.iter()
        .map(|f| match f {
            Fac::U(_) => 1,
            Fac::Mat => 0,
            Fac::Op(name, v)
                if matches!(name.as_str(), "Fn" | "Abs" | "Inv" | "Pow") && has_unknown(v) =>
            {
                2
            }
            Fac::Op(_, v) => degree(v),
            Fac::Adv(a, b) => degree(a) + degree(b),
        })
        .sum()
}

struct Lower<'a> {
    roles: &'a Roles,
}

impl Lower<'_> {
    fn unknown(&self, name: &str) -> Option<usize> {
        self.roles.unknowns.iter().position(|u| u == name)
    }

    fn deriv_name(&self, wrt: &[String]) -> String {
        let time = wrt.iter().filter(|v| is_time(v)).count();
        let space: Vec<String> = wrt
            .iter()
            .filter(|v| !is_time(v))
            .map(|v| {
                format!(
                    "x{}",
                    self.roles
                        .coords
                        .iter()
                        .position(|c| c == v)
                        .map_or(0, |i| i + 1)
                )
            })
            .collect();
        match (time, space.len()) {
            (1, 0) => "Dt".into(),
            (2, 0) => "Dtt".into(),
            (n, 0) => format!("Dt{n}"),
            (0, 1) => "Grad".into(),
            (n, _) => {
                let mut all = vec!["t".to_owned(); n];
                let mut space = space;
                space.sort();
                all.extend(space);
                format!("D[{}]", all.join(","))
            }
        }
    }

    /// Each monomial of `e` with an operator around its factors (constants stay outside).
    fn apply(&self, op: &str, e: &Ex) -> Result<Vec<Mono>, SignError> {
        Ok(self
            .sum(e)?
            .into_iter()
            .filter(|m| !m.facs.is_empty())
            .map(|m| {
                let facs = match (op, m.facs.as_slice()) {
                    ("Div", [Fac::Op(g, inner)]) if g == "Grad" => {
                        vec![Fac::Op("Lap".into(), inner.clone())]
                    }
                    _ => vec![Fac::Op(op.to_owned(), m.facs.clone())],
                };
                Mono { facs, ..m }
            })
            .collect())
    }

    // One arm per form of the reader: long, but each arm is short and independent.
    #[allow(clippy::too_many_lines, clippy::many_single_char_names)]
    fn sum(&self, e: &Ex) -> Result<Vec<Mono>, SignError> {
        Ok(match e {
            Ex::Num(n) => {
                if n.parse::<f64>().is_ok_and(|v| v == 0.0) {
                    Vec::new()
                } else {
                    vec![Mono {
                        neg: n.starts_with('-'),
                        ..Mono::default()
                    }]
                }
            }
            Ex::Sym { base, sub, bold } => {
                let name = sym_name(base, sub.as_ref());
                if self.roles.sub_derivs.contains(&name) {
                    let wrt: Vec<String> = sub
                        .iter()
                        .flat_map(|s| s.chars().map(|c| c.to_string()))
                        .collect();
                    let f = Ex::Sym {
                        base: base.clone(),
                        sub: None,
                        bold: *bold,
                    };
                    return self.apply(&self.deriv_name(&wrt), &f);
                }
                if let Some(i) = self.unknown(&name) {
                    vec![Mono {
                        facs: vec![Fac::U(i)],
                        ..Mono::default()
                    }]
                } else if name == "i" {
                    vec![Mono {
                        imag: true,
                        ..Mono::default()
                    }]
                } else if self.roles.algebraic && is_matrix(base, *bold) {
                    vec![Mono {
                        facs: vec![Fac::Mat],
                        ..Mono::default()
                    }]
                } else {
                    vec![Mono::default()]
                }
            }
            Ex::Sum(v) => {
                let mut out = Vec::new();
                for (neg, x) in v {
                    for mut m in self.sum(x)? {
                        m.neg ^= neg;
                        out.push(m);
                    }
                }
                out
            }
            Ex::Prod(v) => {
                let mut acc = vec![Mono::default()];
                for x in v {
                    let next = self.sum(x)?;
                    acc = acc
                        .iter()
                        .flat_map(|a| next.iter().map(move |b| times(a, b)))
                        .collect();
                }
                acc
            }
            Ex::Group(a) => self.sum(a)?,
            Ex::Frac(a, b) => {
                let num = self.sum(a)?;
                let den = self.sum(b)?;
                let inv = self.inverse(&den);
                num.iter().map(|m| times(m, &inv)).collect()
            }
            Ex::Pow(a, b) => {
                let base = self.sum(a)?;
                let int = match &**b {
                    Ex::Num(n) => n.parse::<i32>().ok(),
                    _ => None,
                };
                match (base.as_slice(), int) {
                    (_, Some(-1)) => vec![self.inverse(&base)],
                    ([m], Some(n)) if (1..=4).contains(&n) => {
                        let mut out = Mono::default();
                        for _ in 0..n {
                            out = times(&out, m);
                        }
                        vec![out]
                    }
                    (ms, _) if ms.iter().all(|m| !has_unknown(&m.facs)) => vec![Mono::default()],
                    (ms, _) => vec![Mono {
                        facs: vec![Fac::Op(
                            "Pow".into(),
                            ms.iter().flat_map(|m| m.facs.clone()).collect(),
                        )],
                        ..Mono::default()
                    }],
                }
            }
            Ex::Deriv { f, wrt } => self.apply(&self.deriv_name(wrt), f)?,
            Ex::Lap(a) => self.apply("Lap", a)?,
            Ex::Grad(a) => self.apply("Grad", a)?,
            Ex::Div(a) => self.apply("Div", a)?,
            Ex::Curl(a) => self.apply("Curl", a)?,
            Ex::Adv(x, y) => {
                let xs = self.sum(x)?;
                let ys = self.sum(y)?;
                let mut out = Vec::new();
                for a in &xs {
                    for b in ys.iter().filter(|b| !b.facs.is_empty()) {
                        let facs = if a.facs.is_empty() {
                            vec![Fac::Op("Grad".into(), b.facs.clone())]
                        } else {
                            vec![Fac::Adv(a.facs.clone(), b.facs.clone())]
                        };
                        out.push(Mono {
                            neg: a.neg ^ b.neg,
                            imag: a.imag ^ b.imag,
                            facs,
                        });
                    }
                }
                out
            }
            Ex::Abs(a) => {
                let ms = self.sum(a)?;
                if ms.iter().all(|m| !has_unknown(&m.facs)) {
                    vec![Mono::default()]
                } else {
                    vec![Mono {
                        facs: vec![Fac::Op(
                            "Abs".into(),
                            ms.iter().flat_map(|m| m.facs.clone()).collect(),
                        )],
                        ..Mono::default()
                    }]
                }
            }
            Ex::Func { args, .. } => {
                let mut facs = Vec::new();
                for a in args {
                    for m in self.sum(a)? {
                        facs.extend(m.facs);
                    }
                }
                if has_unknown(&facs) {
                    vec![Mono {
                        facs: vec![Fac::Op("Fn".into(), facs)],
                        ..Mono::default()
                    }]
                } else {
                    vec![Mono::default()]
                }
            }
            Ex::Min { .. } | Ex::Tuple(_) => {
                return Err(
                    ReadError::Unsupported("a list or a minimum inside a term".into()).into(),
                );
            }
            Ex::OpD(_) | Ex::Nabla | Ex::NablaSq | Ex::Cdot | Ex::Cross | Ex::AdvOp(_) => {
                return Err(
                    ReadError::Unsupported("an operator with nothing to act on".into()).into(),
                );
            }
        })
    }

    fn inverse(&self, den: &[Mono]) -> Mono {
        let _ = self;
        match den {
            [m] if !has_unknown(&m.facs) => Mono {
                neg: m.neg,
                imag: m.imag,
                facs: Vec::new(),
            },
            ms if ms.iter().all(|m| !has_unknown(&m.facs)) => Mono::default(),
            ms => Mono {
                facs: vec![Fac::Op(
                    "Inv".into(),
                    ms.iter().flat_map(|m| m.facs.clone()).collect(),
                )],
                ..Mono::default()
            },
        }
    }
}

// ── Normal form ──────────────────────────────────────────────────────────────────────────

const NAMES: [&str; 3] = ["f", "g", "h"];

fn fac_key(f: &Fac) -> String {
    match f {
        Fac::U(i) => NAMES.get(*i).copied().unwrap_or("h").to_owned(),
        Fac::Mat => "M".into(),
        Fac::Op(name, inner) => format!("{name}({})", product_key(inner)),
        Fac::Adv(a, b) => format!("Adv({},{})", product_key(a), product_key(b)),
    }
}

/// A product as text, its factors in order, repeats as powers (`f^2`).
fn product_key(facs: &[Fac]) -> String {
    let mut keys: Vec<String> = facs.iter().map(fac_key).collect();
    keys.sort();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < keys.len() {
        let n = keys[i..].iter().take_while(|k| **k == keys[i]).count();
        out.push(if n > 1 {
            format!("{}^{n}", keys[i])
        } else {
            keys[i].clone()
        });
        i += n;
    }
    out.join("*")
}

/// `u ∂u/∂x` (a field times its own first derivative in space) is advection by itself.
fn advection(mut facs: Vec<Fac>) -> Vec<Fac> {
    let grad = facs.iter().position(|f| matches!(f, Fac::Op(n, inner) if n == "Grad" && inner.len() == 1 && matches!(inner[0], Fac::U(_))));
    if let Some(g) = grad
        && let Fac::Op(_, inner) = facs[g].clone()
        && let Some(u) = facs.iter().position(|f| *f == inner[0])
    {
        let (hi, lo) = (g.max(u), g.min(u));
        facs.remove(hi);
        facs.remove(lo);
        facs.push(Fac::Adv(vec![inner[0].clone()], inner));
    }
    facs
}

/// Second derivatives in two or more directions (one in 1-D) with one coefficient are `Lap`.
fn laplacians(monos: Vec<Mono>, roles: &Roles) -> (Vec<Mono>, u8) {
    let second = |m: &Mono| -> Option<(usize, String)> {
        match m.facs.as_slice() {
            [Fac::Op(name, inner)] if inner.len() == 1 => {
                let Fac::U(u) = inner[0] else { return None };
                let rest = name.strip_prefix("D[")?.strip_suffix(']')?;
                let v: Vec<&str> = rest.split(',').collect();
                (v.len() == 2 && v[0] == v[1] && v[0] != "t").then(|| (u, v[0].to_owned()))
            }
            _ => None,
        }
    };
    let mut groups: BTreeMap<(usize, bool, bool), BTreeSet<String>> = BTreeMap::new();
    for m in &monos {
        if let Some((u, x)) = second(m) {
            groups.entry((u, m.neg, m.imag)).or_default().insert(x);
        }
    }
    let mut dims = 0u8;
    let mut merged: BTreeSet<(usize, bool, bool)> = BTreeSet::new();
    for (k, xs) in &groups {
        let others = groups.iter().any(|(o, _)| o.0 == k.0 && o != k);
        if !others && (xs.len() >= 2 || roles.coords.len() <= 1) {
            merged.insert(*k);
            dims = dims.max(u8::try_from(xs.len()).unwrap_or(u8::MAX));
        }
    }
    let mut out = Vec::new();
    let mut done: BTreeSet<(usize, bool, bool)> = BTreeSet::new();
    for m in monos {
        if let Some((u, _)) = second(&m)
            && merged.contains(&(u, m.neg, m.imag))
        {
            if done.insert((u, m.neg, m.imag)) {
                out.push(Mono {
                    facs: vec![Fac::Op("Lap".into(), vec![Fac::U(u)])],
                    ..m
                });
            }
            continue;
        }
        out.push(m);
    }
    (out, dims)
}

/// Where a term goes in the normal form: highest time derivative first, the source last.
fn rank(key: &str) -> u8 {
    let op = key.split(['(', '*', '^']).next().unwrap_or(key);
    match op {
        "Dtt" | "Dt3" | "Dt4" => 0,
        "Dt" => 1,
        "Lap" => 2,
        o if o.starts_with("D[") => 3,
        "Div" | "Curl" => 4,
        "Adv" => 5,
        "Grad" => 6,
        "M" => 7,
        "f" | "g" | "h" => 8,
        _ => 9,
    }
}

fn form(monos: Vec<Mono>, least_squares: bool) -> Result<Form, SignError> {
    let mut terms: Vec<Term> = Vec::new();
    let mut source = false;
    for m in monos {
        if !has_unknown(&m.facs) && !m.facs.contains(&Fac::Mat) {
            source = true;
            continue;
        }
        let facs = advection(m.facs);
        let term = Term {
            key: product_key(&facs),
            neg: m.neg,
            imag: m.imag,
            degree: degree(&facs),
        };
        if !terms
            .iter()
            .any(|t| t.key == term.key && t.imag == term.imag)
        {
            terms.push(term);
        }
    }
    if terms.is_empty() {
        return Err(SignError::NoUnknown);
    }
    Ok(normalised(Form {
        terms,
        source,
        least_squares,
    }))
}

/// Terms in order, the first one positive.
fn normalised(mut f: Form) -> Form {
    f.terms
        .sort_by(|a, b| (rank(&a.key), &a.key, a.imag).cmp(&(rank(&b.key), &b.key, b.imag)));
    if f.terms.first().is_some_and(|t| t.neg) {
        for t in &mut f.terms {
            t.neg = !t.neg;
        }
    }
    f
}

fn text(f: &Form) -> String {
    let mut out = String::new();
    for (i, t) in f.terms.iter().enumerate() {
        let coef = match (i, t.imag) {
            (0, false) => String::new(),
            (0, true) => "I*".into(),
            (_, false) => "c*".into(),
            (_, true) => "I*c*".into(),
        };
        if i == 0 {
            let _ = write!(out, "{}{coef}{}", if t.neg { "-" } else { "" }, t.key);
        } else {
            let _ = write!(out, " {} {coef}{}", if t.neg { "-" } else { "+" }, t.key);
        }
    }
    if f.source {
        out.push_str(" + s");
    }
    if f.least_squares {
        format!("LeastSq({out})")
    } else {
        format!("{out} = 0")
    }
}

/// FNV-1a, 64 bits: stable across builds and platforms (unlike the standard hasher).
fn hash(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn op_of(t: &Term) -> &str {
    t.key.split(['(', '*', '^']).next().unwrap_or(&t.key)
}

fn class(f: &Form, dims: u8) -> Class {
    let has = |op: &str| f.terms.iter().any(|t| op_of(t) == op);
    let transient = f.terms.iter().any(|t| op_of(t).starts_with("Dt"));
    let order = f
        .terms
        .iter()
        .map(|t| match op_of(t) {
            "Dtt" | "Lap" => 2,
            "Dt" | "Grad" | "Div" | "Curl" | "Adv" => 1,
            o if o.starts_with("D[") => u8::try_from(o.split(',').count()).unwrap_or(2),
            o if o.starts_with("Dt") => o[2..].parse().unwrap_or(3),
            _ => 0,
        })
        .max()
        .unwrap_or(0);
    let linear = f.terms.iter().all(|t| t.degree <= 1);
    let lap_neg = f.terms.iter().find(|t| op_of(t) == "Lap").map(|t| t.neg);
    let imag = f.terms.iter().any(|t| t.imag);
    let kind = if f.least_squares || imag {
        PdeType::None
    } else if has("Lap") && !transient {
        PdeType::Elliptic
    } else if has("Dtt") && lap_neg == Some(true) {
        PdeType::Hyperbolic
    } else if has("Dt") && lap_neg == Some(true) {
        PdeType::Parabolic
    } else if has("Dt")
        && has("Grad")
        && !has("Lap")
        && !f.terms.iter().any(|t| op_of(t).starts_with("D["))
    {
        PdeType::Hyperbolic
    } else {
        PdeType::None
    };
    Class {
        order,
        linear,
        kind,
        transient,
        dims,
    }
}

fn family(f: &Form) -> Family {
    if f.least_squares {
        return Family::LeastSquares;
    }
    let mut shapes: BTreeSet<String> = f.terms.iter().map(|t| t.key.clone()).collect();
    if f.source {
        shapes.insert("s".into());
    }
    let only = |want: &[&str], optional: &[&str]| {
        want.iter().all(|w| shapes.contains(*w))
            && shapes
                .iter()
                .all(|s| want.contains(&s.as_str()) || optional.contains(&s.as_str()))
    };
    let term = |k: &str| f.terms.iter().find(|t| t.key == k);
    let lap_neg = term("Lap(f)").is_some_and(|t| t.neg);
    let imag = f.terms.iter().any(|t| t.imag);
    let spatial = f.terms.iter().any(|t| {
        !matches!(op_of(t), "Dt" | "Dtt" | "f" | "Fn" | "Pow" | "Abs")
            && !op_of(t).starts_with("Dt")
            && t.key.contains('(')
    });
    if imag && shapes.contains("Dt(f)") && shapes.contains("Lap(f)") {
        Family::Schrodinger
    } else if only(&["Lap(f)"], &[]) {
        Family::Laplace
    } else if only(&["Lap(f)", "s"], &[]) {
        Family::Poisson
    } else if only(&["Lap(f)", "f"], &["s"]) {
        Family::Helmholtz
    } else if only(&["Dt(f)", "Lap(f)"], &["s"]) && lap_neg {
        Family::Diffusion
    } else if only(&["Dtt(f)", "Lap(f)"], &["s"]) && lap_neg {
        Family::Wave
    } else if only(&["Dt(f)", "Grad(f)", "Lap(f)"], &["s"]) && lap_neg {
        Family::AdvectionDiffusion
    } else if only(&["Dt(f)", "Adv(f,f)", "Lap(f)"], &[]) {
        Family::Burgers
    } else if only(&["Dt(f)", "Adv(f,f)", "Grad(g)", "Lap(f)"], &["s"]) {
        Family::NavierStokes
    } else if only(&["Grad(g)", "Lap(f)"], &["s"]) {
        Family::Stokes
    } else if only(&["M*f", "f"], &[]) {
        Family::Eigenproblem
    } else if only(&["M*f", "s"], &[]) {
        Family::LinearSystem
    } else if f.terms.iter().any(|t| op_of(t).starts_with("Dt")) && !spatial {
        Family::OdeIvp
    } else {
        Family::Unknown
    }
}

/// The reduced forms of a form: every combination of the special cases that apply.
fn reductions(f: &Form) -> Vec<(Vec<Reduction>, Form)> {
    let steady = f.terms.iter().any(|t| op_of(t).starts_with("Dt"));
    // k = 0 is a special case of an equation in space (Helmholtz), not of a rate equation.
    let zeroth = f.terms.iter().any(|t| t.key == "f")
        && f.terms
            .iter()
            .any(|t| t.key.contains('(') && !op_of(t).starts_with("Dt"));
    let mut cases = Vec::new();
    if steady {
        cases.push(Reduction::Steady);
    }
    if f.source {
        cases.push(Reduction::NoSource);
    }
    if zeroth {
        cases.push(Reduction::NoZerothOrder);
    }
    let mut out: Vec<(Vec<Reduction>, Form)> = Vec::new();
    for mask in 1u32..(1 << cases.len()) {
        let by: Vec<Reduction> = cases
            .iter()
            .enumerate()
            .filter(|(i, _)| mask & (1 << i) != 0)
            .map(|(_, r)| *r)
            .collect();
        let mut g = f.clone();
        for r in &by {
            match r {
                Reduction::Steady => g.terms.retain(|t| !op_of(t).starts_with("Dt")),
                Reduction::NoSource => g.source = false,
                Reduction::NoZerothOrder => g.terms.retain(|t| t.key != "f"),
            }
        }
        // A reduced form keeps an operator on the unknown; otherwise it says nothing.
        if !g
            .terms
            .iter()
            .any(|t| t.key.contains('(') || t.key.starts_with('M'))
        {
            continue;
        }
        out.push((by, normalised(g)));
    }
    out.sort_by_key(|(by, _)| by.len());
    out
}

fn read(latex: &str) -> Result<Ex, SignError> {
    let toks = latex::tokens(latex);
    if toks.is_empty() {
        return Err(ReadError::Empty.into());
    }
    let mut r = Reader::new(toks);
    let (lhs, rhs) = r.equation()?;
    Ok(match rhs {
        Some(rhs) => Ex::Sum(vec![(false, lhs), (true, rhs)]),
        None if matches!(lhs, Ex::Min { .. }) => lhs,
        None => return Err(SignError::NoUnknown),
    })
}

/// The signature of an equation written in LaTeX (or with the Unicode signs of a PDF).
///
/// # Errors
/// The formula cannot be read, or it is no equation with an unknown.
pub fn sign(latex: &str) -> Result<Signature, SignError> {
    let e = read(latex)?;
    let roles = roles(&e);
    if roles.unknowns.is_empty() {
        return Err(SignError::NoUnknown);
    }
    let low = Lower { roles: &roles };
    let (body, least_squares) = match &e {
        Ex::Min { body, .. } => {
            let inner = match &**body {
                Ex::Pow(a, _) => &**a,
                b => b,
            };
            match inner {
                Ex::Abs(a) => (low.sum(a)?, true),
                _ => {
                    return Err(ReadError::Unsupported(
                        "a minimum of something other than a norm".into(),
                    )
                    .into());
                }
            }
        }
        e => (low.sum(e)?, false),
    };
    let (monos, dims) = laplacians(body, &roles);
    let f = form(monos, least_squares)?;
    let normal = text(&f);
    let dims =
        if dims == 0 && !roles.coords.is_empty() && f.terms.iter().any(|t| t.key.contains("D[")) {
            u8::try_from(roles.coords.len()).unwrap_or(u8::MAX)
        } else {
            dims
        };
    let mut reduced: Vec<Reduced> = Vec::new();
    for (by, g) in reductions(&f) {
        let n = text(&g);
        if n == normal || reduced.iter().any(|r| r.normal == n) {
            continue;
        }
        reduced.push(Reduced {
            hash: hash(&n),
            family: family(&g),
            normal: n,
            by,
        });
    }
    Ok(Signature {
        hash: hash(&normal),
        class: class(&f, dims),
        family: family(&f),
        normal,
        reduced,
    })
}

/// How two equations match.
#[derive(Clone, Debug, PartialEq)]
pub enum How {
    /// The same normal form.
    Exact,
    /// The same form after special cases of one or both (the reasons, for the explanation).
    Reduced {
        /// Special cases of the first equation.
        a: Vec<Reduction>,
        /// Special cases of the second.
        b: Vec<Reduction>,
    },
    /// The same family, different forms.
    Family,
}

/// A match between two signatures.
#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    /// How they match.
    pub how: How,
    /// The family they meet in.
    pub family: Family,
    /// Tree edit distance of the two normal forms, 0–1.
    pub distance: f64,
}

/// Do two equations match, and how: exactly, after named special cases (the fewest), or by
/// family. `None` when they do not.
#[must_use]
pub fn compare(a: &Signature, b: &Signature) -> Option<Match> {
    let distance = distance(a, b);
    if a.hash == b.hash {
        return Some(Match {
            how: How::Exact,
            family: a.family,
            distance,
        });
    }
    let forms = |s: &Signature| -> Vec<(Vec<Reduction>, String, Family)> {
        let mut v = vec![(Vec::new(), s.hash.clone(), s.family)];
        v.extend(
            s.reduced
                .iter()
                .map(|r| (r.by.clone(), r.hash.clone(), r.family)),
        );
        v
    };
    let mut best: Option<(usize, Match)> = None;
    for (ra, ha, fam) in forms(a) {
        for (rb, hb, _) in forms(b) {
            if ha == hb && best.as_ref().is_none_or(|(n, _)| ra.len() + rb.len() < *n) {
                best = Some((
                    ra.len() + rb.len(),
                    Match {
                        how: How::Reduced {
                            a: ra.clone(),
                            b: rb,
                        },
                        family: fam,
                        distance,
                    },
                ));
            }
        }
    }
    if let Some((_, m)) = best {
        return Some(m);
    }
    (a.family == b.family && a.family != Family::Unknown).then_some(Match {
        how: How::Family,
        family: a.family,
        distance,
    })
}

/// Tree edit distance between the two normal forms, divided by the larger tree's size (0–1).
#[must_use]
pub fn distance(a: &Signature, b: &Signature) -> f64 {
    tree::normalised_distance(&a.normal, &b.normal)
}

#[cfg(test)]
mod tests;
