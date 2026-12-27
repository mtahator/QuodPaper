import assert from "node:assert/strict";
import test from "node:test";

import { asked, toBase64 } from "../src/intel/formula-ask.ts";

test("only a whole question is answered", () => {
  assert.deepEqual(asked({ id: 3, latex: "x", picture: true }), { id: 3, latex: "x", picture: true });
  assert.deepEqual(asked({ id: 3, latex: "x" }), { id: 3, latex: "x", picture: false });
  assert.equal(asked({ latex: "x" }), null);
  assert.equal(asked(null), null);
});

test("a large picture keeps every byte", () => {
  const b = Uint8Array.from({ length: 100_001 }, (_, i) => i % 256);
  assert.deepEqual(new Uint8Array(Buffer.from(toBase64(b), "base64")), b);
});
