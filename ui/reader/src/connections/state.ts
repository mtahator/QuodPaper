// Connections (Stage E, design connections-2026-12-16 §16.9): what the side panel, the map and
// Settings ask of the engine. Papers are named by their library title.

import type { Edge, EdgeKind, Graph, MethodCard, MethodNode, MethodSource, MethodUse, NearPage, PackInfo, Paper, PaperProfileInfo, Status } from "@quodpaper/bindings";
import { type MessageKey, t } from "@quodpaper/kit";

import { bus, onBusEvent } from "../host";
import { keptById } from "./titles";

export type { Edge, Graph, MethodCard, MethodNode, MethodSource, MethodUse, NearPage, PackInfo };

export const related = (paper: string): Promise<Edge[]> => bus("connections.related", { paper, limit: 20 });
export const graph = (): Promise<Graph> => bus("connections.graph", {});
export const status = (): Promise<Status> => bus("connections.status", {});
export const methods = (paper: string): Promise<MethodUse[]> => bus("connections.methods", { paper });
export const method = (node: string): Promise<MethodNode> => bus("connections.method", { node });
export const explain = (id: string): Promise<Edge> => bus("connections.explain", { id, force: false });
export const card = (paper: string): Promise<MethodCard> => bus("connections.card", { of: { kind: "paper", paper }, force: false });
export const nearPages = (paper: string): Promise<NearPage[]> => bus("connections.pack_near", { paper, limit: 5 });
export const trace = (paper: string, mention: string): Promise<MethodSource[]> => bus("connections.trace", { paper, mention });
export const profileLibrary = (force = false): Promise<PaperProfileInfo[]> => bus("connections.profile_library", { force });
export const profilePaper = (paper: string): Promise<PaperProfileInfo> => bus("connections.profile_paper", { paper, force: false });
export const packs = (): Promise<PackInfo[]> => bus("connections.packs", null);
export const installPack = (folder: string): Promise<PackInfo> => bus("connections.pack_install", { folder });
export const removePack = (id: string): Promise<null> => bus("connections.pack_remove", { id });

/** The other paper of an edge. */
export const other = (e: Edge, paper: string): string => (e.a === paper ? e.b : e.a);

/** How a kind of connection reads in the panel. */
export function kindLabel(k: EdgeKind): string {
  return t(`connections.kind.${k}` as MessageKey);
}

const titles = keptById(
  (id) => bus("workspace.get_paper", { id }).then((x: Paper) => x.title ?? x.original_name),
  (id) => id.slice(0, 8),
);
// A rename or a looked-up title: asked again when next shown.
void onBusEvent("workspace.paper_changed", (e) => titles.forget((e.data as Paper).id)).catch(() => {});

/** A paper's title, or its file name. */
export const titleOf = (id: string): Promise<string> => titles.get(id);

/** Confidence as the panel shows it: a word, never a bare number. */
export function strength(c: number): string {
  return c >= 0.8 ? t("connections.strong") : c >= 0.55 ? t("connections.medium") : t("connections.weak");
}
