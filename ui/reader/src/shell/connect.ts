// Connecting a service (docs/design/first-run-setup.md, *Connecting a service*): what the person is
// shown at each step, and what a refusal means in plain words. Pure, so it is tested without the
// app; the calls are in ConnectService.tsx.

import type { LlmModels, LlmServerKind } from "@quodpaper/bindings";

import { servedNow } from "./where-models.ts";

export type Service = LlmServerKind | "home" | "compatible";

export interface ServiceFacts {
  /** The product's own name; empty for *another service*. */
  name: string;
  address: string;
  /** An example of a model name, for the empty field. */
  model: string;
}

export const SERVICES: Record<Service, ServiceFacts> = {
  openai: { name: "OpenAI", address: "https://api.openai.com/v1", model: "gpt-5" },
  anthropic: { name: "Anthropic", address: "https://api.anthropic.com", model: "claude-sonnet-5-5" },
  ollama: { name: "Ollama", address: "http://localhost:11434", model: "qwen3:8b" },
  home: { name: "", address: "", model: "" },
  compatible: { name: "", address: "", model: "model name" },
};

/** The grey example where the address of another service is written; a hint, never a value. */
export const EXAMPLE_ADDRESS = "https://api.example.com/v1";
export const SERVICE_IDS = ["openai", "anthropic", "ollama", "home", "compatible"] as const satisfies readonly Service[];

/** What Help shows, all alike: the person chooses. More than the services with a tile, for those behind
 *  *Another service* have their own page and steps too. `steps`: how many `connect.steps.<id>.<n>` texts there are. */
export const HELP = [
  { id: "openai", name: "OpenAI", page: "https://platform.openai.com/api-keys", get: "key", steps: 4 },
  { id: "anthropic", name: "Anthropic", page: "https://platform.claude.com/settings/keys", get: "key", steps: 4 },
  { id: "openrouter", name: "OpenRouter", page: "https://openrouter.ai/settings/keys", get: "key", steps: 4 },
  { id: "ollama", name: "Ollama", page: "https://ollama.com/download", get: "program", steps: 3 },
  { id: "lmstudio", name: "LM Studio", page: "https://lmstudio.ai/download", get: "program", steps: 3 },
  { id: "home", name: "", page: null, get: null, steps: 4 },
  { id: "compatible", name: "", page: null, get: null, steps: 3 },
] as const;
export type HelpEntry = (typeof HELP)[number];

/** The engine's kind of a service. */
export const kindOf = (s: Service): LlmServerKind => (s === "compatible" || s === "home" ? "openai" : s);

/** The name a server gets: the product's, else the host of its address. */
export const nameOf = (s: Service, address: string): string => SERVICES[s].name || address.replace(/^https?:\/\//, "").split("/")[0] || "Server";

/** What a refusal is about; each has a text `connect.why.<reason>`. */
export type Reason = "key" | "credit" | "busy" | "address" | "missing" | "reach" | "network" | "home" | "overlay" | "name" | "other";

/** What the engine's or the service's own words mean. */
export function whyNot(error: string): Reason {
  const e = error.toLowerCase();
  if (/another network than/.test(e)) return "network";
  if (/asked only in a network/.test(e)) return "home";
  if (/overlay network/.test(e)) return "overlay";
  if (/not on the home network|does not lead to a computer|the name .* was not found/.test(e)) return "name";
  if (/http 402|quota|billing|credit|insufficient.?(funds|balance)/.test(e)) return "credit";
  if (/http 40[13]|api.?key|unauthori[sz]ed|authentication/.test(e)) return "key";
  if (/http (429|503|529)|overloaded|rate.?limit/.test(e)) return "busy";
  if (/not a server address|reached with https|starts with https|a port is a number/.test(e)) return "address";
  if (/http 40[45]|not a list of models|does not exist|not found/.test(e)) return "missing";
  if (/in time|connect|dns|refused|resolve|certificate|tls/.test(e)) return "reach";
  return "other";
}

/** A list of models could not be had, but the name can still be typed: the service answered. */
export const canStillType = (r: Reason): boolean => r === "missing";

/** Models that make pictures, sound or search numbers, not answers: listed last. */
const NOT_ANSWERS = /embed|whisper|tts|dall-e|moderation|image|realtime|audio|transcri|rerank|sora/i;

/** The names that hold `search`, models that write answers first; the order is the service's. */
export function modelsShown(list: readonly string[], search: string): string[] {
  const words = search.trim().toLowerCase();
  const has = list.filter((m) => m.toLowerCase().includes(words));
  return [...has.filter((m) => !NOT_ANSWERS.test(m)), ...has.filter((m) => NOT_ANSWERS.test(m))];
}

/** The model chosen for a start: a well-known one of the service, or the only one there is. */
export function modelToStart(s: Service, list: readonly string[]): string {
  const writes = list.filter((m) => !NOT_ANSWERS.test(m));
  if (list.includes(SERVICES[s].model)) return SERVICES[s].model;
  if (s === "anthropic") return writes.find((m) => m.includes("sonnet")) ?? "";
  return writes.length === 1 || s === "ollama" ? (writes[0] ?? "") : "";
}

/** What answers in the chat now, for the card at the top of the AI model page. */
export type Now =
  | { is: "loading" }
  | { is: "none" }
  | { is: "server"; id: string; server: string; model: string; ok: boolean | null; error: string }
  | { is: "here"; model: string };

export function answersNow(all: LlmModels | null): Now {
  if (!all) return { is: "loading" };
  const to = servedNow("chat", all);
  if (to) {
    const check = to.server.checks?.[to.model];
    return { is: "server", id: to.server.id, server: to.server.name, model: to.model, ok: check ? check.ok : null, error: check?.error ?? "" };
  }
  const chat = all.models.filter((m) => m.kind === "chat");
  const first = chat.find((m) => m.id === all.order?.[0]) ?? chat[0];
  return first && all.runtime.backend !== "none" ? { is: "here", model: first.name } : { is: "none" };
}
