// A widget of the notes editor may not have a field named like one of the editor's own methods. The
// type checker says nothing, because `compare` is not in the editor's public types: a field of that
// name once stopped every suggestion in the notes with "n.compare is not a function".
// Run with `pnpm --filter @quodpaper/reader-ui test`.
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";

import { WidgetType } from "@codemirror/view";

const notes = join(import.meta.dirname, "../src/notes");

test("a_widget_hides_no_method_of_the_editor", () => {
  const own = Object.getOwnPropertyNames(WidgetType.prototype);
  assert.ok(own.includes("compare"));
  let widgets = 0;
  for (const f of readdirSync(notes).filter((n) => /\.tsx?$/.test(n))) {
    const text = readFileSync(join(notes, f), "utf8");
    for (const w of text.matchAll(/class (\w+) extends WidgetType \{([\s\S]*?)\n\}/g)) {
      widgets++;
      const fields = [...w[2].matchAll(/\b(?:readonly|private|protected|public)\s+(\w+)\s*[?:]/g)].map((m) => m[1]);
      for (const name of fields) assert.ok(!own.includes(name), `${f}: the field "${name}" of ${w[1]} hides a method of the editor`);
    }
  }
  assert.ok(widgets >= 5, `${widgets} widgets were found`);
});
