// Where a floating thing (card, menu, tooltip) goes beside what it belongs to: inside the window,
// and not over it while there is room beside it. Free of the DOM, so it is tested alone.

export interface Anchor {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export interface View {
  w: number;
  h: number;
  /** Kept free at the top and the bottom (bars); 8 when missing. */
  top?: number;
  bottom?: number;
}

export type Side = "below" | "above" | "right" | "left";

export interface Placement {
  /** `over`: there was no room beside the anchor, so it is only kept inside the window. */
  side: Side | "over";
  left: number;
  top: number;
  /** Height there is on that side. */
  room: number;
}

export interface PlaceOptions {
  /** Sides in the order they are tried. */
  prefer?: readonly Side[];
  /** Space to the anchor, and to the window's left and right edges. */
  gap?: number;
  margin?: number;
  /** Across the anchor: by default centred below and above it, level with its top beside it. */
  align?: "start" | "center";
}

const clamp = (v: number, min: number, max: number): number => Math.max(min, Math.min(v, max));

export function place(anchor: Anchor, size: { w: number; h: number }, view: View, options: PlaceOptions = {}): Placement {
  const { prefer = ["below", "above", "right", "left"], gap = 8, margin = 8, align } = options;
  const minY = view.top ?? 8;
  const maxY = view.h - (view.bottom ?? 8);
  const { w, h } = size;
  const across = clamp(align === "start" ? anchor.left : (anchor.left + anchor.right) / 2 - w / 2, margin, view.w - w - margin);
  const level = clamp(align === "center" ? (anchor.top + anchor.bottom) / 2 - h / 2 : anchor.top, minY, maxY - h);
  const at = (side: Side): { fits: boolean; left: number; top: number; room: number } => {
    if (side === "below") {
      const top = anchor.bottom + gap;
      return { fits: top >= minY && top + h <= maxY, left: across, top, room: maxY - top };
    }
    if (side === "above") {
      const end = anchor.top - gap;
      return { fits: end <= maxY && end - h >= minY, left: across, top: end - h, room: end - minY };
    }
    const left = side === "right" ? anchor.right + gap : anchor.left - gap - w;
    const inside = side === "right" ? left + w <= view.w - margin : left >= margin && anchor.left <= view.w;
    return { fits: inside && h <= maxY - minY, left, top: level, room: maxY - level };
  };
  for (const side of prefer) {
    const p = at(side);
    if (p.fits) return { side, left: p.left, top: p.top, room: p.room };
  }
  // No room beside it: the roomier of above and below, else the last side tried, pushed inside.
  const upright = prefer.filter((s) => s === "below" || s === "above").sort((a, b) => at(b).room - at(a).room);
  const p = at(upright[0] ?? prefer.at(-1) ?? "below");
  const left = clamp(p.left, margin, view.w - w - margin);
  const top = clamp(p.top, minY, maxY - h);
  return { side: "over", left, top, room: maxY - top };
}
