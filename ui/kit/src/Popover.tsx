import { type JSX, onCleanup, onMount, splitProps } from "solid-js";

import { type DismissOptions, dismissable } from "./dismiss";
import { type Anchor, type PlaceOptions, place } from "./place";

export type PopoverProps = Omit<JSX.HTMLAttributes<HTMLDivElement>, "style" | "ref"> & {
  /** What it belongs to, in window coordinates. */
  anchor: Anchor;
  /** Its width, and the height to make room for. */
  size: { w: number; h: number };
  /** Its width, or its width and height, are `size` (else its content's). */
  sized?: boolean | "both";
  where?: PlaceOptions;
  /** Space kept for bars at the top and the bottom. */
  bars?: { top?: number; bottom?: number };
  dismiss?: DismissOptions;
  ref?: (el: HTMLDivElement) => void;
};

/** A thing floating beside its anchor, inside the window (design language §8 Popover). */
export function Popover(props: PopoverProps): JSX.Element {
  const [own, rest] = splitProps(props, ["anchor", "size", "sized", "where", "bars", "dismiss", "ref", "children"]);
  onMount(() => {
    if (own.dismiss) onCleanup(dismissable(own.dismiss));
  });
  const style = (): JSX.CSSProperties => {
    const p = place(own.anchor, own.size, { w: window.innerWidth, h: window.innerHeight, ...own.bars }, own.where);
    return { left: `${p.left}px`, top: `${p.top}px`, ...(own.sized ? { width: `${own.size.w}px` } : {}), ...(own.sized === "both" ? { height: `${own.size.h}px` } : {}) };
  };
  return (
    <div {...rest} style={style()} ref={(el) => own.ref?.(el)}>
      {own.children}
    </div>
  );
}
