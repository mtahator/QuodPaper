//! A small reader of equations in LaTeX (and the Unicode forms PDFs give: `∂`, `∇`, `Δ`, `²`),
//! enough for the normal form of `super`: sums, products, fractions, powers, subscripts,
//! derivatives (`\frac{\partial^2 T}{\partial x^2}`, `\partial_t u`, `\frac{dy}{dt}`, `\dot y`,
//! `u_{xx}`), `\nabla`, `\nabla^2`, `\Delta`, `\nabla\cdot`, `(\mathbf u\cdot\nabla)\mathbf u`,
//! norms and `\min`. Operators are applied to what stands to their right in the same product.
//!
//! How a formula is set says nothing: bold, upright and underlined letters, spaces, the size of
//! brackets, needless braces, a final comma and the number of the formula are dropped first.

/// What went wrong reading a formula.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReadError {
    /// The formula uses something this reader does not know (named).
    #[error("not understood: {0}")]
    Unsupported(String),
    /// Brackets or groups do not close.
    #[error("unbalanced brackets")]
    Unbalanced,
    /// Nothing to read.
    #[error("empty formula")]
    Empty,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Tok {
    Num(String),
    Letter(String),
    Cmd(String),
    Ch(char),
}

/// A formula as read, before roles are given.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Ex {
    Num(String),
    Sym {
        base: String,
        sub: Option<String>,
    },
    Sum(Vec<(bool, Ex)>),
    Prod(Vec<Ex>),
    Frac(Box<Ex>, Box<Ex>),
    Pow(Box<Ex>, Box<Ex>),
    /// A derivative applied to its operand, with the variables in order (`[x, x]` for ∂²/∂x²).
    Deriv {
        f: Box<Ex>,
        wrt: Vec<String>,
    },
    Lap(Box<Ex>),
    Grad(Box<Ex>),
    Div(Box<Ex>),
    Curl(Box<Ex>),
    /// `(X · ∇) Y`.
    Adv(Box<Ex>, Box<Ex>),
    Abs(Box<Ex>),
    Func {
        name: String,
        args: Vec<Ex>,
    },
    Min {
        var: Option<String>,
        body: Box<Ex>,
    },
    Group(Box<Ex>),
    Tuple(Vec<Ex>),
    // Operators not yet applied (only while a product is read).
    OpD(Vec<String>),
    Nabla,
    NablaSq,
    Cdot,
    Cross,
    AdvOp(Box<Ex>),
}

const GREEK: &[&str] = &[
    "alpha",
    "beta",
    "gamma",
    "delta",
    "epsilon",
    "varepsilon",
    "zeta",
    "eta",
    "theta",
    "vartheta",
    "iota",
    "kappa",
    "lambda",
    "mu",
    "nu",
    "xi",
    "pi",
    "rho",
    "varrho",
    "sigma",
    "tau",
    "upsilon",
    "phi",
    "varphi",
    "chi",
    "psi",
    "omega",
    "Gamma",
    "Theta",
    "Lambda",
    "Xi",
    "Pi",
    "Sigma",
    "Upsilon",
    "Phi",
    "Psi",
    "Omega",
    "hbar",
    "ell",
];
const FUNCTIONS: &[&str] = &[
    "sin", "cos", "tan", "exp", "log", "ln", "sinh", "cosh", "tanh",
];
const SPACES: &[&str] = &[
    ",",
    ";",
    ":",
    "!",
    ">",
    " ",
    "quad",
    "qquad",
    "left",
    "right",
    "middle",
    "displaystyle",
    "textstyle",
    "scriptstyle",
    "scriptscriptstyle",
    "hfill",
    "limits",
    "nonumber",
];

/// Commands that only set their letters in another way: bold, underlined, an arrow for a vector.
const STYLES: &[&str] = &[
    "mathbf",
    "boldsymbol",
    "bm",
    "mathbfit",
    "pmb",
    "vec",
    "underline",
];
/// Commands that hold no part of the formula.
const BESIDE: &[&str] = &["tag", "label", "hspace", "vspace"];
/// Words between formulas, when they are set upright and not as text.
const WORDS: &[&str] = &[
    "in", "on", "for", "at", "and", "with", "where", "if", "when",
];

/// `\big`, `\Biggl` and the like: how large a bracket is.
fn is_size(name: &str) -> bool {
    let n = name.trim_end_matches(['l', 'r', 'm']);
    name.len() <= n.len() + 1 && matches!(n, "big" | "Big" | "bigg" | "Bigg")
}

/// What an old switch (`{\bf x}`) is as a command (`\mathbf{x}`).
fn switch(name: &str) -> Option<&'static str> {
    Some(match name {
        "bf" => "mathbf",
        "rm" => "mathrm",
        "it" => "mathit",
        "cal" => "mathcal",
        _ => return None,
    })
}

/// The formula without its number (`\quad (12)`), and without an environment around one line.
fn bare(s: &str) -> &str {
    let mut s = s.trim();
    for name in ["aligned", "split", "gathered"] {
        let line = s
            .strip_prefix("\\begin{")
            .and_then(|s| s.strip_prefix(name)?.strip_prefix('}'))
            .and_then(|s| {
                s.strip_suffix('}')?
                    .strip_suffix(name)?
                    .strip_suffix("\\end{")
            });
        if let Some(line) = line.filter(|l| !l.contains("\\\\")) {
            s = line.trim();
        }
    }
    let number = |n: &str| {
        n.len() <= 6
            && n.starts_with(|c: char| c.is_ascii_digit() || c.is_ascii_uppercase())
            && n.contains(|c: char| c.is_ascii_digit())
            && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '.')
    };
    s.strip_suffix(')')
        .and_then(|s| s.rsplit_once('('))
        .filter(|(_, n)| number(n))
        .map(|(s, _)| s.trim_end())
        .and_then(|s| {
            ["\\quad", "\\qquad", "\\eqno"]
                .iter()
                .find_map(|x| s.strip_suffix(x))
        })
        .unwrap_or(s)
}

fn unicode(c: char) -> Option<Tok> {
    let greek = |s: &str| Some(Tok::Letter(s.to_owned()));
    match c {
        '∂' => Some(Tok::Cmd("partial".into())),
        '∇' => Some(Tok::Cmd("nabla".into())),
        'Δ' | '△' => Some(Tok::Cmd("Delta".into())),
        '·' | '⋅' => Some(Tok::Cmd("cdot".into())),
        '×' => Some(Tok::Cmd("times".into())),
        '−' | '–' => Some(Tok::Ch('-')),
        '‖' => Some(Tok::Cmd("|".into())),
        'α' => greek("alpha"),
        'β' => greek("beta"),
        'γ' => greek("gamma"),
        'ε' | 'ϵ' => greek("epsilon"),
        'θ' => greek("theta"),
        'κ' => greek("kappa"),
        'λ' => greek("lambda"),
        'μ' => greek("mu"),
        'ν' => greek("nu"),
        'π' => greek("pi"),
        'ρ' => greek("rho"),
        'σ' => greek("sigma"),
        'τ' => greek("tau"),
        'φ' | 'ϕ' => greek("phi"),
        'ψ' => greek("psi"),
        'ω' => greek("omega"),
        'Ω' => greek("Omega"),
        'ℏ' => greek("hbar"),
        _ => None,
    }
}

/// The tokens of a formula, without what is only its setting; `\mathrm{d}` and the like become
/// the letter they hold.
pub(crate) fn tokens(s: &str) -> Vec<Tok> {
    let raw = raw_tokens(bare(s));
    let mut out: Vec<Tok> = Vec::with_capacity(raw.len());
    let mut i = 0;
    while let Some(t) = raw.get(i) {
        i += 1;
        match t {
            Tok::Cmd(c) if STYLES.contains(&c.as_str()) => {}
            Tok::Cmd(c) if switch(c).is_some() => {
                let c = switch(c).unwrap_or_default();
                if STYLES.contains(&c) {
                } else if out.last() == Some(&Tok::Ch('{')) {
                    out.pop();
                    out.extend([Tok::Cmd(c.to_owned()), Tok::Ch('{')]);
                } else {
                    out.push(Tok::Cmd(c.to_owned()));
                }
            }
            Tok::Cmd(c) if BESIDE.contains(&c.as_str()) => {
                if raw.get(i) == Some(&Tok::Ch('*')) {
                    i += 1;
                }
                let mut depth = 0;
                while let Some(t) = raw.get(i) {
                    i += 1;
                    match t {
                        Tok::Ch('{') => depth += 1,
                        Tok::Ch('}') => depth -= 1,
                        _ => {}
                    }
                    if depth <= 0 {
                        break;
                    }
                }
            }
            // Braces around one sign are not needed.
            Tok::Ch('}') if matches!(out.as_slice(), [.., Tok::Ch('{'), one] if *one != Tok::Ch('{')) =>
            {
                let one = out.pop();
                out.pop();
                if matches!(&one, Some(Tok::Letter(_)))
                    && matches!(out.last(), Some(Tok::Cmd(c)) if matches!(c.as_str(), "mathrm" | "mathit" | "text"))
                {
                    out.pop();
                }
                out.extend(one);
            }
            t => out.push(t.clone()),
        }
    }
    norms(out)
}

/// `||x||` is `\|x\|`, where every bar has another one beside it.
fn norms(toks: Vec<Tok>) -> Vec<Tok> {
    let bar = Tok::Ch('|');
    let runs = toks.chunk_by(|a, b| (*a == bar) == (*b == bar));
    if !toks.contains(&bar) || runs.clone().any(|r| r[0] == bar && r.len() != 2) {
        return toks;
    }
    runs.flat_map(|r| {
        if r[0] == bar {
            vec![Tok::Cmd("|".into())]
        } else {
            r.to_vec()
        }
    })
    .collect()
}

fn raw_tokens(s: &str) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\\' => {
                let mut name = String::new();
                while let Some(&n) = it.peek() {
                    if n.is_ascii_alphabetic() {
                        name.push(n);
                        it.next();
                    } else {
                        break;
                    }
                }
                if name.is_empty()
                    && let Some(n) = it.next()
                {
                    name.push(n);
                }
                match name.as_str() {
                    "lVert" | "rVert" | "Vert" => out.push(Tok::Cmd("|".into())),
                    "lvert" | "rvert" | "vert" => out.push(Tok::Ch('|')),
                    "{" | "}" => out.push(Tok::Ch(if name == "{" { '(' } else { ')' })),
                    "\\" => out.push(Tok::Ch(';')),
                    "dfrac" | "tfrac" => out.push(Tok::Cmd("frac".into())),
                    "triangle" => out.push(Tok::Cmd("Delta".into())),
                    "imath" => out.push(Tok::Letter("i".into())),
                    n if SPACES.contains(&n) || is_size(n) => {}
                    n if GREEK.contains(&n) => out.push(Tok::Letter(n.to_owned())),
                    _ => out.push(Tok::Cmd(name)),
                }
            }
            '²' | '³' => {
                out.push(Tok::Ch('^'));
                out.push(Tok::Num(if c == '²' { "2" } else { "3" }.into()));
            }
            c if c.is_ascii_digit()
                || (c == '.' && it.peek().is_some_and(char::is_ascii_digit)) =>
            {
                let mut n = c.to_string();
                while let Some(&d) = it.peek() {
                    if d.is_ascii_digit() || d == '.' {
                        n.push(d);
                        it.next();
                    } else {
                        break;
                    }
                }
                out.push(Tok::Num(n));
            }
            c if c.is_whitespace() || matches!(c, '&' | '~') => {}
            c if c.is_alphabetic() => match unicode(c) {
                Some(t) => out.push(t),
                None => out.push(Tok::Letter(c.to_string())),
            },
            c => match unicode(c) {
                Some(t) => out.push(t),
                None => out.push(Tok::Ch(c)),
            },
        }
    }
    out
}

pub(crate) struct Reader {
    toks: Vec<Tok>,
    at: usize,
    /// Norms and absolute values open (`|` closes one only inside one).
    open: usize,
}

type R<T> = Result<T, ReadError>;

fn is_marker(t: Option<&Tok>) -> bool {
    matches!(t, Some(Tok::Cmd(c)) if c == "partial")
        || matches!(t, Some(Tok::Letter(l)) if l == "d")
}

impl Reader {
    pub(crate) fn new(toks: Vec<Tok>) -> Self {
        Self {
            toks,
            at: 0,
            open: 0,
        }
    }

    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.at)
    }

    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.at).cloned();
        self.at += 1;
        t
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(&Tok::Ch(c)) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    pub(crate) fn done(&self) -> bool {
        self.at >= self.toks.len()
    }

    /// The tokens of a `{…}` group (the brace is next), or the one next token.
    fn group_tokens(&mut self) -> R<Vec<Tok>> {
        if !self.eat('{') {
            return self.next().map(|t| vec![t]).ok_or(ReadError::Unbalanced);
        }
        let mut depth = 1;
        let mut out = Vec::new();
        loop {
            let t = self.next().ok_or(ReadError::Unbalanced)?;
            match t {
                Tok::Ch('{') => depth += 1,
                Tok::Ch('}') => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(out);
                    }
                }
                _ => {}
            }
            out.push(t);
        }
    }

    fn sub_reader(toks: Vec<Tok>) -> Self {
        Self::new(toks)
    }

    /// Text of a subscript or variable: letters, digits and command names joined.
    fn text(toks: &[Tok]) -> String {
        toks.iter()
            .filter_map(|t| match t {
                Tok::Num(n) | Tok::Letter(n) | Tok::Cmd(n) => Some(n.clone()),
                Tok::Ch(c) if c.is_alphanumeric() => Some(c.to_string()),
                Tok::Ch(_) => None,
            })
            .collect()
    }

    /// `a = b`, or a sum alone.
    pub(crate) fn equation(&mut self) -> R<(Ex, Option<Ex>)> {
        let lhs = self.sum()?;
        if self.eat('=') {
            let rhs = self.sum()?;
            // Ignore what follows a first equation (a second one, punctuation).
            return Ok((lhs, Some(rhs)));
        }
        Ok((lhs, None))
    }

    pub(crate) fn sum(&mut self) -> R<Ex> {
        let mut terms = Vec::new();
        let mut neg = false;
        loop {
            while let Some(Tok::Ch(c @ ('+' | '-'))) = self.peek() {
                if *c == '-' {
                    neg = !neg;
                }
                self.at += 1;
            }
            let p = self.product()?;
            if let Some(p) = p {
                terms.push((neg, p));
            }
            neg = false;
            match self.peek() {
                Some(Tok::Ch('+' | '-')) => {}
                _ => break,
            }
        }
        match terms.len() {
            0 => Err(ReadError::Empty),
            1 if !terms[0].0 => Ok(terms.remove(0).1),
            _ => Ok(Ex::Sum(terms)),
        }
    }

    fn stops(&self) -> bool {
        let bar = matches!(self.peek(), Some(Tok::Ch('|')))
            || matches!(self.peek(), Some(Tok::Cmd(c)) if c == "|");
        (bar && self.open > 0)
            || matches!(
                self.peek(),
                None | Some(Tok::Ch(
                    '+' | '-' | '=' | ')' | ']' | '}' | ',' | ';' | '.' | '<' | '>'
                ))
            )
    }

    /// `|…|` or `‖…‖`: the bar was read; read up to the closing one.
    fn norm(&mut self, close: &Tok) -> R<Ex> {
        self.open += 1;
        let e = self.sum();
        self.open -= 1;
        let e = e?;
        if self.next().as_ref() != Some(close) {
            return Err(ReadError::Unbalanced);
        }
        Ok(Ex::Abs(Box::new(e)))
    }

    fn product(&mut self) -> R<Option<Ex>> {
        let mut factors = Vec::new();
        while !self.stops() {
            if let Some(f) = self.factor()? {
                factors.push(f);
            }
        }
        if factors.is_empty() {
            return Ok(None);
        }
        Ok(Some(fold(factors)?))
    }

    fn factor(&mut self) -> R<Option<Ex>> {
        let Some(mut a) = self.atom()? else {
            return Ok(None);
        };
        loop {
            match self.peek() {
                Some(Tok::Ch('^')) => {
                    self.at += 1;
                    let g = self.group_tokens()?;
                    let e = Self::sub_reader(g).sum()?;
                    a = match a {
                        Ex::Nabla if e == Ex::Num("2".into()) => Ex::NablaSq,
                        a => Ex::Pow(Box::new(a), Box::new(e)),
                    };
                }
                Some(Tok::Ch('_')) => {
                    self.at += 1;
                    let g = self.group_tokens()?;
                    a = match a {
                        Ex::Sym { base, sub: None } => Ex::Sym {
                            base,
                            sub: Some(Self::text(&g)),
                        },
                        Ex::Min { var: None, body } => Ex::Min {
                            var: Some(Self::text(&g)),
                            body,
                        },
                        other => other,
                    };
                }
                Some(Tok::Ch('\'')) => return Err(ReadError::Unsupported("primes".into())),
                Some(Tok::Ch('(')) if matches!(a, Ex::Sym { .. }) => {
                    // f(x, t), V(x): a function of its arguments; k (a + b): a product.
                    let save = self.at;
                    self.at += 1;
                    let inner = self.list(')')?;
                    let args = match inner {
                        Ex::Tuple(v) => v,
                        e => vec![e],
                    };
                    if args.iter().all(is_coordinate) {
                        // u(x, t), V(x): the symbol itself, a field over the coordinates.
                    } else if args.len() > 1 {
                        let Ex::Sym { base, .. } = &a else {
                            return Err(ReadError::Unsupported("function name".into()));
                        };
                        a = Ex::Func {
                            name: base.clone(),
                            args,
                        };
                    } else {
                        self.at = save;
                        return Ok(Some(a));
                    }
                }
                _ => return Ok(Some(a)),
            }
        }
    }

    /// Items separated by commas up to `close`, as one expression or a tuple.
    fn list(&mut self, close: char) -> R<Ex> {
        let mut items = vec![self.sum()?];
        while self.eat(',') {
            items.push(self.sum()?);
        }
        if !self.eat(close) {
            return Err(ReadError::Unbalanced);
        }
        Ok(if items.len() == 1 {
            Ex::Group(Box::new(items.remove(0)))
        } else {
            Ex::Tuple(items)
        })
    }

    fn atom(&mut self) -> R<Option<Ex>> {
        let Some(t) = self.next() else {
            return Err(ReadError::Empty);
        };
        Ok(Some(match t {
            Tok::Num(n) => Ex::Num(n),
            Tok::Letter(l) => Ex::Sym { base: l, sub: None },
            Tok::Ch('(') => self.list(')')?,
            Tok::Ch('[') => self.list(']')?,
            Tok::Ch('{') => {
                let e = self.sum()?;
                if !self.eat('}') {
                    return Err(ReadError::Unbalanced);
                }
                Ex::Group(Box::new(e))
            }
            Tok::Ch('|') => self.norm(&Tok::Ch('|'))?,
            Tok::Ch('*') => Ex::Cdot,
            Tok::Ch('/') => {
                // a / b: the next factor divides.
                let d = self.factor()?.ok_or(ReadError::Empty)?;
                Ex::Pow(Box::new(d), Box::new(Ex::Num("-1".into())))
            }
            Tok::Ch(c) => return Err(ReadError::Unsupported(c.to_string())),
            Tok::Cmd(c) => return self.command(&c),
        }))
    }

    // One arm per command: long, but each arm is short and independent.
    #[allow(clippy::too_many_lines)]
    fn command(&mut self, c: &str) -> R<Option<Ex>> {
        Ok(Some(match c {
            "|" => self.norm(&Tok::Cmd("|".into()))?,
            "frac" => {
                let num = self.group_tokens()?;
                let den = self.group_tokens()?;
                if let Some(d) = derivative(&num, &den)? {
                    d
                } else {
                    let n = Self::sub_reader(num).sum()?;
                    let d = Self::sub_reader(den).sum()?;
                    Ex::Frac(Box::new(n), Box::new(d))
                }
            }
            "partial" => {
                // ∂_t, ∂_{xx}, ∂_x^2: an operator on what follows.
                let mut wrt = Vec::new();
                if self.eat('_') {
                    let g = self.group_tokens()?;
                    for t in &g {
                        if let Tok::Letter(l) = t {
                            wrt.push(l.clone());
                        }
                    }
                }
                if self.eat('^') {
                    let g = self.group_tokens()?;
                    let n: usize = Self::text(&g).parse().unwrap_or(1);
                    if let Some(v) = wrt.last().cloned() {
                        wrt.extend(std::iter::repeat_n(v, n.saturating_sub(1)));
                    }
                }
                if wrt.is_empty() {
                    return Err(ReadError::Unsupported("∂ without a variable".into()));
                }
                Ex::OpD(wrt)
            }
            "nabla" => Ex::Nabla,
            "Delta" => Ex::NablaSq,
            "cdot" => Ex::Cdot,
            "times" => Ex::Cross,
            "mathrm" | "mathit" | "mathcal" | "mathscr" | "mathsf" => {
                let g = self.group_tokens()?;
                let t = Self::text(&g);
                if t == "d" || t == "i" || t.chars().count() == 1 {
                    Ex::Sym { base: t, sub: None }
                } else if WORDS.contains(&t.as_str()) {
                    return Ok(None);
                } else {
                    return self.command(&t);
                }
            }
            "text" | "textrm" | "mbox" => {
                self.group_tokens()?;
                return Ok(None);
            }
            "operatorname" => {
                let g = self.group_tokens()?;
                return self.command(&Self::text(&g));
            }
            "dot" | "ddot" => {
                let g = self.group_tokens()?;
                let f = Self::sub_reader(g).sum()?;
                let n = if c == "dot" { 1 } else { 2 };
                Ex::Deriv {
                    f: Box::new(f),
                    wrt: vec!["t".into(); n],
                }
            }
            "arg" => {
                // \arg\min: the minimum's argument, read as the minimum.
                if matches!(self.peek(), Some(Tok::Cmd(m)) if m == "min") {
                    self.at += 1;
                }
                return self.command("min");
            }
            "min" | "argmin" | "minimize" => {
                let mut var = None;
                if self.eat('_') {
                    let g = self.group_tokens()?;
                    // The variable as a symbol (\mathbf{w} is w), else its text.
                    var = Some(match Self::sub_reader(g.clone()).sum() {
                        Ok(Ex::Sym { base, sub, .. }) => {
                            sub.map_or(base.clone(), |s| format!("{base}_{s}"))
                        }
                        _ => Self::text(&g),
                    });
                }
                let body = self.sum()?;
                Ex::Min {
                    var,
                    body: Box::new(body),
                }
            }
            "sqrt" => {
                if self.peek() == Some(&Tok::Ch('[')) {
                    return Err(ReadError::Unsupported("a root of another degree".into()));
                }
                let g = self.group_tokens()?;
                Ex::Func {
                    name: c.to_owned(),
                    args: vec![Self::sub_reader(g).sum()?],
                }
            }
            f if FUNCTIONS.contains(&f) => {
                let a = self.factor()?.ok_or(ReadError::Empty)?;
                Ex::Func {
                    name: f.to_owned(),
                    args: vec![a],
                }
            }
            other => return Err(ReadError::Unsupported(format!("\\{other}"))),
        }))
    }
}

/// Coordinates by name: what derivatives are usually taken by.
pub(crate) fn is_coordinate_name(n: &str) -> bool {
    matches!(
        n,
        "x" | "y" | "z" | "t" | "r" | "s" | "theta" | "tau" | "xi" | "eta"
    )
}

fn is_coordinate(e: &Ex) -> bool {
    matches!(e, Ex::Sym { base, sub: None } if is_coordinate_name(base))
        || matches!(e, Ex::Group(g) if is_coordinate(g))
}

/// `\frac{∂² T}{∂x²}`, `\frac{dy}{dt}`, `\frac{∂}{∂t}`: a derivative, or `None` when the
/// fraction is no derivative.
fn derivative(num: &[Tok], den: &[Tok]) -> R<Option<Ex>> {
    let marker_d = |t: &Tok| matches!(t, Tok::Letter(l) if l == "d");
    if !is_marker(num.first()) || !is_marker(den.first()) {
        return Ok(None);
    }
    // d/dt is a derivative only when the denominator is d followed by a variable.
    if marker_d(&num[0]) && !marker_d(&den[0]) {
        return Ok(None);
    }
    let mut wrt = Vec::new();
    let mut r = Reader::new(den.to_vec());
    while !r.done() {
        if !is_marker(r.peek()) {
            return Ok(None);
        }
        r.at += 1;
        let v = match r.next() {
            Some(Tok::Letter(l)) => l,
            Some(Tok::Ch('{')) => {
                r.at -= 1;
                Reader::text(&r.group_tokens()?)
            }
            _ => return Ok(None),
        };
        let mut n = 1;
        if r.eat('^') {
            n = Reader::text(&r.group_tokens()?).parse().unwrap_or(1);
        }
        wrt.extend(std::iter::repeat_n(v, n));
    }
    if wrt.is_empty() {
        return Ok(None);
    }
    let mut r = Reader::new(num[1..].to_vec());
    if r.eat('^') {
        r.group_tokens()?;
    }
    if r.done() {
        return Ok(Some(Ex::OpD(wrt)));
    }
    let f = r.sum()?;
    Ok(Some(Ex::Deriv {
        f: Box::new(f),
        wrt,
    }))
}

/// Apply the operators of a product to what stands to their right, then read `X · ∇Y` as
/// advection and other dots as products.
fn fold(factors: Vec<Ex>) -> R<Ex> {
    let factors: Vec<Ex> = factors
        .into_iter()
        .map(|f| match f {
            Ex::Group(g) if matches!(*g, Ex::AdvOp(_)) => *g,
            f => f,
        })
        .collect();
    let mut right: Vec<Ex> = Vec::new();
    for f in factors.into_iter().rev() {
        let rest = |right: &mut Vec<Ex>| -> Ex {
            let mut r: Vec<Ex> = std::mem::take(right);
            r.reverse();
            if r.len() == 1 {
                r.remove(0)
            } else {
                Ex::Prod(r)
            }
        };
        let applied = match f {
            Ex::OpD(wrt) if !right.is_empty() => Ex::Deriv {
                f: Box::new(rest(&mut right)),
                wrt,
            },
            Ex::NablaSq if !right.is_empty() => Ex::Lap(Box::new(rest(&mut right))),
            Ex::AdvOp(x) if !right.is_empty() => Ex::Adv(x, Box::new(rest(&mut right))),
            Ex::Nabla if !right.is_empty() => match right.last() {
                Some(Ex::Cdot) => {
                    right.pop();
                    Ex::Div(Box::new(rest(&mut right)))
                }
                Some(Ex::Cross) => {
                    right.pop();
                    Ex::Curl(Box::new(rest(&mut right)))
                }
                _ => Ex::Grad(Box::new(rest(&mut right))),
            },
            f => f,
        };
        right.push(applied);
    }
    right.reverse();
    // (X · ∇) as an operator, X · ∇Y as advection, other dots and crosses as products.
    if right.len() == 3 && right[1] == Ex::Cdot && right[2] == Ex::Nabla {
        return Ok(Ex::AdvOp(Box::new(right.remove(0))));
    }
    let mut out: Vec<Ex> = Vec::new();
    let mut it = right.into_iter().peekable();
    while let Some(f) = it.next() {
        match f {
            Ex::Cdot | Ex::Cross => {
                if let (Some(Ex::Grad(_)), Some(x)) = (it.peek(), out.last())
                    && !matches!(x, Ex::Num(_))
                {
                    let x = out.pop().ok_or(ReadError::Empty)?;
                    let Some(Ex::Grad(y)) = it.next() else {
                        return Err(ReadError::Empty);
                    };
                    out.push(Ex::Adv(Box::new(x), y));
                }
            }
            Ex::OpD(_) | Ex::Nabla | Ex::NablaSq | Ex::AdvOp(_) => {
                return Err(ReadError::Unsupported(
                    "an operator with nothing to act on".into(),
                ));
            }
            f => out.push(f),
        }
    }
    Ok(if out.len() == 1 {
        out.remove(0)
    } else {
        Ex::Prod(out)
    })
}
