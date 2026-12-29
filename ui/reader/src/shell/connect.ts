// Connecting a service (docs/design/first-run-setup.md, *Connecting a service*): what the person is
// shown at each step, and what a refusal means in plain words. Pure, so it is tested without the
// app; the calls are in ConnectService.tsx.

import type { LlmServerKind } from "@quodpaper/bindings";

/** The providers of *Custom key* whose address is known, and `other`: the person writes its link. */
export type Provider = "other" | "openrouter" | "openai" | "anthropic" | "gemini" | "deepseek" | "groq" | "mistral";
/** What a computer of the person runs: on this one, or at home. */
export type Service = Provider | "ollama" | "lmstudio" | "home";
/** The cards of the first page; `download`: a model file, where the setup offers it. */
export type Way = "download" | "key" | "here" | "home";
export const WAYS = [
  { id: "download", icon: "file-down" },
  { id: "key", icon: "cloud" },
  { id: "here", icon: "laptop" },
  { id: "home", icon: "server" },
] as const satisfies readonly { id: Way; icon: string }[];

export interface ServiceFacts {
  /** The product's own name; empty for `other` and for a server at home. */
  name: string;
  /** What the list of providers calls it, when that is more than the name. */
  label?: string;
  address: string;
  /** An example of a model name, for the empty field. */
  model: string;
}

export const SERVICES: Record<Service, ServiceFacts> = {
  other: { name: "", address: "", model: "model name" },
  openrouter: { name: "OpenRouter", address: "https://openrouter.ai/api/v1", model: "" },
  openai: { name: "OpenAI", address: "https://api.openai.com/v1", model: "gpt-5" },
  anthropic: { name: "Anthropic", label: "Anthropic (Claude)", address: "https://api.anthropic.com", model: "claude-sonnet-5-5" },
  // The engine asks for `/v1` after it; Google answers there as at the address without it.
  gemini: { name: "Google Gemini", address: "https://generativelanguage.googleapis.com/v1beta/openai", model: "" },
  deepseek: { name: "DeepSeek", address: "https://api.deepseek.com", model: "" },
  groq: { name: "Groq", address: "https://api.groq.com/openai/v1", model: "" },
  mistral: { name: "Mistral", address: "https://api.mistral.ai/v1", model: "" },
  ollama: { name: "Ollama", address: "http://localhost:11434", model: "qwen3:8b" },
  lmstudio: { name: "LM Studio", address: "http://localhost:1234/v1", model: "" },
  home: { name: "", address: "", model: "" },
};

/** The grey example where the link of another provider is written; a hint, never a value. */
export const EXAMPLE_ADDRESS = "https://api.example.com/v1";
/** The list of *Custom key*, in its order; none is chosen beforehand. */
export const PROVIDERS = ["other", "openrouter", "openai", "anthropic", "gemini", "deepseek", "groq", "mistral"] as const satisfies readonly Provider[];
/** The programs of *This computer*; the first is chosen. */
export const HERE = ["ollama", "lmstudio"] as const satisfies readonly Service[];
/** These run without a key. */
export const isHere = (s: Service | null): boolean => HERE.some((h) => h === s);

/** What Help shows, all alike: the person chooses. `page`: where a key is made, or the program is had, from the
 *  provider's own documentation. `steps`: how many `connect.steps.<text>.<n>` texts there are. */
export const HELP = [
  { id: "openrouter", name: "OpenRouter", page: "https://openrouter.ai/keys", get: "key", text: "openrouter", steps: 4 },
  { id: "openai", name: "OpenAI", page: "https://platform.openai.com/api-keys", get: "key", text: "openai", steps: 4 },
  { id: "anthropic", name: "Anthropic", page: "https://platform.claude.com/keys/api-keys", get: "key", text: "anthropic", steps: 4 },
  { id: "gemini", name: "Google Gemini", page: "https://aistudio.google.com/apikey", get: "key", text: "provider", steps: 4 },
  { id: "deepseek", name: "DeepSeek", page: "https://platform.deepseek.com/api_keys", get: "key", text: "provider", steps: 4 },
  { id: "groq", name: "Groq", page: "https://console.groq.com/keys", get: "key", text: "provider", steps: 4 },
  { id: "mistral", name: "Mistral", page: "https://console.mistral.ai/api-keys", get: "key", text: "provider", steps: 4 },
  { id: "ollama", name: "Ollama", page: "https://ollama.com/download", get: "program", text: "ollama", steps: 3 },
  { id: "lmstudio", name: "LM Studio", page: "https://lmstudio.ai/download", get: "program", text: "lmstudio", steps: 3 },
  { id: "home", name: "", page: null, get: null, text: "home", steps: 4 },
  { id: "other", name: "", page: null, get: null, text: "other", steps: 3 },
] as const;
export type HelpEntry = (typeof HELP)[number];

/** The page of a provider where its key is made. */
export const keyPage = (s: Service | null): string | null => HELP.find((h) => h.id === s && h.get === "key")?.page ?? null;

/** The page of a provider where credit is added, from its own documentation. */
const BILLING: Partial<Record<Provider, string>> = {
  openrouter: "https://openrouter.ai/settings/credits",
  openai: "https://platform.openai.com/settings/organization/billing",
  anthropic: "https://platform.claude.com/spending/billing",
  gemini: "https://aistudio.google.com/billing",
  deepseek: "https://platform.deepseek.com/top_up",
  groq: "https://console.groq.com/settings/billing",
  mistral: "https://admin.mistral.ai/organization/billing",
};
const hostOf = (address: string): string => (URL.canParse(address) ? new URL(address).hostname : "");
/** The provider at an address, when it is one the app knows. */
export const providerAt = (address: string): Provider | null => PROVIDERS.find((p) => p !== "other" && hostOf(SERVICES[p].address) === hostOf(address)) ?? null;
/** Only for a provider the app knows: an address that anybody wrote gives no page to open. */
export const billingPage = (address: string): string | null => BILLING[providerAt(address) ?? "other"] ?? null;

/** The engine's kind of a service. */
export const kindOf = (s: Service): LlmServerKind => (s === "anthropic" || s === "ollama" ? s : "openai");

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
  if (SERVICES[s].model && list.includes(SERVICES[s].model)) return SERVICES[s].model;
  if (s === "anthropic") return writes.find((m) => m.includes("sonnet")) ?? "";
  return writes.length === 1 || isHere(s) ? (writes[0] ?? "") : "";
}
