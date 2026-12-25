// Original race HUD logic (no DOM). Run: node --test web/*.test.mjs
// Uses NFS5_GAME_DIR or the repository's local/game installation.
import assert from "node:assert/strict";
import test from "node:test";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import {
  anchorBox, parseHudFiles, selectConfig, carGauges, speedoUnits, tachUnits, needleAngle,
  needleQuad, dialCentre, SLOT, formatTicks, gearText, accentColor, mapZoom, markerScale, mapView,
  parseCourseMap, mapTransform, damageColor, DAMAGE_UNDAMAGED, DAMAGE_RAMP, damageLevel, damageDraws,
  mirrorY, DAMAGE_PARTS, gaugePacks, countdownState, countdownDraws, wedgePoints, hudElementsVisible,
  DISPLAY_OPTIONS, OPTION_NAMES, configOptions, hudKey, HUD_KEYS, translucencyAlpha, hudPreviewDraws,
  digitalSpeedText, digitalRpmText, textDamageValues, textDamagePercent, textDamageRowY, textDamageBars,
  wrongWayBlink, wrongWayLines, mirrorFrameQuads, tachFactor,
} from "./race-hud-core.js";
import { HudOptions } from "./hud-options.js";

const gameDir = process.env.NFS5_GAME_DIR
  ?? fileURLToPath(new URL("../../../local/game/", import.meta.url));
const hasGame = existsSync(join(gameDir, "FEData/Data/nfs5-1.hud"));
const read = p => new Uint8Array(readFileSync(join(gameDir, p)));

test("quadrant anchoring of 640x480 positions (VA 0x41e480)", () => {
  assert.deepEqual(anchorBox(392, 352, 128, 128, 640, 480), [392, 352]);
  assert.deepEqual(anchorBox(392, 352, 128, 128, 800, 600), [552, 472]); // right, bottom
  assert.deepEqual(anchorBox(502, 1, 138, 15, 800, 600), [662, 1]); // right, top
  assert.deepEqual(anchorBox(0, 358, 120, 120, 800, 600), [0, 478]); // left, bottom
  assert.deepEqual(anchorBox(185, 0, 240, 84, 800, 600), [280, 0]); // across x = 320: centred
  assert.deepEqual(anchorBox(512, 307, 128, 128, 640, 480), [512, 307]);
  assert.deepEqual(anchorBox(600, 400, 128, 128, 640, 480), [512, 352]); // kept on screen
});

test("needle table: start angle at the last unit, clockwise with the value (VA 0x4212a0)", () => {
  const g = { total: 300, start: -40, perUnit: 0.91 };
  const deg = a => a / (3.14 / 180);
  assert.ok(Math.abs(deg(needleAngle(299, g)) - -40) < 1e-9);
  assert.ok(Math.abs(deg(needleAngle(0, g)) - (-40 + 299 * 0.91)) < 1e-9);
  assert.equal(needleAngle(500, g), needleAngle(299, g)); // clamped to total - 1
  // Pointing straight up around 156 km/h on the 300 km/h face (race-hud-chase.png).
  assert.ok(Math.abs(deg(needleAngle(156, g)) - 90.13) < 0.01);
  const q = needleQuad(100, 100, Math.PI / 2, [5, 74], 18);
  // Up: tip 56 px above the centre, back 18 px below, 3 px either side.
  assert.ok(Math.abs(q[0][1] - 44) < 0.01 && Math.abs(q[3][1] - 118) < 0.01);
  assert.ok(q[0][0] < 100 && q[1][0] > 100);
  assert.deepEqual(dialCentre({ x: 392, y: 352, w: 128, h: 128 }), [456, 416]);
});

test("dial values (VA 0x42e840, 0x42f660)", () => {
  assert.equal(speedoUnits(10), 35); // 10 · 3.5999999 = 35.999999, truncated (recorded)
  assert.equal(speedoUnits(27.8), 100);
  assert.equal(speedoUnits(27.8, 1), 62);
  assert.equal(tachUnits(0, 6500), 75); // idle floor 750 rpm
  assert.equal(tachUnits(6500, 6500), 649); // 6500 · f32(5750/6500) + 750 = 6499.9998 (recorded)
  assert.equal(tachUnits(3000, 6000), 337);
  assert.deepEqual(gaugePacks(false, 0), { speedFace: "speedK", speedNeedle: "needle2", tachFace: "tach", tachNeedle: "needle", backing: "circletach" });
  assert.equal(gaugePacks(true, 1).speedFace, "speedMN");
});

test("texts: gear, 64 Hz time, accent colours", () => {
  assert.equal(gearText(0), "R");
  assert.equal(gearText(1), "N");
  assert.equal(gearText(5), "4");
  assert.equal(formatTicks(64 * 157 + 43), "02:37.67");
  assert.equal(formatTicks(64 * 3600), "59:59.99");
  assert.equal(formatTicks(-64 * 2, true), "-00:02.00");
  assert.equal(accentColor(0), 0xccfab400);
  assert.equal(accentColor(2), 0xcc1ee605);
  assert.equal(damageColor(0), DAMAGE_UNDAMAGED);
  assert.equal(damageColor(1), DAMAGE_UNDAMAGED); // zone values are 0..100: below 10 is level 0
  assert.equal(damageColor(9.9), DAMAGE_UNDAMAGED);
  assert.equal(damageColor(10), 0xaa058228);
  assert.equal(damageColor(35), DAMAGE_RAMP[2]);
  assert.equal(damageColor(100), 0xaadc1905);
});

test("map zoom, markers, outline and view (VA 0x41e9c0, 0x433110, 0x432230, 0x433440)", () => {
  assert.deepEqual(mapZoom(1, 0), { z: 185, whole: false });
  assert.deepEqual(mapZoom(1, 4), { z: 600, whole: true });
  assert.ok(Math.abs(mapZoom(3, 4).z - 20) < 1e-9);
  assert.equal(markerScale(1, false), 20);
  assert.equal(markerScale(1, true), 60);
  assert.equal(markerScale(3, false), 1);
  // Course map: header (centre, extent, circuit flag) then segments; empty input is empty.
  const cm = parseCourseMap([5, -6, 700, 1, 0, 0, 10, 0, 10, 0, 10, 10]);
  assert.deepEqual(cm.bbox, { cx: 5, cz: -6, ext: 700 });
  assert.equal(cm.closed, true);
  assert.deepEqual(cm.segs, [0, 0, 10, 0, 10, 0, 10, 10]);
  assert.deepEqual(parseCourseMap([]), { segs: [], bbox: null, closed: false });
  // Heading up = +z: a point ahead of the centre is above the box centre.
  const t = mapTransform({ x: 0, y: 0, w: 120, h: 120 }, 0, 0, 60, 0);
  assert.deepEqual(t(0, 30), [60, 30]);
  const r = mapTransform({ x: 0, y: 0, w: 120, h: 120 }, 0, 0, 60, Math.PI / 2);
  const [x, y] = r(30, 0); // heading +x is up
  assert.ok(Math.abs(x - 60) < 1e-9 && Math.abs(y - 30) < 1e-9);
});

test("shipped configs: Config 1 at 800x600 places the gauges of race-hud-chase.png", { skip: !hasGame }, () => {
  const records = parseHudFiles(read("FEData/Data/nfs5-1.hud"), read("FEData/Data/nfs5-2.hud"));
  assert.deepEqual(records.map(r => r.name), ["Config 1", "Config 2", "Config 3", "Config 4", "Config 2"]);
  const c640 = selectConfig(records, 0, 640, 480);
  assert.equal(c640.matched, true);
  assert.deepEqual(c640.slots[SLOT.SPEEDO], { x: 392, y: 352, w: 128, h: 128 });
  assert.equal(c640.options.speedometer, 2);
  assert.equal(c640.options.tachometer, 2);
  assert.equal(c640.options.map, 1);
  assert.equal(c640.translucency, 0x80);
  assert.deepEqual(c640.fonts, ["UniversC12b.ffn", "unviers9b.ffn", "unviers9bi.ffn"]);
  const c800 = selectConfig(records, 0, 800, 600);
  assert.equal(c800.matched, false);
  // Reference (800x600 scaled to 640x480): speedometer centre (493, 429), tach (589, 393).
  const [sx, sy] = dialCentre(c800.slots[SLOT.SPEEDO]);
  const [tx, ty] = dialCentre(c800.slots[SLOT.TACH]);
  assert.ok(Math.abs(sx * 0.8 - 493) <= 2 && Math.abs(sy * 0.8 - 429) <= 2, `${sx},${sy}`);
  assert.ok(Math.abs(tx * 0.8 - 589) <= 2 && Math.abs(ty * 0.8 - 393) <= 2, `${tx},${ty}`);
  // Config 2 has its own 1600x1200 record.
  assert.equal(selectConfig(records, 1, 1600, 1200).matched, true);
});

test("car gauge settings from nfs5.car (VA 0x4eb710)", { skip: !hasGame }, () => {
  const car = read("FEData/Data/nfs5.car");
  const rec = i => car.subarray(i * 0x670, (i + 1) * 0x670);
  const a356 = carGauges(rec(8));
  assert.deepEqual(a356.speedo, { style: 0, total: 200, start: -45, perUnit: 1.35 });
  assert.deepEqual(a356.tach, { style: 1, total: 600, start: -48, perUnit: 0.5 });
  assert.equal(a356.needleStyle, 0);
  assert.equal(a356.needlePivot, 18);
  const t930 = carGauges(rec(43));
  assert.equal(t930.speedo.style, 4);
  assert.equal(t930.speedo.total, 300);
  assert.equal(carGauges(rec(43), 1).speedo.total, 200);
});

test("damage silhouette: mirrored lower half and zone mapping (VA 0x4229d0, 0x422470, 0x423c70)", () => {
  assert.equal(damageLevel(0), 0);
  assert.equal(damageLevel(30), 3);
  assert.equal(damageLevel(100), 10);
  // Offsets stored by the ctor: (27 - y) * 2 - h = 37, 43, 32 [VA 0x421e00]; y' = y + offset - 1 [VA 0x423c70].
  assert.deepEqual([0, 2, 3].map(i => mirrorY(DAMAGE_PARTS[i])), [38, 43, 35]);
  const draws = damageDraws();
  // Every zone 0..8 is shown exactly once; parts 0, 2, 3 have a flipped second copy.
  const zones = draws.filter(d => d.zone >= 0).map(d => d.zone).sort((a, b) => a - b);
  assert.deepEqual(zones, [0, 1, 2, 3, 4, 5, 6, 7, 8]);
  assert.equal(draws.filter(d => d.flip && d.zone >= 0).length, 3);
  // Lower half: the mirrored outline and parts reach below the axis y = 27.
  assert.ok(draws.filter(d => d.flip).every(d => d.y + (d.h ?? 27) > 27));
  assert.ok(Math.max(...draws.map(d => d.y + (d.h ?? 27))) >= 50);
});

test("HUD elements hidden during the start (g_SchedStep <= 0x1c0, VA 0x425a29)", () => {
  assert.equal(hudElementsVisible(1), false);
  assert.equal(hudElementsVisible(2), true);
  assert.equal(hudElementsVisible(0), true);
});

test("countdown H321Go: stages, sweep tick and window (VA 0x4184f0)", () => {
  assert.equal(countdownState(0xff), null);
  assert.equal(countdownState(0x1c1), null);
  assert.deepEqual(countdownState(0x100), { stage: 0, n: 0, k: 0 });
  assert.equal(countdownState(0x13f).stage, 0);
  assert.equal(countdownState(0x140).stage, 1);
  assert.equal(countdownState(0x180).stage, 2);
  assert.equal(countdownState(0x1c0).stage, 2);
  assert.equal(countdownState(0x100 + 3).k, 0); // (15n + 15) / 64 truncated
  assert.equal(countdownState(0x100 + 4).k, 1);
  assert.equal(countdownState(0x100 + 63).k, 15);
});

test("countdown draws: zoom 8x..1x, previous digit, wedge fan", () => {
  const sizes = (pack, frame) => ({ "321go:1": [45, 58], "321go:0": [44, 57], "321go2:0": [41, 55] }[`${pack}:${frame}`] ?? [45, 58]);
  const sprites = d => d.filter(x => x.kind === "sprite");
  // "3" stage, k = 5: 8x the 45x58 art, 25 % white, centred on 640x480.
  const d = countdownDraws(0x100 + 21, 640, 480, sizes); // n = 21 -> k = 5
  const z = sprites(d).find(x => x.art[0] === "321go" && x.art[1] === 1);
  assert.deepEqual([z.w, z.h, z.color], [360, 464, 0x3fffffff]);
  assert.equal(z.x + z.w / 2, 320);
  assert.equal(z.y + z.h / 2, 240);
  // the wedge covers k + 1 of the 16 triangles
  assert.equal(d.at(-1).tris.length, 6);
  // "2" stage, first ticks: previous "3" solid stays at 1:1, no zoom yet
  const e = countdownDraws(0x140, 640, 480, sizes);
  const solids = sprites(e).filter(x => x.art[0] === "321go" && x.art[1] === 1);
  assert.deepEqual([solids.length, solids[0].w, solids[0].color], [1, 45, 0x80ffffff]);
  assert.equal(sprites(e).some(x => x.art[0] === "321go" && x.art[1] === 0), false);
  // last tick of "1": full circle of triangles, zoom 1x at 75 % -> 50 %
  const f = countdownDraws(0x1bf, 640, 480, sizes);
  assert.equal(f.at(-1).tris.length, 16);
  assert.equal(sprites(f).find(x => x.art[0] === "321go2" && x.art[1] === 0).color, 0x80ffffff);
  const pts = wedgePoints(640, 480);
  assert.deepEqual([pts[0], pts[4], pts[8], pts[12]], [[320, 0], [640, 240], [320, 480], [0, 240]]);
});

test("HUD car colours are the cars' paint, with a palette for cars without one (VA 0x42b000, 0x433110)", async () => {
  const { carHudColour, FALLBACK_CAR_COLOURS } = await import("./race-hud-core.js");
  const colours = [0x112233, 0xaabbcc];
  assert.equal(carHudColour(colours, 0), 0x112233);
  assert.equal(carHudColour(colours, 1), 0xaabbcc);
  assert.equal(carHudColour(colours, 2), FALLBACK_CAR_COLOURS[2]);
  assert.equal(carHudColour(null, 9), FALLBACK_CAR_COLOURS[1]);
  assert.equal(carHudColour([0xff112233], 0), 0x112233); // alpha is dropped
});

test("display options: accessor lists in value order (VA 0x4e4f70, lists 0x5b6c48..)", () => {
  const by = Object.fromEntries(DISPLAY_OPTIONS.map(e => [e.accessor, e]));
  assert.deepEqual(by["Display.ScreenLayout"].strings, [1824, 1825, 1826, 1827]);
  assert.deepEqual(by["Display.Damage"].strings, [1500, 1805, 1806, 1807]); // off, car icon, bar graph, percentages
  assert.deepEqual(by["Display.Map"].strings, [1500, 1808, 1809, 1830]); // off, rotating, static, radar
  assert.deepEqual(by["Display.Translucency"].strings, [1501, 1500]); // value 0 = "on"
  for (const e of DISPLAY_OPTIONS) if (e.option) assert.ok(OPTION_NAMES.includes(e.option), e.option);
  assert.equal(translucencyAlpha(0), 0x80);
  assert.equal(translucencyAlpha(1), 0);
});

test("in-race HUD keys (VA 0x4273b0, 0x427550, 0x427360, 0x426740, 0x427600, 0x427630, 0x4275d0)", () => {
  assert.equal(HUD_KEYS.F5, "toggleHud");
  assert.equal(HUD_KEYS.Digit1, undefined); // I_CYCLEHUD: predicate 0x427ac0 is always false
  const s0 = { shown: true, map: 1, mapScale: 0, rearViewMirror: 1, savedMap: null, alpha: 0x80 };
  let s = hudKey(s0, "cycleMap");
  assert.equal(s.map, 3);
  s = hudKey(s, "cycleMap");
  assert.equal(s.map, 2);
  s = hudKey(s, "cycleMap");
  assert.equal(s.map, 1);
  assert.equal(hudKey(s0, "zoomIn").mapScale, 2); // 0 -> 2
  assert.equal(hudKey({ ...s0, mapScale: 4 }, "zoomIn").mapScale, 4);
  assert.equal(hudKey({ ...s0, mapScale: 2 }, "zoomOut").mapScale, 1);
  assert.equal(hudKey({ ...s0, mapScale: 1 }, "zoomOut").mapScale, 1);
  const off = hudKey({ ...s0, map: 3 }, "toggleMap");
  assert.equal(off.map, 0);
  assert.equal(hudKey(off, "toggleMap").map, 3); // restored
  assert.equal(hudKey({ ...s0, map: 0 }, "toggleMap").map, 1); // nothing saved -> rotating
  assert.equal(hudKey(s0, "toggleMirror").rearViewMirror, 0);
  assert.equal(hudKey({ ...s0, rearViewMirror: 0, shown: false }, "toggleMirror").rearViewMirror, 0);
  assert.equal(hudKey(s0, "translucency").alpha, 0);
  const hidden = hudKey(s0, "toggleHud");
  assert.deepEqual([hidden.shown, hidden.map, hidden.rearViewMirror], [false, 0, 0]);
  const back = hudKey(hidden, "toggleHud");
  assert.deepEqual([back.shown, back.map, back.rearViewMirror], [true, 1, 1]);
});

test("shipped configs 1-4: what each draws (data nfs5-2.hud)", { skip: !hasGame }, () => {
  const records = parseHudFiles(read("FEData/Data/nfs5-1.hud"), read("FEData/Data/nfs5-2.hud"));
  const pick = i => { const o = configOptions(records, i); return [o.speedometer, o.tachometer, o.damageDisplay, o.map, o.opponentList, o.rearViewMirror, o.gear, o.translucency]; };
  assert.deepEqual(pick(0), [2, 2, 1, 1, 1, 1, 1, 0]); // dials, car icon, rotating map, list, mirror
  assert.deepEqual(pick(1), [2, 2, 3, 3, 1, 1, 1, 0]); // percentages, radar
  assert.deepEqual(pick(2), [2, 2, 2, 1, 2, 0, 1, 1]); // bar graph, time gaps, no mirror, no boxes
  assert.deepEqual(pick(3), [1, 1, 0, 1, 0, 0, 0, 1]); // digital speed and rpm only
  const c3 = selectConfig(records, 3, 640, 480);
  assert.equal(c3.translucency, 0);
  const edited = selectConfig(records, 0, 640, 480, { damageDisplay: 3, translucency: 1 });
  assert.equal(edited.options.damageDisplay, 3);
  assert.equal(edited.translucency, 0);
  // Preview (0x4cb970): road picture, then the elements of Config 1 at 640x480.
  const p = hudPreviewDraws(selectConfig(records, 0, 640, 480), 640, 480, () => [10, 10]);
  assert.deepEqual(p.map(d => d.shape), [0, 3, 4, 6, 7, 10, 11, 14, 13]);
  const mirror = p.find(d => d.shape === 7);
  assert.ok(Math.abs(mirror.x - 185 / 640 * 240) < 0.5 && mirror.y === 0);
});

test("HudOptions: per-config edits and layout persist", () => {
  const mem = new Map();
  const storage = { getItem: k => mem.get(k) ?? null, setItem: (k, v) => mem.set(k, v) };
  const opts = new HudOptions(storage);
  const str = id => `s${id}`;
  const layout = opts.accessor("Display.ScreenLayout", str);
  assert.equal(layout.text(), "s1824");
  layout.select(2);
  opts.accessor("Display.Gear", str).select(0);
  assert.deepEqual(opts.overrides(2), { gear: 0 });
  assert.equal(opts.overrides(0), null);
  const again = new HudOptions(storage);
  assert.equal(again.layout, 2);
  assert.deepEqual(again.overrides(2), { gear: 0 });
  assert.equal(again.accessor("Display.Nope", str), null);
});

test("digital speed and rpm (VA 0x42e570, 0x42f740)", () => {
  assert.equal(digitalSpeedText(0.5), "000");
  assert.equal(digitalSpeedText(1.5), "005");
  assert.equal(digitalSpeedText(10), "035");
  assert.equal(digitalSpeedText(50), "179"); // 179.999995 (recorded, replay-hud-gauges.py)
  assert.equal(digitalSpeedText(50, 1), "111");
  assert.equal(digitalRpmText(0.4), "0000");
  assert.equal(digitalRpmText(7), "0007");
  assert.equal(digitalRpmText(850.9), "0850");
  assert.equal(digitalRpmText(6500), "6500");
});

test("text damage rows (VA 0x430150, 0x4938a0, 0x493960, 0x493c90, 0x493bc0)", () => {
  const zones = [10, 30, 50, 0, 0, 0, 0, 0, 30];
  // drivetrain = zone 1 (no parts), steering (z0 + z2) / 2, body sum / 12, handling 0 (no parts)
  assert.deepEqual(textDamageValues(zones), [30, 30, 10, 0]);
  assert.equal(textDamagePercent(0), "0%");
  assert.equal(textDamagePercent(42), "42%");
  const box = { x: 0, y: 0, w: 124, h: 100 };
  assert.deepEqual([0, 1, 2, 3, 4].map(i => textDamageRowY(box, i)), [0, 20, 40, 60, 80]);
  const bars = textDamageBars(box, 1, 25, 5, 10, 3, 0xffd70a0f, 0xc8a58c0a);
  assert.deepEqual(bars, [
    { x: 5, y: 34, w: 28, h: 3, color: 0xffd70a0f },
    { x: 33, y: 34, w: 86, h: 3, color: 0xc8a58c0a },
  ]);
  assert.equal(textDamageBars(box, 0, 100, 5, 10, 3, 1, 2).length, 1);
});

test("wrong way: blink and corner brackets (VA 0x436f70, 0x437360)", () => {
  let b = wrongWayBlink(null, 1000); // first update after the start: the long gap hides it
  assert.equal(b.visible, false);
  b = wrongWayBlink(b, 1032);
  assert.equal(b.visible, false); // 32 steps: not more than 0x20 yet
  b = wrongWayBlink(b, 1033);
  assert.equal(b.visible, true);
  b = wrongWayBlink(b, 1033 + 64);
  assert.equal(b.visible, true);
  b = wrongWayBlink(b, 1033 + 65);
  assert.equal(b.visible, false);
  const g = wrongWayLines(640, 480, 100, 12);
  assert.deepEqual([g.textX, g.textY], [270, 240]);
  assert.deepEqual(g.lines[0], [265, 235, 270, 235]);
  assert.deepEqual(g.lines[7], [375, 257, 375, 252]);
});

test("race-hud.js and hud-options.js load as modules", async () => {
  const m = await import("./race-hud.js");
  assert.equal(typeof m.RaceHud, "function");
});

test("rear-view mirror slot and bevel frame (VA 0x42c510, 0x435a20)", { skip: !hasGame }, () => {
  const records = parseHudFiles(read("FEData/Data/nfs5-1.hud"), read("FEData/Data/nfs5-2.hud"));
  // Config 1 at 800x600: 240x84 centred at the top (race-hud-chase.png: x 280..520 at 800 px).
  assert.deepEqual(selectConfig(records, 0, 800, 600).slots[10], { x: 280, y: 0, w: 240, h: 84 });
  const q = mirrorFrameQuads(280, 0, 240, 84, 4);
  assert.deepEqual(q.map(x => x.side), ["top", "right", "bottom", "left"]);
  assert.deepEqual(q[0].pts, [[276, -4], [524, -4], [520, 0], [280, 0]]);
  assert.equal(q[0].outer, 0x05ffffff);
  assert.equal(q[1].outer, 0x4c000000);
});

// Recorded gauge values: nfs5.exe 0x42e840 / 0x42e570 (speedometer needle and digital text),
// 0x42f501..0x42f532 + 0x42f660 / 0x42f740 (tachometer factor, needle, digital text) executed in
// Unicorn on synthetic inputs (scripts/research/replay-hud-gauges.py). Bit for bit.
test("gauge values match the original recording (0x42e840, 0x42e570, 0x42f660, 0x42f740)", () => {
  const text = readFileSync(
    fileURLToPath(new URL("../crates/nfs-assets/tests/fixtures/hud-gauges.tsv", import.meta.url)),
    "utf8",
  );
  const f32bits = h => new Float32Array(new Uint32Array([parseInt(h, 16)]).buffer)[0];
  const counts = {};
  for (const line of text.split("\n")) {
    if (!line || line.startsWith("#") || line.startsWith("kind\t")) continue;
    const [kind, a, b, out] = line.split("\t");
    counts[kind] = (counts[kind] ?? 0) + 1;
    if (kind === "speedo") {
      const [needle, label, digits] = out.split("|");
      const s = f32bits(a), units = Number(b);
      assert.equal(speedoUnits(s, units), Number(needle), `needle ${s} units ${units}`);
      assert.equal(digitalSpeedText(s, units), digits, `text ${s} units ${units}`);
      assert.equal(Number(label), units ? 20 : 11);
    } else if (kind === "tach_k") {
      assert.equal(tachFactor(Number(a)), f32bits(out), `tach factor ${a}`);
    } else if (kind === "tach") {
      const [needle, label, digits] = out.split("|");
      const rpm = f32bits(a), redline = Number(b);
      assert.equal(tachUnits(rpm, redline), Number(needle), `tach ${rpm} redline ${redline}`);
      assert.equal(digitalRpmText(rpm), digits, `rpm text ${rpm}`);
      assert.equal(Number(label), 18144);
    }
  }
  assert.ok(counts.speedo > 1000 && counts.tach > 900 && counts.tach_k === 14, JSON.stringify(counts));
});

test("position list colour follows the grid slot, not the rank (list, map markers and paint share one index)", async () => {
  const { standingsRows, carHudColour } = await import("./race-hud-core.js");
  const colours = [0x111111, 0x222222, 0x333333];
  const json = JSON.stringify([
    { name: "B", slot: 2, rank: 1 }, { name: "P", slot: 0, rank: 2, player: true }, { name: "A", slot: 1, rank: 3 }]);
  const rows = standingsRows(json);
  assert.deepEqual(rows.map(r => carHudColour(colours, r.slot)), [0x333333, 0x111111, 0x222222]);
});

// Map modes [VA 0x433440, 0x433690, 0x433110]: MAP 3 (radar, Config 2's default) turns with the
// player's track node, draws no track outline and true-size markers; the earlier port drew it
// north up with the outline at 5 m half extent, so the car sat metres off a line that crossed the
// box at the road's world angle (user playtest 2026-12-26).
test("map view: rotating, static and radar modes", () => {
  const box = { x: 0, y: 0, w: 120, h: 120 };
  const deg = Math.PI / 180;
  const road = [Math.sin(60 * deg), Math.cos(60 * deg)]; // road heading 60 deg from +z towards +x
  const player = [100, 50, Math.sin(70 * deg), Math.cos(70 * deg)]; // 10 deg off the road
  const rot = mapView(1, 0, player, null, road);
  assert.ok(Math.abs(rot.up - 70 * deg) < 1e-9);
  assert.equal(rot.drawTrack, true);
  assert.equal(rot.k, 20);
  const stat = mapView(2, 0, player, null, road);
  assert.equal(stat.up, 0);
  assert.equal(stat.Z, 185);
  assert.equal(stat.drawTrack, true);
  const radar = mapView(3, 0, player, null, road);
  assert.equal(radar.Z, 5);
  assert.equal(radar.k, 1);
  assert.equal(radar.drawTrack, false); // Draw3D skips the outline when MAP == 3
  assert.ok(Math.abs(radar.up - 60 * deg) < 1e-9);
  // A point 3 m ahead along the road is straight above the centred player.
  const tf = mapTransform(box, radar.cx, radar.cz, radar.Z, radar.up, true);
  const [px, py] = tf(player[0], player[1]);
  const [ax, ay] = tf(player[0] + 3 * road[0], player[1] + 3 * road[1]);
  assert.ok(Math.abs(px - 60) < 1e-9 && Math.abs(py - 60) < 1e-9);
  assert.ok(Math.abs(ax - 60) < 1e-9);
  assert.ok(Math.abs(ay - (60 - 3 * 12)) < 1e-9); // 12 px per metre at Z = 5
  // No node graph: the radar stays north up.
  assert.equal(mapView(3, 0, player, null, null).up, 0);
  assert.equal(mapView(3, 0, player, null, []).up, 0);
  // Whole track (Z 600) uses the bounding box, north up; not in radar.
  const whole = mapView(1, 4, player, { cx: 5, cz: 6, ext: 1000 }, road);
  assert.deepEqual([whole.cx, whole.cz, whole.Z, whole.up, whole.k], [5, 6, 700, 0, 60]);
  assert.equal(mapView(3, 4, player, { cx: 5, cz: 6, ext: 1000 }, road).Z, 20);
});
