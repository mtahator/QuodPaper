// End-to-end check of the LaTeX of equations (ADR-019): read by LaTeX-OCR, checked against the page
// with the window's drawing, and corrected by a picture model only when the person asks and agrees.
//
//   EP_MODELS_DIR=<page models with egret-medium and latex-ocr> node e2e/equations.mjs <reader.exe> <scratch-dir> <out-dir>
//
// The picture model is a stand-in on this computer. A local service is told apart from one far away
// in the words of the card only, so the way of the picture is the same.

import { existsSync, mkdirSync, symlinkSync } from "node:fs";
import { join, resolve } from "node:path";

import { sleep, suite } from "./lib.mjs";
import { standInModel } from "./lib/model.mjs";

/** Pages with numbered equations; each is asked for. */
const PAGES = [18, 19];

await suite("equations", async (t) => {
  const { check, report } = t;
  const shared = process.env.EP_MODELS_DIR;
  if (!shared || !existsSync(join(shared, "latex-ocr"))) throw new Error("EP_MODELS_DIR needs the folder latex-ocr");
  const data = t.dir("equations");
  const own = `${resolve(data)}-models`;
  mkdirSync(own, { recursive: true });
  if (!existsSync(join(own, "latex-ocr"))) symlinkSync(join(resolve(shared), "latex-ocr"), join(own, "latex-ocr"), "junction");

  const model = await standInModel({ answer: () => "SAME" });
  const s = await t.launch({ args: [t.paper("arxiv-1909.13129v1.pdf")], data, webview: t.dir("equations-webview") });
  try {
    await s.until(`document.querySelectorAll(".pane.focused .text-layer span[data-page]").length > 50 ? true : null`, 30000);
    const paper = (await s.call("workspace.list_papers", {}))[0];
    const file = paper.file;
    const objects = [];
    for (const page of PAGES) for (const o of (await s.call("document.objects", { file, page })).objects) if (o.kind === "equation") objects.push(o);
    const read = [];
    for (const o of objects) {
      const from = Date.now();
      const e = await s.call("document.equation", { file, object: { page: o.rect.page, id: o.id } });
      read.push({ o, e, ms: Date.now() - from });
    }
    report.read = read.map(({ o, e, ms }) => ({ page: o.rect.page, number: o.number, check: e.check, latex: e.latex, error: e.error, ms }));
    const sure = read.filter((r) => r.e.check === "sure");
    const open = read.filter((r) => r.e.check === "compare" && r.e.latex);
    check("some_equations_are_proven_by_the_window_s_drawing", sure.length > 0, { sure: sure.length, of: read.length });
    check("the_others_are_to_be_compared", open.length > 0 && read.every((r) => !r.e.looked_by && !r.e.corrected), { open: open.length });

    const target = open[0].o;
    const ask = { file, object: { page: target.rect.page, id: target.id } };
    const none = await s.call("document.correct_equation", { ...ask, consent: true });
    check("without_a_chosen_model_nothing_is_sent", !!none?.error, { said: none });

    const id = await model.use(s);
    const other = await s.call("document.correct_equation", { ...ask, consent: true });
    check("a_model_for_the_other_work_is_no_choice_for_equations", !!other?.error && model.asked.length === 0, { said: other, asked: model.asked.length });
    await s.call("inference.choose", { routes: { equations: `${id}/stand-in` } });
    const silent = await s.call("document.correct_equation", { ...ask, consent: false });
    check("nothing_is_sent_without_consent", !!silent?.error && model.asked.length === 0, { said: silent });

    // The page asks for the choices when it starts or when they are made in it.
    await s.js(`location.reload()`);
    await sleep(1500);
    await s.until(`document.querySelectorAll(".pane.focused .text-layer span[data-page]").length > 50 ? true : null`, 30000);

    /** The questions about an equation: the stand-in answers other work of the app too. */
    const shown = () => model.asked.filter((a) => a.body?.messages?.some((m) => Array.isArray(m.content) && m.content.some((c) => c.type === "image_url")));

    /** Ctrl+click on an equation opens its card; what the card says once the LaTeX is there. */
    const says = `(() => { const c = document.querySelector(".equation-mark")?.closest(".ep-card"); return c ? { mark: c.querySelector(".equation-mark").textContent.trim(), sure: !!c.querySelector(".state-mark[data-mark=sure]"), image: !!c.querySelector("img")?.naturalWidth, latex: c.querySelector("pre.latex")?.textContent.trim(), check: c.querySelector(".equation-check")?.textContent.trim() ?? null } : null; })()`;
    const card = async (o) => {
      const page = `document.querySelector(".pane.focused .page[data-page='${o.rect.page}']")`;
      await s.js(`(() => { const b = document.querySelector(".page-box"); b.value = "${o.rect.page}"; b.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); })()`);
      await s.until(`${page} ? true : null`);
      await sleep(800);
      const w = (await s.call("document.info", { file })).sizes[o.rect.page - 1].width;
      const at = `(() => { const r = ${page}.getBoundingClientRect(); const k = r.width / ${w}; return { x: r.left + ${(o.rect.x0 + o.rect.x1) / 2} * k, y: r.top + ${(o.rect.y0 + o.rect.y1) / 2} * k }; })()`;
      const p = await s.js(at);
      await s.js(`(() => { const e = document.querySelector(".pane.focused .scroller"); e.scrollTop += ${p.y} - e.getBoundingClientRect().top - e.clientHeight / 2; })()`);
      await sleep(600);
      const q = await s.js(at);
      await s.send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "Control", code: "ControlLeft", windowsVirtualKeyCode: 17, modifiers: 2 });
      await sleep(200);
      for (const type of ["mousePressed", "mouseReleased"]) await s.send("Input.dispatchMouseEvent", { type, x: q.x, y: q.y, button: "left", clickCount: 1, modifiers: 2 });
      await s.send("Input.dispatchKeyEvent", { type: "keyUp", key: "Control", code: "ControlLeft", windowsVirtualKeyCode: 17, modifiers: 0 });
      return s.until(says, 20000);
    };
    const button = (label) => `[...document.querySelectorAll(".equation-check button")].find((b) => b.textContent.trim() === ${JSON.stringify(label)})`;

    if (sure.length) {
      const proven = await card(sure[0].o);
      await s.shot("equations-sure.png");
      check("a_proven_equation_says_sure_beside_its_picture", proven?.sure === true && proven.image && proven.check === null, { card: proven });
      await s.press("Escape", "Escape", 27);
      await sleep(400);
    }
    const before = await card(target);
    await s.shot("equations-compare.png");
    check("another_says_compare_and_offers_the_model", before?.sure === false && before.image && before.check === "Enhance with stand-in", { card: before });
    await s.click(button("Enhance with stand-in"));
    const consent = await s.until(`document.querySelector(".equation-check p")?.textContent ?? null`, 3000);
    await s.shot("equations-consent.png");
    check("it_asks_before_a_picture_is_shown_to_a_model", !!consent && consent.includes("picture of this equation") && shown().length === 0, { consent });
    await s.click(button("Check"));
    const after = await s.until(`(() => { const c = ${says}; return c && c.mark.includes("stand-in") ? c : null; })()`, 60000);
    await s.shot("equations-looked.png");
    const first = shown()[0]?.body;
    const parts = [first?.messages?.find((m) => m.role === "user")?.content ?? []].flat();
    check("the_model_sees_pictures_and_its_word_is_no_proof", after?.sure === false && after.latex === before.latex && after.check === null && parts.filter((p) => p.type === "image_url" && p.image_url.url.startsWith("data:image/png;base64,")).length >= 1, { card: after, parts: parts.map((p) => p.type), asked: shown().length });
    const asked = shown().length;
    const again = await s.call("document.correct_equation", { ...ask, consent: true });
    check("an_equation_is_paid_for_once", again?.looked_by === "stand-in" && shown().length === asked, { asked: [asked, shown().length] });
    if (sure.length) {
      const kept = await s.call("document.correct_equation", { file, object: { page: sure[0].o.rect.page, id: sure[0].o.id }, consent: true });
      check("a_proven_equation_is_never_sent", kept?.check === "sure" && shown().length === asked, { check: kept?.check });
    }
  } finally {
    await s.shot("equations-last.png");
    await s.close();
    model.close();
  }
});
