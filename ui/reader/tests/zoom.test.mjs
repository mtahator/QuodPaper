// Zooming with the wheel and the touchpad (design language §17.8).

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { pinchWheel, zoomStep, zoomsInterface } from "../src/viewer/zoom.ts";

const near = (a, b) => assert.ok(Math.abs(a - b) < 1e-9, `${a} is not ${b}`);

test("a_touchpad_pinch_follows_the_fingers", () => {
  // Fingers spread to 1.5 times: ten events that add up to -100 ln 1.5.
  const deltaY = (-100 * Math.log(1.5)) / 10;
  let zoom = 1;
  for (let i = 0; i < 10; i++) zoom *= zoomStep({ deltaY, deltaMode: 0 }, false);
  near(zoom, 1.5);
  near(zoomStep({ deltaY, deltaMode: 0 }, false) * zoomStep({ deltaY: -deltaY, deltaMode: 0 }, false), 1);
});

test("a_pinch_on_a_mac_zooms_as_far_as_the_fingers_spread", () => {
  let zoom = 1;
  let last = 1;
  for (const scale of [1.1, 1.3, 1.25, 1.6]) {
    zoom *= zoomStep(pinchWheel(scale, last), false);
    last = scale;
  }
  near(zoom, 1.6);
});

test("ctrl_and_a_wheel_go_by_calm_steps", () => {
  near(zoomStep({ deltaY: -100, deltaMode: 0 }, true), Math.exp(0.25));
  // The key went down while another window was in front.
  near(zoomStep({ deltaY: -100, deltaMode: 0 }, false), Math.exp(0.25));
  // Two fingers with Ctrl down.
  near(zoomStep({ deltaY: -10, deltaMode: 0 }, true), Math.exp(0.025));
});

test("only_ctrl_with_plus_minus_zero_would_zoom_the_interface", () => {
  const press = (key, o = {}) => zoomsInterface({ key, ctrlKey: true, metaKey: false, altKey: false, ...o });
  for (const key of ["+", "=", "-", "0"]) assert.equal(press(key), true, key);
  assert.equal(press("+", { ctrlKey: false }), false);
  assert.equal(press("f"), false);
});

test("the_window_lets_pinches_through", () => {
  // Without it WebView2 keeps a touchpad's pinch from the page, and no code of the page can zoom.
  const host = readFileSync(new URL("../../../hosts/reader/src-tauri/src/system/windows.rs", import.meta.url), "utf8");
  assert.match(host, /zoom_hotkeys_enabled = true/);
  const main = readFileSync(new URL("../../../hosts/reader/src-tauri/src/main.rs", import.meta.url), "utf8");
  assert.match(main, /system::configure\(context\.config_mut\(\)\)/);
  assert.match(main, /\.build\(context\(\)\)/);
});
