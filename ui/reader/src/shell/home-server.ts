// A server on another computer at home (docs/design/home-server.md): what the person writes for its
// address and ports, and what was found there, in plain words. Pure, so it is tested without the app.
// Whether an address really is at home is the engine's to judge.

import type { LlmPortSeen } from "@quodpaper/bindings";

/** The usual ports, tried when none is written; as in the engine (look.rs). */
export const USUAL_PORTS = [11434, 1234, 9931, 8080, 8000] as const;
/** Most ports that are tried. */
export const MOST_PORTS = 10;

/** The programs with their own help; each has `home.help.<id>.open` and `home.help.<id>.key`. */
export const PROGRAMS = [
  { id: "ollama", name: "Ollama" },
  { id: "lmstudio", name: "LM Studio" },
  { id: "llama", name: "llama.cpp" },
  { id: "vllm", name: "vLLM" },
] as const;

export type Wrong = "digits" | "range" | "many" | "ranges";

/** The ports written in the Port field, in order; each kind of mistake has a text `home.port.<wrong>`. */
export function readPorts(written: string): { ports: number[] } | { wrong: Wrong } {
  const parts = written
    .split(/[,\s]+/)
    .map((p) => p.trim())
    .filter(Boolean);
  if (parts.some((p) => /^\d+[-–]\d*$/.test(p) || /^[-–]\d*$/.test(p))) return { wrong: "ranges" };
  if (parts.some((p) => !/^\d+$/.test(p))) return { wrong: "digits" };
  const ports = [...new Set(parts.map(Number))];
  if (ports.some((p) => p < 1 || p > 65535)) return { wrong: "range" };
  return ports.length > MOST_PORTS ? { wrong: "many" } : { ports };
}

/** An address without its port, and the port. `192.168.1.20:5000/v1` → `192.168.1.20/v1`, 5000. */
export function splitPort(address: string): { address: string; port: string | null } {
  const a = address.trim();
  const m = /^(https?:\/\/)?(\[[^\]]*\]|[^/:[\]]*)(?::(\d+))?(\/.*)?$/i.exec(a);
  // An IPv6 address without brackets has colons of its own.
  if (!m?.[3]) return { address: a, port: null };
  return { address: `${m[1] ?? ""}${m[2] ?? ""}${m[4] ?? ""}`, port: m[3] };
}

/** What the two fields say together: the port of the address moves into the empty Port field; when
 *  both name one and they differ, the person is asked. */
export function join(address: string, ports: string): { address: string; ports: string; differ: string | null } {
  const s = splitPort(address);
  if (s.port === null) return { address: s.address, ports, differ: null };
  if (!ports.trim()) return { address: s.address, ports: s.port, differ: null };
  const same = ports.split(/[,\s]+/).filter(Boolean).join() === s.port;
  return same ? { address: s.address, ports, differ: null } : { address: address.trim(), ports, differ: s.port };
}

/** The programs that answered. */
export const answering = (seen: readonly LlmPortSeen[]): LlmPortSeen[] => seen.filter((p) => p.state === "open" || p.state === "key");

/** Why nothing was found: another program answers there, the computer is there but no program answers,
 *  or the computer does not answer at all. Each has a text `home.none.<why>`. */
export function whyNone(seen: readonly LlmPortSeen[]): "other" | "refused" | "silent" {
  if (seen.some((p) => p.state === "other")) return "other";
  return seen.some((p) => /refused/.test(p.error ?? "")) ? "refused" : "silent";
}

/** The name a server at home gets: its program and its computer. */
export function homeName(program: string | undefined | null, address: string): string {
  const host = splitPort(address).address.replace(/^https?:\/\//i, "").split("/")[0] ?? "";
  return program ? `${program} (${host})` : host;
}

/** A strong key: 32 bytes of the system's own randomness, in letters and digits a command takes. */
export function strongKey(random: (into: Uint8Array) => Uint8Array = (b) => crypto.getRandomValues(b)): string {
  return [...random(new Uint8Array(32))].map((b) => b.toString(16).padStart(2, "0")).join("");
}

/** A model as shown: llama-server names it by its file, of which only the last part says something. */
export function modelName(model: string): string {
  return /\.gguf$/i.test(model) ? (model.split(/[\\/]/).pop() ?? model) : model;
}
