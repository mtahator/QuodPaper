// The tool rail (guideline §2, P1.MD.FRM.2): annotation tools as icons with tooltips and keys,
// grouped; the chosen tool's options (colour, category, line width) in a small flyout next to it.
// At the bottom: show/hide annotations and Save into PDF.

import type { Category } from "@quodpaper/bindings";
import { FoldButton, IconButton, type IconName, type MenuItem, Segmented, Swatches, t, density, dismissable, foldToFit } from "@quodpaper/kit";
import { For, type JSX, Show, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";

import { categoryLabel } from "./Editor";
import {
  CATEGORIES,
  COLORS,
  INK_COLORS,
  type Tool,
  annotationsOf,
  category,
  colorNames,
  inkColor,
  isMarkup,
  markColor,
  marksHidden,
  setCategory,
  setInkColor,
  setMarkColor,
  setMarksHidden,
  setStrokeWidth,
  setTool,
  strokeWidth,
  tool,
} from "./state";

interface ToolDef {
  tool: Tool;
  icon: IconName;
  key?: string;
}

interface ToolGroup {
  tools: ToolDef[];
  /** Folds into one button in a low window (§17.21): its name, and when, the first being 1. */
  fold?: { name: "marks" | "notes" | "shapes"; at: number };
}

export const TOOL_GROUPS: ToolGroup[] = [
  { tools: [{ tool: "select", icon: "mouse-pointer-2", key: "V" }] },
  {
    fold: { name: "marks", at: 2 },
    tools: [
      { tool: "highlight", icon: "highlighter", key: "H" },
      { tool: "underline", icon: "underline", key: "U" },
      { tool: "strike_out", icon: "strikethrough", key: "S" },
      { tool: "squiggly", icon: "spline" },
    ],
  },
  {
    fold: { name: "notes", at: 3 },
    tools: [
      { tool: "note", icon: "message-circle-plus", key: "N" },
      { tool: "free_text", icon: "type", key: "T" },
    ],
  },
  {
    fold: { name: "shapes", at: 1 },
    tools: [
      { tool: "ink", icon: "pen-line", key: "D" },
      { tool: "rectangle", icon: "square", key: "R" },
      { tool: "ellipse", icon: "circle", key: "O" },
      { tool: "line", icon: "minus", key: "L" },
      { tool: "arrow", icon: "move-up-right", key: "A" },
    ],
  },
  { tools: [{ tool: "eraser", icon: "eraser", key: "E" }] },
];
/** Last, what is also in the `⋯` menu goes: hide the marks, save into the PDF. */
const LAST_FOLD = 4;

/** What to do with a tool (tooltip and status line, design language §9.2). */
export const toolHint = (tl: Tool): string => t(`annot.hint.${tl}` as Parameters<typeof t>[0]);

export const toolLabel = (tl: Tool): string => t(tl === "select" ? "annot.tool.select" : tl === "eraser" ? "annot.tool.eraser" : (`annot.kind.${tl}` as Parameters<typeof t>[0]));

const usesMarkColors = (tl: Tool): boolean => isMarkup(tl) || tl === "note";
const DRAWS = new Set<Tool>(["ink", "rectangle", "ellipse", "line", "arrow"]);
const hasOptions = (tl: Tool): boolean => tl !== "select" && tl !== "eraser";

export function ToolRail(props: { paper: string; onSave: () => void; saving: boolean }): JSX.Element {
  const fold = foldToFit("height", () => LAST_FOLD, density);
  // The tool a folded group shows: the one used last.
  const [last, setLast] = createSignal<Record<string, ToolDef | undefined>>({});
  createEffect(() => {
    for (const g of TOOL_GROUPS) {
      const d = g.tools.find((x) => x.tool === tool());
      if (g.fold && d) setLast((l) => ({ ...l, [g.fold?.name ?? ""]: d }));
    }
  });
  const [flyout, setFlyout] = createSignal<{ top: number } | null>(null);
  const set = (): ReturnType<typeof annotationsOf> => annotationsOf(props.paper);

  const pick = (d: ToolDef, el: HTMLElement): void => {
    const again = tool() === d.tool;
    setTool(d.tool);
    if (!hasOptions(d.tool)) return void setFlyout(null);
    // Choosing a tool shows its options; choosing it again hides them.
    if (again && flyout()) return void setFlyout(null);
    const r = el.getBoundingClientRect();
    setFlyout({ top: r.top });
  };

  // Esc also goes on: it puts the tool down.
  createEffect(
    on(
      () => !!flyout(),
      (open) => open && onCleanup(dismissable({ close: () => setFlyout(null), inside: (el) => !!el.closest(".tool-rail, .tool-flyout"), escape: "pass" })),
    ),
  );

  const colorOf = (tl: Tool): string | undefined => (tl === "select" || tl === "eraser" ? undefined : usesMarkColors(tl) ? markColor() : inkColor());

  return (
    <>
      <nav class="tool-rail" ref={fold.ref} aria-label={t("annot.tools")} data-tip-side="right">
        <For each={TOOL_GROUPS}>
          {(group) => {
            const folded = createMemo(() => !!group.fold && fold.step() >= group.fold.at);
            const chosen = (): ToolDef | undefined => group.tools.find((d) => d.tool === tool());
            const name = (): string => t(`annot.group.${group.fold?.name ?? "marks"}`);
            const items = (button: HTMLElement): MenuItem[] =>
              group.tools.map((d) => ({ label: toolLabel(d.tool), icon: d.icon, shortcut: d.key, checked: tool() === d.tool || undefined, run: () => pick(d, button) }));
            return (
              <div class="tool-group" role="group">
                <Show
                  when={!folded()}
                  fallback={
                    <FoldButton
                      group={group.fold?.name ?? ""}
                      side="right"
                      icon={(chosen() ?? last()[group.fold?.name ?? ""] ?? group.tools[0])?.icon ?? "pen-line"}
                      label={name()}
                      pressed={!!chosen()}
                      swatch={chosen() ? colorOf(tool()) : undefined}
                      items={items}
                    />
                  }
                >
                  <For each={group.tools}>
                    {(d) => (
                      <IconButton
                        icon={d.icon}
                        label={`${toolLabel(d.tool)}: ${toolHint(d.tool)}`}
                        shortcut={d.key}
                        pressed={tool() === d.tool}
                        swatch={tool() === d.tool ? colorOf(d.tool) : undefined}
                        data-tool={d.tool}
                        onClick={(e) => pick(d, e.currentTarget)}
                      />
                    )}
                  </For>
                </Show>
              </div>
            );
          }}
        </For>
        <span class="ep-spacer" />
        <Show when={fold.step() < LAST_FOLD}>
          <div class="tool-group" role="group">
            <IconButton icon={marksHidden() ? "eye-off" : "eye"} label={marksHidden() ? t("annot.show_all") : t("annot.hide_all")} shortcut="Ctrl+H" pressed={marksHidden()} onClick={() => setMarksHidden(!marksHidden())} />
            <IconButton
              icon="file-down"
              label={set()?.unsaved ? t("annot.save_pdf") : t("annot.in_pdf")}
              shortcut="Ctrl+S"
              dot={!!set()?.unsaved}
              disabled={props.saving || !set()?.unsaved}
              data-action="save-pdf"
              onClick={props.onSave}
            />
          </div>
        </Show>
      </nav>
      <Show when={flyout() && hasOptions(tool())}>
        <div class="tool-flyout ep-card" role="dialog" aria-label={`${toolLabel(tool())}: ${t("annot.options")}`} style={{ top: `${flyout()?.top ?? 0}px` }}>
          <div class="ep-card-body">
            <strong>{toolLabel(tool())}</strong>
            <Swatches
              label={t("annot.color")}
              colors={usesMarkColors(tool()) ? COLORS : INK_COLORS}
              names={colorNames}
              value={usesMarkColors(tool()) ? markColor() : inkColor()}
              onPick={(c) => (usesMarkColors(tool()) ? setMarkColor(c) : setInkColor(c))}
            />
            <Show when={!DRAWS.has(tool()) && tool() !== "free_text"}>
              <select class="ep-select" aria-label={t("annot.category")} value={category() ?? ""} onChange={(e) => setCategory((e.currentTarget.value || null) as Category | null)}>
                <option value="">{t("annot.no_category")}</option>
                <For each={CATEGORIES}>{(c) => <option value={c}>{categoryLabel(c)}</option>}</For>
              </select>
            </Show>
            <Show when={DRAWS.has(tool())}>
              <Segmented
                label={t("annot.width")}
                value={String(strokeWidth())}
                options={["0.75", "1.5", "3", "5"].map((w) => ({ value: w, label: `${w} pt` }))}
                onChange={(w) => setStrokeWidth(Number(w))}
              />
            </Show>
          </div>
        </div>
      </Show>
    </>
  );
}
