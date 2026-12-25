// End-to-end check of references (P1.M6.UI.4–7, design language §17.15), with recorded scholarly
// sources (`EP_SCHOLAR_REPLAY`): nothing reaches the network.
//
//   node e2e/references.mjs <reader.exe> <scratch-dir> <out-dir>
//
// The references panel lists the paper's references from the paper alone and asks nothing online;
// after the person allows it, an entry is looked up (abstract, DOI) and the others by themselves, papers citing it are listed, a
// citation marker shows the card, and Settings lists every request.

import { createServer } from "node:http";

import { sleep, suite } from "./lib.mjs";
import { replayOf } from "./lib/replay.mjs";

/** A page of a paper as arXiv gives it: its title in large letters and the stamp with its number. */
const ARXIV_PAGE = (() => {
  const text = "BT /F1 20 Tf 72 700 Td (Attention Is All You Need) Tj ET BT /F1 10 Tf 72 640 Td (A page in the place of the paper, with a line of text below its title.) Tj ET BT /F1 10 Tf 72 620 Td (arXiv:1706.03762v7 [cs.CL] 2 Aug 2023) Tj ET";
  const objects = [
    "<< /Type /Catalog /Pages 2 0 R >>",
    "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>",
    `<< /Length ${text.length} >>\nstream\n${text}\nendstream`,
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
  ];
  let out = "%PDF-1.4\n";
  const places = objects.map((o, n) => {
    const at = out.length;
    out += `${n + 1} 0 obj\n${o}\nendobj\n`;
    return `${String(at).padStart(10, "0")} 00000 n \n`;
  });
  return `${out}xref\n0 6\n0000000000 65535 f \n${places.join("")}trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n${out.length}\n%%EOF\n`;
})();

await suite("references", async (t) => {
  const { check } = t;
  const paper = t.paper("arxiv-2111.12066v2.pdf");
  process.env.EP_SCHOLAR_REPLAY = t.file("fixtures/replay/scholar");
  delete process.env.EP_LLM_DIR;
  const s = await t.launch({ args: [paper] });
  const click = (sel, text) =>
    s.js(`(() => { const e = [...document.querySelectorAll(${JSON.stringify(sel)})].find((x) => ${text ? `x.textContent.includes(${JSON.stringify(text)})` : "true"}); e?.click(); return !!e; })()`);
  const log = () => s.call("knowledge.network_log", { limit: 500 });

  try {
    await s.until(`document.querySelector(".pane.focused img.page-canvas")`, 20000);
    // The references panel, from the paper alone.
    await s.js(`(() => { if (!document.querySelector(".side.left")) document.querySelector('.topbar [aria-label^="Side panel"]').click(); })()`);
    await s.until(`document.querySelector('.side.left [role="tab"][aria-label^="References"]') ? true : null`, 4000);
    await click('.side.left [role="tab"][aria-label^="References"]');
    const rows = await s.until(`document.querySelectorAll(".refs-list > li").length > 10 ? document.querySelectorAll(".refs-list > li").length : null`, 20000);
    const asked = await log();
    await s.shot("references-panel.png");
    check("references_listed_offline_and_nothing_asked", !!rows && asked?.length === 0, { rows, asked: asked?.length });

    // One entry: shown as printed, with an offer to look it up.
    await click(".refs-list .work-row", "Raissi");
    const offer = await s.until(`(() => { const w = document.querySelector(".refs-list li.open .work"); return w && /Look up online/.test(w.textContent) ? w.textContent : null; })()`, 5000);
    check("entry_offers_a_look_up", !!offer, { offer: offer?.slice(0, 120) });

    // Allowed: looked up from the recorded sources.
    await click(".refs-list li.open .work .link-button", "Look up online");
    const found = await s.until(`document.querySelector(".refs-list li.open .work-abstract")?.textContent ?? null`, 10000);
    const setting = await s.call("knowledge.network_setting", null);
    const doi = await s.js(`[...document.querySelectorAll(".refs-list li.open .work-links button")].some((b) => b.textContent.trim() === "DOI")`);
    await s.shot("references-looked-up.png");
    check("allowed_then_looked_up", setting?.allowed === true && /physics-informed/i.test(found ?? "") && doi, { found: found?.slice(0, 80), setting });

    // Papers citing it.
    await click('.refs-list li.open .work-actions [aria-label^="Papers citing it"]');
    const citing = await s.until(`document.querySelector(".refs-list li.open .work-list .work-row-title")?.textContent ?? null`, 10000);
    check("papers_citing_it", /Thermal Modeling of Buildings/i.test(citing ?? ""), { citing });

    // The others are looked up by themselves until stopped; every row has one link: its page, or a search.
    const all = await s.until(`(() => { const h = document.querySelector(".refs-head").textContent; const links = document.querySelectorAll(".refs-list .work-line [aria-label]").length; return /linked/.test(h) && /Finding [1-9]/.test(h) ? { h, links } : null; })()`, 40000);
    await click(".refs-head button", "Stop");
    const stopped = await s.until(`/Look up all/.test(document.querySelector(".refs-head").textContent) || null`, 5000);
    check("references_found_by_themselves", !!all && all.links === rows && !!stopped, { all, rows, stopped });

    // The paper is renewed behind the panel (a found title): the reference that is open stays open.
    const [first] = await s.call("workspace.list_papers", {});
    if (!(await s.js(`!!document.querySelector(".refs-list li.open")`))) await s.js(`document.querySelector(".refs-list .work-row").click()`);
    const wasOpen = await s.until(`document.querySelector(".refs-list li.open") ? true : null`, 4000).catch(() => null);
    await s.call("workspace.set_paper_metadata", { id: first.id, title: "A renewed title", source: "user" });
    const renewed = await s.until(`document.querySelector(".tabs, [role=tablist]") && /A renewed title/.test(document.body.innerText) ? true : null`, 6000).catch(() => null);
    await sleep(500);
    const stays = await s.js(`!!document.querySelector(".refs-list li.open")`);
    check("an_open_reference_stays_open", !!wasOpen && !!renewed && stays, { wasOpen, renewed, stays });
    await s.call("workspace.set_paper_metadata", { id: first.id, title: first.title ?? "", source: first.metadata_source ?? "" });

    // A citation marker shows the card with what is known of the work.
    await click(".side.left .ep-panel [aria-label^='Close'], .side.left [aria-label^='Close']");
    await sleep(300);
    const markers = await s.until(`document.querySelectorAll(".pane.focused .mention.citation").length || null`, 20000);
    await s.js(`[...document.querySelectorAll(".pane.focused .mention.citation")][0]?.click()`);
    const card = await s.until(`document.querySelector(".peek .work .work-title, .peek .ref-choices .work-row-title")?.textContent ?? null`, 10000);
    await s.shot("references-card.png");
    check("citation_marker_shows_the_card", !!markers && !!card, { markers, card });

    // A long list in the card (papers citing it, related papers) scrolls inside the window; the head stays.
    const long = await s.js(`(() => {
      const work = document.querySelector(".peek .work");
      if (!work) return null;
      const list = document.createElement("div");
      list.className = "work-list";
      list.innerHTML = "<ul>" + Array.from({ length: 40 }, (_, i) => '<li><button type="button" class="work-row"><span class="work-row-title">A long list of papers, number ' + i + '</span><span class="muted small">Someone, 2020</span></button></li>').join("") + "</ul>";
      work.append(list);
      const card = document.querySelector(".peek .ep-card").getBoundingClientRect();
      const body = document.querySelector(".peek .ep-card-body");
      body.scrollTop = body.scrollHeight;
      const last = list.querySelector("li:last-child").getBoundingClientRect();
      const head = document.querySelector(".peek .ep-card-head")?.getBoundingClientRect();
      return { top: card.top, bottom: card.bottom, window: innerHeight, scrolled: body.scrollTop, last: last.bottom, head: head?.top };
    })()`);
    await s.shot("references-long-list.png");
    check("a_long_list_scrolls_inside_the_card", !!long && long.top >= 0 && long.bottom <= long.window && long.scrolled > 0 && long.last <= long.bottom + 1 && long.head >= long.top - 1, { long });
    await s.key("Escape");

    // Where a term is used (KNO.9): a selected abbreviation, its written-out form, pages, definitions first.
    const selected = await s.js(`(() => { const w = [...document.querySelectorAll(".pane.focused .text-layer span[data-page]")].find((e) => /\\bMPCs?\\b/.test(e.textContent) && e.getBoundingClientRect().top > 80);
      if (!w) return false; w.scrollIntoView({ block: "center" }); const n = w.firstChild; const i = n.textContent.search(/\\bMPC/);
      const r = document.createRange(); r.setStart(n, i); r.setEnd(n, i + 3); const g = getSelection(); g.removeAllRanges(); g.addRange(r);
      document.querySelector(".pane.focused .scroller").dispatchEvent(new MouseEvent("mouseup", { bubbles: true })); return true; })()`);
    await s.until(`document.querySelector(".selection-bar") ? true : null`, 4000);
    await click('.selection-bar [aria-label^="Where is it used"]');
    const usage = await s.until(`(() => { const u = document.querySelector(".peek .term-usage"); return u ? { pages: u.querySelectorAll(".term-pages .loc-chip").length, uses: u.querySelectorAll(".term-list li").length, forms: u.querySelector("p.muted")?.textContent ?? "" } : null; })()`, 15000);
    await s.shot("references-term-usage.png");
    check("term_usage_lists_every_place", selected && usage?.pages > 1 && usage?.uses > 2 && /predictive/i.test(usage?.forms ?? ""), { usage });
    await s.key("Escape");
    await s.js("getSelection().removeAllRanges()");

    // From the web (§17.22): a DOI. One without a free copy says so and offers its page; one with a
    // copy downloads it, keeps its details and opens it.
    const give = async (text) => {
      if (!(await s.js(`!!document.querySelector(".ep-dialog .prompt-input")`))) {
        await s.key("O", { ctrl: true, shift: true });
        await s.until(`document.querySelector(".ep-dialog .prompt-input") ? true : null`, 4000);
      }
      await s.js(`(() => { const e = document.querySelector(".ep-dialog .prompt-input"); e.value = ${JSON.stringify(text)}; e.dispatchEvent(new InputEvent("input", { bubbles: true })); })()`);
      await click(".ep-dialog .ep-dialog-actions button", "Download");
    };
    const said = (words) => s.until(`(() => { const w = document.querySelector(".ep-dialog .from-web")?.textContent ?? ""; return ${words}.test(w) ? w : null; })()`, 10000);
    await give("https://doi.org/10.1016/j.jcp.2018.10.045");
    const closed = await said(/No free PDF.*Open the page in the browser/);
    await s.shot("from-web-no-free-copy.png");
    await give("not an address");
    const nowhere = await said(/not a web address, a DOI or an arXiv number/);
    await give("http://127.0.0.1:9/a.pdf");
    const silent = await said(/did not answer/);
    check("what_goes_wrong_is_said_in_the_dialog", !!closed && !!nowhere && !!silent, { closed, nowhere, silent });
    // Air-gapped: an address is not asked either, and the log has nothing new.
    const entries = (await log())?.length;
    await s.call("knowledge.set_network", { allowed: true, air_gapped: true });
    await give("http://127.0.0.1:9/b.pdf");
    const gapped = await said(/air-gapped/);
    const still = (await log())?.length;
    await s.call("knowledge.set_network", { allowed: true, air_gapped: false });
    check("air_gapped_downloads_nothing", !!gapped && still === entries, { gapped, entries, still });
    const papers = () => s.call("workspace.list_papers", { offset: 0, sort: "added" });
    const tab = (words) => s.until(`(() => { const x = document.querySelector('.tab-strip [aria-selected="true"]')?.textContent ?? ""; return !document.querySelector(".ep-dialog") && ${words}.test(x) ? x : null; })()`, 15000);
    const before = (await papers())?.length;
    await give("doi:10.48550/arXiv.1706.03762");
    const opened = await tab(/Attention Is All You Need/);
    const added = (await papers())?.find((p) => p.metadata_source === "scholar");
    await s.shot("from-web-doi.png");
    check("a_doi_is_given_and_the_paper_opens", !!opened && added?.title === "Attention Is All You Need" && added?.authors?.length === 2, { opened, added });
    // A web address: the file says neither authors nor year, its arXiv number finds them.
    const server = createServer((_, r) => r.writeHead(200, { "Content-Type": "application/pdf" }).end(ARXIV_PAGE)).listen(0, "127.0.0.1");
    await new Promise((r) => server.once("listening", r));
    await s.call("workspace.remove_paper", { id: added?.id });
    await give(`http://127.0.0.1:${server.address().port}/1706.03762.pdf`);
    await tab(/Attention Is All You Need/);
    let whole = null;
    for (let i = 0; i < 40 && !whole; i++) {
      whole = (await papers())?.find((p) => p.looked_up_ms && p.source_url?.startsWith("http://127.0.0.1")) ?? null;
      if (!whole) await sleep(250);
    }
    server.close();
    const cited = whole && (await s.call("publishing.cite", { sources: [{ paper: whole.id }], style: "apa" }))?.entries?.[0];
    check("an_address_brings_authors_and_year", /Vaswani, A\., & Shazeer, N\. \(2017\)/.test(cited?.text ?? "") && !(cited.missing ?? []).includes("year"), { cited, whole });
    // The paper this began with has its DOI from its first page: it is opened, not added again.
    await give("10.48550/arXiv.2111.12066");
    const again = await tab(/Thermal Modeling of Buildings/);
    const after = (await papers())?.length;
    check("a_paper_of_the_library_is_opened_by_its_doi", !!again && after === before + 1, { again, before, after });

    // A download that finds nobody (an address of this computer where nothing listens) is logged too,
    // without what follows the "?".
    await s.js(`window.__TAURI_INTERNALS__.invoke("download_pdf", { url: "http://127.0.0.1:9/a.pdf?key=secret" }).then(() => true, () => false)`);
    await sleep(500);
    const download = (await log())?.find((e) => e.purpose === "download");
    check("a_download_is_logged_without_its_query", download?.url === "http://127.0.0.1:9/a.pdf" && download.status === 0, { download });

    // Every request is listed in Settings.
    const requests = (await log())?.length ?? 0;
    await s.key(",", { ctrl: true });
    const shown = await s.until(`document.querySelectorAll(".ep-dialog .net-log tbody tr").length || null`, 5000);
    const crossref = await s.js(`[...document.querySelectorAll(".ep-dialog .net-log tbody tr")].some((r) => r.textContent.includes("Crossref") && r.textContent.includes("10.1016/j.jcp.2018.10.045"))`);
    const row = await s.js(`[...document.querySelectorAll(".ep-dialog .net-log tbody tr")].find((r) => r.textContent.includes("a.pdf"))?.textContent ?? null`);
    await click(".ep-dialog button, .ep-dialog [role=tab]", "Sources");
    await sleep(500);
    await s.js(`document.querySelector(".ep-dialog .net-log")?.scrollIntoView()`);
    await s.shot("references-settings-log.png");
    check("settings_lists_every_request", requests > 0 && shown >= Math.min(requests, 200) && crossref && /Download/.test(row ?? ""), { requests, shown, row });
  } finally {
    await s.close();
  }

  // Every source asks to wait ten minutes: that is said, with what was found and a way to go on.
  await t.phase("sources that ask to wait", async () => {
    process.env.EP_SCHOLAR_REPLAY = replayOf(t.dir("replay-wait"), [{ url: "https://*", status: 429, retry_after: 600 }]);
    const w = await t.launch({ args: [paper], data: t.dir("data-wait"), webview: t.dir("webview-wait") });
    const press = (sel, text) =>
      w.js(`(() => { const e = [...document.querySelectorAll(${JSON.stringify(sel)})].find((x) => x.textContent.includes(${JSON.stringify(text)})); e?.click(); return !!e; })()`);
    await w.until(`document.querySelector(".pane.focused img.page-canvas")`, 20000);
    await w.js(`(() => { if (!document.querySelector(".side.left")) document.querySelector('.topbar [aria-label^="Side panel"]').click(); })()`);
    await w.until(`document.querySelector('.side.left [role="tab"][aria-label^="References"]') ? true : null`, 4000);
    await w.js(`document.querySelector('.side.left [role="tab"][aria-label^="References"]').click()`);
    await w.until(`document.querySelectorAll(".refs-list > li").length > 10 ? true : null`, 20000);
    await press(".refs-list .work-row", "Raissi");
    await w.until(`/Look up online/.test(document.querySelector(".refs-list li.open .work")?.textContent ?? "") || null`, 5000);
    await press(".refs-list li.open .work .link-button", "Look up online");
    const waits = await w.until(`document.querySelector(".refs-wait")?.textContent ?? null`, 40000).catch(() => null);
    await w.shot("references-waiting.png");
    // It stays quiet: nothing more is asked by itself.
    const count = async () => (await w.call("knowledge.network_log", { limit: 500 }))?.length;
    const asked = await count();
    await sleep(3000);
    const later = await count();
    check("waiting_is_said", /ask us to wait/.test(waits ?? "") && /Go on/.test(waits ?? "") && later === asked, { waits, asked, later });
  });
});
