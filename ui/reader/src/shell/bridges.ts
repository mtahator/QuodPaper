// Bridges to the Lab (P1.M7.BRG.2): what the host has on its bus. The Reader has none, so
// "Make an experiment from this method" stays hidden; the Lab turns it on.

import { invoke } from "@tauri-apps/api/core";
import { createSignal } from "solid-js";

const [lab, setLab] = createSignal(false);
void invoke<{ lab: boolean }>("host_bridges")
  .then((b) => setLab(!!b?.lab))
  .catch(() => setLab(false));

/** Whether the Lab's Realization engine is there. */
export const labPresent = lab;
