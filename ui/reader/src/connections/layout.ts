// A small force layout for the connections map: papers repel, edges pull by their strength.
// Deterministic (seeded by order), so the same library draws the same map.

export interface Point {
  id: string;
  x: number;
  y: number;
}

export interface Link {
  a: string;
  b: string;
  weight: number;
}

/** Lay out `ids` in a `w`×`h` box. */
export function layout(ids: string[], links: Link[], w: number, h: number, steps = 300): Point[] {
  const n = ids.length;
  const at = new Map<string, number>(ids.map((id, i) => [id, i]));
  const x = ids.map((_, i) => w / 2 + (w / 3) * Math.cos((2 * Math.PI * i) / Math.max(1, n)));
  const y = ids.map((_, i) => h / 2 + (h / 3) * Math.sin((2 * Math.PI * i) / Math.max(1, n)));
  const k = Math.sqrt((w * h) / Math.max(1, n)) * 0.6;
  for (let s = 0; s < steps; s++) {
    const temp = (1 - s / steps) * k * 0.5;
    const dx = new Array<number>(n).fill(0);
    const dy = new Array<number>(n).fill(0);
    for (let i = 0; i < n; i++) {
      for (let j = i + 1; j < n; j++) {
        const ex = (x[i] ?? 0) - (x[j] ?? 0);
        const ey = (y[i] ?? 0) - (y[j] ?? 0);
        const d = Math.max(1, Math.hypot(ex, ey));
        const f = (k * k) / d;
        dx[i] = (dx[i] ?? 0) + (ex / d) * f;
        dy[i] = (dy[i] ?? 0) + (ey / d) * f;
        dx[j] = (dx[j] ?? 0) - (ex / d) * f;
        dy[j] = (dy[j] ?? 0) - (ey / d) * f;
      }
    }
    for (const l of links) {
      const i = at.get(l.a);
      const j = at.get(l.b);
      if (i === undefined || j === undefined) continue;
      const ex = (x[i] ?? 0) - (x[j] ?? 0);
      const ey = (y[i] ?? 0) - (y[j] ?? 0);
      const d = Math.max(1, Math.hypot(ex, ey));
      const f = ((d * d) / k) * (0.3 + l.weight);
      dx[i] = (dx[i] ?? 0) - (ex / d) * f;
      dy[i] = (dy[i] ?? 0) - (ey / d) * f;
      dx[j] = (dx[j] ?? 0) + (ex / d) * f;
      dy[j] = (dy[j] ?? 0) + (ey / d) * f;
    }
    for (let i = 0; i < n; i++) {
      const d = Math.max(1, Math.hypot(dx[i] ?? 0, dy[i] ?? 0));
      const m = Math.min(d, temp);
      x[i] = Math.min(w - 20, Math.max(20, (x[i] ?? 0) + ((dx[i] ?? 0) / d) * m));
      y[i] = Math.min(h - 20, Math.max(20, (y[i] ?? 0) + ((dy[i] ?? 0) / d) * m));
    }
  }
  return ids.map((id, i) => ({ id, x: x[i] ?? 0, y: y[i] ?? 0 }));
}
