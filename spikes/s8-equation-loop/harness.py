"""Equation harness: keeps our LaTeX and corrects only what differs from the printed formula.
round: draw -> compare with the characters of the PDF -> the model sees both pictures -> small edits -> guard -> again.
It stops by itself: confirmed the same, going round in circles, or nothing gained; `most` is only a safety limit."""

import base64
import difflib
import io
import json
import os
import re
import sys
import threading
import time
import urllib.error
import urllib.request
from collections import Counter
from concurrent.futures import ThreadPoolExecutor

import numpy as np
from PIL import Image

from draw import accs, bag, close, draw, loose, pacc, shape, signs
from levels import far_levels, off_levels, our_levels, pdf_levels, say_levels
from picture import sim

E = os.environ
LK = threading.Lock()
USE = Counter()


def png(a):
    b = io.BytesIO()
    Image.fromarray(a).save(b, "PNG")
    return {
        "type": "image_url",
        "image_url": {
            "url": "data:image/png;base64," + base64.b64encode(b.getvalue()).decode(),
            "detail": "high",
        },
    }


def txt(s):
    return {"type": "text", "text": s}


def ask(system, parts, effort, use):
    q = {
        "model": E["EP_BENCH_MODEL"],
        "messages": [{"role": "system", "content": system}, {"role": "user", "content": parts}],
        "max_completion_tokens": 6000,
    }
    if effort:
        q["reasoning_effort"] = effort
    for k in range(3):
        try:
            t = time.time()
            r = json.load(
                urllib.request.urlopen(
                    urllib.request.Request(
                        E["EP_BENCH_URL"].rstrip("/") + "/chat/completions",
                        json.dumps(q).encode(),
                        {
                            "Content-Type": "application/json",
                            "Authorization": "Bearer " + E["EP_BENCH_KEY"],
                            "User-Agent": "curl/8.0",
                        },
                    ),
                    timeout=100,
                )
            )
            use["calls"] += 1
            use["in"] += r["usage"]["prompt_tokens"]
            use["out"] += r["usage"]["completion_tokens"]
            use["sec"] += time.time() - t
            return r["choices"][0]["message"]["content"] or ""
        except urllib.error.HTTPError as e:
            e.read()
            use["http%d" % e.code] += 1
            time.sleep(3 * (k + 1))
        except Exception:
            use["fail"] += 1
            time.sleep(3)
    return ""


COPY = """The printed picture is the only truth. You are a copyist, not an author: never improve, complete, simplify or repair the formula, even when it looks like a printing mistake (an unpaired bracket, a strange index, a small letter where a capital is usual). """
FIX = (
    """You are a proofreader for LaTeX that a small program read from a printed formula. You see the printed formula and our LaTeX as it is drawn, and you correct our LaTeX only where the two differ.
"""
    + COPY
    + """Everything that already agrees stays untouched, character for character: do not restyle, reorder or reformat it.

Compare sign by sign, line by line, from left to right, and for every sign check: which letter and capital or small; its indices (i or j, one missing, on the wrong sign or level); accents and lines over or under it (dot, two dots, hat, tilde, bar, breve, underline) and how far they reach; bold, script, fraktur or double-struck letters; signs that look alike (nu and v, single and double bars, = and the triple bar, not-equal and not-congruent, arrow kinds, plain dot and centred dot); brackets, also unpaired ones; what is above and below fractions and sums (\\prod and \\sum are big signs, not the letters Pi and Sigma); rows and columns.
No difference: font, size, line thickness, spacing, alignment of columns, size of brackets, \\frac or \\tfrac.

Answer in exactly one of these ways.
1. Nothing differs: only the word SAME
2. Something differs: one block for each difference, nothing else
<<<<
the piece of our LaTeX to change, copied exactly, long enough to occur only once
====
what stands there instead
>>>>
Keep each piece as short as possible. Use only amsmath, amssymb, mathrsfs and \\bm. No equation number."""
)
WRITE = (
    """You copy a printed formula into LaTeX. """
    + COPY
    + """Use only amsmath, amssymb, mathrsfs and \\bm; one aligned block for several lines; no equation number. If a draft is given, keep its parts that are right. Look closely at small signs: indices, accents, underlines, bold, script and fraktur letters, single and double bars. Answer only with the LaTeX in one ``` block."""
)
AB = (
    """Two LaTeX versions of a printed formula differ in a few places. Look at the printed formula and decide which version, as drawn, is printed there. """
    + COPY
    + """Answer with one letter only: A or B."""
)


def apart(a, b):
    return (
        0
        if a == b
        else sum(
            max(j - i, l - k)
            for t, i, j, k, l in difflib.SequenceMatcher(None, a, b, autojunk=False).get_opcodes()
            if t != "equal"
        )
    )


def where(l, a):  # the places a too short piece stands at, with their surroundings
    return ", ".join(
        "`" + l[max(0, m.start() - 8) : m.end() + 8].replace("\n", " ") + "`"
        for m in list(re.finditer(re.escape(a), l))[:6]
    )


def fence(s):
    m = re.search(r"```(?:latex|tex)?\s*(.*?)```", s, re.S)
    s = (m[1] if m else s).strip()
    return re.sub(r"^\s*(\$\$|\\\[|\$)|(\$\$|\\\]|\$)\s*$", "", s).strip()


def edits(s):
    return [
        (a.strip("\n"), b.strip("\n"))
        for a, b in re.findall(r"<{3,}[ \t]*\n(.*?)\n={3,}[ \t]*\n(.*?)\n?>{3,}", s, re.S)
    ]


def put(l, ed):
    bad = []
    for a, b in ed:
        a1 = a.strip()
        n = l.count(a1)
        if n != 1 and a1:  # spaces may differ
            rx = r"\s*".join(re.escape(c) for c in re.findall(r"\\[a-zA-Z]+|\S", a1))
            m = list(re.finditer(rx, l))
            if len(m) == 1:
                a1 = m[0][0]
                n = 1
        if n == 1:
            i = l.index(a1)
            e = i + len(a1)
            b = b.strip()
            sp = " " if re.search(r"\\[a-zA-Z]+$", b) and re.match(r"[a-zA-Z]", l[e:]) else ""
            b = (" " if re.match(r"[a-zA-Z]", b) and re.search(r"\\[a-zA-Z]+$", l[:i]) else "") + b
            l = l[:i] + b + sp + l[e:]
        else:
            bad.append((a1, "not found" if n == 0 else f"occurs {n} times"))
    return l, bad


class Text:  # the characters the PDF itself holds; useful also when a few are garbled
    def __init__(s, chars):
        s.b = bag(chars or "")
        s.n = sum(s.b.values())

    def diff(s, m):
        d = signs(m)
        a, b = +(s.b - d), +(d - s.b)
        for big, as_ in (
            ("∫", "ZR"),
            ("Σ", "XP"),
            ("Π", "YQ"),
            ("(", "\x00"),
        ):  # big signs lie in many PDFs under a letter's name
            for l in as_:
                n = min(a[l], b[big])
                a[l] -= n
                b[big] -= n
        return +a, +b

    def far(s, m):
        a, b = s.diff(m)
        return sum(a.values()) + sum(b.values())

    def good(s, m):
        d = signs(m)
        return s.n >= 8 and sum((s.b & d).values()) >= 0.8 * max(s.n, sum(d.values()))


def over(T, m):
    d = signs(m)
    return sum((T.b & d).values()) / max(1, T.n, sum(d.values()))


def strict(m):
    return re.sub(r"&+", "", shape(m))


def off(a, b):
    return sum((a - b).values()) + sum((b - a).values())


def az(c):
    return {k for k in c if k.isascii() and k.isalnum()}


def undot(l, T, chars):  # a dot over i or j that the PDF does not hold is the letter's own dot
    m = draw(l)[2]
    if not m or not T.good(m) or pacc(chars)["dot"]:
        return l
    n = re.sub(r"\\dot\s*\{?\s*(?:\\([ij])math|([ij]))(?![a-zA-Z])\s*\}?", lambda q: (q[1] or q[2]) + " ", l)
    return n if n != l and draw(n)[2] and n.count("{") == n.count("}") else l


def say(c):
    return " ".join(f"{k}" + (f"×{n}" if n > 1 else "") for k, n in sorted(c.items()))


def fit(a, w):
    return (
        a
        if a.shape[1] <= w
        else np.array(
            Image.fromarray(a).resize((w, max(1, round(a.shape[0] * w / a.shape[1]))), Image.LANCZOS)
        )
    )


def big(a, f):
    return np.array(Image.fromarray(a).resize((round(a.shape[1] * f), round(a.shape[0] * f)), Image.LANCZOS))


def pairs(c, p, n):  # the same part of both, one over the other, enlarged
    p = big(p, c.shape[1] / p.shape[1])
    W = c.shape[1]
    out = []
    for i in range(n):
        x0 = max(0, int(W * i / n - W * 0.03))
        x1 = min(W, int(W * (i + 1) / n + W * 0.03))
        a, b = c[:, x0:x1], p[:, x0:x1]
        S = np.vstack(
            [
                a,
                np.full((14, a.shape[1]), 255, np.uint8),
                np.full((3, a.shape[1]), 120, np.uint8),
                np.full((14, a.shape[1]), 255, np.uint8),
                b,
            ]
        )
        out.append(big(S, min(2.2, 1100 / S.shape[1])))
    return out


def tidy(l):  # plainer LaTeX that is drawn the same; free of charge
    o = l
    for a, b in (
        (r"\\int(?:\\[!,;]|\s)*\\int(?:\\[!,;]|\s)*\\int(?![a-zA-Z])", r"\\iiint "),
        (r"\\int(?:\\[!,;]|\s)*\\int(?![a-zA-Z])", r"\\iint "),
        (r"\\operatorname\*?\s*\{\s*(lim|max|min|sup|inf|log|exp|det|ln)\s*\}", r"\\\1"),
        (
            r"\{\s*\\(bf|cal|rm|it|sf)\s+([A-Za-z0-9 ]+?)\s*\}",
            lambda m: (
                {"bf": r"\mathbf", "cal": r"\mathcal", "rm": r"\mathrm", "it": r"\mathit", "sf": r"\mathsf"}[
                    m[1]
                ]
                + "{"
                + m[2].replace(" ", "" if m[1] != "rm" else " ")
                + "}"
            ),
        ),
        (r"\{\{\{([^{}]*)\}\}\}", r"{\1}"),
        (r"\{\{([^{}]*)\}\}", r"{\1}"),
        (r"(?<=[A-Za-z0-9}])\s+(?=[A-Za-z0-9])", None),
    ):
        if b is None:
            continue
        n = re.sub(a, b, o)
        if n != o and draw(n)[2] and strict(draw(n)[2]) == strict(draw(o)[2]):
            o = n
    n = re.sub(
        r"\\stackrel\s*\{\s*\}\s*\{([^{}]*)\}", r"\1 ", re.sub(r"\\frac\s*\{\s*\}\s*\{\s*\}", " ", o)
    )  # empty fractions and empty stacks hold nothing
    if n != o and draw(n)[2]:
        o = n
    return o


def halves(l):
    """LaTeX without paired brackets. In print a bracket may stand alone, but LaTeX wants \\right for every \\left."""
    n = re.sub(r"\\(left|right)\s*\.", "", l)
    return re.sub(r"\\(left|right|middle)(?![a-zA-Z])\s*", "", n)


def drawn(l):
    """The LaTeX and its drawing; with single brackets if that is what it takes."""
    d = draw(l)
    if d[2] or not re.search(r"\\(left|right)(?![a-zA-Z])", l):
        return l, d
    n = halves(l)
    e = draw(n)
    return (n, e) if e[2] else (l, d)


def tok(s):
    return re.findall(r"\\[a-zA-Z]+|\\.|[^\s]", s)


def near(l, a):  # the one place that is nearly the piece asked for
    P = [(m[0], m.start(), m.end()) for m in re.finditer(r"\\[a-zA-Z]+|\\.|[^\s]", l)]
    A = tok(a)
    best = []
    if len(A) < 4:
        return None
    for w in range(max(3, len(A) - 2), len(A) + 3):
        for i in range(len(P) - w + 1):
            r = difflib.SequenceMatcher(None, A, [p[0] for p in P[i : i + w]], autojunk=False).ratio()
            best.append((r, P[i][1], P[i + w - 1][2]))
    best.sort(reverse=True)
    if not best or best[0][0] < 0.8:
        return None
    r, x, y = best[0]
    far = [q for q in best if q[2] <= x or q[1] >= y]
    q = l[x:y]
    return (
        q
        if (not far or far[0][0] < r - 0.05)
        and l.count(q) == 1
        and q.count("{") - q.count("}") == a.count("{") - a.count("}")
        else None
    )


def gaps(x, y, most=7):  # where two readings part, with a few signs around
    o = []
    for t, i, j, k, l in difflib.SequenceMatcher(None, x, y, autojunk=False).get_opcodes():
        if t != "equal":
            if o and i - o[-1][1] < 5:
                o[-1][1] = j
                o[-1][3] = l
            else:
                o.append([i, j, k, l])
    return "\n".join(
        f"- ours: {x[max(0, i - 9) : j + 7]}   second reader: {y[max(0, k - 9) : l + 7]}"
        for i, j, k, l in o[:most]
    )


def solve(
    crop,
    first,
    chars,
    sizes=None,
    fonts=None,
    effort="low",
    most=12,
    use_text=True,
    witness=True,
    wide=1300,
    choose=False,
    more=(),
):
    if choose:  # is a first reading good as it is? decided without the model
        from gate import gate

        t0 = time.time()
        for reading in (first, *more):
            if not reading.strip():
                continue
            g, why, f = gate(crop, reading, chars, sizes, use_text, fonts)
            if g == "ocr":
                log = [dict(did="kept", why=why)]
                return dict(
                    tex=f["tex"], end="kept", rounds=0, use={}, sec=round(time.time() - t0, 2), log=log
                )
    use = Counter()
    T = Text(chars if use_text else "")
    LV = pdf_levels(chars, sizes) if use_text and sizes and len(sizes) == len(chars) else None
    log = []
    t0 = time.time()
    end = "limit"
    cur = tidy(first) if first.strip() and draw(first)[2] else first
    whole = png(fit(big(crop, 1.4) if crop.shape[1] < 1000 else crop, wide))
    PDF = (
        [
            txt(
                "The characters the PDF holds for the printed formula (the order may be mixed, a few may be wrong or missing; long arrows and signs such as \\cong or \\neq may lie there in pieces like =⇒, −→, ∼=; big signs such as an integral, a sum or a product may lie there as letters like Z, X, P, Y or Q): "
                + chars[:700]
            )
        ]
        if T.n >= 8
        else []
    )

    def write(draft="", err=""):
        for k in range(3):
            n = fence(
                ask(
                    WRITE,
                    [txt("The printed formula:"), whole]
                    + ([txt("A bad draft, for its right parts only:\n" + draft[:1500])] if draft else [])
                    + ([txt("The renderer refused the last try: " + err)] if err else []),
                    effort,
                    use,
                )
            )
            d = draw(n)
            if d[2]:
                return n
            draft, err = n, d[1]
        return n

    p, err, m = draw(cur)
    broken = not m or (over(T, m) < 0.5 if T.n >= 8 else sim(crop, p) < 0.35)
    wit = None
    job = None
    own = True
    if witness:
        ex = ThreadPoolExecutor(1)
        job = ex.submit(write)
    if broken:
        log.append(dict(tex=cur, did="written", far=T.far(m) if m else 999))
        cur = job.result() if job else write(cur if len(cur) > 5 else "")
        own = False
        job = ex.submit(write) if witness else None
        cur = cur if draw(cur)[2] else (first if m else cur)
    told = False
    wt = ""
    moved = False
    sames = 0
    note = ""
    seen = {}
    refused = set()
    shown = False
    miss = 0
    for k in range(most):
        cur = undot(cur, T, chars)
        p, err, m = draw(cur)
        if not m:
            end = "not drawable"
            break
        good = T.good(m)
        sh = strict(m)
        mi, ex_ = T.diff(m)
        ac, pc = accs(m), pacc(chars) if good else Counter()
        lv = off_levels(LV, our_levels(m)) if good else {}
        far = T.far(m) + (off(ac, pc) + far_levels(LV, our_levels(m)) if good else 0)
        clean = good and not mi and not ex_ and not lv and (ac == pc or not pc and not ac)
        log.append(dict(tex=cur, far=far))
        alarm = good and bool(lv or (az(mi) and az(ex_))) and not told
        if wit and loose(m) == wit and not alarm:
            end = "agreed"
            break
        if moved and sh in seen:
            o = min(
                (
                    x
                    for x in log[seen[sh] + (0 if own else 1) : -1]
                    if x.get("tex") and x["tex"] != cur and draw(x["tex"])[2]
                ),
                key=lambda x: x["far"],
                default=None,
            )
            if o and strict(draw(o["tex"])[2]) != sh:
                if good and o["far"] != far:
                    cur = o["tex"] if o["far"] < far else cur
                else:
                    a = ask(
                        AB,
                        [
                            txt("The printed formula:"),
                            whole,
                            txt(
                                "A and B part here (A is called ours, B second reader):\n"
                                + gaps(loose(m), loose(draw(o["tex"])[2]))
                            ),
                            txt("A, drawn:"),
                            png(fit(p, wide)),
                            txt("B, drawn:"),
                            png(fit(draw(o["tex"])[0], wide)),
                        ],
                        effort,
                        use,
                    )
                    cur = o["tex"] if a.strip()[:1].upper() == "B" else cur
            end = "circle"
            break
        seen.setdefault(sh, k)
        moved = False
        ra = (crop.shape[1] / crop.shape[0]) / (p.shape[1] / p.shape[0])
        n = min(4, max(1, round(crop.shape[1] / 600)))
        parts = [txt("The printed formula:"), whole]
        if 0.85 < ra < 1.18:
            parts += [
                txt(
                    "Part by part, each time the printed one above the grey line and our LaTeX, drawn, below it:"
                )
            ] + [png(x) for x in pairs(crop, p, n)]
        else:
            parts += [txt("Our LaTeX, drawn:"), png(fit(p, wide))] + (
                [txt("The printed formula enlarged, part by part:")]
                + [
                    png(
                        big(
                            crop[
                                :,
                                max(0, int(crop.shape[1] * i / n) - 20) : int(crop.shape[1] * (i + 1) / n)
                                + 20,
                            ],
                            1.6,
                        )
                    )
                    for i in range(n)
                ]
                if n > 1
                else []
            )
        if good:
            parts += PDF
            if mi or ex_:
                parts.append(
                    txt(
                        f"Counted: in the PDF but not in ours: {say(mi) or 'none'}. In ours but not in the PDF: {say(ex_) or 'none'}. Look at these places first; the picture decides."
                    )
                )
            if lv:
                told = True
                parts.append(
                    txt(
                        "By the size of its characters in the PDF these signs stand at another level than in our LaTeX (small = index or exponent, smallest = index of an index): "
                        + say_levels(lv)
                        + ". Look which signs belong up, down or on the line."
                    )
                )
            if mi and ex_:
                told = True
            if ac != pc and (pc or ac):
                parts.append(
                    txt(
                        f"Accents counted in the PDF: {say(pc) or 'none'}; in ours: {say(ac) or 'none'}. (The dot that belongs to the letters i and j is not an accent.)"
                    )
                )
        if wit and not shown:
            parts.append(
                txt(
                    "A second reader copied the print on his own, without seeing our LaTeX. Where the two readings part (letter styles left out, ^ and _ mark upper and lower signs):\n"
                    + gaps(loose(m), wit)
                    + "\nSettle each place by the print: ours may be right, his may be right, or neither."
                )
            )
            shown = True
        if note:
            parts.append(txt(note))
            note = ""
        s = ask(FIX, parts + [txt("Our LaTeX:\n" + cur)], effort, use)
        ed = [x for x in edits(s) if x[0].strip() != x[1].strip()]
        log[-1]["said"] = s[:1500]
        if job is not None:
            w = job.result()
            job = None
            dw = draw(w)[2]
            w = undot(w, T, chars) if dw else w
            dw = draw(w)[2]
            wit = loose(dw) if dw else None
            wt = w
            log[-1]["wit"] = w
        if wit and own and loose(m) == wit and not alarm:
            end = "agreed"
            break  # two independent readings against one doubt
        if ed:
            new, bad = put(cur, ed)
            for a, b in list(bad):
                q = near(new, a)
                if q:
                    new, _ = put(new, [(q, dict((x[0].strip(), x[1]) for x in ed)[a])])
            new, (pn, en, mn) = drawn(new)
            if not mn and len(ed) > 1:
                new = cur
                kept = []
                for x in ed:
                    y, _ = put(new, [x])
                    y, dy = drawn(y)
                    if y != new and dy[2]:
                        new = y
                        kept.append(x)
                if kept:
                    lost = [x for x in ed if x not in kept]
                    pn, en1, mn = draw(new)
                    note = "These changes could not be drawn and were left out: " + "; ".join(
                        f"{a} -> {b}" for a, b in lost
                    )
                    ed = kept
            if not mn:
                note = (
                    "Your last changes could not be drawn ("
                    + en
                    + "), so they were not used:\n"
                    + "\n".join(f"{a}  ->  {b}" for a, b in ed)
                )
                log[-1]["did"] = "refused: not drawable"
                miss += 1
                shown = False
            elif new == cur:
                miss += 1
                note = (
                    "These pieces could not be placed: "
                    + "; ".join(
                        f"{a} ({w}" + (": " + where(cur, a) if w.startswith("occurs") else "") + ")"
                        for a, w in bad
                    )
                    + ". Copy the piece exactly from our LaTeX, longer or shorter."
                )
                log[-1]["did"] = "not placed"
            elif strict(mn) == sh:
                cur = new
                ed = []
                log[-1]["did"] = "style"
            else:
                key = strict(mn)
                like, liken = sim(crop, p), sim(crop, pn)
                fn = T.far(mn) + (off(accs(mn), pc) + far_levels(LV, our_levels(mn)) if good else 0)
                a, b = T.diff(mn)
                if (
                    good and az(a - mi) and az(b - ex_) and fn > far
                ):  # swaps a letter the PDF holds for one it does not: never
                    note = (
                        "The PDF holds "
                        + say(Counter({x: 1 for x in az(a - mi)}))
                        + " and not "
                        + say(Counter({x: 1 for x in az(b - ex_)}))
                        + ", so this change is not allowed:\n"
                        + "\n".join(f"{x}  ->  {y}" for x, y in ed)
                        + "\nIf the other changes in it are right, give only those; if nothing else differs, answer SAME."
                    )
                    log[-1]["did"] = "against the PDF"
                    miss += 1
                elif key not in refused and (
                    (good and fn > far)
                    or (liken < like - 0.02 and fn >= far)
                    or (wit and fn >= far and apart(loose(mn), wit) > apart(loose(m), wit))
                ):
                    refused.add(key)
                    a, b = T.diff(mn)
                    note = (
                        "Your last changes were held back, because "
                        + (
                            "the PDF does not hold these signs: "
                            + (say(b - ex_) or "-")
                            + (", and holds these, which would be lost: " + say(a - mi) if a - mi else "")
                            if good and fn > far
                            else "the second reader, on his own, read it as we had it"
                            if wit and apart(loose(mn), wit) > apart(loose(m), wit)
                            else "the drawing became less like the print"
                        )
                        + ". The changes were:\n"
                        + "\n".join(f"{x}  ->  {y}" for x, y in ed)
                        + "\nLook again. Repeat a change only if the print clearly shows it."
                    )
                    log[-1]["did"] = "held back"
                else:
                    cur = new
                    sames = 0
                    moved = True
                    log[-1]["did"] = "changed"
                    continue
            if ed:
                if miss >= 3:
                    end = "stuck"
                    break
                continue
        now = loose(draw(cur)[2])
        sames += 1
        if wit and now == wit and (told or not alarm):
            end = "agreed"
            break
        if clean and not (wit and not shown):
            end = "counted"
            break
        if wit and not shown:
            continue
        if sames >= 2 or (wit and shown):
            end = "same"
            break
        note = "An earlier look found no difference. Check once more on your own: accents and lines that only one of the two has; how far a line reaches; what stands under or beside a sum, product or limit; towers of indices; brackets."
    if job is not None:
        job.result()
    if (
        wt
        and draw(wt)[2]
        and loose(draw(wt)[2]) != loose(draw(cur)[2])
        and (not own or end in ("stuck", "limit"))
    ):  # ours was unusable or could not be mended: the reading nearer to the PDF
        a, b = draw(wt), draw(cur)
        f = lambda m: T.far(m) + off(accs(m), pacc(chars)) + far_levels(LV, our_levels(m))
        if (T.good(a[2]) and f(a[2]) < f(b[2])) or (
            end == "stuck" and not T.good(a[2]) and sim(crop, a[0]) > sim(crop, b[0])
        ):
            cur = wt
            end = "second reader"
    return dict(tex=cur, end=end, rounds=use["calls"], use=dict(use), sec=round(time.time() - t0, 1), log=log)


if __name__ == "__main__":
    f, out, names = sys.argv[1:4]
    kw = json.loads(sys.argv[4]) if len(sys.argv) > 4 else {}
    start = kw.pop("start", "got")
    R = json.load(open(f, encoding="utf8"))
    R = [r for r in R if names == "all" or r["name"] in names.split(",")]
    t = time.time()
    done = []

    def one(r):
        try:
            r["h"] = solve(
                np.array(
                    Image.open(os.path.join(os.path.dirname(os.path.abspath(f)), r["crop"])).convert("L")
                ),
                r[start],
                r["chars"],
                r.get("sizes"),
                r.get("fonts"),
                more=r.get("more", ()),
                **kw,
            )
        except Exception:
            import traceback

            traceback.print_exc()
            r["h"] = dict(tex=r[start], end="error", rounds=0, use={}, sec=0, log=[])
        r["new"] = r["h"]["tex"]
        with LK:
            done.append(r)
            json.dump(done, open(out, "w", encoding="utf8"), ensure_ascii=False, indent=0)

    with ThreadPoolExecutor(12) as ex:
        list(ex.map(one, R))
    from score import right

    U = Counter()
    for r in R:
        U.update({k: v for k, v in r["h"]["use"].items()})
    if R and "want" in R[0]:
        b = [(r["name"], r["h"]["end"]) for r in R if not right(r["new"], r["want"])]
        sure = [r for r in R if r["h"]["end"] in ("agreed", "counted", "kept")]
        print(
            "right",
            len(R) - len(b),
            "of",
            len(R),
            "| sure and right",
            sum(r["name"] not in [x[0] for x in b] for r in sure),
            "of",
            len(sure),
        )
        print("wrong", b)
    print(
        "calls",
        U["calls"],
        "in",
        U["in"],
        "out",
        U["out"],
        "per eq",
        round((U["in"] + U["out"]) / len(R)),
        "rounds",
        dict(Counter(r["h"]["rounds"] for r in R)),
        "ends",
        dict(Counter(r["h"]["end"] for r in R)),
        {k: v for k, v in U.items() if k.startswith(("http", "fail"))},
        "sec a call",
        round(U["sec"] / max(1, U["calls"]), 1),
        "median sec eq",
        sorted(r["h"]["sec"] for r in R)[len(R) // 2],
        "total",
        round(time.time() - t),
    )
    close()
