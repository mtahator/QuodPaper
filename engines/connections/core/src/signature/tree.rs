//! Tree edit distance between normal forms (Zhang and Shasha, unit costs): close forms that do
//! not hash alike are compared by how many nodes must be changed, added or removed.

/// An ordered tree, flattened in post-order.
struct Flat {
    labels: Vec<String>,
    /// Post-order index of each node's leftmost leaf.
    leftmost: Vec<usize>,
}

#[derive(Debug)]
struct Node {
    label: String,
    children: Vec<Node>,
}

/// The tree of a normal form: the equation, its terms (sign and constant), their factors and the
/// operators inside them. `Dt(f) - c*Lap(f) = 0` is
/// `eq(+(Dt(f)), -(c, Lap(f)))`.
fn parse(normal: &str) -> Node {
    let body = normal.trim_end_matches(" = 0");
    let (root, body) = match body
        .strip_prefix("LeastSq(")
        .and_then(|b| b.strip_suffix(')'))
    {
        Some(inner) => ("lsq", inner),
        None => ("eq", body),
    };
    let mut terms = Vec::new();
    let mut sign = "+".to_owned();
    for part in body.split(' ') {
        match part {
            "+" | "-" => part.clone_into(&mut sign),
            "" => {}
            p => {
                let (s, p) = match p.strip_prefix('-') {
                    Some(rest) => ("-".to_owned(), rest),
                    None => (sign.clone(), p),
                };
                terms.push(Node {
                    label: s,
                    children: factors(p),
                });
                "+".clone_into(&mut sign);
            }
        }
    }
    Node {
        label: root.into(),
        children: terms,
    }
}

/// Factors of a product, each an operator tree.
fn factors(p: &str) -> Vec<Node> {
    split_top(p, '*').into_iter().map(|f| factor(&f)).collect()
}

fn factor(f: &str) -> Node {
    match f.find('(') {
        Some(i) if f.ends_with(')') => {
            let args = &f[i + 1..f.len() - 1];
            let mut children = Vec::new();
            for a in split_top(args, ',') {
                children.extend(factors(&a));
            }
            Node {
                label: f[..i].to_owned(),
                children,
            }
        }
        _ => Node {
            label: f.to_owned(),
            children: Vec::new(),
        },
    }
}

/// Split at `sep` outside brackets.
fn split_top(s: &str, sep: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    for c in s.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if c == sep && depth == 0 {
            out.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn flatten(n: &Node, f: &mut Flat) -> usize {
    let mut first = None;
    for c in &n.children {
        let l = flatten(c, f);
        first.get_or_insert(l);
    }
    let me = f.labels.len();
    f.labels.push(n.label.clone());
    f.leftmost.push(first.unwrap_or(me));
    f.leftmost[me]
}

fn flat(normal: &str) -> Flat {
    let mut f = Flat {
        labels: Vec::new(),
        leftmost: Vec::new(),
    };
    flatten(&parse(normal), &mut f);
    f
}

/// Nodes with no later node of the same leftmost leaf.
fn keyroots(f: &Flat) -> Vec<usize> {
    let n = f.labels.len();
    (0..n)
        .filter(|&i| !(i + 1..n).any(|j| f.leftmost[j] == f.leftmost[i]))
        .collect()
}

/// The number of node changes, additions and removals that turn one tree into the other.
fn edit_distance(a: &Flat, b: &Flat) -> usize {
    let (n, m) = (a.labels.len(), b.labels.len());
    let mut td = vec![vec![0usize; m]; n];
    for &i in &keyroots(a) {
        for &j in &keyroots(b) {
            let (li, lj) = (a.leftmost[i], b.leftmost[j]);
            let (rows, cols) = (i - li + 2, j - lj + 2);
            let mut fd = vec![vec![0usize; cols]; rows];
            for x in 1..rows {
                fd[x][0] = fd[x - 1][0] + 1;
            }
            for y in 1..cols {
                fd[0][y] = fd[0][y - 1] + 1;
            }
            for x in 1..rows {
                for y in 1..cols {
                    let (ai, bj) = (li + x - 1, lj + y - 1);
                    let del = fd[x - 1][y] + 1;
                    let ins = fd[x][y - 1] + 1;
                    if a.leftmost[ai] == li && b.leftmost[bj] == lj {
                        let change = fd[x - 1][y - 1] + usize::from(a.labels[ai] != b.labels[bj]);
                        fd[x][y] = del.min(ins).min(change);
                        td[ai][bj] = fd[x][y];
                    } else {
                        let px = a.leftmost[ai] - li;
                        let py = b.leftmost[bj] - lj;
                        fd[x][y] = del.min(ins).min(fd[px][py] + td[ai][bj]);
                    }
                }
            }
        }
    }
    td[n - 1][m - 1]
}

/// The tree edit distance of two normal forms over the size of the larger tree: 0 for the same
/// form, 1 for nothing in common.
pub(super) fn normalised_distance(a: &str, b: &str) -> f64 {
    let (fa, fb) = (flat(a), flat(b));
    let d = edit_distance(&fa, &fb);
    let size = fa.labels.len().max(fb.labels.len()).max(1);
    // Trees here have at most a few dozen nodes: the conversion is exact.
    let as_f64 = |n: usize| f64::from(u32::try_from(n).unwrap_or(u32::MAX));
    (as_f64(d) / as_f64(size)).min(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_edit_distance_counts_the_changed_nodes() {
        assert!(normalised_distance("Lap(f) = 0", "Lap(f) = 0").abs() < 1e-12);
        // eq, +, Lap, f against eq, +, Lap, f, +, s: two nodes added out of six.
        let d = normalised_distance("Lap(f) = 0", "Lap(f) + s = 0");
        assert!((d - 2.0 / 6.0).abs() < 1e-9, "{d}");
        // One label changed: Lap → Grad.
        let d = normalised_distance("Lap(f) = 0", "Grad(f) = 0");
        assert!((d - 0.25).abs() < 1e-9, "{d}");
        let far = normalised_distance("Lap(f) = 0", "LeastSq(M*f + s)");
        assert!(far > 0.5, "{far}");
    }

    #[test]
    fn normal_forms_become_trees() {
        let t = parse("Dt(f) - c*Lap(f) + s = 0");
        assert_eq!(t.label, "eq");
        assert_eq!(
            t.children
                .iter()
                .map(|c| c.label.as_str())
                .collect::<Vec<_>>(),
            ["+", "-", "+"]
        );
        assert_eq!(
            t.children[1]
                .children
                .iter()
                .map(|c| c.label.as_str())
                .collect::<Vec<_>>(),
            ["c", "Lap"]
        );
        let t = parse("Dt(f) + c*Adv(f,f) = 0");
        assert_eq!(t.children[1].children[1].children.len(), 2);
    }
}
