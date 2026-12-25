// Career-screen control logic. Run: node --test web/*.test.mjs
import assert from "node:assert/strict";
import test from "node:test";
import {
  listboxLayout, scrollRange, clampFirst, visibleRows, rowAt, listboxBar, barHit, firstForThumb,
  firstForTrackClick, sliderKnobX, sliderIndexAt, makeRepeater, panelOffset, offsetPoint,
} from "./fe-listbox.js";

const rows = n => Array.from({ length: n }, (_, i) => ({ h: i === 0 ? 27 : 14, kind: "item", text: `r${i}` }));

test("list box height clamps to selectionboxmaxheight, bar when total >= max", () => {
  const small = listboxLayout(rows(3), 129, 438); // 27+14+14 = 55
  assert.deepEqual(small, { total: 55, visibleH: 55, hasBar: false, rowW: 438 });
  const big = listboxLayout(rows(20), 129, 438);
  assert.equal(big.visibleH, 129);
  assert.equal(big.hasBar, true);
  assert.equal(big.rowW, 422);
  assert.equal(listboxLayout(rows(0), 98, 438).hasBar, false);
  assert.equal(listboxLayout([{ h: 14 }, { h: 14 }], 28, 100).hasBar, true); // >=
});

test("scroll range and visible rows", () => {
  const r = rows(20);
  const L = listboxLayout(r, 129, 438);
  const range = scrollRange(r, L.visibleH, L.hasBar);
  // bottom rows of 14 px: 10 rows = 140 >= 129 -> k = 10, slider count 12
  assert.deepEqual(range, { maxFirst: 10, sliderCount: 12 });
  assert.equal(clampFirst(99, range), 10);
  assert.equal(clampFirst(-3, range), 0);
  const v = visibleRows(r, 0, 129);
  assert.deepEqual(v.slice(0, 3), [{ index: 0, y: 0 }, { index: 1, y: 27 }, { index: 2, y: 41 }]);
  assert.equal(v.length, 9); // 27 + 8*14 = 139 > 129 starts the 9th at 27+7*14=125 < 129
  assert.equal(scrollRange(r, 0, false).sliderCount, 0);
});

test("row under a y offset", () => {
  const r = rows(20);
  assert.equal(rowAt(r, 0, 129, 5), 0);
  assert.equal(rowAt(r, 0, 129, 27), 1);
  assert.equal(rowAt(r, 0, 129, 40), 1);
  assert.equal(rowAt(r, 0, 129, 41), 2);
  assert.equal(rowAt(r, 3, 129, 0), 3);
  assert.equal(rowAt(r, 0, 129, 129), -1);
  assert.equal(rowAt(r, 0, 129, -1), -1);
  assert.equal(rowAt(rows(2), 0, 41, 40), 1);
});

test("scrollbar geometry and hit parts", () => {
  const bar = listboxBar(524, 132, 129, 12, 0);
  assert.deepEqual(bar.up, { x: 524, y: 132, w: 16, h: 13 });
  assert.deepEqual(bar.down, { x: 524, y: 248, w: 16, h: 13 });
  assert.equal(bar.thumb.h, 129 - 26 - 12); // 91
  assert.equal(bar.thumb.x, 525);
  assert.equal(bar.thumb.w, 14);
  assert.equal(bar.thumb.y, 145);
  assert.equal(listboxBar(524, 132, 129, 12, 12).thumb.y, 145 + 12);
  assert.equal(listboxBar(0, 0, 40, 30, 0).thumb.h, 16);
  assert.equal(barHit(bar, 530, 133), "up");
  assert.equal(barHit(bar, 530, 255), "down");
  assert.equal(barHit(bar, 530, 150), "thumb");
  assert.equal(barHit(bar, 530, 240), "track");
  assert.equal(barHit(bar, 500, 150), null);
});

test("thumb drag and track click map to rows", () => {
  const r = rows(20);
  const range = scrollRange(r, 129, true);
  const bar = listboxBar(0, 0, 129, range.sliderCount, 0);
  assert.equal(firstForThumb(bar, range, 13 + 5, 5), 0);
  assert.equal(firstForThumb(bar, range, 1000, 5), range.maxFirst);
  const mid = firstForThumb(bar, range, 13 + bar.room / 2 + 5, 5);
  assert.ok(mid > 0 && mid < range.maxFirst);
  assert.equal(firstForTrackClick(bar, range, 5), 0);
  assert.equal(firstForTrackClick(bar, range, 128), range.maxFirst);
});

test("slider value mapping", () => {
  assert.equal(sliderKnobX(0, 11, 90, 6), 0);
  assert.equal(sliderKnobX(10, 11, 90, 6), 84);
  assert.equal(sliderKnobX(5, 11, 90, 6), 42);
  assert.equal(sliderKnobX(3, 1, 90, 6), 0);
  assert.equal(sliderIndexAt(-20, 11, 90, 6), 0);
  assert.equal(sliderIndexAt(500, 11, 90, 6), 10);
  assert.equal(sliderIndexAt(45, 11, 90, 6), 5);
  for (let i = 0; i < 11; i++) assert.equal(sliderIndexAt(sliderKnobX(i, 11, 90, 6) + 3, 11, 90, 6), i);
});

test("button repeat: step at once, then every 150 ms until released", () => {
  const timers = [];
  let steps = 0;
  const rep = makeRepeater(() => steps++, { set: (fn, ms) => { timers.push({ fn, ms }); return timers.length; }, clear: () => { timers.cancelled = true; } });
  rep.start();
  assert.equal(steps, 1);
  assert.equal(timers.at(-1).ms, 150);
  timers.at(-1).fn();
  timers.at(-1).fn();
  assert.equal(steps, 3);
  rep.stop();
  assert.equal(rep.active, false);
  timers.at(-1).fn(); // late timer after release does nothing
  assert.equal(steps, 3);
});

test("panel offset", () => {
  assert.deepEqual(panelOffset({ pos: "379,160" }), [379, 160]);
  assert.deepEqual(panelOffset({}), [0, 0]);
  assert.deepEqual(offsetPoint([379, 160], 400, 170), [21, 10]);
  assert.deepEqual(offsetPoint(undefined, 4, 5), [4, 5]);
});
