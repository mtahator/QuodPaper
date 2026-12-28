"""Build made-up documents whose equations are known: text, number, page and box.

    python make.py <set> <out-dir>        # set1, set2: the modules beside this file

A document is a list of blocks: strings are LaTeX text, `eq(...)`, `rows(...)` are displayed
equations. Each document is built twice from one source. Only the values of the colours differ, so
both have the same layout: in the coloured one every equation and every number has a colour of its
own, and its pixels give the box. The black one is what the app gets.

Needs a LaTeX that is there already (nothing is installed) and PyMuPDF.
"""

import importlib
import json
import random
import re
import subprocess
import sys
from pathlib import Path

import fitz
import numpy as np

DPI = 144


class Eq:
    """One displayed block. `units`: the equations in it, one for each printed number."""

    def __init__(self, env, rows, tags):
        self.env, self.rows, self.tags = env, rows, tags


def eq(latex, number=None, *tags):
    """One equation on one line (or in one environment of its own)."""
    return Eq("equation", [([latex], number)], tags)


def rows(env, lines, *tags):
    """Several lines: `lines` = [(cells, number)]. A line without a number belongs to the next
    numbered one, or to the last before it when none follows."""
    return Eq(env, [([c] if isinstance(c, str) else list(c), n) for c, n in lines], tags)


SENTENCES = [
    "We assume that the field $%s$ is smooth and that its mean stays bounded on every interval.",
    "The value of $%s$ is kept fixed in this section, and only the slow part of the motion is studied.",
    "Table entries that depend on $%s$ were measured three times, and the middle value was kept.",
    "This choice is not the only one, but it keeps the notation short and the proof simple.",
    "A larger step makes the scheme faster, while the error grows with $%s$ as one expects.",
    "Here the first term describes the storage and the second one the exchange with the surroundings.",
    "It follows that $%s$ holds for all indices, which we use without further comment below.",
    "The remaining part is small, since the samples are independent and have the same spread.",
    "In practice the sum is cut after a few hundred terms, and nothing visible changes after that.",
    "Readers who know this result may go on to the next section, where $%s$ is replaced by its estimate.",
    "The same argument was used for thin plates and for the flow in narrow channels.",
    "We write $%s$ for the norm of the difference, and we drop the index when it is clear.",
    "Two cases have to be told apart, because the sign of the slope decides which branch is taken.",
    "None of the constants depends on the size of the grid, so the bound is uniform in $%s$.",
    "The observed spread is close to that of the model, although the tails are a little heavier.",
]
INLINE = [
    r"u(x,t)", r"\alpha_{k}", r"\sigma^{2}/n", r"x_{i}\le y_{i}", r"\sum_{i=1}^{n}w_{i}=1", r"\|e_{h}\|",
    r"\lambda>0", r"\frac{a}{b}", r"f'(x)=0", r"\mathbf{A}^{\top}\mathbf{A}", r"O(h^{2})", r"p(z\mid x)",
]


class Text:
    """Made-up prose, the same at every run."""

    def __init__(self, seed):
        self.r = random.Random(seed)

    def __call__(self, n=4):
        out = []
        for s in self.r.sample(SENTENCES, n):
            out.append(s % self.r.choice(INLINE) if "%s" in s else s)
        return " ".join(out)


PREAMBLE = r"""
\usepackage{amsmath,amssymb,bm,xcolor,array}
"""


def source(doc, coloured, packages=PREAMBLE):
    """The LaTeX of a document and its equations."""
    truth, body, defs = [], [], []

    def colour(i, number):
        # The value of the first two channels tells the equation; the third what it is.
        rgb = (8 * (i % 30) + 12, 8 * (i // 30) + 12, 40 if number else 200) if coloured else (0, 0, 0)
        name = f"{'n' if number else 'e'}{i}"
        defs.append(rf"\definecolor{{{name}}}{{RGB}}{{{rgb[0]},{rgb[1]},{rgb[2]}}}")
        return name

    for block in doc["blocks"]:
        if isinstance(block, str):
            body.append(block)
            continue
        lines, start = [], len(truth)
        # Which equation a line belongs to.
        owner, i = [], start
        numbered = [n is not None for _, n in block.rows]
        for k, (_, n) in enumerate(block.rows):
            owner.append(i)
            if n is not None and any(numbered[k + 1 :]):
                i += 1
        for unit in range(start, i + 1):
            mine = [k for k, o in enumerate(owner) if o == unit]
            truth.append(
                {
                    "latex": [" & ".join(block.rows[k][0]) for k in mine],
                    "number": next((block.rows[k][1] for k in mine if block.rows[k][1]), None),
                    "tags": list(block.tags) + (["lines"] if len(mine) > 1 else []) + (["beside"] if len(set(owner)) > 1 else []),
                }
            )
        names = {u: (colour(u, False), colour(u, True)) for u in set(owner)}
        for (cells, n), o in zip(block.rows, owner):
            e, num = names[o]
            line = " & ".join(rf"\begingroup\color{{{e}}}{c}\endgroup" if c.strip() else "" for c in cells)
            line += rf"\tag*{{\color{{{num}}}({n})}}" if n is not None else (r"\notag" if block.env != "equation" else "")
            lines.append(line)
        env = block.env
        if env == "equation" and block.rows[0][1] is None:
            env = "equation*"
        body.append(rf"\begin{{{env}}}" + "\n" + " \\\\\n".join(lines) + "\n" + rf"\end{{{env}}}" + "%")
    text = "\n".join(
        [
            rf"\documentclass[{doc.get('options', '11pt')}]{{{doc.get('class', 'article')}}}",
            packages,
            doc.get("preamble", ""),
            *defs,
            r"\begin{document}",
            *body,
            r"\end{document}",
        ]
    )
    return text, truth


def build(folder, name, text, engine):
    (folder / f"{name}.tex").write_text(text, encoding="utf-8")
    for _ in range(2):
        done = subprocess.run(
            [engine, "--disable-installer", "-interaction=nonstopmode", "-halt-on-error", f"{name}.tex"],
            cwd=folder,
            capture_output=True,
        )
        if done.returncode:
            log = (folder / f"{name}.log").read_text(encoding="latin-1")
            sys.exit(f"{name}: " + "\n".join(re.findall(r"^!.*(?:\n.*){4}", log, re.M)[:3]))


def boxes(pdf, truth):
    """Where the pixels of every equation are: [{page, box, number_box}] for each."""
    fitz.TOOLS.set_aa_level(0)
    found = [[] for _ in truth]
    with fitz.open(pdf) as d:
        for p, page in enumerate(d, 1):
            pix = page.get_pixmap(dpi=DPI)
            a = np.frombuffer(pix.samples, np.uint8).reshape(pix.height, pix.width, pix.n)[:, :, :3].astype(int)
            of = np.round((a[:, :, 0] - 12) / 8) + 30 * np.round((a[:, :, 1] - 12) / 8)
            grey = (abs(a[:, :, 0] - a[:, :, 1]) < 3) & (abs(a[:, :, 1] - a[:, :, 2]) < 3)
            for i in range(len(truth)):
                part = {}
                for what, blue in (("box", 200), ("number_box", 40)):
                    ys, xs = np.nonzero(~grey & (of == i) & (abs(a[:, :, 2] - blue) < 6))
                    if len(xs):
                        s = 72 / DPI
                        part[what] = [round(float(v), 1) for v in (xs.min() * s, ys.min() * s, (xs.max() + 1) * s, (ys.max() + 1) * s)]
                if "box" in part:
                    found[i].append({"page": p, **part})
    return found


def main():
    which, out = sys.argv[1], Path(sys.argv[2]).resolve()
    out.mkdir(parents=True, exist_ok=True)
    everything = {}
    documents = importlib.import_module(which)
    packages = getattr(documents, "PREAMBLE", PREAMBLE)
    for doc in documents.DOCUMENTS:
        name, engine = doc["name"], doc.get("engine", "pdflatex")
        text, truth = source(doc, True, packages)
        build(out, f"{name}-colour", text, engine)
        build(out, name, source(doc, False, packages)[0], engine)
        for t, at in zip(truth, boxes(out / f"{name}-colour.pdf", truth)):
            t["at"] = at
        lost = [t["latex"] for t in truth if not t["at"]]
        if lost:
            sys.exit(f"{name}: not found in the coloured page: {lost}")
        everything[name] = truth
        print(name, len(truth), "equations")
    (out / "truth.json").write_text(json.dumps(everything, indent=1), encoding="utf-8")


if __name__ == "__main__":
    main()
