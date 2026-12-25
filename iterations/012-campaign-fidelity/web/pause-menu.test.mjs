import test from "node:test";
import assert from "node:assert/strict";
import { PauseMenu, CODE, buttonYs, buttonX, windowRect } from "./pause-menu.js";

test("button rows for 640x480 follow the original formulas", () => {
  assert.deepEqual(buttonYs(480, 3), [194, 224, 254]);
  assert.deepEqual(buttonYs(480, 4), [179, 209, 239, 269]);
  assert.equal(buttonX(640), 249);
  assert.deepEqual(windowRect(640, 480), { x: 70, y: 77, w: 500, h: 325 });
});

test("pause menu rectangles", () => {
  const m = new PauseMenu(); m.open();
  assert.deepEqual(m.buttons().map(b => [b.x, b.y, b.w, b.h]),
    [[249, 194, 142, 19], [249, 224, 142, 19], [249, 254, 142, 19]]);
  assert.deepEqual(m.buttons().map(b => b.label), ["continue", "race again", "quit…"]);
  assert.equal(m.title(), "Pause Menu");
});

test("clicks return the original codes", () => {
  const m = new PauseMenu(); m.open();
  assert.equal(m.click(300, 200), CODE.CONTINUE);
  assert.equal(m.click(300, 230), CODE.RACE_AGAIN);
  assert.equal(m.click(10, 10), null);
});

test("quit opens the exit menu and cancel returns", () => {
  const m = new PauseMenu(); m.open();
  assert.equal(m.click(300, 260), CODE.QUIT);
  assert.equal(m.kind, "exit");
  assert.equal(m.title(), "exit");
  assert.deepEqual(m.buttons().map(b => b.label), ["exit to game menu", "cancel"]);
  assert.deepEqual(m.buttons().map(b => b.y), [209, 239]);
  assert.equal(m.click(300, 245), CODE.CANCEL);
  assert.equal(m.kind, "pause");
});

test("exit menu with view replay and exit to windows has the four original rows", () => {
  const m = new PauseMenu({ viewReplay: true, exitWindows: true }); m.open(); m.click(300, 260);
  assert.deepEqual(m.buttons().map(b => [b.code, b.y]), [[0x15, 179], [4, 209], [5, 239], [0x18, 269]]);
});

test("exit menu with view replay only compacts to three rows", () => {
  const m = new PauseMenu({ viewReplay: true }); m.open(); m.click(300, 260);
  assert.deepEqual(m.buttons().map(b => [b.code, b.y]), [[0x15, 194], [5, 224], [0x18, 254]]);
});

test("exit to windows is not reachable by keyboard by default", () => {
  const m = new PauseMenu(); m.open(); m.click(300, 260);
  m.key("ArrowDown");
  assert.equal(m.key("Enter"), CODE.EXIT_GAME_MENU);
});

test("keyboard: arrows, enter, escape", () => {
  const m = new PauseMenu(); m.open();
  assert.equal(m.key("Enter"), null);
  m.key("ArrowDown"); m.key("ArrowDown");
  assert.equal(m.hot, 1);
  assert.equal(m.key("Enter"), CODE.RACE_AGAIN);
  assert.equal(m.key("Escape"), CODE.CONTINUE);
  m.click(300, 260);
  assert.equal(m.key("Escape"), CODE.CANCEL);
  assert.equal(m.kind, "pause");
});

test("strings come from hud.loc ids", () => {
  const m = new PauseMenu({ strings: { "18128": "Pausemenü" } }); m.open();
  assert.equal(m.title(), "Pausemenü");
});

test("layout follows the view size", () => {
  const m = new PauseMenu(); m.open(); m.resize(1280, 720);
  assert.equal(m.buttons()[0].x, 640 - 71);
  assert.equal(m.buttons()[0].y, Math.trunc(360 - 45.6));
});

import { animStart, animStep, windowLayout, barSweep, buttonColors, menuScale, COL } from "./pause-menu.js";

test("original look: window animation 40,105,170,235,300 then full", () => {
  let a = animStart(); const hs = [a.h];
  while (a.state === 1) { a = animStep(a); hs.push(a.h); }
  assert.deepEqual(hs, [40, 105, 170, 235, 300, 325]);
  assert.equal(a.state, 3);
  let c = { state: 2, h: 325 }; const cs = [];
  while (c) { c = animStep(c); if (c) cs.push(c.h); }
  assert.deepEqual(cs, [260, 195, 130, 65]);
});

test("original look: window and bar layout at 640x480", () => {
  const L = windowLayout(325);
  assert.deepEqual([L.x0, L.y0], [70, 77]);
  assert.deepEqual(L.top, { x: 70, y: 77, w: 500, h: 22 });
  assert.deepEqual(L.bottom, { x: 70, y: 358, w: 500, h: 22 });
  assert.equal(L.bottomEdge, 380);
});

test("original look: bar sweep ping-pongs, bottom mirrors top", () => {
  let st = { flag: 0, prev: 0 };
  let s = barSweep(8, 70, 500, st);
  assert.equal(s.top, 70 + ((8 * 500) >> 5));
  assert.equal(s.bottom, 70 + 500 - ((8 * 500) >> 5));
  st = barSweep(31, 70, 500, s);
  st = barSweep(0.5, 70, 500, st); // wrap: offset drops, the flag flips
  assert.equal(st.flag, 1);
  assert.equal(st.top, 570);
});

test("original look: button colours and menu scale", () => {
  assert.deepEqual(buttonColors(false), { fill: 0xffbc0000, text: 0xffffffff });
  assert.deepEqual(buttonColors(true), { fill: 0xfffab400, text: 0xff000000 });
  assert.equal(COL.bodyTop, 0xb2fedd81);
  assert.equal(menuScale(1280, 800), 1);
  assert.equal(menuScale(320, 844), 0.5);
  assert.equal(menuScale(844, 240), 0.5);
});

test("original look: pointer is mapped into the centred menu", () => {
  const m = new PauseMenu(); m.original = true; m.open(); m.resize(1280, 720);
  const b = m.buttons()[0];
  assert.equal(b.x, 640 - 71);
  assert.equal(b.y, Math.trunc(360 - 45.6));
  assert.equal(m.click(b.x + 5, b.y + 5), CODE.CONTINUE);
  m.resize(320, 480); // phone: scale 0.5, logical 640x960
  const c = m.buttons()[0];
  assert.equal(m.click((c.x + 5) * 0.5, (c.y + 5) * 0.5), CODE.CONTINUE);
  assert.equal(m.click(5, 5), null);
  assert.equal(m.visible, true);
  m.close();
  assert.equal(m.isOpen, false);
  assert.equal(m.visible, true); // closing animation
});
