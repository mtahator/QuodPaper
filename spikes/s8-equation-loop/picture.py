"""Trims a picture of a formula and tells how alike two of them are."""

import cv2
import numpy as np


def trim(a, mg=6):
    y, x = np.where(a < 160)
    return (
        np.full((20, 20), 255, np.uint8)
        if not len(y)
        else np.pad(a[y.min() : y.max() + 1, x.min() : x.max() + 1], mg, constant_values=255)
    )


def norm(a, H=64):  # size of the ink does not matter
    a = trim(a, 0)
    w = max(8, round(a.shape[1] * H / a.shape[0]))
    return 1 - cv2.resize(a, (w, H), interpolation=cv2.INTER_AREA).astype(np.float32) / 255


def sim(a, b):  # 0..1 likeness of two pictures of a formula, without knowing the answer
    A = norm(a)
    B = norm(b)
    r = min(A.shape[1], B.shape[1]) / max(A.shape[1], B.shape[1])
    B = cv2.resize(B, (A.shape[1], 64))
    g = lambda x: cv2.GaussianBlur(x, (0, 0), 1.6)
    A, B = g(A), g(B)
    return float((A * B).sum() / np.sqrt((A * A).sum() * (B * B).sum()) * r)
