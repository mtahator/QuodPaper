// Mouse, keys and pictures of the app's window on Linux (X11), for webkit.mjs: real input through
// `xdotool`, so a click goes the way a person's does. Under `xvfb-run` it needs a window manager
// (openbox), or the window never gets the keys. The picture is ImageMagick's `import`.

import { execFileSync } from "node:child_process";

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
/** Two clicks closer than this are a double click to GTK (400 ms by default). */
const APART = 450;

const NAMES = {
  Enter: "Return",
  " ": "space",
  Backspace: "BackSpace",
  PageUp: "Prior",
  PageDown: "Next",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  ArrowDown: "Down",
  ArrowUp: "Up",
  "=": "equal",
  "+": "plus",
  "-": "minus",
  ",": "comma",
  ".": "period",
  "/": "slash",
  "?": "question",
  "[": "bracketleft",
  "]": "bracketright",
  "\\": "backslash",
};
/** The X name of a key. */
export const xKey = (key) => NAMES[key] ?? (key.length === 1 && !/[a-z0-9]/i.test(key) ? `U${key.codePointAt(0).toString(16).padStart(4, "0")}` : key);
/** DevTools' modifiers as X keys. */
export const xModifiers = (m = 0) => [[1, "alt"], [2, "ctrl"], [4, "super"], [8, "shift"]].filter(([bit]) => m & bit).map(([, name]) => name);

/** The input of the window titled `title`. */
export function x11(title = "QuodPaper", run = (...args) => execFileSync("xdotool", args.map(String), { encoding: "utf8" })) {
  let win = null;
  const window = () => (win ??= run("search", "--onlyvisible", "--name", `^${title}$`).trim().split("\n").at(-1));
  let last = { at: 0, x: 0, y: 0 };
  let down = null;
  return {
    focus: () => run("windowactivate", "--sync", window()),
    mouse: async ({ type, x, y, button = "left", clickCount = 1, modifiers = 0, deltaY = 0 }) => {
      const held = xModifiers(modifiers);
      const near = Math.hypot(x - last.x, y - last.y) < 6;
      if (type === "mousePressed" && clickCount === 1 && near) await sleep(Math.max(0, last.at + APART - Date.now()));
      const act = [];
      if (type === "mousePressed") act.push("mousedown", (down = button === "right" ? 3 : 1));
      if (type === "mouseReleased") act.push("mouseup", down ?? 1);
      if (type === "mouseWheel") act.push("click", "--repeat", Math.max(1, Math.round(Math.abs(deltaY) / 120)), "--delay", 10, deltaY < 0 ? 4 : 5);
      run("mousemove", "--window", window(), Math.round(x), Math.round(y), ...held.flatMap((k) => ["keydown", k]), ...act, ...held.flatMap((k) => ["keyup", k]));
      if (type === "mouseReleased") [last, down] = [{ at: Date.now(), x, y }, null];
    },
    key: ({ type, key, modifiers = 0 }) => {
      const held = xModifiers(modifiers);
      if (type === "keyUp") run("keyup", xKey(key), ...held.flatMap((k) => ["keyup", k]));
      else run(...held.flatMap((k) => ["keydown", k]), "keydown", xKey(key));
    },
    picture: (file) => execFileSync("import", ["-window", "root", file]),
  };
}
