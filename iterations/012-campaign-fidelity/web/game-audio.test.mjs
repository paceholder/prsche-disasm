// Pure helpers of the original music and race speech (web/game-audio.js).
import assert from "node:assert/strict";
import test from "node:test";
import {
  FE_SOUND,
  announcerStep, countdownDigit, launchSoundId, launchWaitMs, holdFor, countdownStep, parseFeAudio, parseVivToc, RaceEvents, ScreenMusic,
  screenMusicPattern, START_SECS, VolumeRamp, MUSIC_TICK_ORIGINAL_MS, nextMusicDue,
} from "./game-audio.js";

test("viv table of contents", () => {
  const names = ["game13-Activator-Morphadron", "menu01-a"];
  const toc = [];
  names.forEach((n, i) => {
    toc.push(0, 0, 0, 100 + i, 0, 0, 0, 10 + i, ...[...n].map(c => c.charCodeAt(0)), 0);
  });
  const head = [..."BIGF"].map(c => c.charCodeAt(0)).concat([0, 0, 1, 0, 0, 0, 0, 2, 0, 0, 0, 0]);
  const e = parseVivToc(new Uint8Array([...head, ...toc]));
  assert.deepEqual(e, [
    { name: names[0], offset: 100, size: 10 },
    { name: names[1], offset: 101, size: 11 },
  ]);
  assert.throws(() => parseVivToc(new Uint8Array(4)));
});

test("fe.txt audio keys", () => {
  const fe = "musiclevel = 127\r\nspeechlevel = 100\r\nnumplaylistsongs = 11\r\nplaylist = 0,1,2,3,4,5,6,7,8,9,10\r\n";
  assert.deepEqual(parseFeAudio(fe), {
    musicLevel: 127, speechLevel: 100, playlist: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10], randomPlaylist: false,
  });
  assert.deepEqual(parseFeAudio("").playlist, []);
});

test("countdown steps and digits follow Sched_Step", () => {
  assert.equal(START_SECS, 7);
  assert.equal(countdownStep(7), 0);
  assert.equal(countdownStep(3), 0x100); // "3"
  assert.equal(countdownStep(0), 0x1c0); // "Go"
  assert.equal(countdownDigit(5), null);
  assert.equal(countdownDigit(2.5), "3");
  assert.equal(countdownDigit(0.2), "1");
});

test("screen music: change fades out, same pattern continues, NONE stops", () => {
  const calls = [];
  const d = { stop: ms => calls.push(["stop", ms]), play: (p, m) => calls.push(["play", p, m]) };
  const s = new ScreenMusic();
  assert.equal(screenMusicPattern({ musicfile: "" }), "menu*");
  s.update("menu*", d);
  s.update("menu*", d);
  assert.deepEqual(calls, [["stop", 1500], ["play", "menu*", 0]]);
  calls.length = 0;
  s.update("NONE", d);
  assert.deepEqual(calls, [["stop", 1500], ["stop", 150]]);
});

test("volume ramps are linear", () => {
  const r = new VolumeRamp();
  r.set(79, 0);
  r.fade(500, 0, 1);
  assert.equal(r.value(1), 79);
  assert.equal(r.value(1.25), 40);
  assert.equal(r.value(2), 0);
});

test("race events: start, laps, best lap, finish", () => {
  const ev = new RaceEvents();
  assert.equal(ev.update({ phase: 1, lap: 1, best: 0 }).start, true);
  assert.equal(ev.update({ phase: 2, lap: 1, best: 0 }).lap, null);
  assert.deepEqual(ev.update({ phase: 2, lap: 2, best: 60 }).lap, { lapsDone: 1, best: false });
  assert.deepEqual(ev.update({ phase: 2, lap: 3, best: 55 }).lap, { lapsDone: 2, best: true });
  assert.deepEqual(ev.update({ phase: 2, lap: 4, best: 55 }).lap, { lapsDone: 3, best: false });
  assert.equal(ev.update({ phase: 4, lap: 4, best: 55 }).finished, true);
  assert.equal(ev.update({ phase: 5, lap: 4, best: 55 }).finished, false);
});

test("Go (step 0x1c0) is delivered on the countdown to racing transition", () => {
  assert.equal(announcerStep(1, 0, 3), 0x100);
  assert.equal(announcerStep(1, 1, 0.01), 0x1bf);
  assert.equal(announcerStep(2, 1, 0), 0x1c0);
  assert.equal(announcerStep(2, 2, 0), null);
  assert.equal(announcerStep(0, 0, 0), null);
});

test("no countdown speech after the start: laps, pause and finish never ask for a step", () => {
  const ev = new RaceEvents();
  const asked = [];
  const frame = (phase, lap, remaining = 0) => {
    const before = ev.phase;
    const e = ev.update({ phase, lap, best: 0 });
    const step = announcerStep(phase, before, remaining);
    if (step !== null) asked.push(step);
    return e;
  };
  frame(1, 1, 7);
  frame(2, 1);
  asked.length = 0;
  for (let lap = 2; lap <= 4; lap++) {
    assert.equal(frame(2, lap).start, false);
    frame(3, lap); frame(2, lap); // pause and resume on the line
  }
  frame(4, 4); frame(5, 4);
  assert.deepEqual(asked, []);
});

import { AudioRecovery } from "./game-audio.js";

function fakeAudio({ resumeWorks = true } = {}) {
  const timers = [];
  const env = {
    visible: true, restarts: 0, recreates: 0, resumeWorks, ctx: null, timers,
    mk() {
      const c = { state: "suspended", onstatechange: null, resumes: 0 };
      c.resume = () => { c.resumes++; if (!env.resumeWorks) return Promise.reject(new Error("no")); c.set("running"); return Promise.resolve(); };
      c.set = s => { c.state = s; c.onstatechange?.(); };
      return c;
    },
  };
  env.ctx = env.mk();
  env.host = {
    ctx: () => env.ctx, visible: () => env.visible, restart: () => env.restarts++,
    recreate: () => { env.recreates++; env.ctx = env.mk(); },
    setTimer: fn => { timers.push(fn); return timers.length; }, clearTimer: id => { timers[id - 1] = null; },
  };
  return env;
}

test("audio recovery: interrupted context resumes on return and restarts the music once", () => {
  const e = fakeAudio();
  const r = new AudioRecovery(e.host);
  r.attach(e.ctx);
  e.ctx.set("running");
  e.visible = false;
  e.ctx.set("interrupted"); // hidden: pending, no resume attempt
  assert.equal(e.ctx.resumes, 0);
  assert.equal(e.restarts, 0);
  e.visible = true;
  r.returned();
  assert.equal(e.ctx.state, "running");
  assert.equal(e.restarts, 1);
  r.returned(); // already running: nothing more
  assert.equal(e.restarts, 1);
});

test("audio recovery: a failing resume waits for a gesture, then restarts", () => {
  const e = fakeAudio({ resumeWorks: false });
  const r = new AudioRecovery(e.host);
  r.attach(e.ctx);
  e.ctx.set("running");
  e.ctx.set("suspended");
  r.returned();
  assert.equal(e.ctx.state, "suspended");
  e.resumeWorks = true;
  r.gesture();
  assert.equal(e.ctx.state, "running");
  assert.equal(e.restarts, 1);
});

test("audio recovery: recreates the context when resume does not take within the timeout", async () => {
  const e = fakeAudio({ resumeWorks: false });
  const r = new AudioRecovery(e.host);
  r.attach(e.ctx);
  e.ctx.set("running");
  e.ctx.set("interrupted");
  r.returned();
  assert.equal(e.recreates, 0);
  e.timers.at(-1)(); // 2 s later
  assert.equal(e.recreates, 1);
  assert.notEqual(e.ctx.state, "running");
  e.resumeWorks = true;
  r.gesture();
  assert.equal(e.ctx.state, "running");
  assert.equal(e.restarts, 1);
});

test("audio recovery: first start (never ran) does not owe a restart", () => {
  const e = fakeAudio();
  const r = new AudioRecovery(e.host);
  r.attach(e.ctx);
  r.gesture();
  assert.equal(e.ctx.state, "running");
  assert.equal(e.restarts, 0);
});

test("RACE click plays fesfx id 0x14 + rand % 5", () => {
  assert.deepEqual([0, 1, 2, 3, 4, 5, 12].map(launchSoundId), [0x14, 0x15, 0x16, 0x17, 0x18, 0x14, 0x16]);
});

test("launch wait is the sample length at its playback rate (A323)", () => {
  assert.equal(launchWaitMs(22050, 22050, 0), 1000);
  assert.equal(launchWaitMs(22050, 22050, 1200), 500);
  assert.equal(launchWaitMs(0, 22050, 0), 0);
  assert.equal(launchWaitMs(100, 0, 0), 0);
});

test("holdFor resolves after the wait and at once for 0", async () => {
  const calls = [];
  await holdFor(750, (fn, ms) => { calls.push(ms); fn(); });
  assert.deepEqual(calls, [750]);
  await holdFor(0, () => assert.fail("no timer for 0"));
  await holdFor(undefined, () => assert.fail("no timer"));
});

test("career front-end sound ids follow docs/re/career-sounds.md", () => {
  assert.deepEqual({ ...FE_SOUND }, { SCREEN: 0, BACK: 1, BACK_EMPTY: 4, CLICK: 5, SOLD: 10, BOUGHT: 11 });
});

test("music tick period is 25 / 128 s without catch-up", () => {
  assert.equal(MUSIC_TICK_ORIGINAL_MS, 195.3125);
  assert.equal(nextMusicDue(1000), 1195.3125);
  assert.equal(nextMusicDue(5000.5, 100), 5100.5);
});

test("envelopeRamp maps the voice set-up envelope to a gain ramp", async () => {
  const { envelopeRamp, AUDIO_TICK_S } = await import("./game-audio.js");
  assert.equal(envelopeRamp([], AUDIO_TICK_S), null);
  assert.equal(envelopeRamp([0, 127, 127, 0x7fffffff, 127]), null);
  assert.deepEqual(envelopeRamp([0, 62, 0, 22, 127]), { start: 0, target: 1, seconds: 22 * AUDIO_TICK_S });
  assert.deepEqual(envelopeRamp([0, 62, 64, 0x7fffffff, 64]), { start: 64 / 127, target: 64 / 127, seconds: 0 });
});

test("streamFadeMs follows the ms / 10 tick count of 0x566ae0", async () => {
  const { streamFadeMs } = await import("./game-audio.js");
  assert.equal(streamFadeMs(5), 10);
  assert.equal(streamFadeMs(0), 10);
  assert.equal(streamFadeMs(15), 10);
  assert.equal(streamFadeMs(500), 500);
  assert.equal(streamFadeMs(-20), 10);
});
