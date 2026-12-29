// The Reader window (guideline §2): one-row top bar, tool rail, left panel (navigation), the
// panes with the document, right panel (notes), status line; focus mode shows only the page.

import type { Cite, Hit, Paper } from "@quodpaper/bindings";
import { BusError } from "@quodpaper/bindings";
import { Banner, Button, Dialog, dialogOpen, FoldButton, Icon, IconButton, type MenuItem, Panel, StatusItem, StatusLine, PAPERS, TEXT_SIZES, THEMES, density, foldToFit, hideToast, kept, openMenu, paperChoice, setDensity, setPaper, setTextSize, setTheme, showToast, t, textSize, theme, primary, followPointer, tip } from "@quodpaper/kit";
import { For, type JSX, Show, createEffect, createMemo, createSignal, on, onCleanup, onMount, untrack } from "solid-js";
import { createStore } from "solid-js/store";

import { ToolRail, toolHint } from "./annotations/ToolRail";
import { annotationsOf, marksHidden, onAnnotationError, picked, redo, remove, saveIntoPdf, savedAt, setMarksHidden, setPicked, setTool, tool, typing, undo } from "./annotations/state";
import { bus, onBusEvent, onDropFiles, onOpenFiles, onPrintFailed, openPaperExternally, pickPdfs, takePendingFiles } from "./host";
import { shutBrowserMenu } from "./shell/browser-menu";
import { serverIcon } from "./shell/ModelState";
import { undoInFields } from "./shell/field-undo";
import { exportNotes, saveCopyWithAnnotations } from "./shell/paper-files";
import { DownloadsDialog } from "./downloads/Downloads";
import { type Download, percent } from "./downloads/queue";
import { downloads, downloadsOpen, fetchModel, onPageModelReady, setDownloadsOpen } from "./downloads/state";
import { addTextLayer, canAddTextLayer, layoutModel, prepare, refreshModels, running, setPeek, setSettingsOpen as setSettings, settingsOpen as settings } from "./intel/state";
import { importPdf, lookUpDetails, openDefaultLibrary, project, whyNot } from "./library";
import { NotesPanel } from "./notes/NotesPanel";
import { ChatPanel } from "./assistant/ChatPanel";
import { findReferences, leaveFinding, netBusy, network, startNetwork, useOpener } from "./references/state";
import { flushAll, onNotesError } from "./notes/state";
import { registerActions } from "./shell/actions";
import { libraryUndo } from "./shell/undo-slot";
import { eachFile, listFailed } from "./shell/batch";
import {
  type LeftTab,
  focusMode,
  goToPlace,
  leftPanel,
  leftWidth,
  marginView,
  onNavigate,
  onOpenAssistant,
  onOpenPlace,
  rightPanel,
  RIGHT_LEAST,
  rightWidth,
  setFocusMode,
  setLeftPanel,
  setLeftWidth,
  setRightPanel,
  setRightWidth,
  toggleMarginView,
  toggleRightPanel,
} from "./shell/frame";
import { answerCost, digestStatus, digests, makeDigests, setAskOpen, stopDigests } from "./assistant/ask";
import { setUnderstandOn, startUnderstanding, understand, understandOn } from "./assistant/understand";
import { LibraryView } from "./shell/LibraryView";
import { exportLibrary, focusLibrarySearch, setZoteroOpen } from "./shell/library-actions";
import { FromWeb } from "./shell/FromWeb";
import { KeymapSettings, Palette } from "./shell/Overlays";
import { activate, activeTab, closeTab, moveTab, openPapers, openTab, paperOnScreen, papersShown, restore, session, setShowLibrary, showInOther, splitSame, tabIds, toggleSplit, updatePaper } from "./shell/session";
import { setSheetOpen, sheetOpen, supplements } from "./intel/attachments";
import { findLabelled } from "./intel/sheet";
import { SheetView } from "./intel/SheetView";
import { togglePins } from "./intel/PinPane";
import { pins, pinsHidden } from "./intel/pins";
import { PrintSheet } from "./shell/Print";
import { canExplain, explainCard, languageModels, lookingAtAll, refreshLanguageModels, servedBy, stopLookingAtAll } from "./assistant/explain";
import { Settings } from "./shell/Settings";
import { guideOpen, openSettings, setGuideOpen, setSetupAt, setupAt } from "./shell/settings-page";
import { modelChoices } from "./shell/model-choice";
import { Setup, setupDone } from "./shell/Setup";
import { UpdateNotice } from "./updates/UpdateNotice";
import { noticed, startUpdates, whatIsNew } from "./updates/state";
import { SetupGuide } from "./shell/SetupGuide";
import { PaperLimitAsk } from "./shell/PaperLimitAsk";
import { ReadingCostAsk } from "./shell/ReadingCostAsk";
import { tokens } from "./shell/where-models";
import { startEnhancing } from "./connections/Enhancing";
import { askPaperUse, paperUse, startPaperUse, usedLine } from "./shell/paper-use";
import { SidePanel } from "./shell/SidePanel";
import type { Marks, ViewerApi, ViewerStatus } from "./viewer/Viewer";
import { bindFind, hideFindMarks } from "./viewer/find";
import { FindBar } from "./viewer/FindBar";
import { Viewer } from "./viewer/Viewer";

const ZOOM_STEPS = [0.5, 0.75, 1, 1.25, 1.5, 2, 3, 4];
const LEFT_TABS: { id: LeftTab; icon: Parameters<typeof IconButton>[0]["icon"]; label: () => string; shortcut?: string }[] = [
  { id: "outline", icon: "list-tree", label: () => t("panel.outline") },
  { id: "thumbnails", icon: "layout-grid", label: () => t("panel.thumbnails") },
  { id: "find", icon: "search", label: () => t("panel.find"), shortcut: "Ctrl+F" },
  { id: "bookmarks", icon: "bookmark", label: () => t("panel.bookmarks") },
  { id: "annotations", icon: "list-checks", label: () => t("panel.annotations") },
  { id: "references", icon: "quote", label: () => t("panel.references") },
  { id: "connected", icon: "network", label: () => t("panel.connected") },
  { id: "history", icon: "history", label: () => t("panel.history") },
];
const TOOL_KEYS = [
  ["select", "V"],
  ["highlight", "H"],
  ["underline", "U"],
  ["strike_out", "S"],
  ["note", "N"],
  ["free_text", "T"],
  ["ink", "D"],
  ["rectangle", "R"],
  ["ellipse", "O"],
  ["line", "L"],
  ["arrow", "A"],
  ["eraser", "E"],
  ["squiggly", ""],
] as const;

export function App(): JSX.Element {
  const [error, setError] = createSignal<string | null>(null);
  const [busy, setBusy] = createSignal(false);
  const [dragging, setDragging] = createSignal(false);
  const [findFocus, setFindFocus] = createSignal(0);
  const [palette, setPalette] = createSignal(false);
  const [keymap, setKeymap] = createSignal(false);
  /** The first-run setup: once on a new computer, and again from the palette. */
  if (!setupDone()) setSetupAt("welcome");
  const [confirm, setConfirm] = createSignal<{ message: string; detail?: string; answer: (ok: boolean) => void } | null>(null);
  const [urlPrompt, setUrlPrompt] = createSignal(false);
  const [savingPdf, setSavingPdf] = createSignal(false);
  const [showSaved, setShowSaved] = createSignal(false);
  // Focus mode's top bar, shown while the pointer is at the top edge; hidden again whenever focus
  // mode starts or ends.
  const [barShown, setBarShown] = createSignal(false);
  createEffect(on(focusMode, () => setBarShown(false), { defer: true }));
  const [modelDialog, setModelDialog] = createSignal(false);
  const [addingText, setAddingText] = createSignal(false);
  // The find bar over the focused pane (design language §17.4).
  const [findBar, setFindBar] = createSignal(0);
  // Printing prints the paper through the Reader's print sheet and the standard print dialog
  // (design language §17.9): it needs no other PDF app.
  const [printing, setPrinting] = createSignal<Paper | null>(null);
  const printPdf = (p: Paper): void => {
    setPrinting(p);
  };
  // Share of the first pane in split view (design language §17.6), remembered.
  const keptSplit = kept("ep.pane-split", 0.5, (v) => typeof v === "number" && v >= 0.15 && v <= 0.85);
  const [split, setSplit] = createSignal(keptSplit.read());
  // Pins are kept while their paper is open (plan C4).
  const saveSplit = (v: number): void => {
    setSplit(v);
    keptSplit.write(v);
  };
  let panesBox: HTMLDivElement | undefined;
  const dragSplit = (e: PointerEvent): void => {
    const box = panesBox?.getBoundingClientRect();
    if (!box) return;
    const handle = e.currentTarget as HTMLElement;
    handle.classList.add("dragging");
    const min = Math.min(0.45, 280 / box.width);
    followPointer({
      move: (m) => saveSplit(Math.min(1 - min, Math.max(min, (m.clientX - box.left) / box.width))),
      end: () => handle.classList.remove("dragging"),
    });
  };
  const [note, setNote] = createSignal<string | null>(null);
  const [status, setStatus] = createStore<Record<string, ViewerStatus>>({});
  const [marks, setMarks] = createStore<Record<string, Marks>>({});
  const apis = new Map<string, ViewerApi>();
  // What is kept for a tab goes with it, however it was closed (its button, Ctrl+W, the paper
  // removed, the split joined).
  createEffect(() => {
    const open = tabIds();
    untrack(() => {
      for (const id of apis.keys()) if (!open.has(id)) apis.delete(id);
      for (const id of Object.keys(status)) if (!open.has(id)) setStatus(id, undefined as unknown as ViewerStatus);
      for (const id of Object.keys(marks)) if (!open.has(id)) setMarks(id, undefined as unknown as Marks);
    });
  });

  const report = (e: unknown): void => {
    setError(e instanceof BusError ? e.message : String((e as Error)?.message ?? e));
  };
  onAnnotationError(report);
  onNotesError(report);
  const ask = (message: string, detail?: string): Promise<boolean> => new Promise((answer) => setConfirm({ message, detail, answer }));
  const current = (): { api: ViewerApi | undefined; status: ViewerStatus | undefined; paper: Paper | null } => {
    const tab = activeTab();
    return { api: tab ? apis.get(tab.id) : undefined, status: tab ? status[tab.id] : undefined, paper: tab?.paper ?? null };
  };
  // Commands act on what is on screen: the paper of the focused pane, never one behind the
  // Library or in a tab at the back.
  const reading = (): boolean => !!paperOnScreen();
  /** The view on screen (behind the Library its viewer is gone, though its API is kept). */
  const view = (): ViewerApi | undefined => (reading() ? current().api : undefined);

  // A mark's card closes when its paper leaves the screen (another tab, the Library), so Delete
  // never removes a mark nobody sees; a card opened over a paper (peek) when another paper comes.
  createEffect(() => {
    const shown = papersShown();
    const p = untrack(picked);
    if (p && !shown.includes(p.paper)) setPicked(null);
  });
  createEffect(on(() => paperOnScreen()?.id, () => setPeek(null), { defer: true }));

  // The references of the paper on screen are found and linked by themselves, a moment after it
  // opens, when the person allows the scholarly sources.
  // A memo: the paper is renewed with every change of it, and that must not begin anew.
  const findFor = createMemo(() => {
    const p = paperOnScreen();
    return p && network().allowed && !network().air_gapped && !p.air_gapped ? p.id : null;
  });
  createEffect(
    on(findFor, (id) => {
      leaveFinding();
      if (!id) return;
      const wait = window.setTimeout(() => findReferences(id), 4000);
      onCleanup(() => window.clearTimeout(wait));
    }),
  );

  // "Saved" shows for two seconds after each change (guideline §9.3).
  createEffect(
    on(savedAt, (at) => {
      if (!at) return;
      setShowSaved(true);
      const id = window.setTimeout(() => setShowSaved(false), 2000);
      onCleanup(() => window.clearTimeout(id));
    }),
  );

  // Save into PDF (Ctrl+S): the paper gets a new managed copy; open tabs keep showing the same
  // pages (annotations are drawn from the store), so nothing reloads.
  const savePdf = async (paper: Paper): Promise<void> => {
    setSavingPdf(true);
    try {
      const updated = await saveIntoPdf(paper.id);
      if (updated) updatePaper(updated);
    } finally {
      setSavingPdf(false);
    }
  };

  // Scanned pages: write the recognised text into a new version of the PDF (P1.M4.OCR.2).
  const addText = async (paper: Paper): Promise<void> => {
    setAddingText(true);
    try {
      const r = await addTextLayer(paper);
      updatePaper(r.paper);
      setNote(t("intel.added_text_layer", { pages: r.pages }));
      window.setTimeout(() => setNote(null), 3000);
    } catch (e) {
      report(e);
    } finally {
      setAddingText(false);
    }
  };

  // The one search (design language §17.4): the find bar and the Find list share it.
  bindFind({
    paper: () => current().paper,
    openPapers: () => openPapers(),
    page: () => current().status?.page ?? 1,
    onHits: (hits, active) => showHits(hits, active),
  });
  const openFindBar = (): void => {
    if (!current().paper) return openFind();
    setFindBar((n) => n + 1);
  };
  const closeFindBar = (): void => {
    setFindBar(0);
    if (leftPanel() !== "find") hideFindMarks();
    current().api?.focus();
  };

  // Several files are added each on its own: the ones that worked open, and one message names
  // the files that did not (by name) and why.
  async function importAndOpen(paths: string[]): Promise<void> {
    if (paths.length === 0) return;
    setBusy(true);
    setError(null);
    try {
      const { done, failed } = await eachFile(paths, (f) => importPdf(f), whyNot(t("file.not_pdf")));
      for (const p of done) openTab(p);
      const [one] = failed;
      if (failed.length === 1 && one) setError(t("library.not_added_one", { name: one.name, why: one.why }));
      else if (failed.length > 1) setError(t("library.not_added", { n: failed.length, list: listFailed(failed) }));
    } catch (e) {
      report(e);
    } finally {
      setBusy(false);
    }
  }
  const addPdfs = async (): Promise<void> => importAndOpen(await pickPdfs(t("library.add")));

  // Find hits: give each open tab the hits in its paper; bring the active hit's tab forward.
  const showHits = (hits: Hit[], active: number | null): void => {
    for (const pane of session.panes) {
      for (const tab of pane.tabs) {
        const mine = hits.map((h, i) => ({ h, i })).filter(({ h }) => h.paper === tab.paper.file.hash);
        const idx = mine.findIndex(({ i }) => i === active);
        setMarks(tab.id, { hits: mine.map(({ h }) => ({ page: h.page, rects: h.rects })), active: idx >= 0 ? idx : null });
      }
    }
    const a = active === null ? undefined : hits[active];
    if (a) {
      session.panes.forEach((pane, pi) => {
        const tab = pane.tabs.find((tb) => tb.paper.file.hash === a.paper);
        if (tab && pane.active !== tab.id) activate(pi, tab.id);
      });
    }
  };

  // The history opens the chat.
  onOpenAssistant(() => setRightPanel("assistant"));
  // Location chips in notes go back to the place: the paper's tab comes forward, the passage
  // flashes once, a quoted mark opens its card.
  onNavigate((paper, page, y, annotation) => {
    let found: { pane: number; tab: string } | null = null;
    session.panes.forEach((pane, pi) => {
      const tab = pane.tabs.find((tb) => tb.paper.id === paper);
      if (tab && !found) found = { pane: pi, tab: tab.id };
    });
    const f = found as { pane: number; tab: string } | null;
    if (!f) return;
    activate(f.pane, f.tab);
    queueMicrotask(() => {
      const api = apis.get(f.tab);
      api?.goTo(page, Math.max(0, y - 60));
      if (annotation) setPicked({ paper, id: annotation, edit: true });
      else api?.flash(page, y);
    });
  });

  // One way to open a paper at a place, by the paper or its id (fetched when it is not open);
  // what goes wrong is said. `where` may have to be looked up in the paper.
  type Place = { page: number; y: number };
  const openPlace = async (who: Paper | string, where: Place | ((p: Paper) => Promise<Place>)): Promise<Paper | null> => {
    try {
      const p = typeof who === "string" ? (openPapers().find((x) => x.id === who) ?? (await bus("workspace.get_paper", { id: who }))) : who;
      const at = typeof where === "function" ? await where(p) : where;
      openAt(p, at.page, at.y);
      return p;
    } catch (e) {
      showToast((e as Error).message ?? String(e));
      return null;
    }
  };

  // A pinned card goes back to its place: the paper comes forward, or is opened at the place.
  onOpenPlace((paper, page, y) => {
    // Shown in a pane: that view scrolls there.
    if (session.panes.some((pane) => pane.tabs.some((tb) => tb.id === pane.active && tb.paper.id === paper))) return goToPlace(paper, page, y);
    // Open in a tab behind another: its view is made again when the tab comes forward, so the
    // place waits for the new view (the old one is gone) instead of its last place being kept.
    for (const pane of session.panes) for (const tb of pane.tabs) if (tb.paper.id === paper) apis.delete(tb.id);
    void openPlace(paper, { page, y });
  });

  // A paper named by id (a reference in the library, or a copy just added) opens in a tab.
  useOpener((id) => void openPlace(id, { page: 1, y: 0 }));
  startNetwork();
  // Details of papers that were never looked up, once sources are allowed and the window is ready.
  createEffect(() => {
    if (!network().allowed || !project()) return;
    const soon = setTimeout(lookUpDetails, 3000);
    onCleanup(() => clearTimeout(soon));
  });

  // A cited passage (chat): its paper comes forward (opened when needed), the page goes to the
  // passage and it is marked with the find marks until the next search or cite.
  const openCite = (cite: Cite): void => {
    const rects = cite.quads.map((q) => {
      const xs = q.p.map((x) => x.x);
      const ys = q.p.map((x) => x.y);
      return { page: q.page, x0: Math.min(...xs), y0: Math.min(...ys), x1: Math.max(...xs), y1: Math.max(...ys) };
    });
    const y = rects[0]?.y0 ?? 0;
    const mark = (): boolean => {
      for (const pane of session.panes)
        for (const tab of pane.tabs)
          if (tab.paper.id === cite.paper) {
            setMarks(tab.id, { hits: rects[0] ? [{ page: rects[0].page, rects }] : [], active: 0 });
            return true;
          }
      return false;
    };
    void openPlace(cite.paper, { page: cite.page, y: Math.max(0, y - 60) }).then((p) => {
      if (!p) return;
      // The tab may still be on its way.
      const end = Date.now() + 15000;
      const again = (): void => {
        if (!mark() && Date.now() < end) window.setTimeout(again, 50);
      };
      again();
    });
  };

  // An SI PDF opens as a paper; at the figure or table a mention names, when it is found (plan C7).
  supplements.open = (a, label) => {
    if (a.kind !== "pdf") {
      setSheetOpen(a);
      return;
    }
    if (!a.as_paper) {
      showToast(t("supplement.deleted", { name: a.name }));
      return;
    }
    void openPlace(a.as_paper, async (p) => {
      if (!label) return { page: 1, y: 0 };
      const c = await bus("document.contents", { file: p.file }).catch(() => null);
      const o = c ? findLabelled([...c.figures, ...c.tables], label) : null;
      return { page: o?.rect.page ?? 1, y: Math.max(0, (o?.rect.y0 ?? 0) - 40) };
    });
  };
  const openAt = (p: Paper, page: number, y: number): void => {
    openTab(p);
    const end = Date.now() + 15000;
    const go = (): void => {
      const tab = activeTab();
      const api = tab?.paper.id === p.id ? apis.get(tab.id) : undefined;
      if (api) api.openAt(page, y);
      else if (tab?.paper.id === p.id && Date.now() < end) window.setTimeout(go, 50);
    };
    queueMicrotask(go);
  };

  const withPaper = (f: (p: Paper) => void) => (): void => {
    const p = paperOnScreen();
    if (p) f(p);
  };
  const toggleLeft = (tab: LeftTab): void => setLeftPanel(leftPanel() === tab ? null : tab);
  const openFind = (): void => {
    setLeftPanel("find");
    setFindFocus((v) => v + 1);
  };

  registerActions([
    { id: "file.add", title: () => t("library.add"), keys: "Ctrl+O", run: () => void addPdfs() },
    { id: "file.url", title: () => t("library.open_url"), keys: "Ctrl+Shift+O", run: () => setUrlPrompt(true) },
    { id: "view.library", title: () => t("library.title"), keys: "Ctrl+L", run: () => setShowLibrary(!session.showLibrary) },
    {
      id: "library.ask",
      title: () => t("ask.title"),
      keys: "Ctrl+Shift+L",
      run: () => {
        setAskOpen(true);
        setShowLibrary(true);
      },
    },
    { id: "library.zotero", title: () => t("zotero.import"), enabled: () => session.showLibrary, run: () => setZoteroOpen(true) },
    { id: "library.export", title: () => t("export_files.action"), enabled: () => session.showLibrary, run: () => void exportLibrary().catch(report) },
    { id: "palette", title: () => t("palette.title"), keys: "Ctrl+K", run: () => setPalette(true) },
    { id: "keymap", title: () => t("keymap.title"), run: () => setKeymap(true) },
    { id: "settings", title: () => t("settings.title"), keys: "Ctrl+,", run: () => setSettings(true) },
    { id: "about", title: () => t("about.command"), run: whatIsNew },
    { id: "guide.ai", title: () => t("guide.title"), run: () => setGuideOpen("all") },
    { id: "setup", title: () => t("setup.again"), run: () => setSetupAt("welcome") },
    { id: "find", title: () => t("panel.find"), keys: "Ctrl+F", run: () => (session.showLibrary ? focusLibrarySearch() : openFindBar()) },
    { id: "find.list", title: () => `${t("panel.find")}: ${t("panel.title_list")}`, keys: "Ctrl+Shift+F", enabled: reading, run: openFind },
    { id: "panel.left", title: () => t("frame.left_panel"), keys: "Ctrl+B", enabled: () => reading() && !typing(), run: () => setLeftPanel(leftPanel() ? null : "outline") },
    ...LEFT_TABS.filter((x) => x.id !== "find").map((x) => ({ id: `panel.${x.id}`, title: x.label, enabled: reading, run: () => toggleLeft(x.id) })),
    { id: "panel.notes", title: () => t("panel.notes"), keys: "Ctrl+Shift+N", enabled: reading, run: () => toggleRightPanel("notes") },
    { id: "panel.assistant", title: () => t("panel.assistant"), keys: "Ctrl+Shift+A", enabled: () => reading() && !typing(), run: () => toggleRightPanel("assistant") },
    { id: "view.focus", title: () => t("frame.focus_mode"), keys: "F11", run: () => setFocusMode(!focusMode()) },
    { id: "view.focus2", title: () => t("frame.focus_mode"), keys: "Ctrl+.", run: () => setFocusMode(!focusMode()) },
    {
      id: "bookmark.add",
      title: () => t("panel.add_bookmark"),
      keys: "Ctrl+D",
      enabled: reading,
      run: withPaper((paper) => {
        const page = current().status?.page ?? 1;
        void bus("workspace.add_bookmark", { name: "", location: { paper: paper.id, page } }).then(() => setLeftPanel("bookmarks"), report);
      }),
    },
    { id: "view.split", title: () => (session.panes.length > 1 ? t("tabs.unsplit") : t("tabs.split")), keys: "Ctrl+\\", enabled: reading, run: toggleSplit },
    { id: "view.split_same", title: () => t("tabs.split_same"), enabled: reading, run: splitSame },
    {
      id: "tab.close",
      title: () => t("tabs.close"),
      keys: "Ctrl+W",
      enabled: reading,
      run: () => {
        const tab = activeTab();
        if (tab) closeTab(session.focused, tab.id);
      },
    },
    {
      id: "tab.next",
      title: () => t("tabs.next"),
      keys: "Ctrl+Tab",
      run: () => {
        const pane = session.panes[session.focused];
        if (!pane || pane.tabs.length === 0) return;
        const i = pane.tabs.findIndex((tb) => tb.id === pane.active);
        const next = pane.tabs[(i + 1) % pane.tabs.length];
        if (next) activate(session.focused, next.id);
      },
    },
    { id: "nav.back", title: () => t("viewer.back"), enabled: () => !!view(), run: () => view()?.back() },
    { id: "nav.forward", title: () => t("viewer.forward"), enabled: () => !!view(), run: () => view()?.forward() },
    { id: "zoom.width", title: () => t("viewer.fit_width"), enabled: () => !!view(), run: () => view()?.setZoom({ kind: "fit_width" }) },
    { id: "zoom.page", title: () => t("viewer.fit_page"), enabled: () => !!view(), run: () => view()?.setZoom({ kind: "fit_page" }) },
    { id: "mode.continuous", title: () => t("viewer.mode_continuous"), enabled: () => !!view(), run: () => view()?.setMode("continuous") },
    { id: "mode.single", title: () => t("viewer.mode_single"), enabled: () => !!view(), run: () => view()?.setMode("single") },
    { id: "mode.two_page", title: () => t("viewer.mode_two_page"), enabled: () => !!view(), run: () => view()?.setMode("two_page") },
    { id: "paper.external", title: () => t("viewer.open_external"), enabled: reading, run: withPaper((p) => void openPaperExternally(p.file.hash).catch(report)) },
    { id: "paper.print", title: () => t("viewer.print"), keys: "Ctrl+P", enabled: reading, run: withPaper((p) => printPdf(p)) },
    {
      id: "annot.undo",
      title: () => t("annot.undo"),
      keys: "Ctrl+Z",
      // In a paper its last edit; on the Library its last change (a removal, a move), once.
      enabled: () => !typing() && (reading() || (session.showLibrary && !dialogOpen() && libraryUndo.has())),
      run: () => {
        const p = paperOnScreen();
        if (p) void undo(p.id);
        else if (session.showLibrary) void libraryUndo.run().then((done) => done && hideToast(), report);
      },
    },
    { id: "annot.redo", title: () => t("annot.redo"), keys: "Ctrl+Y", enabled: () => reading() && !typing(), run: withPaper((p) => void redo(p.id)) },
    { id: "annot.redo2", title: () => t("annot.redo"), keys: "Ctrl+Shift+Z", enabled: () => reading() && !typing(), run: withPaper((p) => void redo(p.id)) },
    { id: "annot.save_pdf", title: () => t("annot.save_pdf"), keys: "Ctrl+S", enabled: () => reading() && !savingPdf(), run: withPaper((p) => void savePdf(p)) },
    {
      id: "intel.text_layer",
      title: () => t("intel.add_text_layer"),
      enabled: () => canAddTextLayer(paperOnScreen()?.file.hash ?? "") && !addingText(),
      run: withPaper((p) => void addText(p)),
    },
    { id: "annot.hide", title: () => (marksHidden() ? t("annot.show_all") : t("annot.hide_all")), keys: "Ctrl+H", enabled: reading, run: () => setMarksHidden(!marksHidden()) },
    { id: "notes.margin", title: () => t("notes.margin_view"), keys: "Ctrl+Shift+M", enabled: reading, run: withPaper((p) => toggleMarginView(p.id)) },
    {
      id: "annot.delete",
      title: () => t("annot.delete"),
      keys: "Delete",
      enabled: () => papersShown().includes(picked()?.paper ?? "") && !typing(),
      run: () => {
        const p = picked();
        if (p) void remove(p.paper, p.id);
      },
    },
    { id: "explain.selection", title: () => t("explain.selection"), keys: "Ctrl+E", enabled: () => !!view() && canExplain(), run: () => void view()?.explainSelection() },
    { id: "annot.copy_cite", title: () => t("annot.copy_cite"), keys: "Ctrl+Shift+C", enabled: () => !!view(), run: () => void view()?.copyCitation() },
    ...TOOL_KEYS.map(([tl, key]) => ({
      id: `tool.${tl}`,
      title: () => `${t("annot.tools")}: ${t(tl === "select" ? "annot.tool.select" : tl === "eraser" ? "annot.tool.eraser" : `annot.kind.${tl}`)}`,
      ...(key ? { keys: key } : {}),
      enabled: () => reading() && !typing(),
      run: () => setTool(tl),
    })),
    ...THEMES.map((th) => ({ id: `theme.${th}`, title: () => `${t("settings.theme")}: ${t(`theme.${th}`)}`, run: () => setTheme(th) })),
    { id: "paper.auto", title: () => `${t("settings.paper")}: ${t("paper.auto")}`, run: () => setPaper("auto") },
    ...PAPERS.map((p) => ({ id: `paper.${p}`, title: () => `${t("settings.paper")}: ${t(`paper.${p}`)}`, run: () => setPaper(p) })),
    { id: "view.density", title: () => t("settings.compact"), run: () => setDensity(density() === "compact" ? "comfortable" : "compact") },
  ]);

  // Prepare the open papers again, now with a new model.
  const prepareAll = (): void => {
    for (const pane of session.panes) for (const tab of pane.tabs) void prepare(tab.paper.file, [status[tab.id]?.page ?? 1]);
  };
  onPageModelReady(prepareAll);
  const downloading = (): Download | undefined => downloads().find((d) => d.state === "running");

  // Ctrl+P is the Reader's print (the paper), never the browser's print of the interface.
  // What services used for the paper on screen, and its limit, which Settings can change.
  createEffect(() => {
    const id = current().paper?.id;
    void languageModels()?.paper_limit;
    if (id) void askPaperUse(id);
  });
  onMount(() => {
    const stopBrowserPrint = (e: KeyboardEvent): void => {
      if (!(primary(e) && !e.shiftKey && e.key.toLowerCase() === "p")) return;
      e.preventDefault();
      e.stopPropagation();
      const p = paperOnScreen();
      if (p) printPdf(p);
    };
    window.addEventListener("keydown", stopBrowserPrint, true);
    onCleanup(() => window.removeEventListener("keydown", stopBrowserPrint, true));
  });

  onMount(() => onCleanup(shutBrowserMenu()));
  onMount(() => onCleanup(undoInFields()));

  // A paper that was opened (or added) is understood next, in the background.
  let last = "";
  createEffect(() => {
    const id = current().paper?.id ?? "";
    if (!id || id === last) return;
    last = id;
    understand([id]);
  });
  const understandMenu = (at: DOMRect): void => {
    const s = digestStatus();
    openMenu(
      t("brain.menu"),
      [
        ...(s?.waiting === "battery" ? [{ label: t("brain.anyway"), icon: "sparkles" as const, run: () => void makeDigests({ full: true, papers: [...digests().values()].filter((d) => !d.ready && !d.problem).map((d) => d.paper) }).catch(report) }] : []),
        ...(s?.cost ? [{ label: t("cost.start_now", { tokens: tokens(s.cost.tokens) }), icon: "sparkles" as const, run: () => void answerCost(true).catch(report) }] : []),
        { label: s?.running ? t("brain.pause") : t("summary.go_on"), icon: "brain", run: () => void (s?.running ? stopDigests() : setUnderstandOn(true)) },
        { label: t("ask.title"), icon: "sparkles", run: () => (setAskOpen(true), setShowLibrary(true)) },
        // Which model reads the papers, as in the chat: what is being read goes on with it at once.
        { separator: true },
        { heading: t("brain.model") },
        ...modelChoices("digest").map((m) => ({ label: m.name, icon: m.icon, checked: m.chosen, choice: true, disabled: m.disabled, tip: m.tip, light: m.light, run: m.pick })),
        { label: t("chat.model_choose"), icon: "settings", run: () => openSettings("llm") },
      ],
      at,
    );
  };

  onMount(async () => {
    // The library first: nothing on the first screen can be shown without it.
    const library = openDefaultLibrary().then(
      () => null,
      (e: unknown) => ({ e }),
    );
    startUnderstanding();
    onCleanup(startUpdates(() => !setupAt()));
    void refreshLanguageModels();
    void startPaperUse().catch(() => undefined);
    void startEnhancing().catch(() => undefined);
    void refreshModels();
    // Before the waiting files are taken: from then on they come as events.
    const opened = await onOpenFiles((paths) => void importAndOpen(paths));
    onCleanup(opened);
    onCleanup(await onPrintFailed(report));
    try {
      const failed = await library;
      if (failed) throw failed.e;
      await restore(async (id) => bus("workspace.get_paper", { id }).catch(() => null));
      await importAndOpen(await takePendingFiles());
    } catch (e) {
      report(e);
    }
    const offs = await Promise.all([
      onBusEvent("workspace.paper_changed", (e) => updatePaper(e.data as Paper)),
      onDropFiles((paths) => void importAndOpen(paths), setDragging),
    ]);
    onCleanup(() => offs.forEach((off) => off()));
  });
  onCleanup(() => void flushAll());

  const st = (): ViewerStatus | undefined => current().status;
  const zoomLabel = (): string => {
    const s = st();
    return s ? `${Math.round(s.scale * 100)} %` : "";
  };

  // A narrow window: groups of the bar fold in this order, as many as it takes (§17.21).
  const barFolds = (): string[] => (session.showLibrary ? ["look", "word"] : ["look", "edits", "zoom", "places", "word", "view"]);
  const barFold = foldToFit(
    "width",
    () => barFolds().length,
    () => [session.showLibrary, reading(), !!paperOnScreen(), !!st(), pins().length > 0, st()?.pages, textSize(), density(), busy()],
  );
  const foldedGroups = createMemo(() => barFolds().slice(0, barFold.step()).join());
  const folded = (group: string): boolean => foldedGroups().split(",").includes(group);

  const zoomMenu = (at: DOMRect): void => {
    const z = st()?.zoom;
    openMenu(
      t("viewer.zoom"),
      [
        ...(folded("zoom")
          ? [
              { label: t("viewer.zoom_in"), icon: "zoom-in" as const, shortcut: "Ctrl+=", run: () => current().api?.zoomBy(1.2) },
              { label: t("viewer.zoom_out"), icon: "zoom-out" as const, shortcut: "Ctrl+−", run: () => current().api?.zoomBy(1 / 1.2) },
              { separator: true as const },
            ]
          : []),
        { label: t("viewer.fit_width"), checked: z?.kind === "fit_width", run: () => current().api?.setZoom({ kind: "fit_width" }) },
        { label: t("viewer.fit_page"), checked: z?.kind === "fit_page", run: () => current().api?.setZoom({ kind: "fit_page" }) },
        { separator: true },
        ...ZOOM_STEPS.map((f) => ({ label: `${Math.round(f * 100)} %`, checked: z?.kind === "scale" && Math.abs(z.factor - f) < 0.001, run: () => current().api?.setZoom({ kind: "scale", factor: f }) })),
      ],
      at,
    );
  };

  // App theme and paper colour are separate (e.g. a dark app with pages in their true colours).
  const themeMenu = (at: DOMRect): void =>
    openMenu(
      t("settings.theme"),
      [
        { heading: t("settings.app_theme") },
        ...THEMES.map((th) => ({ label: t(`theme.${th}`), checked: theme() === th, run: () => setTheme(th) })),
        { separator: true },
        { heading: t("settings.paper") },
        { label: t("paper.auto"), checked: paperChoice() === "auto", run: () => setPaper("auto") },
        ...PAPERS.map((p) => ({ label: t(`paper.${p}`), checked: paperChoice() === p, run: () => setPaper(p) })),
      ],
      at,
    );

  const moreMenu = (at: DOMRect): void => {
    const s = st();
    const p = paperOnScreen();
    const items: MenuItem[] = [];
    if (folded("look"))
      items.push(
        { label: t("settings.theme"), icon: "sun-moon", run: () => themeMenu(at) },
        { label: t("settings.title"), icon: "settings", shortcut: "Ctrl+,", run: () => setSettings(true) },
        { separator: true },
      );
    if (s && p) {
      items.push(
        { heading: t("viewer.mode") },
        { label: t("viewer.mode_continuous"), checked: s.mode === "continuous", run: () => current().api?.setMode("continuous") },
        { label: t("viewer.mode_single"), checked: s.mode === "single", run: () => current().api?.setMode("single") },
        { label: t("viewer.mode_two_page"), checked: s.mode === "two_page", run: () => current().api?.setMode("two_page") },
        { separator: true },
        { label: t("frame.focus_mode"), icon: "maximize-2", shortcut: "F11", run: () => setFocusMode(true) },
        { label: marksHidden() ? t("annot.show_all") : t("annot.hide_all"), icon: marksHidden() ? "eye" : "eye-off", shortcut: "Ctrl+H", run: () => setMarksHidden(!marksHidden()) },
        { label: t("notes.margin_view"), icon: "panel-right", shortcut: "Ctrl+Shift+M", checked: marginView(p.id), run: () => toggleMarginView(p.id) },
        { label: t("annot.save_pdf"), icon: "file-down", shortcut: "Ctrl+S", disabled: !annotationsOf(p.id)?.unsaved, run: () => void savePdf(p) },
        { label: t("paper_files.save_copy"), icon: "file-down", run: () => void saveCopyWithAnnotations(p).then(updatePaper).catch(report) },
        { label: t("paper_files.notes_markdown"), icon: "file-text", run: () => void exportNotes(p, "markdown").catch(report) },
        { label: t("paper_files.notes_typst"), icon: "file-text", run: () => void exportNotes(p, "typst").catch(report) },
        ...(canAddTextLayer(p.file.hash) ? [{ label: t("intel.add_text_layer"), icon: "scan-text" as const, disabled: addingText(), run: () => void addText(p) }] : []),
        { separator: true },
        { label: t("viewer.open_external"), icon: "external-link", run: () => void openPaperExternally(p.file.hash).catch(report) },
        { label: t("viewer.print"), icon: "printer", shortcut: "Ctrl+P", run: () => printPdf(p) },
        { separator: true },
      );
    }
    items.push(
      { label: t("settings.compact"), checked: density() === "compact", run: () => setDensity(density() === "compact" ? "comfortable" : "compact") },
      { heading: t("settings.text_size") },
      ...TEXT_SIZES.map((n) => ({ label: `${n} %`, checked: textSize() === n, run: () => setTextSize(n) })),
      { separator: true },
      { label: t("keymap.title"), icon: "keyboard", run: () => setKeymap(true) },
      { label: t("palette.title"), icon: "command", shortcut: "Ctrl+K", run: () => setPalette(true) },
    );
    openMenu(t("frame.more"), items, at);
  };

  const resize = (e: PointerEvent, side: "left" | "right"): void => {
    const startX = e.clientX;
    const startW = side === "left" ? leftWidth() : rightWidth();
    followPointer({
      move: (m) => {
        const d = side === "left" ? m.clientX - startX : startX - m.clientX;
        const w = Math.min(side === "left" ? 480 : 560, Math.max(side === "left" ? 220 : RIGHT_LEAST, startW + d));
        if (side === "left") setLeftWidth(w);
        else setRightWidth(w);
      },
      end: () => {},
    });
  };

  const unsaved = (): boolean => !!(current().paper && annotationsOf(current().paper?.id ?? "")?.unsaved);

  return (
    <div class="app" classList={{ "focus-mode": focusMode(), "bar-shown": focusMode() && barShown() }}>
      <Show when={focusMode()}>
        <div class="bar-zone" onPointerEnter={() => setBarShown(true)} />
      </Show>
      <header class="topbar" ref={barFold.ref} onPointerLeave={() => setBarShown(false)}>
        <div class="bar-group">
          {/* The one way back from a paper, so it has its word (§17.20). */}
          <Button variant="quiet" icon="library" class="to-library" aria-label={t("library.title")} data-tip={tip(t("library.title"), "Ctrl+L")} aria-pressed={session.showLibrary} onClick={() => setShowLibrary(!session.showLibrary)}>
            <Show when={!folded("word")}>
              <span>{t("library.title")}</span>
            </Show>
          </Button>
          {/* The Library shows its own tools, a paper the paper's (design language §17.20). */}
          <Show when={!session.showLibrary}>
            <IconButton icon="panel-left" label={t("frame.left_panel")} shortcut="Ctrl+B" pressed={!!leftPanel()} onClick={() => setLeftPanel(leftPanel() ? null : "outline")} />
          </Show>
          <Show when={reading() && paperOnScreen()}>
            {(p) => (
              <>
                <span class="bar-sep" />
                <Show
                  when={!folded("edits")}
                  fallback={
                    <FoldButton
                      group="edits"
                      icon="undo-2"
                      label={t("frame.group.edits")}
                      pressed={leftPanel() === "history"}
                      items={() => [
                        { label: t("annot.undo"), icon: "undo-2", shortcut: "Ctrl+Z", disabled: !annotationsOf(p().id)?.can_undo, run: () => void undo(p().id) },
                        { label: t("annot.redo"), icon: "redo-2", shortcut: "Ctrl+Y", disabled: !annotationsOf(p().id)?.can_redo, run: () => void redo(p().id) },
                        { label: t("panel.history_of_paper"), icon: "history", checked: leftPanel() === "history" || undefined, run: () => toggleLeft("history") },
                      ]}
                    />
                  }
                >
                  <IconButton icon="undo-2" label={t("annot.undo")} shortcut="Ctrl+Z" disabled={!annotationsOf(p().id)?.can_undo} onClick={() => void undo(p().id)} />
                  <IconButton icon="redo-2" label={t("annot.redo")} shortcut="Ctrl+Y" disabled={!annotationsOf(p().id)?.can_redo} onClick={() => void redo(p().id)} />
                  <IconButton icon="history" label={t("panel.history_of_paper")} pressed={leftPanel() === "history"} onClick={() => toggleLeft("history")} />
                </Show>
              </>
            )}
          </Show>
          <Show when={session.showLibrary}>
            <span class="bar-sep" />
            <div class="bar-group library-bar">
              <Button variant="primary" icon="file-plus" data-tip={tip(t("library.add"), "Ctrl+O")} disabled={busy()} onClick={() => void addPdfs()}>
                {busy() ? t("library.adding") : t("library.add")}
              </Button>
              <Button variant="quiet" icon="link" data-tip={tip(t("library.open_url"), "Ctrl+Shift+O")} disabled={busy()} onClick={() => setUrlPrompt(true)}>
                {t("library.from_web")}
              </Button>
              <Button variant="quiet" icon="book-down" data-tip={t("zotero.import")} onClick={() => setZoteroOpen(true)}>
                {t("library.from_zotero")}
              </Button>
              <span class="bar-sep" />
              <Button variant="quiet" icon="folder-output" data-tip={t("export_files.action")} onClick={() => void exportLibrary().catch(report)}>
                {t("library.export")}
              </Button>
            </div>
          </Show>
        </div>
        <span class="ep-spacer" />
        <Show when={reading() && st()}>
          {(s) => (
            <div class="bar-group viewer-tools">
              <Show
                when={!folded("places")}
                fallback={
                  <FoldButton
                    group="places"
                    icon="arrow-left"
                    label={t("frame.group.places")}
                    items={() => [
                      { label: t("viewer.back"), icon: "arrow-left", shortcut: "Alt+←", disabled: !s().canBack, run: () => current().api?.back() },
                      { label: t("viewer.forward"), icon: "arrow-right", shortcut: "Alt+→", disabled: !s().canForward, run: () => current().api?.forward() },
                    ]}
                  />
                }
              >
                <IconButton icon="arrow-left" label={t("viewer.back")} shortcut="Alt+←" disabled={!s().canBack} onClick={() => current().api?.back()} />
                <IconButton icon="arrow-right" label={t("viewer.forward")} shortcut="Alt+→" disabled={!s().canForward} onClick={() => current().api?.forward()} />
              </Show>
              <span class="bar-sep" />
              <label class="page-field">
                <input
                  class="ep-input page-box"
                  aria-label={t("viewer.page_box")}
                  value={s().page}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") current().api?.goTo(Number(e.currentTarget.value) || 1, null);
                  }}
                  onFocus={(e) => e.currentTarget.select()}
                />
                <span class="muted">/ {s().pages}</span>
              </label>
              <span class="bar-sep" />
              <Show when={!folded("zoom")}>
                <IconButton icon="zoom-out" label={t("viewer.zoom_out")} shortcut="Ctrl+−" onClick={() => current().api?.zoomBy(1 / 1.2)} />
              </Show>
              <button type="button" class="zoom-button" aria-label={`${t("viewer.zoom")}: ${zoomLabel()}`} data-tip={t("viewer.zoom")} onClick={(e) => zoomMenu(e.currentTarget.getBoundingClientRect())}>
                {zoomLabel()}
                <Show when={folded("zoom")}>
                  <Icon name="chevron-down" size={12} />
                </Show>
              </button>
              <Show when={!folded("zoom")}>
                <IconButton icon="zoom-in" label={t("viewer.zoom_in")} shortcut="Ctrl+=" onClick={() => current().api?.zoomBy(1.2)} />
              </Show>
            </div>
          )}
        </Show>
        <span class="ep-spacer" />
        <div class="bar-group">
          <Show when={!session.showLibrary}>
            <Show
              when={!folded("view")}
              fallback={
                <FoldButton
                  group="view"
                  icon="search"
                  label={t("frame.group.view")}
                  pressed={findBar() > 0 || session.panes.length > 1}
                  items={() => [
                    { label: t("panel.find"), icon: "search", shortcut: "Ctrl+F", checked: findBar() > 0 || undefined, run: () => (findBar() > 0 ? closeFindBar() : openFindBar()) },
                    { label: session.panes.length > 1 ? t("tabs.unsplit") : t("tabs.split"), icon: "columns-2", shortcut: "Ctrl+\\", run: toggleSplit },
                  ]}
                />
              }
            >
              <IconButton icon="search" label={t("panel.find")} shortcut="Ctrl+F" pressed={findBar() > 0} onClick={() => (findBar() > 0 ? closeFindBar() : openFindBar())} />
              <IconButton icon="columns-2" label={session.panes.length > 1 ? t("tabs.unsplit") : t("tabs.split")} shortcut="Ctrl+\" pressed={session.panes.length > 1} onClick={toggleSplit} />
            </Show>
            <IconButton icon="notebook-pen" label={t("panel.notes")} shortcut="Ctrl+Shift+N" pressed={rightPanel() === "notes"} disabled={!current().paper} onClick={() => toggleRightPanel("notes")} />
            <IconButton icon="bot-message-square" label={t("panel.assistant")} shortcut="Ctrl+Shift+A" pressed={rightPanel() === "assistant"} disabled={!current().paper} onClick={() => toggleRightPanel("assistant")} />
            <Show when={pins().length > 0}>
              {/* The pin window unfolds from here and folds back into it. */}
              <span class="pins-button">
                <IconButton icon="pin" label={t("pin.toggle", { n: pins().length })} pressed={!pinsHidden()} data-pins-button onClick={togglePins} />
                <span class="pins-count" aria-hidden="true">
                  {pins().length}
                </span>
              </span>
            </Show>
            <span class="bar-sep" />
          </Show>
          <Show when={!folded("look")}>
            <IconButton icon="sun-moon" label={t("settings.theme")} onClick={(e) => themeMenu(e.currentTarget.getBoundingClientRect())} />
            <IconButton icon="settings" label={t("settings.title")} shortcut="Ctrl+," onClick={() => setSettings(true)} />
          </Show>
          <IconButton icon="ellipsis" label={t("frame.more")} onClick={(e) => moreMenu(e.currentTarget.getBoundingClientRect())} />
        </div>
      </header>
      <Show when={error()}>
        <Banner onClose={() => setError(null)} closeLabel={t("common.close")}>
          {error()}
        </Banner>
      </Show>
      <Show
        when={!session.showLibrary}
        fallback={<LibraryView
            onOpen={openTab}
            onOpenAt={openAt}
            onError={report}
            confirm={(name) => ask(t("confirm.delete_collection", { name }))}
            onRemoved={(p) =>
              session.panes.forEach((pane, pi) => pane.tabs.filter((tb) => tb.paper.id === p.id).forEach((tb) => closeTab(pi, tb.id)))
            }
          />}
      >
        <div class="frame">
          <Show when={current().paper}>{(p) => <ToolRail paper={p().id} saving={savingPdf()} onSave={() => void savePdf(p())} />}</Show>
          <Show when={leftPanel()}>
            {(k) => (
              <>
                <div class="side left" style={{ width: `${leftWidth()}px` }}>
                  <Panel
                    side="left"
                    label={t("frame.left_panel")}
                    title={t(`panel.${k()}`)}
                    tabs={LEFT_TABS.filter((x) => x.id !== "history").map((x) => ({ id: x.id, icon: x.icon, label: x.label(), shortcut: x.shortcut }))}
                    active={k()}
                    onTab={(id) => (id === "find" ? openFind() : setLeftPanel(id as LeftTab))}
                    onClose={() => setLeftPanel(null)}
                    closeLabel={t("common.close")}
                  >
                    <SidePanel
                      kind={k()}
                      paper={current().paper}
                      pages={st()?.pages ?? 0}
                      current={st()?.page ?? 1}
                      openPapers={openPapers()}
                      onGoTo={(page, y) => current().api?.goTo(page, y)}
                      onShow={(o, edit) => current().api?.show(o, edit)}
                      onHits={showHits}
                      findFocus={findFocus()}
                      confirm={ask}
                    />
                  </Panel>
                </div>
                <div class="resizer" role="separator" aria-orientation="vertical" onPointerDown={(e) => resize(e, "left")} />
              </>
            )}
          </Show>
          <div class="panes" ref={panesBox}>
            <For each={session.panes}>
              {(pane, pi) => (
                <>
                <Show when={pi() > 0}>
                  <div
                    class="pane-resizer"
                    role="separator"
                    aria-orientation="vertical"
                    aria-label={t("frame.resize")}
                    data-tip={t("frame.resize")}
                    onPointerDown={dragSplit}
                    onDblClick={() => saveSplit(0.5)}
                  />
                </Show>
                <section
                  class="pane"
                  classList={{ focused: session.focused === pi() }}
                  style={session.panes.length > 1 ? { flex: `0 0 calc(${(pi() === 0 ? split() : 1 - split()) * 100}% - 3px)` } : {}}
                  onDragOver={(e) => e.preventDefault()}
                  onDrop={(e) => {
                    const data = e.dataTransfer?.getData("application/x-ep-tab");
                    if (data) {
                      const { pane: from, id } = JSON.parse(data) as { pane: number; id: string };
                      moveTab(from, id, pi());
                    }
                  }}
                >
                  <div class="tab-strip" role="tablist">
                    <For each={pane.tabs}>
                      {(tab) => (
                        <div
                          class="tab"
                          role="tab"
                          aria-selected={pane.active === tab.id}
                          classList={{ active: pane.active === tab.id }}
                          draggable={true}
                          onDragStart={(e) => e.dataTransfer?.setData("application/x-ep-tab", JSON.stringify({ pane: pi(), id: tab.id }))}
                          onClick={() => activate(pi(), tab.id)}
                          onContextMenu={(e) => {
                            e.preventDefault();
                            const close = (): void => closeTab(pi(), tab.id);
                            openMenu(
                              tab.paper.title ?? tab.paper.original_name ?? "",
                              [
                                { label: t("tabs.show_in_other"), icon: "columns-2", run: () => showInOther(pi(), tab.id) },
                                ...(session.panes.length > 1 ? [{ label: t("tabs.move_to_other"), icon: "arrow-right" as const, run: () => moveTab(pi(), tab.id, pi() === 0 ? 1 : 0) }] : []),
                                { separator: true as const },
                                { label: t("tabs.close"), icon: "x", run: close },
                              ],
                              { x: e.clientX, y: e.clientY },
                            );
                          }}
                          data-tip={tab.paper.title ?? tab.paper.original_name}
                        >
                          <span class="tab-title">{tab.paper.title ?? tab.paper.original_name}</span>
                          <IconButton
                            icon="x"
                            size="sm"
                            label={t("tabs.close")}
                            class="tab-close"
                            onClick={(e) => {
                              e.stopPropagation();
                              closeTab(pi(), tab.id);
                            }}
                          />
                        </div>
                      )}
                    </For>
                  </div>
                  <div class="pane-body" onPointerDown={() => pane.active && session.focused !== pi() && activate(pi(), pane.active)}>
                    <Show when={pane.tabs.find((tb) => tb.id === pane.active)} keyed fallback={<p class="muted center">{t("viewer.empty")}</p>}>
                      {(tab) => (
                        <Viewer
                          paper={tab.paper}
                          active={session.focused === pi()}
                          marks={marks[tab.id] ?? { hits: [], active: null }}
                          onReady={(api) => apis.set(tab.id, api)}
                          onStatus={(s) => setStatus(tab.id, s)}
                        />
                      )}
                    </Show>
                    <Show when={findBar() > 0 && session.focused === pi() && pane.tabs.find((tb) => tb.id === pane.active)}>
                      <Show when={findBar()} keyed>
                        {(_) => <FindBar onList={openFind} onClose={closeFindBar} />}
                      </Show>
                    </Show>
                  </div>
                </section>
                </>
              )}
            </For>
          </div>
          <Show when={rightPanel() && current().paper}>
            <div class="resizer" role="separator" aria-orientation="vertical" onPointerDown={(e) => resize(e, "right")} />
            <div class="side right" style={{ width: `${rightWidth()}px` }}>
              <Panel
                side="right"
                label={rightPanel() === "assistant" ? t("panel.assistant") : t("panel.notes")}
                tabs={rightPanel() === "assistant" ? [{ id: "assistant", icon: "bot-message-square", label: t("panel.assistant") }] : [{ id: "notes", icon: "notebook-pen", label: t("panel.notes") }]}
                active={rightPanel() ?? "notes"}
                onClose={() => setRightPanel(null)}
                closeLabel={t("common.close")}
              >
                <Show when={rightPanel() === "assistant"} fallback={<NotesPanel paper={current().paper as Paper} />}>
                  <ChatPanel paper={current().paper as Paper} openPapers={openPapers()} onCite={openCite} />
                </Show>
              </Panel>
            </div>
          </Show>
        </div>
      </Show>
      <Show when={sheetOpen()} keyed>
        {(a) => <SheetView file={a} onClose={() => setSheetOpen(null)} />}
      </Show>
      <StatusLine
        left={
          <>
            <Show when={busy()}>
              <StatusItem icon="file-plus">{t("library.adding")}</StatusItem>
            </Show>
            <Show when={network().air_gapped}>
              <StatusItem icon="cloud-off" label={t("status.air_gapped")} onClick={() => openSettings("llm")}>
                {t("status.air_gapped")}
              </StatusItem>
            </Show>
            <Show when={!network().air_gapped && reading() && current().paper?.air_gapped}>
              <StatusItem icon="cloud-off">{t("status.offline_paper")}</StatusItem>
            </Show>
            <Show when={servedBy()}>
              {(s) => (
                <StatusItem icon={serverIcon(s())} tone="accent">
                  {t("status.served", { server: s() })}
                </StatusItem>
              )}
            </Show>
            <Show when={reading() && current().paper && paperUse(current().paper?.id ?? "")?.tokens ? paperUse(current().paper?.id ?? "") : undefined}>
              {(u) => (
                <StatusItem icon="cloud" label={t("limit.used_tip")} onClick={() => openSettings("llm")}>
                  {usedLine(u())}
                </StatusItem>
              )}
            </Show>
            <Show when={netBusy()}>
              <StatusItem icon="cloud" label={t("refs.asking")} onClick={() => openSettings("sources")}>
                {t("refs.asking")}
              </StatusItem>
            </Show>
            <Show when={savingPdf()}>
              <StatusItem icon="file-down">{t("annot.saving_pdf")}</StatusItem>
            </Show>
            <Show when={showSaved() && !savingPdf()}>
              <StatusItem icon="check">{t("annot.saved")}</StatusItem>
            </Show>
            <Show when={reading() && unsaved() && !savingPdf()}>
              <StatusItem icon="file-down" tone="accent" label={t("annot.save_pdf")} onClick={() => current().paper && void savePdf(current().paper as Paper)}>
                {t("annot.not_in_pdf")}
              </StatusItem>
            </Show>
            <Show when={reading() && current().paper && running(current().paper?.file.hash ?? "")}>
              {(r) => (
                <StatusItem icon="cpu">
                  {t("intel.preparing", { stage: t(`intel.stage.${r().stage}`), done: r().done, total: r().total })}
                </StatusItem>
              )}
            </Show>
            <Show when={understandOn() && canExplain("digest") && ((digestStatus()?.running && digestStatus()?.paper) || digestStatus()?.cost?.later) ? digestStatus() : null}>
              {(s) => (
                <button type="button" class="ep-status-item understanding" data-tone="muted" aria-label={t("brain.menu")} onClick={(e) => understandMenu(e.currentTarget.getBoundingClientRect())}>
                  <Icon name="brain" size={14} />
                  <span>{!s().paper ? t("cost.waits", { n: s().cost?.papers ?? 0 }) : s().waiting === "battery" ? t("brain.battery") : `${t("brain.status", { n: s().done, total: s().total })}${s().step ? ` · ${t("brain.sections", { step: s().step ?? "" })}` : ""}`}</span>
                </button>
              )}
            </Show>
            <Show when={explainCard()?.phase === "starting"}>
              <StatusItem icon="sparkles">{t("explain.starting")}</StatusItem>
            </Show>
            <Show when={lookingAtAll()}>
              {(a) => (
                <button type="button" class="ep-status-item" data-tone="muted" onClick={(e) => openMenu(t("look.progress_start"), [{ label: t("look.stop"), icon: "x", run: stopLookingAtAll }], e.currentTarget.getBoundingClientRect())}>
                  <Icon name="eye" size={14} />
                  <span>{a().total > 0 ? t("look.progress", { n: Math.min(a().done + 1, a().total), total: a().total }) : t("look.progress_start")}</span>
                </button>
              )}
            </Show>
            <Show when={addingText()}>
              <StatusItem icon="scan-text">{t("intel.adding_text_layer")}</StatusItem>
            </Show>
            <Show when={note()}>
              <StatusItem icon="check">{note()}</StatusItem>
            </Show>
            <Show when={downloading()}>
              {(d) => (
                <StatusItem icon="file-down" label={t("downloads.open")} onClick={() => setDownloadsOpen(true)}>
                  {t("downloads.status", { name: d().label, percent: percent(d()) })}
                </StatusItem>
              )}
            </Show>
            <Show when={!downloading() && downloads().find((d) => d.state === "failed")}>
              <StatusItem icon="circle-alert" tone="danger" label={t("downloads.open")} onClick={() => setDownloadsOpen(true)}>
                {t("downloads.failed")}
              </StatusItem>
            </Show>
            <Show when={reading() && !downloads().some((d) => d.id === "egret-medium" && d.state !== "done") && layoutModel() && !layoutModel()?.present}>
              <StatusItem icon="cpu" label={t("intel.get_model")} onClick={() => setModelDialog(true)}>
                {t("intel.get_model")}
              </StatusItem>
            </Show>
            <Show when={reading() && tool() !== "select"}>
              <StatusItem icon="mouse-pointer-2">
                {toolHint(tool())} · {t("annot.stop_hint")}
              </StatusItem>
            </Show>
            <Show when={reading() && marksHidden()}>
              <StatusItem icon="eye-off" label={t("annot.show_all")} onClick={() => setMarksHidden(false)}>
                {t("annot.hidden")}
              </StatusItem>
            </Show>
          </>
        }
        right={
          <Show when={reading() && st()}>
            {(s) => (
              <>
                <StatusItem>{t("viewer.page", { n: s().page, total: s().pages })}</StatusItem>
                <StatusItem>{zoomLabel()}</StatusItem>
              </>
            )}
          </Show>
        }
      />
      <Show when={focusMode() && st()}>
        {(s) => (
          <div class="focus-indicator" aria-hidden="true">
            {s().page} / {s().pages}
          </div>
        )}
      </Show>
      <Show when={dragging()}>
        <div class="drop-overlay">{t("library.drop_here")}</div>
      </Show>
      <Show when={palette()}>
        <Palette onClose={() => setPalette(false)} />
      </Show>
      <Show when={printing()}>
        {(p) => <PrintSheet paper={p()} pages={st()?.pages ?? p().pages ?? 1} current={st()?.page ?? 1} onClose={() => setPrinting(null)} />}
      </Show>
      <Show when={settings()}>
        <Settings onClose={() => setSettings(false)} />
      </Show>
      <Show when={downloadsOpen()}>
        <DownloadsDialog />
      </Show>
      <Show when={noticed() && !settings() && !setupAt()}>
        <UpdateNotice />
      </Show>
      <Show when={setupAt()}>{(at) => <Setup at={at()} onClose={() => setSetupAt(null)} />}</Show>
      <Show when={guideOpen()}>
        <SetupGuide />
      </Show>
      <PaperLimitAsk />
      <ReadingCostAsk />
      <Show when={keymap()}>
        <KeymapSettings onClose={() => setKeymap(false)} />
      </Show>
      <Show when={urlPrompt()}>
        <FromWeb
          onClose={() => setUrlPrompt(false)}
          onPaper={(p) => {
            setUrlPrompt(false);
            openTab(p);
          }}
        />
      </Show>
      <Show when={modelDialog()}>
        <Dialog
          title={t("intel.model_title")}
          onCancel={() => setModelDialog(false)}
          actions={
            <>
              <Button onClick={() => setModelDialog(false)}>{t("intel.not_now")}</Button>
              <Button
                variant="primary"
                icon="file-down"
                onClick={() => {
                  setModelDialog(false);
                  void fetchModel("egret-medium");
                }}
              >
                {t("intel.download", { mb: Math.round((layoutModel()?.size ?? 0) / 1e6) })}
              </Button>
            </>
          }
        >
          <p>{t("intel.model_body")}</p>
        </Dialog>
      </Show>
      <Show when={confirm()}>
        {(c) => (
          <Dialog
            title={c().message}
            onCancel={() => {
              const { answer } = c();
              setConfirm(null);
              answer(false);
            }}
            actions={
              <>
                <Button
                  onClick={() => {
                    const { answer } = c();
                    setConfirm(null);
                    answer(false);
                  }}
                >
                  {t("common.cancel")}
                </Button>
                <Button
                  variant="danger"
                  data-autofocus
                  onClick={() => {
                    const { answer } = c();
                    setConfirm(null);
                    answer(true);
                  }}
                >
                  {t("common.delete")}
                </Button>
              </>
            }
          >
            {c().detail ?? t("confirm.papers_stay")}
          </Dialog>
        )}
      </Show>
    </div>
  );
}
