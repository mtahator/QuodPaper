"""Cuts a picture of a formula into its parts and pairs them with the parts of another picture."""

import cv2
import numpy as np


def blobs(a):
    n, _, s, _ = cv2.connectedComponentsWithStats((a < 150).astype(np.uint8), connectivity=8)
    return [[x, y, x + w, y + h] for x, y, w, h, k in s[1:].tolist() if k >= 4]


def size(B):  # height of an ordinary letter
    h = sorted(b[3] - b[1] for b in B if b[3] - b[1] > 6 and (b[2] - b[0]) < 4 * (b[3] - b[1]))
    return float(np.percentile(h, 60)) if h else 20.0


def uni(L):
    L = list(L)
    return [min(b[0] for b in L), min(b[1] for b in L), max(b[2] for b in L), max(b[3] for b in L)]


def atoms(a):  # a sign with the pieces it is made of: dot of i, accents, bars of = and of <=
    B = blobs(a)
    H = size(B)
    B.sort(key=lambda b: b[1])
    n = len(B)
    P = list(range(n))

    def f(i):
        while P[i] != i:
            i = P[i]
        return i

    ov = lambda a, b: min(a[2], b[2]) - max(a[0], b[0])
    w = lambda b: b[2] - b[0]
    h = lambda b: b[3] - b[1]

    def bar(i):  # a fraction line has something above and below
        b = B[i]
        if h(b) > 0.16 * H or w(b) < 0.7 * H:
            return False
        up = [
            c
            for c in B
            if c is not b
            and c[3] <= b[1] + 1
            and b[1] - c[3] < 0.7 * H
            and ov(b, c) > 0.6 * w(c)
            and not (h(c) < 0.16 * H and abs(w(c) - w(b)) < 0.15 * w(b))
        ]
        dn = [
            c
            for c in B
            if c is not b
            and c[1] >= b[3] - 1
            and c[1] - b[3] < 0.7 * H
            and ov(b, c) > 0.6 * w(c)
            and not (h(c) < 0.16 * H and abs(w(c) - w(b)) < 0.15 * w(b))
        ]
        return bool(up and dn)

    F = [bar(i) for i in range(n)]
    for i in range(n):
        for j in range(n):
            if i == j or F[i] or F[j]:
                continue
            a_, b = B[i], B[j]  # a_ above b
            g = b[1] - a_[3]
            if a_[1] > b[1] or g > 0.3 * H or ov(a_, b) < 0.55 * min(w(a_), w(b)):
                continue
            if (
                g < 0
                and ov(a_, b) > 0.9 * min(w(a_), w(b))
                and min(h(a_), h(b)) < 0.5 * H
                and max(w(a_), w(b)) < 1.6 * H
                and max(h(a_), h(b)) < 1.6 * H
            ):
                P[f(i)] = f(j)
                continue  # one inside the other
            if g < 0:
                continue
            small = h(a_) < 0.42 * H and w(a_) < 2.2 * max(w(b), 0.3 * H) and w(a_) > 0.0
            flat = h(b) < 0.25 * H and w(b) < 1.5 * H and 0.5 < w(a_) / max(1, w(b)) < 2
            if (
                small
                and h(b) < 2.2 * H
                and g < 0.28 * H
                and w(b) < 1.8 * H
                and not (h(b) < 0.42 * H and h(a_) >= 0.25 * H and g > 0.12 * H)
            ) or (flat and g < 0.28 * H and h(a_) < 1.1 * H):
                P[f(i)] = f(j)
    G = {}
    for i in range(n):
        G.setdefault(f(i), []).append(B[i])
    return [
        dict(b=uni(v), n=len(v), bar=any(F[i] for i in range(n) if f(i) == k), top=max((h(x) for x in v)))
        for k, v in G.items()
    ], H


def order(A, H, top=True):  # reading order by cutting at white gaps
    if len(A) < 2:
        return list(A)

    def cut(ax, least):
        S = sorted(A, key=lambda x: x["b"][ax])
        o = [[S[0]]]
        e = S[0]["b"][ax + 2]
        for x in S[1:]:
            if x["b"][ax] - e >= least:
                o.append([x])
            else:
                o[-1].append(x)
            e = max(e, x["b"][ax + 2])
        return o

    if top:
        L = cut(1, 0.45 * H)
        if len(L) > 1 and all(len(l) > 2 for l in L):
            return [y for i, l in enumerate(L) for y in [dict(x, line=i) for x in order(l, H, False)]]
    C = cut(0, 1)
    if len(C) > 1:
        return [y for c in C for y in order(c, H, False)]
    R = cut(1, 1)
    if len(R) > 1:
        return [y for r in R for y in order(r, H, False)]
    return sorted(A, key=lambda x: (x["b"][0], x["b"][1]))


def feat(a, x, H):
    b = x["b"]
    g = 255 - a[b[1] : b[3], b[0] : b[2]]
    h, w = g.shape
    f = 22 / max(h, w)
    g = cv2.resize(g, (max(1, round(w * f)), max(1, round(h * f))), interpolation=cv2.INTER_AREA).astype(
        np.float32
    )
    z = np.zeros((26, 26), np.float32)
    y0, x0 = (26 - g.shape[0]) // 2, (26 - g.shape[1]) // 2
    z[y0 : y0 + g.shape[0], x0 : x0 + g.shape[1]] = g
    z = cv2.GaussianBlur(z, (0, 0), 1.3)
    z -= z.mean()
    return z / (np.linalg.norm(z) + 1e-6), h / H, w / H


def like(p, q):
    s = float((p[0] * q[0]).sum())
    r = abs(np.log((p[1] + 0.12) / (q[1] + 0.12))) + abs(np.log((p[2] + 0.12) / (q[2] + 0.12)))
    return s - 0.35 * min(r, 2)


def look(a):
    A, H = atoms(a)
    O = order(A, H)
    return dict(a=a, H=H, O=O, F=[feat(a, x, H) for x in O])


def pair(
    P, Q, skip=0.12
):  # best run of pairs in reading order; returns for each part of P its partner in Q and their likeness
    n, m = len(P["O"]), len(Q["O"])
    S = np.array([[like(p, q) for q in Q["F"]] for p in P["F"]]).reshape(n, m)
    D = np.zeros((n + 1, m + 1))
    for i in range(1, n + 1):
        for j in range(1, m + 1):
            D[i, j] = max(D[i - 1, j], D[i, j - 1], D[i - 1, j - 1] + S[i - 1, j - 1] - skip)
    i, j = n, m
    o = [None] * n
    while i and j:
        if D[i, j] == D[i - 1, j]:
            i -= 1
        elif D[i, j] == D[i, j - 1]:
            j -= 1
        else:
            o[i - 1] = (j - 1, float(S[i - 1, j - 1]))
            i -= 1
            j -= 1
    return o, sorted(set(range(m)) - {x[0] for x in o if x})
