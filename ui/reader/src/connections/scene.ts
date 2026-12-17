// The library map's 3D view (design connections-2026-12-16 §17.3): turning, perspective, what
// is under the pointer. Pure, so it is tested without a window.

export type Vec3 = readonly [number, number, number];

export interface Camera {
  /** Turn around the vertical axis, radians. */
  yaw: number;
  /** Tilt, radians, within ±1.2. */
  pitch: number;
  /** How near: 1 is the whole ball in view. */
  zoom: number;
}

export interface Projected {
  x: number;
  y: number;
  /** Depth after turning: larger is nearer. */
  z: number;
  /** Size factor from perspective. */
  scale: number;
}

export const DEFAULT_CAMERA: Camera = { yaw: 0.6, pitch: -0.35, zoom: 1 };

/** Where the eye is, in ball radii from the centre. */
const EYE = 3.2;

/** Turn a point by the camera. */
export function turn(p: Vec3, c: Camera): Vec3 {
  const [x, y, z] = p;
  const cy = Math.cos(c.yaw);
  const sy = Math.sin(c.yaw);
  const x1 = x * cy + z * sy;
  const z1 = -x * sy + z * cy;
  const cp = Math.cos(c.pitch);
  const sp = Math.sin(c.pitch);
  return [x1, y * cp - z1 * sp, y * sp + z1 * cp];
}

/** A point on the screen of size `w`×`h`. */
export function project(p: Vec3, c: Camera, w: number, h: number): Projected {
  const [x, y, z] = turn(p, c);
  const scale = (EYE / (EYE - z)) * c.zoom;
  const r = Math.min(w, h) * 0.4;
  return { x: w / 2 + x * r * scale, y: h / 2 - y * r * scale, z, scale };
}

/** Clamp a camera after dragging or scrolling. */
export function clamp(c: Camera): Camera {
  return { yaw: c.yaw, pitch: Math.max(-1.2, Math.min(1.2, c.pitch)), zoom: Math.max(0.5, Math.min(3, c.zoom)) };
}

/** Distance from a point to a segment on the screen. */
export function toSegment(px: number, py: number, a: { x: number; y: number }, b: { x: number; y: number }): number {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const l2 = dx * dx + dy * dy;
  const t = l2 === 0 ? 0 : Math.max(0, Math.min(1, ((px - a.x) * dx + (py - a.y) * dy) / l2));
  return Math.hypot(px - (a.x + t * dx), py - (a.y + t * dy));
}

export interface Hittable {
  id: string;
  x: number;
  y: number;
  /** Radius on the screen. */
  r: number;
  z: number;
}

/** What is under the pointer: the nearest (front-most) dot within reach, or null. */
export function pick(px: number, py: number, items: Hittable[], slack = 4): string | null {
  let best: Hittable | null = null;
  for (const it of items) {
    if (Math.hypot(px - it.x, py - it.y) <= it.r + slack && (!best || it.z > best.z)) best = it;
  }
  return best?.id ?? null;
}

/** Order for drawing: far first. */
export function backToFront<T extends { z: number }>(xs: T[]): T[] {
  return [...xs].sort((a, b) => a.z - b.z);
}

/** Fog: far things fade (0.35 at the back, 1 at the front). */
export function fade(z: number): number {
  return Math.max(0.35, Math.min(1, 0.675 + z * 0.36));
}
