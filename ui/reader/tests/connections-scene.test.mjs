// The library map's 3D view (design connections §17.3). Run with `pnpm --filter @electropaper/reader-ui test`
// (Node 24 runs the TypeScript module directly).
import assert from "node:assert/strict";
import { test } from "node:test";

import { DEFAULT_CAMERA, backToFront, clamp, fade, pick, project, toSegment, turn } from "../src/connections/scene.ts";

const near = (a, b) => Math.abs(a - b) < 1e-9;

test("turning keeps a point's distance from the centre", () => {
  const p = [0.3, -0.4, 0.5];
  const q = turn(p, { yaw: 1.1, pitch: -0.7, zoom: 1 });
  assert.ok(near(Math.hypot(...p), Math.hypot(...q)));
});

test("the centre is drawn in the middle, and nearer is bigger", () => {
  const c = project([0, 0, 0], DEFAULT_CAMERA, 800, 600);
  assert.ok(near(c.x, 400) && near(c.y, 300));
  const flat = { yaw: 0, pitch: 0, zoom: 1 };
  const front = project([0, 0, 0.8], flat, 800, 600);
  const back = project([0, 0, -0.8], flat, 800, 600);
  assert.ok(front.scale > back.scale && front.z > back.z);
});

test("the camera stays within its limits", () => {
  const c = clamp({ yaw: 9, pitch: 5, zoom: 10 });
  assert.equal(c.pitch, 1.2);
  assert.equal(c.zoom, 3);
  assert.equal(c.yaw, 9);
  assert.equal(clamp({ yaw: 0, pitch: -5, zoom: 0.1 }).zoom, 0.5);
});

test("the front-most dot under the pointer is picked", () => {
  const items = [
    { id: "back", x: 100, y: 100, r: 10, z: -0.5 },
    { id: "front", x: 104, y: 100, r: 10, z: 0.5 },
    { id: "far", x: 300, y: 300, r: 10, z: 0.9 },
  ];
  assert.equal(pick(102, 100, items), "front");
  assert.equal(pick(200, 200, items), null);
});

test("far things are drawn first and fade", () => {
  assert.deepEqual(backToFront([{ z: 0.3 }, { z: -0.2 }, { z: 0.9 }]).map((x) => x.z), [-0.2, 0.3, 0.9]);
  assert.ok(fade(-1) < fade(0) && fade(0) < fade(1));
  assert.equal(fade(-5), 0.35);
});

test("a point's distance to a connection is measured to its nearest part", () => {
  const a = { x: 0, y: 0 };
  const b = { x: 10, y: 0 };
  assert.equal(toSegment(5, 3, a, b), 3);
  assert.equal(toSegment(-4, 3, a, b), 5);
});
