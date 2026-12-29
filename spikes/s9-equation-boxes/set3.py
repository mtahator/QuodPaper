"""The third set: the documents of the first two in the letters of newtx (Times), and one more with
Greek capitals and other alphabets. For the check of the LaTeX, not for the finder."""

import re

import set1
import set2
from make import Text, eq

# Takes the place of the packages that every other document has.
PREAMBLE = r"""
\usepackage[T1]{fontenc}\usepackage{amsmath}\usepackage{newtxtext,newtxmath}\usepackage{bm,xcolor,array}
"""

LETTERS = [
    r"\Delta q=\sum_{i=1}^{n}k_{i}x_{i}+b",
    r"E=\frac{1}{2}mv^{2}+\Omega p",
    r"\Gamma=\frac{a+b}{c}-\Delta h",
    r"y=ax^{2}+bx+c",
    r"\alpha+\beta=\Delta T",
    r"\nabla\cdot u=\Phi+\Psi",
    r"\frac{\partial u}{\partial t}=\Delta u+f",
    r"x\in\mathbb{R}^{n}",
    r"\mathfrak{g}=\mathfrak{h}+\mathfrak{a}",
    r"\mathcal{L}=\mathbb{E}+\Lambda",
    r"\boldsymbol{\Delta}=\mathbf{A}+\mathbf{b}",
    r"i\hbar\Theta=H+\Xi",
]


def newtx(doc):
    own = re.sub(r"\\usepackage(\[[^]]*\])?\{(times|lmodern|fontenc|palatino|bookman|helvet)\}", "", doc.get("preamble", ""))
    return {**doc, "name": "n-" + doc["name"], "preamble": own}


def letters():
    text = Text(5)
    return [b for i, e in enumerate(LETTERS, 1) for b in (text(3), eq(e, str(i)))]


DOCUMENTS = [newtx(d) for d in set1.DOCUMENTS + set2.DOCUMENTS if d.get("engine", "pdflatex") == "pdflatex"]
DOCUMENTS.append({"name": "n-greek", "blocks": letters()})
