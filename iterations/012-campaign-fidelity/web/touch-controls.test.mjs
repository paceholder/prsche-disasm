// Floating touch stick logic (no DOM). Run: node --test web/*.test.mjs
import assert from "node:assert/strict";
import test from "node:test";
import {
  TouchStick, applyDeadZone, inStickRegion, mergeAxis, stickRadius, stickValues, STICK_RADIUS,
} from "./touch-controls.js";

const W = 844, H = 390;
const touch = (id, x, y, extra = {}) => ({ pointerId: id, pointerType: "touch", clientX: x, clientY: y, width: 20, height: 20, ...extra });

test("dead zone rescales so the edge of the zone is zero and full pull is one", () => {
  assert.equal(applyDeadZone(0.05, 0.1), 0);
  assert.equal(applyDeadZone(0.1, 0.1), 0);
  assert.ok(Math.abs(applyDeadZone(0.55, 0.1) - 0.5) < 1e-9);
  assert.equal(applyDeadZone(1, 0.1), 1);
  assert.equal(applyDeadZone(-1, 0.1), -1);
});

test("radius scales with the short side", () => {
  assert.equal(stickRadius(844, 390), STICK_RADIUS);
  assert.equal(stickRadius(1000, 780), STICK_RADIUS * 2);
});

test("stick values: steer right and accelerate, brake, clamp", () => {
  const r = 64;
  const a = stickValues(r / 2, -r, r);
  assert.ok(Math.abs(a.steer - 0.4 / 0.9) < 1e-9);
  assert.equal(a.throttle, 1);
  assert.equal(stickValues(0, r, r).throttle, -1);
  assert.equal(stickValues(-1000, 0, r).steer, -1);
  assert.equal(stickValues(3, 5, r).steer, 0); // resting thumb
  assert.equal(stickValues(3, 5, r).throttle, 0);
});

test("stick is created at the touch-down point and follows the pull", () => {
  const s = new TouchStick();
  assert.equal(s.begin(touch(1, 300, 300), W, H), true);
  assert.deepEqual([s.cx, s.cy], [300, 300]);
  s.move(touch(1, 300 + 32, 300 - 64));
  assert.ok(s.steer > 0.4 && s.steer < 0.5);
  assert.equal(s.throttle, 1);
  s.move(touch(1, 300, 300 + 64));
  assert.equal(s.throttle, -1);
  assert.equal(s.end(1), true);
  assert.deepEqual([s.steer, s.throttle, s.active], [0, 0, false]);
});

test("knob is clamped to the ring", () => {
  const s = new TouchStick();
  s.begin(touch(1, 300, 300), W, H);
  s.move(touch(1, 300 + 300, 300));
  assert.ok(Math.abs(s.knob().x - s.radius) < 1e-9);
});

test("region, pointer type and palm filters", () => {
  assert.equal(inStickRegion(0.34 * H, H), false);
  assert.equal(inStickRegion(0.36 * H, H), true);
  const s = new TouchStick();
  assert.equal(s.begin(touch(1, 300, 20), W, H), false); // top edge grip
  assert.equal(s.begin(touch(1, 300, 300, { pointerType: "mouse" }), W, H), false);
  assert.equal(s.begin(touch(1, 300, 300, { width: 120, height: 120 }), W, H), false); // palm
  assert.equal(s.active, false);
});

test("second finger does not disturb the stick", () => {
  const s = new TouchStick();
  s.begin(touch(1, 300, 300), W, H);
  s.move(touch(1, 364, 300));
  assert.equal(s.begin(touch(2, 600, 300), W, H), false);
  assert.equal(s.move(touch(2, 700, 100)), false);
  assert.equal(s.end(2), false);
  assert.equal(s.steer, 1);
});

test("a pressed key overrides the touch value", () => {
  assert.equal(mergeAxis(-1, 0.7), -1);
  assert.equal(mergeAxis(0, 0.7), 0.7);
});

import { readFileSync } from "node:fs";

test("hamburger sits bottom-left with safe-area insets and its menu opens upward from it", () => {
  const css = readFileSync(new URL("style.css", import.meta.url), "utf8");
  const rule = name => css.match(new RegExp(`^\\.${name} \\{[^}]*\\}`, "m"))[0];
  const burger = rule("touch-burger"), menu = rule("touch-menu");
  assert.match(burger, /bottom: calc\(10px \+ env\(safe-area-inset-bottom\)\)/);
  assert.match(burger, /left: calc\(10px \+ env\(safe-area-inset-left\)\)/);
  assert.doesNotMatch(burger, /\btop:/);
  assert.match(menu, /bottom: calc\(62px \+ env\(safe-area-inset-bottom\)\)/);
  assert.doesNotMatch(menu, /\btop:/);
});
