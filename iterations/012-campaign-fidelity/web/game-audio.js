// Original music and race speech: browser helpers around the wasm MusicDirector /
// RaceAnnouncer (docs/re/music.md, docs/re/audio.md "race speech" in the research workspace).
// Pure functions here are tested by game-audio.test.mjs; Web Audio glue is in main.js.

// Sched_Step 0x414ff0: the start lasts 0x1c0 steps at 64 Hz.
export const SCHED_HZ = 64;
export const START_SECS = 0x1c0 / SCHED_HZ;
// FEScreen_UpdateMusic 0x4d1bd0.
export const SCREEN_FADE_MS = 1500;
export const NONE_FADE_MS = 150;
// Approximation A51 (default): Music_Tick 0x4ad9c0 every 100 ms.
export const MUSIC_TICK_MS = 100;
// Original (experimental-original-port): TIMER_init(0x80) 0x4a5410 = 128 Hz, the sync task has
// period 25 (0x4ae010), so Music_Tick runs every 25/128 s = 195.3 ms (read from upstream's
// clock_worker / window_scheduler proofs, not recorded).
export const MUSIC_TICK_ORIGINAL_MS = (25 * 1000) / 128;
// 0x5366e0 has no catch-up: after a run the next due time is `now + period`.
export const nextMusicDue = (now, period = MUSIC_TICK_ORIGINAL_MS) => now + period;

// BIGF table of contents (big-endian: magic, size, count, header size; then offset, size, name\0).
export function parseVivToc(bytes) {
  const d = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  const dv = new DataView(d.buffer, d.byteOffset, d.byteLength);
  if (d.length < 16 || String.fromCharCode(d[0], d[1], d[2], d[3]) !== "BIGF") throw new Error("not a BIGF archive");
  const count = dv.getUint32(8);
  const entries = [];
  let p = 16;
  for (let i = 0; i < count; i++) {
    if (p + 8 > d.length) throw new Error("viv TOC truncated");
    const offset = dv.getUint32(p), size = dv.getUint32(p + 4);
    p += 8;
    let e = p;
    while (e < d.length && d[e] !== 0) e++;
    if (e >= d.length) throw new Error("viv TOC truncated");
    entries.push({ name: String.fromCharCode(...d.subarray(p, e)), offset, size });
    p = e + 1;
  }
  return entries;
}

// fe.txt audio keys (data fe.txt:50-57); randomplaylist is absent in the shipped file (0).
export function parseFeAudio(text) {
  const get = key => {
    const m = new RegExp(`^\\s*${key}\\s*=\\s*([^\\r\\n]*)`, "mi").exec(text || "");
    return m ? m[1].trim() : null;
  };
  const int = (key, def) => {
    const v = parseInt(get(key) ?? "", 10);
    return Number.isFinite(v) ? v : def;
  };
  const count = int("numplaylistsongs", 0);
  const list = (get("playlist") || "").split(",").map(s => parseInt(s, 10)).filter(Number.isFinite);
  return {
    musicLevel: Math.max(0, Math.min(127, int("musiclevel", 127))),
    speechLevel: Math.max(0, Math.min(127, int("speechlevel", 127))),
    playlist: list.slice(0, count),
    randomPlaylist: int("randomplaylist", 0) !== 0,
  };
}

// Scheduler step of the start from the browser countdown (remaining seconds).
export function countdownStep(remaining, startSecs = START_SECS) {
  return Math.floor((startSecs - remaining) * SCHED_HZ);
}

// Scheduler step for the announcer this frame, or null. The browser phase switches to racing in the
// frame where the clock reaches 0, so the last step (0x1c0, "Go") is only seen as phase 2 right
// after phase 1: it is delivered on that transition (the original asks at step 0x1c0, 0x414ff0).
export function announcerStep(phase, prevPhase, remaining, startSecs = START_SECS) {
  if (phase === 1) return countdownStep(remaining, startSecs);
  if (phase === 2 && prevPhase === 1) return Math.round(startSecs * SCHED_HZ);
  return null;
}

// HUD digit: only the last 3 s show "3", "2", "1", in step with the phrases.
export function countdownDigit(remaining) {
  if (remaining > 3.0) return null;
  if (remaining > 2.0) return "3";
  if (remaining > 1.0) return "2";
  return "1";
}

// Layout musicfile, empty = "menu*" (0x4d1bd0, string 0x5d9184).
export function screenMusicPattern(attrs) {
  const p = attrs && typeof attrs.musicfile === "string" ? attrs.musicfile.trim() : "";
  return p || "menu*";
}

// FEScreen_UpdateMusic 0x4d1bd0 against a director (play/stop like MusicDirector).
export class ScreenMusic {
  constructor() { this.pattern = null; }
  reset() { this.pattern = null; }
  update(pattern, director) {
    if (pattern !== this.pattern) {
      director.stop(SCREEN_FADE_MS);
      if (pattern !== "NONE") director.play(pattern, 0);
      this.pattern = pattern;
    }
    if (pattern === "NONE") director.stop(NONE_FADE_MS);
  }
}

// Stream volume 0..127 with linear ramps (AudioStream_Fade 0x566ae0; 1/100 s steps).
export class VolumeRamp {
  constructor() { this.from = 0; this.to = 0; this.t0 = 0; this.dur = 0; }
  set(v, t) { this.from = this.to = v; this.t0 = t; this.dur = 0; }
  fade(ms, v, t) { this.from = this.value(t); this.to = v; this.t0 = t; this.dur = Math.max(0, ms) / 1000; }
  value(t) {
    if (this.dur <= 0 || t >= this.t0 + this.dur) return this.to;
    const k = Math.max(0, (t - this.t0) / this.dur);
    return Math.round(this.from + (this.to - this.from) * k);
  }
}

// Race events for the announcer from the HUD state polled each frame.
export class RaceEvents {
  constructor() { this.reset(); }
  reset() { this.phase = 0; this.lap = 1; this.best = 0; }
  // Returns { start, lap: {lapsDone, best} | null, finished, pause, resume }.
  update({ phase, lap, best }) {
    const out = { start: false, lap: null, finished: false, pause: false, resume: false };
    if (phase === 1 && this.phase !== 1) {
      out.start = true;
      this.lap = lap;
      this.best = 0;
    }
    if (phase === 2 && lap > this.lap) {
      const lapsDone = lap - 1;
      const newBest = lapsDone >= 2 && best > 0 && (this.best === 0 || best < this.best);
      out.lap = { lapsDone, best: newBest };
    }
    if ((phase === 4 || phase === 5) && this.phase !== 4 && this.phase !== 5 && this.phase > 0) out.finished = true;
    if (phase === 3 && this.phase !== 3) out.pause = true;
    if (phase !== 3 && this.phase === 3) out.resume = true;
    if (phase === 2 || phase === 1) { this.lap = lap; this.best = best; }
    this.phase = phase;
    return out;
  }
}

// Audio recovery after the page was in the background (web plumbing, A321; the original has no
// such case). iOS leaves the AudioContext "suspended" or "interrupted"; resume() must be retried
// on the next gesture and, when it does not take within `timeoutMs` while the page is visible,
// the context is recreated. Whenever the context runs again after an interruption `restart()`
// replays the music stream (the queued sources are stale) and re-arms the engine/tyre voices.
// host: { ctx(), recreate(), restart(), visible(), setTimer(fn, ms), clearTimer(id) }.
export const AUDIO_RECREATE_MS = 2000;

export class AudioRecovery {
  constructor(host, timeoutMs = AUDIO_RECREATE_MS) {
    this.host = host;
    this.timeoutMs = timeoutMs;
    this.everRan = false;
    this.pending = false; // interrupted, restart owed once running again
    this.timer = null;
    this.attached = null;
    this.recreated = 0;
  }

  // Watch a context (call again after a recreate).
  attach(ctx) {
    if (!ctx || this.attached === ctx) return;
    this.attached = ctx;
    if (ctx.state === "running") this.everRan = true;
    ctx.onstatechange = () => this.stateChanged();
  }

  stateChanged() {
    const ctx = this.host.ctx();
    if (!ctx) return;
    if (ctx.state === "running") {
      this.clearTimer();
      this.everRan = true;
      if (this.pending) { this.pending = false; this.host.restart(); }
    } else if (this.everRan) {
      this.pending = true;
      if (this.host.visible()) this.tryResume();
    }
  }

  // visibilitychange (visible), pageshow, focus.
  returned() {
    const ctx = this.host.ctx();
    if (!ctx || !this.host.visible()) return;
    this.attach(ctx);
    if (ctx.state === "running") return;
    if (this.everRan) this.pending = true;
    this.tryResume();
  }

  // pointerdown / touchend / keydown: a gesture may be what lets resume() succeed.
  gesture() {
    const ctx = this.host.ctx();
    if (!ctx) return;
    this.attach(ctx);
    if (ctx.state !== "running") this.tryResume(true);
  }

  tryResume(fromGesture = false) {
    const ctx = this.host.ctx();
    if (!ctx) return;
    try { Promise.resolve(ctx.resume()).catch(() => {}); } catch { /* synchronous failure */ }
    if (!fromGesture && this.timer === null) {
      this.timer = this.host.setTimer(() => {
        this.timer = null;
        const now = this.host.ctx();
        if (now && now.state !== "running" && this.host.visible() && this.everRan) {
          this.recreated++;
          this.host.recreate();
          this.attach(this.host.ctx());
          this.pending = true; // the new context starts suspended; the next gesture runs it
        }
      }, this.timeoutMs);
    }
  }

  clearTimer() {
    if (this.timer !== null) { this.host.clearTimer(this.timer); this.timer = null; }
  }
}

// Career front-end sounds of fesfx.bnk (bank slot = sound id; docs/re/career-sounds.md, read from the
// decompile, not recorded): screen change 0 (FE_GotoLayout 0x4d2100), back 1 / 4 with nothing to go
// back to (0x4d5fb0), button click 5 (FEGoToButton 0x4c9470), car sold 10 (Garage_SellCar 0x502190),
// car bought 11 (Garage_BuyDealerCar 0x501cf0, Garage_BuyUsedCar 0x501f40). Refusals play nothing.
export const FE_SOUND = Object.freeze({ SCREEN: 0, BACK: 1, BACK_EMPTY: 4, CLICK: 5, SOLD: 10, BOUGHT: 11 });

// Sound id of the RACE click: FE_LaunchRace plays fesfx.bnk id 0x14 + rand % 5, the revving engines
// [VA 0x4d5730 tail, FUN_004aadb0 0x4aadb0; bank slot = sound id, docs/re/frontend.md].
export const LAUNCH_SOUND_BASE = 0x14;
export const LAUNCH_SOUND_COUNT = 5;
export function launchSoundId(rand) {
  return LAUNCH_SOUND_BASE + (Math.floor(rand) % LAUNCH_SOUND_COUNT);
}

// Wait before the race starts so the launch rev finishes first (A323): the buffer's real length at its
// playback rate (detune in cents), in ms, no padding. 0 when nothing was played.
// Promise that resolves after waitMs (immediately when 0 or invalid): the hold until the launch rev ends.
export function holdFor(waitMs, setTimer = setTimeout) {
  return waitMs > 0 ? new Promise(resolve => setTimer(resolve, waitMs)) : Promise.resolve();
}

export function launchWaitMs(frames, rate, detuneCents = 0) {
  if (!(frames > 0) || !(rate > 0)) return 0;
  return Math.ceil((frames / rate) / 2 ** (detuneCents / 1200) * 1000);
}

// Audio-library tick of the envelope and fade appliers (unrecovered; 100 Hz as A8 / A110).
export const AUDIO_TICK_S = 0.01;
const HELD = 0x7fffffff;

// First envelope segment of a voice set-up `[cents, level, envStart, envTicks, envTarget]` (wasm
// voice_setup, 0x590420: +0x34 start level, +0x38 ticks, step to the target) as a linear gain ramp
// in 0..1, or null when the voice has no envelope (default {held, 127}). The ramp shape, the tick
// rate and holding the target after the first segment are approximations (A109): the per-tick
// applier is not recovered.
export function envelopeRamp(setup, tickS = AUDIO_TICK_S) {
  if (!setup || setup.length < 5) return null;
  const [, , start, ticks, target] = setup;
  if (ticks === HELD && start === 127) return null;
  const g = x => Math.max(0, Math.min(1, x / 127));
  if (ticks === HELD) return { start: g(start), target: g(start), seconds: 0 };
  return { start: g(start), target: g(target), seconds: Math.max(0, ticks) * tickS };
}

// Length of a stream fade in the original (Audio_FadeStream 0x566ae0 -> Audio_FadeVoice 0x565dd0,
// recorded): ms / 10 ticks (truncated), at least one, at the library tick (AUDIO_TICK_S, assumed
// 100 Hz). A 5 ms start ramp becomes one 10 ms tick. The linear shape is our assumption: the
// per-tick applier is not recovered (A50).
export function streamFadeMs(ms) {
  return Math.max(Math.trunc(ms / 10), 1) * AUDIO_TICK_S * 1000;
}
