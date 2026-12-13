import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { test } from "node:test";

const root = fileURLToPath(new URL("..", import.meta.url));
const read = (p) => readFileSync(join(root, p), "utf8");

test("other hosts embed the paper view through the package's export", () => {
  const pkg = JSON.parse(read("package.json"));
  const entry = pkg.exports?.["./embed"];
  assert.ok(entry && existsSync(join(root, entry)), "an ./embed export to a file");
  assert.match(read(entry), /export \{ PaperView, type PaperViewProps \}/);
  // The test host embeds it through that export, with a method panel.
  const host = read("src/embed/TestHost.tsx");
  assert.match(host, /from "@electropaper\/reader-ui\/embed"/);
  assert.match(host, /<PaperView [^>]*showMethodPanel[^>]*methodPanel=/);
});

test("the Reader keeps the method panel hidden", () => {
  const files = [];
  const walk = (d) => {
    for (const e of readdirSync(join(root, d), { withFileTypes: true })) {
      const p = `${d}/${e.name}`;
      if (e.isDirectory()) walk(p);
      else if (/\.tsx?$/.test(e.name) && !p.startsWith("src/embed/")) files.push(p);
    }
  };
  walk("src");
  assert.deepEqual(files.filter((f) => /showMethodPanel/.test(read(f))), []);
});
