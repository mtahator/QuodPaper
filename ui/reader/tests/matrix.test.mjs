import assert from "node:assert/strict";
import { test } from "node:test";

import { asked, cellKey, cellText, fillAll, isColumns, matrixTable, missing, moved, unproven } from "../src/intel/matrix.ts";
import { exportTable } from "../src/intel/table-export.ts";

test("the matrix exports as CSV and Markdown, with Not stated and pages", () => {
  const papers = [
    { id: "a", title: "Wood, carbon" },
    { id: "b", title: "Steel" },
  ];
  const [datasets, metrics] = [{ kind: "datasets" }, { kind: "metrics" }];
  const cells = new Map([
    [cellKey("a", datasets), { status: "stated", value: "ImageNet", quote: "We use ImageNet.", page: 4 }],
    [cellKey("a", metrics), { status: "not_stated" }],
    [cellKey("b", datasets), { status: "stated", value: "CIFAR-10 | 100", page: null }],
  ]);
  const columns = [
    { column: datasets, name: "Datasets" },
    { column: metrics, name: "Metrics" },
  ];
  const t = matrixTable(papers, columns, cells, { paper: "Paper", say: (k) => ({ "matrix.not_stated": "Not stated", "matrix.unproven": "Not proven:", "matrix.named": "Named, no answer." })[k], page: (n) => `p. ${n}` });
  assert.equal(exportTable(t, "csv"), 'Paper,Datasets,Metrics\r\n"Wood, carbon",ImageNet (p. 4),Not stated\r\nSteel,CIFAR-10 | 100,');
  const md = exportTable(t, "markdown").split("\n");
  assert.equal(md[0], "| Paper | Datasets | Metrics |");
  assert.equal(md[3], "| Steel | CIFAR-10 \\| 100 |  |");
});

test("a_cell_belongs_to_its_question_not_to_its_place", () => {
  const cells = new Map([[cellKey("a", { kind: "metrics" }), { status: "not_stated" }]]);
  const left = missing(["a", "b"], [{ kind: "custom", question: "Cost?" }, { kind: "metrics" }], cells);
  assert.deepEqual(
    left.map((t) => `${t.paper} ${t.column.kind}`),
    ["a custom", "b custom", "b metrics"],
  );
  assert.notEqual(cellKey("a", { kind: "custom", question: "Cost?" }), cellKey("a", { kind: "custom", question: "Size?" }));
});

const eight = Array.from({ length: 8 }, (_, i) => ({ paper: `p${i}`, column: { kind: "metrics" } }));
const soon = () => new Promise((r) => setTimeout(r, 1));

test("cells_are_filled_side_by_side_and_one_failure_does_not_lose_the_rest", async () => {
  for (const atOnce of [1, 4]) {
    let now = 0;
    let most = 0;
    const done = [];
    const all = await fillAll(eight, atOnce, async (t) => {
      most = Math.max(most, (now += 1));
      await soon();
      now -= 1;
      if (t.paper === "p2") return "failed";
      done.push(t.paper);
      return "done";
    });
    assert.deepEqual([all, most, done.length], [true, atOnce, 7]);
  }
});

test("filling_stops_when_told_and_when_nothing_answers", async () => {
  let asked = 0;
  const told = async () => ((asked += 1), await soon(), asked >= 2 ? "stop" : "done");
  assert.equal(await fillAll(eight, 1, told), false);
  assert.equal(asked, 2);
  asked = 0;
  assert.equal(await fillAll(eight, 1, async () => ((asked += 1), "failed")), false);
  assert.equal(asked, 4);
});

test("a cell without a proven answer says what is known", () => {
  const names = { quote: "Once compared by XRD.", page: 7 };
  const cells = {
    none: { status: "not_stated" },
    named: { status: "unproven", names },
    value: { status: "unproven", value: "only mentioned", quote: "No new data.", page: 9, names },
    lost: { status: "unproven" },
  };
  assert.deepEqual(Object.values(cells).map(unproven), ["matrix.not_stated", "matrix.named", "matrix.unproven", "matrix.no_proof"]);
  const text = (c) => cellText(c, (k) => k.slice(7), (n) => `p. ${n}`);
  assert.equal(text(cells.named), "named (p. 7)");
  assert.equal(text(cells.value), "unproven only mentioned (p. 9)");
  assert.equal(text({ status: "stated", value: "used", page: 3 }), "used (p. 3)");
});

test("each_line_typed_is_a_question_of_its_own", () => {
  assert.deepEqual(asked("  How  large?\n\nWhat cost?\nHow large? "), [
    { kind: "custom", question: "How large?" },
    { kind: "custom", question: "What cost?" },
  ]);
  assert.deepEqual(asked(" \n "), []);
});

test("columns_move_and_only_good_ones_are_taken_back", () => {
  assert.deepEqual(moved(["a", "b", "c"], 2, 0), ["c", "a", "b"]);
  assert.deepEqual(moved(["a", "b", "c"], 0, 1), ["b", "a", "c"]);
  assert.ok(isColumns([{ kind: "metrics" }, { kind: "custom", question: "Cost?" }]));
  for (const bad of [null, {}, [null], [{ kind: "custom" }], [{ kind: "custom", question: " " }], [{ kind: "other" }]]) assert.equal(isColumns(bad), false);
});

test("what_is_asked_during_a_run_is_filled_in_it", async () => {
  const queue = eight.slice(0, 2);
  const done = [];
  await fillAll(queue, 1, async (t) => {
    if (done.length === 0) queue.push(eight[5]);
    done.push(t.paper);
    return "done";
  });
  assert.deepEqual(done, ["p0", "p1", "p5"]);
});
