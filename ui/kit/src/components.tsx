// Kit components (guideline §8). Every app builds its interface from these; styles in kit.css.

import { Dynamic } from "solid-js/web";
import { For, type JSX, Show, createMemo, createSignal, onCleanup, onMount, splitProps } from "solid-js";

import { type Countdown, countdown } from "./countdown";
import { dismissable } from "./dismiss";
import { ICONS, type IconName } from "./icons";
import { type Anchor, type Side, place } from "./place";
import { shortcut, tabTo, tip } from "./platform";
import { openDialog, topDialog } from "./dialogs";

// ---------------------------------------------------------------------------------- Icon -----

export interface IconProps {
  name: IconName;
  /** Pixels; defaults to the bar size (20). */
  size?: number;
  class?: string;
}

/** An icon from the one set (decorative: the control around it carries the name). */
export function Icon(props: IconProps): JSX.Element {
  return <Dynamic component={ICONS[props.name]} size={props.size ?? 20} stroke-width={1.75} class={`ep-icon ${props.class ?? ""}`} aria-hidden="true" />;
}

// -------------------------------------------------------------------------------- Buttons ----

export interface ButtonProps extends JSX.ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: "primary" | "secondary" | "quiet" | "danger";
  icon?: IconName;
}

/** A text button (verbs; at most one primary per view). */
export function Button(props: ButtonProps): JSX.Element {
  const [local, rest] = splitProps(props, ["variant", "class", "icon", "children"]);
  return (
    <button type="button" {...rest} class={`ep-button ${local.class ?? ""}`} data-variant={local.variant ?? "secondary"}>
      <Show when={local.icon}>{(i) => <Icon name={i()} size={16} />}</Show>
      {local.children}
    </button>
  );
}

export interface IconButtonProps extends Omit<JSX.ButtonHTMLAttributes<HTMLButtonElement>, "children"> {
  icon: IconName;
  /** Accessible name and tooltip. */
  label: string;
  /** Shown in the tooltip, e.g. "Ctrl+Z". */
  shortcut?: string;
  /** Toggle state (sets aria-pressed). */
  pressed?: boolean;
  /** A small dot (e.g. unsaved changes). */
  dot?: boolean;
  /** Colour shown as a small bar under the icon (the tool's colour). */
  swatch?: string;
  size?: "sm" | "md";
}

/** An icon-only button: always has a name and a tooltip (guideline §6). */
export function IconButton(props: IconButtonProps): JSX.Element {
  const [local, rest] = splitProps(props, ["icon", "label", "shortcut", "pressed", "dot", "swatch", "size", "class"]);
  return (
    <button
      type="button"
      {...rest}
      class={`ep-icon-button ${local.class ?? ""}`}
      data-size={local.size ?? "md"}
      aria-label={local.label}
      aria-pressed={local.pressed === undefined ? undefined : local.pressed}
      data-tip={tip(local.label, local.shortcut)}
    >
      <Icon name={local.icon} size={local.size === "sm" ? 16 : 20} />
      <Show when={local.dot}>
        <span class="ep-dot" aria-hidden="true" />
      </Show>
      <Show when={local.swatch}>
        <span class="ep-swatch-bar" style={{ background: local.swatch }} aria-hidden="true" />
      </Show>
    </button>
  );
}

/** A group of tools folded into one button for want of room (§17.21): its sign and an arrow; a
 *  press opens the group as a menu, with words. */
export function FoldButton(props: { icon: IconName; label: string; pressed?: boolean; dot?: boolean; swatch?: string; group: string; side?: Side; items: (button: HTMLElement) => MenuItem[] }): JSX.Element {
  return (
    <button
      type="button"
      class="ep-icon-button ep-fold"
      aria-label={props.label}
      aria-haspopup="menu"
      data-on={props.pressed ? "" : undefined}
      data-fold={props.group}
      data-tip={props.label}
      onClick={(e) => openMenu(props.label, props.items(e.currentTarget), e.currentTarget.getBoundingClientRect(), props.side)}
    >
      <Icon name={props.icon} size={20} />
      <Icon name="chevron-down" size={12} />
      <Show when={props.dot}>
        <span class="ep-dot" aria-hidden="true" />
      </Show>
      <Show when={props.swatch}>
        <span class="ep-swatch-bar" style={{ background: props.swatch }} aria-hidden="true" />
      </Show>
    </button>
  );
}

// ------------------------------------------------------------------------- State of a model ------

/**
 * Where a model stands (design §17.19). On this computer: `gpu`, `part`, `cpu`; on a server: `ok`.
 * `loading`: starting or being tested; `limit`: no credit left, or asked too often; `off`: not
 * running or not tested yet.
 */
export type RunState = "gpu" | "part" | "cpu" | "ok" | "loading" | "limit" | "failed" | "off";

/** The dot of a model's state: the one way it is shown, with its words beside it. */
export function RunDot(props: { state: RunState }): JSX.Element {
  return <span class="ep-run-dot" data-run={props.state} aria-hidden="true" />;
}

// ------------------------------------------------------------------------------ Choices ------

export interface SegmentedProps<T extends string> {
  label: string;
  value: T;
  options: { value: T; label: string; icon?: IconName }[];
  onChange: (v: T) => void;
  /** Fill the row, the choices sharing it equally (a switch at the top of a panel). */
  wide?: boolean;
}

/** Two to four exclusive choices. */
export function Segmented<T extends string>(props: SegmentedProps<T>): JSX.Element {
  return (
    <div class="ep-segmented" classList={{ wide: props.wide }} role="radiogroup" aria-label={props.label}>
      <For each={props.options}>
        {(o) => (
          <button type="button" role="radio" aria-checked={props.value === o.value} aria-label={o.label} data-tip={o.icon ? o.label : undefined} onClick={() => props.onChange(o.value)}>
            {o.icon ? <Icon name={o.icon} size={16} /> : <span class="ep-segmented-text">{o.label}</span>}
          </button>
        )}
      </For>
    </div>
  );
}

/** A row of colour choices from a fixed palette (guideline §3.3). */
export function Swatches(props: { label: string; colors: readonly string[]; value: string | null; onPick: (c: string) => void; names?: Record<string, string> }): JSX.Element {
  return (
    <div class="ep-swatches" role="radiogroup" aria-label={props.label}>
      <For each={props.colors}>
        {(c) => (
          <button
            type="button"
            class="ep-swatch"
            role="radio"
            aria-checked={props.value === c}
            aria-label={props.names?.[c] ?? c}
            data-tip={props.names?.[c]}
            style={{ background: c }}
            onClick={() => props.onPick(c)}
          />
        )}
      </For>
    </div>
  );
}

/** A keyboard shortcut. */
export function Kbd(props: { children: string }): JSX.Element {
  return <kbd class="ep-kbd">{shortcut(props.children)}</kbd>;
}

// --------------------------------------------------------------------------- Containers -----

export interface CardProps {
  title: string;
  icon?: IconName;
  meta?: string;
  onClose?: () => void;
  closeLabel?: string;
  children: JSX.Element;
  footer?: JSX.Element;
  class?: string;
  style?: JSX.CSSProperties;
  ref?: (el: HTMLDivElement) => void;
}

/** A thing on the page or in a panel: header, body, footer (guideline §8 Card). */
export function Card(props: CardProps): JSX.Element {
  return (
    <div class={`ep-card ${props.class ?? ""}`} style={props.style} ref={props.ref} role="group" aria-label={props.title}>
      <header class="ep-card-head">
        <Show when={props.icon}>{(i) => <Icon name={i()} size={16} />}</Show>
        <strong>{props.title}</strong>
        <span class="ep-card-meta">{props.meta ?? ""}</span>
        <Show when={props.onClose}>
          <IconButton icon="x" size="sm" label={props.closeLabel ?? "Close"} shortcut="Esc" onClick={() => props.onClose?.()} />
        </Show>
      </header>
      <div class="ep-card-body">{props.children}</div>
      <Show when={props.footer}>
        <footer class="ep-card-foot">{props.footer}</footer>
      </Show>
    </div>
  );
}

export interface PanelTab {
  id: string;
  icon: IconName;
  label: string;
  shortcut?: string;
}

/** A side panel: its name and a close button; icon tabs over them when it holds more than one.
 *  `title` names what is shown when it has no tab of its own (opened from elsewhere). */
export function Panel(props: { label: string; title?: string; tabs: PanelTab[]; active: string; onTab?: (id: string) => void; onClose: () => void; closeLabel: string; children: JSX.Element; side: "left" | "right" }): JSX.Element {
  return (
    <aside class="ep-panel" data-side={props.side} aria-label={props.label}>
      <Show when={props.tabs.length > 1}>
        <div class="ep-panel-tabs" role="tablist">
          <For each={props.tabs}>
            {(tb) => (
              <IconButton icon={tb.icon} label={tb.label} shortcut={tb.shortcut} role="tab" aria-selected={props.active === tb.id} pressed={props.active === tb.id} onClick={() => props.onTab?.(tb.id)} />
            )}
          </For>
        </div>
      </Show>
      <div class="ep-panel-title">
        <span>{props.tabs.find((tb) => tb.id === props.active)?.label ?? props.title ?? ""}</span>
        <IconButton icon="x" size="sm" label={props.closeLabel} onClick={props.onClose} />
      </div>
      <div class="ep-panel-body">{props.children}</div>
    </aside>
  );
}

/** What a panel or list is for, when it has nothing yet, with one action. */
export function EmptyState(props: { icon: IconName; text: string; action?: JSX.Element }): JSX.Element {
  return (
    <div class="ep-empty">
      <Icon name={props.icon} size={28} />
      <p>{props.text}</p>
      <Show when={props.action}>{props.action}</Show>
    </div>
  );
}

/** Neutral placeholder lines while a panel's content loads. */
export function Skeleton(props: { lines?: number }): JSX.Element {
  return (
    <div class="ep-skeleton" aria-busy="true">
      <For each={Array.from({ length: props.lines ?? 4 })}>{(_, i) => <span style={{ width: `${90 - ((i() * 17) % 40)}%` }} />}</For>
    </div>
  );
}

/** A problem that blocks work: one sentence and one action. */
export function Banner(props: { children: JSX.Element; onClose?: () => void; closeLabel?: string; tone?: "error" | "info" }): JSX.Element {
  return (
    <div class="ep-banner" data-tone={props.tone ?? "error"} role="alert">
      <Icon name="circle-alert" size={16} />
      <div class="ep-banner-text">{props.children}</div>
      <Show when={props.onClose}>
        <IconButton icon="x" size="sm" label={props.closeLabel ?? "Close"} onClick={() => props.onClose?.()} />
      </Show>
    </div>
  );
}

/** The status line (24 px): items on the left, items on the right. */
export function StatusLine(props: { left: JSX.Element; right: JSX.Element }): JSX.Element {
  return (
    <footer class="ep-status" role="status" aria-live="polite">
      <div class="ep-status-side">{props.left}</div>
      <div class="ep-status-side">{props.right}</div>
    </footer>
  );
}

/** One status item: optional icon, short text, optional click for details. */
export function StatusItem(props: { icon?: IconName; tone?: "muted" | "accent" | "danger" | "success"; children: JSX.Element; onClick?: () => void; label?: string }): JSX.Element {
  const content = (
    <>
      <Show when={props.icon}>{(i) => <Icon name={i()} size={14} />}</Show>
      <span>{props.children}</span>
    </>
  );
  return (
    <Show when={props.onClick} fallback={<span class="ep-status-item" data-tone={props.tone ?? "muted"}>{content}</span>}>
      <button type="button" class="ep-status-item" data-tone={props.tone ?? "muted"} onClick={() => props.onClick?.()} aria-label={props.label}>
        {content}
      </button>
    </Show>
  );
}

// ------------------------------------------------------------------------------ Dialog ------

/** What lies in a closed `<details>`. */
const FOLDED = "details:not([open]) > :not(summary), details:not([open]) > :not(summary) *";

/** Tab goes round inside a dialog: after its last control its first, and back. */
function keepTab(e: KeyboardEvent, box: HTMLElement): void {
  // A field that uses Tab itself has already taken it.
  if (e.defaultPrevented) return;
  const at = document.activeElement;
  const passed = (el: Element): boolean => Number(el.getAttribute("tabindex") ?? 0) < 0;
  // Of a group of radio buttons only the chosen one is a stop, as everywhere.
  const notChosen = (el: HTMLElement): boolean =>
    el instanceof HTMLInputElement && el.type === "radio" && !el.checked && !!box.querySelector(`input[type="radio"][name="${CSS.escape(el.name)}"]:checked`);
  const all = [
    ...box.querySelectorAll<HTMLElement>("a[href], button, input, select, textarea, summary, [tabindex], [contenteditable='true']"),
  ].filter((el) => el === at || (!passed(el) && !el.matches(`:disabled, ${FOLDED}`) && el.getClientRects().length > 0 && !notChosen(el)));
  if (!all.length) return e.preventDefault();
  let from = at === box || !box.contains(at) ? -1 : all.indexOf(at as HTMLElement);
  // The focus is on what Tab does not stop at: go on from its place.
  if (from >= 0 && passed(all[from]!)) {
    all.splice(from, 1);
    from -= 0.5;
  }
  const to = from === -0.5 ? (e.shiftKey ? all.length - 1 : 0) : tabTo(from, all.length, e.shiftKey);
  if (to === null || !all[to]) return;
  e.preventDefault();
  all[to].focus();
}

/** The keys of a box that is a dialog: Esc and Tab are its own as long as it is open, also when the focus falls
 *  out of it (the focused button went away or was switched off). Called while the box is made; returns its `onKeyDown`. */
export function dialogKeys(box: () => HTMLElement, onEscape: () => void): (e: KeyboardEvent) => void {
  const keys = (e: KeyboardEvent): void => {
    if (e.key === "Escape") {
      e.stopPropagation();
      // Taken: the dialog below, which is the top one from now on, does not close with it.
      e.preventDefault();
      onEscape();
    }
    if (e.key === "Tab") keepTab(e, box());
  };
  const lostKeys = (e: KeyboardEvent): void => {
    const at = document.activeElement;
    if (!e.defaultPrevented && topDialog() === box() && (!at || at === document.body)) keys(e);
  };
  onMount(() => {
    const closed = openDialog(box());
    document.addEventListener("keydown", lostKeys);
    onCleanup(() => {
      document.removeEventListener("keydown", lostKeys);
      closed();
    });
  });
  return keys;
}

/** Stops the app to ask: title, one paragraph, at most two buttons. Esc cancels. */
/** A dialog. `size="lg"` is for lists, `"xl"` for settings, `"wide"` for a picture that needs the window;
 *  content never sets its own width (§5.4, §9.9). */
export function Dialog(props: { title: string; children: JSX.Element; actions: JSX.Element; onCancel: () => void; size?: "lg" | "xl" | "wide" }): JSX.Element {
  let box!: HTMLDivElement;
  const keys = dialogKeys(() => box, () => props.onCancel());
  onMount(() => {
    const prev = document.activeElement as HTMLElement | null;
    // What is folded away cannot take the focus: the keys would stay with the dialog below.
    (box.querySelector<HTMLElement>("[data-autofocus]") ?? [...box.querySelectorAll<HTMLElement>("input, textarea, button")].find((el) => !el.matches(FOLDED)))?.focus();
    onCleanup(() => prev?.focus?.());
  });
  return (
    <div class="ep-scrim" onPointerDown={(e) => e.target === e.currentTarget && props.onCancel()}>
      <div
        class="ep-dialog"
        data-size={props.size}
        role="dialog"
        aria-modal="true"
        aria-label={props.title}
        tabIndex={-1}
        ref={box}
        onKeyDown={keys}
      >
        <h2>{props.title}</h2>
        <div class="ep-dialog-body">{props.children}</div>
        <div class="ep-dialog-actions">{props.actions}</div>
      </div>
    </div>
  );
}

// ------------------------------------------------------------------------------- Menus ------

export type MenuItem =
  | {
      label: string;
      icon?: IconName;
      shortcut?: string;
      run: () => void;
      danger?: boolean;
      checked?: boolean;
      disabled?: boolean;
      /** One of several whose icon says something: when checked it takes the accent and keeps its icon. */
      choice?: boolean;
      tip?: string;
      /** The state of a model, at the end of the row. */
      light?: RunState;
    }
  | { separator: true }
  | { heading: string };

const [menu, setMenu] = createSignal<{ items: MenuItem[]; at: Anchor; gap: number; label: string; side: Side } | null>(null);

/** Open a menu at a point, or under an element (or on another side of it). */
export function openMenu(label: string, items: MenuItem[], at: { x: number; y: number } | DOMRect, side: Side = "below"): void {
  const under = "width" in at;
  setMenu({ items, at: under ? at : { left: at.x, top: at.y, right: at.x, bottom: at.y }, gap: under ? 4 : 0, label, side });
}

/** The label of the open menu, so that its button can show itself as open. */
export const openedMenu = (): string | null => menu()?.label ?? null;

export function closeMenu(): void {
  setMenu(null);
}

/** Renders the open menu (one per window; mount once in the app). */
export function MenuHost(): JSX.Element {
  let box: HTMLDivElement | undefined;
  const arrows = (e: KeyboardEvent): void => {
    if (!menu() || !box || (e.key !== "ArrowDown" && e.key !== "ArrowUp")) return;
    const items = [...box.querySelectorAll<HTMLButtonElement>("button:not(:disabled)")];
    const i = items.indexOf(document.activeElement as HTMLButtonElement);
    e.preventDefault();
    items[(i + (e.key === "ArrowDown" ? 1 : items.length - 1)) % items.length]?.focus();
  };
  onMount(() => {
    window.addEventListener("keydown", arrows, true);
    onCleanup(() => window.removeEventListener("keydown", arrows, true));
  });
  return (
    <Show when={menu()} keyed>
      {(m) => {
        // Placed once its size is known: the words set the width, the text size the height.
        const [size, setSize] = createSignal({ w: 220, h: 0 });
        const p = createMemo(() => place(m.at, size(), { w: window.innerWidth, h: window.innerHeight, top: 4, bottom: 4 }, { prefer: m.side === "below" ? ["below", "above"] : [m.side, "below", "above"], align: "start", gap: m.gap, margin: 4 }));
        onMount(() => {
          if (box) setSize({ w: box.offsetWidth, h: box.offsetHeight });
          onCleanup(dismissable({ close: closeMenu, inside: (el) => !!box?.contains(el), escape: "take" }));
          box?.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus();
        });
        return (
          <div class="ep-menu" role="menu" aria-label={m.label} ref={box} style={{ left: `${p().left}px`, top: `${p().top}px` }}>
            <For each={m.items}>
              {(it) => {
                if ("separator" in it) return <div class="ep-menu-sep" role="separator" />;
                if ("heading" in it) return <div class="ep-menu-heading">{it.heading}</div>;
                return (
                  <button
                    type="button"
                    role={it.checked === undefined ? "menuitem" : "menuitemradio"}
                    aria-checked={it.checked}
                    class="ep-menu-item"
                    data-danger={it.danger ? "" : undefined}
                    data-choice={it.choice ? "" : undefined}
                    data-tip={it.tip}
                    disabled={it.disabled}
                    onClick={() => {
                      closeMenu();
                      it.run();
                    }}
                  >
                    <span class="ep-menu-icon">{it.checked && !it.choice ? <Icon name="check" size={16} /> : it.icon ? <Icon name={it.icon} size={16} /> : null}</span>
                    <span class="ep-menu-label">{it.label}</span>
                    <Show when={it.shortcut}>
                      {(keys) => <span class="ep-menu-key">{shortcut(keys())}</span>}
                    </Show>
                    <Show when={it.light}>{(light) => <RunDot state={light()} />}</Show>
                  </button>
                );
              }}
            </For>
          </div>
        );
      }}
    </Show>
  );
}

// ------------------------------------------------------------------------------- Toasts -----

const [toast, setToast] = createSignal<{ text: string; action?: { label: string; run: () => void }; id: number } | null>(null);
let toastTime: Countdown | null = null;
let toastSeq = 0;
// The toast waits while the pointer is over it or the focus in it.
const toastAt = { pointer: false, focus: false };
const holdToast = (): void => (toastAt.pointer || toastAt.focus ? toastTime?.pause() : toastTime?.resume());

/** Confirm an action whose result is not visible on screen (one at a time). It stays `ms` (an
 *  Undo 10 s, design language §17.10) and waits while it is pointed at or focused. */
export function showToast(text: string, action?: { label: string; run: () => void }, ms = 5000): void {
  toastTime?.stop();
  const id = ++toastSeq;
  setToast({ text, action, id });
  toastTime = countdown(ms, () => setToast((t) => (t?.id === id ? null : t)));
  holdToast();
}

/** Close the toast now (what it offered was done another way, e.g. Undo by its key). */
export function hideToast(): void {
  toastTime?.stop();
  setToast(null);
}

export function ToastHost(): JSX.Element {
  return (
    <Show when={toast()}>
      {(t) => {
        onCleanup(() => {
          toastAt.pointer = false;
          toastAt.focus = false;
        });
        const at = (k: "pointer" | "focus", v: boolean) => (): void => {
          toastAt[k] = v;
          holdToast();
        };
        return (
        <div class="ep-toast" role="status" onPointerEnter={at("pointer", true)} onPointerLeave={at("pointer", false)} onFocusIn={at("focus", true)} onFocusOut={at("focus", false)}>
          <span>{t().text}</span>
          <Show when={t().action}>
            {(a) => (
              <button
                type="button"
                class="ep-toast-action"
                onClick={() => {
                  hideToast();
                  a().run();
                }}
              >
                {a().label}
              </button>
            )}
          </Show>
        </div>
        );
      }}
    </Show>
  );
}
