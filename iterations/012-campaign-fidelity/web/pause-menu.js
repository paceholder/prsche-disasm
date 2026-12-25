// Original in-race pause menu and its exit menu (docs/re/pause.md).
// Model and geometry are pure (tested in pause-menu.test.mjs); drawing uses the HUD fonts.
// 1 unit = 1 CSS px of the 3D view, as the original uses its render size directly.
// Deviations (keyboard, no "view replay", panel look): docs/approximations.md A150, A151.

export const CODE = Object.freeze({
  CONTINUE: 2, RACE_AGAIN: 3, QUIT: 0x1a, // pause menu (PauseMenu_Handle 0x42a6a0)
  VIEW_REPLAY: 0x15, EXIT_WINDOWS: 4, EXIT_GAME_MENU: 5, CANCEL: 0x18, // exit menu (0x421b70)
});

// hud.loc ids (hexadecimal in the exe: 0x46d0 ...).
export const STR = Object.freeze({
  PAUSE_TITLE: 0x46d0, CONTINUE: 0x46bc, RACE_AGAIN: 0x46bd, QUIT: 0x46be,
  EXIT_TITLE: 0x46ba, VIEW_REPLAY: 0x46b6, EXIT_WINDOWS: 0x46b7, EXIT_GAME_MENU: 0x46b8, CANCEL: 0x46b9,
});
const FALLBACK = {
  [STR.PAUSE_TITLE]: "Pause Menu", [STR.CONTINUE]: "continue", [STR.RACE_AGAIN]: "race again",
  [STR.QUIT]: "quit…", [STR.EXIT_TITLE]: "exit", [STR.VIEW_REPLAY]: "view replay",
  [STR.EXIT_WINDOWS]: "exit to windows", [STR.EXIT_GAME_MENU]: "exit to game menu", [STR.CANCEL]: "cancel",
};

export const WINDOW = Object.freeze({ w: 500, h: 325 }); // 0x5b2d40/44, 0x5b2af4
export const BUTTON = Object.freeze({ w: 142, h: 19 }); // 0x5b2d48/4c
const STEP = BUTTON.h * 1.6; // fmul by the double 1.6 at 0x5b2b00

// Window rectangle, centred (0x41ae20, 0x41b100).
export function windowRect(W, H) {
  return { x: Math.trunc((W - WINDOW.w) / 2), y: Math.trunc((H - WINDOW.h) / 2), w: WINDOW.w, h: WINDOW.h };
}

// Button y positions of `count` buttons: first = trunc(H/2 - STEP*count*0.5), next = trunc(prev + STEP)
// (the pause menu has 3, the exit menu 4). H/2 is the integer half of the height.
export function buttonYs(H, count) {
  const ys = [Math.trunc(Math.trunc(H / 2) - STEP * count * 0.5)];
  for (let i = 1; i < count; i++) ys.push(Math.trunc(ys[i - 1] + STEP));
  return ys;
}

// ---- original look (docs/re/pause.md section 8) -----------------------------------------
export const STAGE = Object.freeze({ w: 640, h: 480 });
export const BAR_H = 22; // 0x41ada0

// The menu is drawn 1:1 in CSS px, centred in the real view (the original does not scale). Only a view
// smaller than 640x480 (phones) shrinks it uniformly so that it still fits (A151).
export function menuScale(W, H) {
  return Math.min(1, W / STAGE.w, H / STAGE.h);
}

// Open/close animation, one step per rendered frame (0x41a7f0): state 1 opening h 40, += h/5 until
// >= full (then state 3, full height); state 2 closing h -= h/5 until <= 40 (then hidden, null).
export const ANIM_START_H = 40;
export function animStart() { return { state: 1, h: ANIM_START_H }; }
export function animStep(a) {
  const step = WINDOW.h / 5;
  if (a.state === 1) {
    const h = a.h + step;
    return h >= WINDOW.h ? { state: 3, h: WINDOW.h } : { state: 1, h };
  }
  if (a.state === 2) {
    const h = a.h - step;
    return h <= ANIM_START_H ? null : { state: 2, h };
  }
  return a;
}

// Window rectangle for the animated height h and the two bars (0x41ae20).
export function windowLayout(h, W = STAGE.w, H = STAGE.h) {
  const x0 = Math.trunc((W - WINDOW.w) / 2), y0 = Math.trunc((H - h) / 2), w = WINDOW.w;
  return {
    x0, y0, w, h,
    top: { x: x0, y: y0, w, h: BAR_H },
    bottom: { x: x0, y: y0 + h - 2 * BAR_H, w, h: BAR_H },
    bottomEdge: y0 + h - BAR_H, // end of the box: bevel and bar B end here
  };
}

// Moving bar sweep (0x41a8a1): clock = 0x606ac8 (32 Hz). Returns the new state and the split x of
// the top / bottom bars; the direction flag flips whenever the offset wraps.
export function barSweep(clock, x0, w, state) {
  const k = Math.trunc(clock % 32);
  const o = (k * Math.trunc(w)) >> 5;
  const flag = o < state.prev ? state.flag ^ 1 : state.flag;
  return { flag, prev: o, top: flag ? x0 + w - o : x0 + o, bottom: flag ? x0 + o : x0 + w - o };
}

// Colours (D3D ARGB) of a button: fill and text.
export const COL = Object.freeze({
  bodyTop: 0xb2fedd81, bodyBottom: 0x8082a8b0, barEnd: 0x80000000, barMid: 0xff000000,
  normalFill: 0xffbc0000, normalText: 0xffffffff, hotFill: 0xfffab400, hotText: 0xff000000,
  title: 0xffffffff, outline: 0xff000000,
});
export function buttonColors(hot) {
  return hot ? { fill: COL.hotFill, text: COL.hotText } : { fill: COL.normalFill, text: COL.normalText };
}

export function buttonX(W) { return Math.trunc(W / 2) - Math.trunc(BUTTON.w / 2); }

const PAUSE_ITEMS = [
  { str: STR.CONTINUE, code: CODE.CONTINUE },
  { str: STR.RACE_AGAIN, code: CODE.RACE_AGAIN },
  { str: STR.QUIT, code: CODE.QUIT },
];
// Creation order of the exit menu: view replay, exit to windows, exit to game menu, cancel.
const EXIT_ITEMS = [
  { str: STR.VIEW_REPLAY, code: CODE.VIEW_REPLAY },
  { str: STR.EXIT_WINDOWS, code: CODE.EXIT_WINDOWS },
  { str: STR.EXIT_GAME_MENU, code: CODE.EXIT_GAME_MENU },
  { str: STR.CANCEL, code: CODE.CANCEL },
];

export class PauseMenu {
  // opts.viewReplay: offer "view replay" (the engine has no replay: A151).
  // opts.exitWindows: offer "exit to windows" (a browser page cannot quit: A153).
  constructor({ strings = {}, viewReplay = false, exitWindows = false } = {}) {
    this.strings = strings;
    this.viewReplay = viewReplay;
    this.exitWindows = exitWindows;
    this.kind = null; // null (closed) | "pause" | "exit"
    this.hot = -1;
    this.W = 640;
    this.H = 480;
    // Original look (docs/re/pause.md section 8, gated by the experimental port flag): the layout is
    // unscaled and centred in the view, shrunk only below 640x480 (A151), the window animates open and closed.
    this.original = false;
    this.anim = null; // { state: 1 opening | 2 closing | 3 open, h }
    this.sweep = { flag: 0, prev: 0 };
  }

  // Logical stage size and the view-to-stage mapping.
  get scale() { return this.original ? menuScale(this.W, this.H) : 1; }
  get LW() { return this.W / this.scale; }
  get LH() { return this.H / this.scale; }
  toLogical(px, py) { const k = this.scale; return [px / k, py / k]; }
  get visible() { return this.isOpen || (this.original && this.anim?.state === 2); }
  // One rendered frame of the open/close animation (0x41a7f0); called once per drawn frame.
  advance() { if (this.original && this.anim) this.anim = animStep(this.anim); }

  get isOpen() { return this.kind !== null; }
  str(id) { return this.strings[String(id)] || FALLBACK[id] || ""; }
  title() { return this.str(this.kind === "exit" ? STR.EXIT_TITLE : STR.PAUSE_TITLE); }

  open() { this.kind = "pause"; this.hot = -1; this.anim = animStart(); }
  close() {
    if (this.original && this.kind && this.anim?.state === 3) this.anim = { state: 2, h: WINDOW.h };
    else if (this.original && this.kind && this.anim?.state === 1) this.anim = { state: 2, h: this.anim.h };
    else this.anim = null;
    this.kind = null; this.hot = -1;
  }
  resize(W, H) { this.W = W; this.H = H; }

  // Visible buttons: { label, code, x, y, w, h }.
  buttons() {
    if (!this.kind) return [];
    const all = this.kind === "pause" ? PAUSE_ITEMS : EXIT_ITEMS;
    // Hidden items are not laid out: the visible ones are centred contiguously (A151).
    const items = all.filter(it => !(it.code === CODE.VIEW_REPLAY && !this.viewReplay)
      && !(it.code === CODE.EXIT_WINDOWS && !this.exitWindows));
    const ys = buttonYs(this.LH, items.length);
    const x = buttonX(this.LW);
    return items.map((it, i) => ({ label: this.str(it.str), code: it.code, x, y: ys[i], w: BUTTON.w, h: BUTTON.h }));
  }

  hit(px, py) {
    return this.buttons().findIndex(b => px >= b.x && px < b.x + b.w && py >= b.y && py < b.y + b.h);
  }

  pointerMove(px, py) { this.hot = this.hit(...this.toLogical(px, py)); return this.hot; }

  // A click on a hot button returns its code (RaceButton_Click 0x41b300 + the handler).
  click(px, py) {
    const i = this.hit(...this.toLogical(px, py));
    this.hot = i;
    return i < 0 ? null : this.#activate(this.buttons()[i].code);
  }

  // Keyboard (A150): Up/Down move, Enter presses, Esc closes as continue (cancel in the exit menu).
  key(code) {
    const n = this.buttons().length;
    if (!n) return null;
    if (code === "ArrowDown") this.hot = (this.hot + 1) % n;
    else if (code === "ArrowUp") this.hot = this.hot <= 0 ? n - 1 : this.hot - 1;
    else if (code === "Enter" || code === "NumpadEnter") {
      return this.hot < 0 ? null : this.#activate(this.buttons()[this.hot].code);
    } else if (code === "Escape") {
      return this.#activate(this.kind === "exit" ? CODE.CANCEL : CODE.CONTINUE);
    }
    return null;
  }

  // Menu-stack reaction (RaceMenus_Update 0x425ef0): quit... shows the exit menu, cancel returns.
  // Every code is returned so that the caller reacts (continue, race again, exits).
  #activate(code) {
    if (code === CODE.QUIT) { this.kind = "exit"; this.hot = -1; this.anim = animStart(); }
    else if (code === CODE.CANCEL) { this.kind = "pause"; this.hot = -1; this.anim = animStart(); }
    return code;
  }
}

// Drawing. fe = { assets }, fonts = { big, list } from RaceHud; plain canvas text when fonts are missing.
export function drawPauseMenu(ctx, menu, { fe = null, fonts = {}, drawText = null, textWidth = null, clock = 0, pressed = false } = {}) {
  if (menu.original) return drawOriginal(ctx, menu, { fe, fonts, drawText, textWidth, clock, pressed });
  const { W, H } = menu;
  ctx.clearRect(0, 0, W, H);
  if (!menu.isOpen) return;
  const win = windowRect(W, H);
  ctx.fillStyle = "rgba(0,0,0,0.72)";
  ctx.fillRect(win.x, win.y, win.w, win.h);
  ctx.strokeStyle = "rgba(255,255,255,0.7)";
  ctx.lineWidth = 1;
  ctx.strokeRect(win.x + 0.5, win.y + 0.5, win.w - 1, win.h - 1);
  const text = (font, s, cx, y, color, px) => {
    if (font && drawText && fe) {
      const c = { a: (color >>> 24) & 255, r: (color >>> 16) & 255, g: (color >>> 8) & 255, b: color & 255 };
      drawText(ctx, fe, font, s, Math.round(cx - textWidth(font, s) / 2), y, c);
    } else {
      ctx.fillStyle = `#${(color & 0xffffff).toString(16).padStart(6, "0")}`;
      ctx.font = `${px}px sans-serif`;
      ctx.textAlign = "center";
      ctx.textBaseline = "top";
      ctx.fillText(s, cx, y);
    }
  };
  text(fonts.big, menu.title(), W / 2, win.y + 16, 0xffffffff, 20);
  menu.buttons().forEach((b, i) => {
    const hot = i === menu.hot;
    ctx.fillStyle = hot ? "#ffc61a" : "rgba(40,40,40,0.85)";
    ctx.fillRect(b.x, b.y, b.w, b.h);
    ctx.strokeStyle = hot ? "#ffffff" : "rgba(255,255,255,0.5)";
    ctx.strokeRect(b.x + 0.5, b.y + 0.5, b.w - 1, b.h - 1);
    text(fonts.list, b.label, b.x + b.w / 2, b.y + 3, hot ? 0xff000000 : 0xffffffff, 13);
  });
}

const rgba = c => `rgba(${(c >>> 16) & 255},${(c >>> 8) & 255},${c & 255},${((c >>> 24) & 255) / 255})`;

// A Gouraud quad that is a linear gradient between two edge colours; poly = [[x,y]...].
function gradQuad(ctx, poly, [x0, y0], [x1, y1], c0, c1) {
  const g = ctx.createLinearGradient(x0, y0, x1, y1);
  g.addColorStop(0, rgba(c0));
  g.addColorStop(1, rgba(c1));
  ctx.fillStyle = g;
  ctx.beginPath();
  poly.forEach(([x, y], i) => (i ? ctx.lineTo(x, y) : ctx.moveTo(x, y)));
  ctx.closePath();
  ctx.fill();
}
const rectPoly = (x, y, w, h) => [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];

// 0x435da0 gloss: white 0x7f at the top to 0 at mid height, 0 to black 0x7f at the bottom.
function gloss(ctx, x, y, w, h) {
  const m = Math.trunc(h / 2);
  gradQuad(ctx, rectPoly(x, y, w, m), [0, y], [0, y + m], 0x7fffffff, 0x00ffffff);
  gradQuad(ctx, rectPoly(x, y + m, w, h - m), [0, y + m], [0, y + h], 0x00000000, 0x7f000000);
}

// 0x435a20 raised frame: four 4 px trapezoids outside the box, white top/left, black right/bottom.
function bevel(ctx, x, y, w, h, n = 4) {
  const W0 = 0x4cffffff, W1 = 0x05ffffff, K0 = 0x4c000000, K1 = 0x05000000;
  const r = x + w, b = y + h;
  gradQuad(ctx, [[x - n, y - n], [r + n, y - n], [r, y], [x, y]], [0, y], [0, y - n], W0, W1);
  gradQuad(ctx, [[x - n, y - n], [x, y], [x, b], [x - n, b + n]], [x, 0], [x - n, 0], W0, W1);
  gradQuad(ctx, [[r, y], [r + n, y - n], [r + n, b + n], [r, b]], [r, 0], [r + n, 0], K0, K1);
  gradQuad(ctx, [[x, b], [r, b], [r + n, b + n], [x - n, b + n]], [0, b], [0, b + n], K0, K1);
}

// 0x436130 sunken frame inside the box: black top/left, white right/bottom, 0xcc to 0x19.
function sunken(ctx, x, y, w, h, n = 4) {
  const K0 = 0xcc000000, K1 = 0x19000000, W0 = 0xccffffff, W1 = 0x19ffffff;
  const r = x + w, b = y + h;
  gradQuad(ctx, [[x, y], [r, y], [r - n, y + n], [x + n, y + n]], [0, y], [0, y + n], K0, K1);
  gradQuad(ctx, [[x, y], [x + n, y + n], [x + n, b - n], [x, b]], [x, 0], [x + n, 0], K0, K1);
  gradQuad(ctx, [[r - n, y + n], [r, y], [r, b], [r - n, b - n]], [r, 0], [r - n, 0], W0, W1);
  gradQuad(ctx, [[x + n, b - n], [r - n, b - n], [r, b], [x, b]], [0, b], [0, b - n], W0, W1);
}

// 0x435f80 drop shadow, 5 px, below and to the right.
function shadow(ctx, x, y, w, h, n = 5) {
  const K0 = 0xcc000000, K1 = 0x19000000;
  gradQuad(ctx, rectPoly(x + n, y + h, w, n), [0, y + h], [0, y + h + n], K0, K1);
  gradQuad(ctx, rectPoly(x + w, y + n, n, h - n), [x + w, 0], [x + w + n, 0], K0, K1);
}

// Bar: two quads split at s, black 50 % at the ends, opaque at the split.
function bar(ctx, b, s) {
  gradQuad(ctx, rectPoly(b.x, b.y, s - b.x, b.h), [b.x, 0], [s, 0], COL.barEnd, COL.barMid);
  gradQuad(ctx, rectPoly(s, b.y, b.x + b.w - s, b.h), [s, 0], [b.x + b.w, 0], COL.barMid, COL.barEnd);
}

// Original look, drawn 1:1 centred in the view (shrunk only below 640x480). Draw order of 0x41a330:
// quads, then texts, then lines.
function drawOriginal(ctx, menu, { fe, fonts, drawText, textWidth, clock, pressed }) {
  ctx.clearRect(0, 0, menu.W, menu.H);
  if (!menu.visible || !menu.anim) return;
  ctx.save();
  ctx.scale(menu.scale, menu.scale);
  const a = menu.anim;
  const L = windowLayout(a.h, menu.LW, menu.LH);
  const open = a.state === 3;
  // body between the bars (not drawn while the bars overlap)
  if (L.top.y + L.top.h < L.bottom.y) {
    gradQuad(ctx, rectPoly(L.x0, L.top.y + L.top.h, L.w, L.bottom.y - L.top.y - L.top.h),
      [0, L.top.y + L.top.h], [0, L.bottom.y], COL.bodyTop, COL.bodyBottom);
  }
  menu.sweep = barSweep(clock, L.x0, L.w, menu.sweep);
  bar(ctx, L.top, menu.sweep.top);
  bar(ctx, L.bottom, menu.sweep.bottom);
  bevel(ctx, L.x0, L.y0, L.w, L.bottomEdge - L.y0);
  gloss(ctx, L.top.x, L.top.y, L.w, BAR_H);
  gloss(ctx, L.bottom.x, L.bottom.y, L.w, BAR_H);
  const buttons = open ? menu.buttons() : [];
  buttons.forEach((b, i) => {
    const hot = i === menu.hot;
    const press = hot && pressed;
    ctx.fillStyle = rgba(buttonColors(hot).fill);
    ctx.fillRect(b.x, b.y, b.w, b.h);
    if (press) sunken(ctx, b.x, b.y, b.w, b.h); else gloss(ctx, b.x, b.y, b.w, b.h);
    shadow(ctx, b.x, b.y, b.w, b.h);
  });
  // texts
  const text = (font, s, x, y, color) => {
    const c = { a: (color >>> 24) & 255, r: (color >>> 16) & 255, g: (color >>> 8) & 255, b: color & 255 };
    if (font && drawText && fe) drawText(ctx, fe, font, s, Math.trunc(x), Math.trunc(y), c);
    else { ctx.fillStyle = rgba(color); ctx.font = "12px sans-serif"; ctx.textAlign = "left"; ctx.textBaseline = "top"; ctx.fillText(s, x, y); }
  };
  const font = fonts.big;
  const tw = (s) => (font && textWidth ? textWidth(font, s) : s.length * 7);
  const th = font?.lineHeight ?? 12;
  if (open) {
    const t = menu.title();
    text(font, t, Math.trunc(L.x0 + L.w - 10) - tw(t), (BAR_H - th) * 0.5 + L.y0, COL.title);
    buttons.forEach((b, i) => {
      text(font, b.label, (BUTTON.w - tw(b.label)) * 0.5 + b.x, (BUTTON.h - th) * 0.5 + b.y,
        buttonColors(i === menu.hot).text);
    });
  }
  // lines: top, right, bottom, left, extra right edge
  ctx.fillStyle = rgba(COL.outline);
  for (const b of buttons) {
    ctx.fillRect(b.x, b.y, b.w, 1);
    ctx.fillRect(b.x + b.w, b.y, 1, b.h + 1);
    ctx.fillRect(b.x, b.y + b.h, b.w, 1);
    ctx.fillRect(b.x, b.y, 1, b.h);
    ctx.fillRect(b.x + b.w + 1, b.y, 1, b.h + 1);
  }
  ctx.restore();
}
