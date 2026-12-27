//! `MathML` as a tree: just enough of a reader for what the formula drawer writes.

/// An element with its attributes, its children and the text directly in it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Node {
    /// The name of the element (`mi`).
    pub tag: String,
    /// Attributes, as written.
    pub attrs: Vec<(String, String)>,
    /// The elements in it.
    pub kids: Vec<Node>,
    /// The text before its first child.
    pub text: String,
}

impl Node {
    /// An attribute.
    #[must_use]
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|a| a.0 == name)
            .map(|a| a.1.as_str())
    }

    /// Every element from here down, in the order of the text.
    pub fn each<'a>(&'a self, f: &mut dyn FnMut(&'a Node)) {
        f(self);
        for k in &self.kids {
            k.each(f);
        }
    }

    /// An element that holds signs.
    #[must_use]
    pub fn holds_signs(&self) -> bool {
        matches!(self.tag.as_str(), "mi" | "mn" | "mo" | "mtext")
    }
}

/// Deeper formulas are not read.
const DEEPEST: usize = 200;

/// The `<math>` of `m`; nothing when it is not well formed.
#[must_use]
pub fn read(m: &str) -> Option<Node> {
    let from = m.find("<math")?;
    let to = from + m[from..].find("</math>")? + "</math>".len();
    let mut rest = &m[from..to];
    let mut open: Vec<Node> = Vec::new();
    loop {
        let at = rest.find('<')?;
        let text = unescape(&rest[..at]);
        if let Some(n) = open.last_mut()
            && n.kids.is_empty()
        {
            n.text.push_str(&text);
        }
        let end = at + rest[at..].find('>')?;
        let inner = &rest[at + 1..end];
        rest = &rest[end + 1..];
        let done = if let Some(name) = inner.strip_prefix('/') {
            let n = open.pop()?;
            if n.tag != name.trim() {
                return None;
            }
            Some(n)
        } else {
            let alone = inner.ends_with('/');
            let n = element(inner.trim_end_matches('/'))?;
            if alone {
                Some(n)
            } else {
                open.push(n);
                if open.len() > DEEPEST {
                    return None;
                }
                None
            }
        };
        if let Some(n) = done {
            match open.last_mut() {
                Some(p) => p.kids.push(n),
                None => return Some(n),
            }
        }
    }
}

fn element(s: &str) -> Option<Node> {
    let s = s.trim();
    let cut = s.find(char::is_whitespace).unwrap_or(s.len());
    let mut n = Node {
        tag: s[..cut].to_string(),
        ..Node::default()
    };
    let mut rest = s[cut..].trim_start();
    while !rest.is_empty() {
        let eq = rest.find('=')?;
        let name = rest[..eq].trim().to_string();
        let v = rest[eq + 1..].trim_start();
        let quote = v.chars().next().filter(|q| matches!(q, '"' | '\''))?;
        let end = 1 + v[1..].find(quote)?;
        n.attrs.push((name, unescape(&v[1..end])));
        rest = v[end + 1..].trim_start();
    }
    Some(n)
}

fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.find(';').filter(|e| *e < 12);
        let named = end.and_then(|e| {
            Some((
                e,
                match &rest[1..e] {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    "apos" => '\'',
                    "nbsp" => '\u{a0}',
                    n => {
                        let n = n.strip_prefix('#')?;
                        let code = match n.strip_prefix(['x', 'X']) {
                            Some(h) => u32::from_str_radix(h, 16).ok()?,
                            None => n.parse().ok()?,
                        };
                        char::from_u32(code)?
                    }
                },
            ))
        });
        if let Some((e, c)) = named {
            out.push(c);
            rest = &rest[e + 1..];
        } else {
            out.push('&');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mathml_is_read_with_its_attributes_and_entities() {
        let n = read(r#"<span><math xmlns="x"><mrow><mi mathvariant="bold">x</mi><mo>&lt;</mo><mspace width="1em"/><mo>&#x27;</mo></mrow></math></span>"#).unwrap();
        assert_eq!(n.tag, "math");
        let row = &n.kids[0];
        assert_eq!(row.kids.len(), 4);
        assert_eq!(row.kids[0].attr("mathvariant"), Some("bold"));
        assert_eq!(row.kids[1].text, "<");
        assert_eq!(row.kids[3].text, "'");
        assert_eq!(read("<math><mi>x</mo></math>"), None);
        assert_eq!(read("nothing"), None);
    }
}
