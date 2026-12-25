// Touch driving controls for phones (web plumbing, approximation A321; the original keyboard
// path is digital, this adds an analog floating stick that feeds the same update_car call).
// Pure logic first (tested by touch-controls.test.mjs), DOM overlay last.

// Starting values; tune on the phone.
export const STICK_RADIUS = 64;      // CSS px at a 390 px short side, scaled by the short side
export const STICK_DEAD_X = 0.10;    // fraction of the radius
export const STICK_DEAD_Y = 0.15;    // vertical dead zone so a resting thumb does not creep
export const REGION_TOP = 0.35;      // the stick region is the lower 65% of the screen
export const PALM_SIZE = 80;         // contact width/height in CSS px above which a touch is a palm

const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));

// Normalised -1..1 axis value with a dead zone, rescaled so the edge of the dead zone is 0.
export function applyDeadZone(n, dead) {
  const a = Math.abs(n);
  if (a <= dead) return 0;
  return Math.sign(n) * clamp((a - dead) / (1 - dead), 0, 1);
}

export function stickRadius(width, height) {
  return STICK_RADIUS * Math.min(width, height) / 390;
}

// dx, dy: pull from the touch-down point in CSS px (screen y grows downwards).
// Left is negative steer, up accelerates, down brakes/reverses.
export function stickValues(dx, dy, radius) {
  return {
    steer: applyDeadZone(clamp(dx / radius, -1, 1), STICK_DEAD_X),
    throttle: applyDeadZone(clamp(-dy / radius, -1, 1), STICK_DEAD_Y),
  };
}

export function inStickRegion(y, height) {
  return y >= height * REGION_TOP;
}

// A pressed key overrides the touch value on that axis.
export function mergeAxis(key, touch) {
  return key !== 0 ? key : touch;
}

export function isPalm(event) {
  return Math.max(event.width ?? 0, event.height ?? 0) > PALM_SIZE;
}

// One floating stick; other pointers are not tracked (they belong to the buttons).
export class TouchStick {
  constructor() { this.clear(); }

  clear() {
    this.id = null;
    this.cx = 0; this.cy = 0; // centre = touch-down point
    this.dx = 0; this.dy = 0;
    this.radius = STICK_RADIUS;
    this.steer = 0;
    this.throttle = 0;
  }

  get active() { return this.id !== null; }

  // e: {pointerId, pointerType, clientX, clientY, width, height}; w, h: viewport size.
  begin(e, w, h) {
    if (this.active || e.pointerType !== "touch" || isPalm(e) || !inStickRegion(e.clientY, h)) return false;
    this.id = e.pointerId;
    this.cx = e.clientX; this.cy = e.clientY;
    this.radius = stickRadius(w, h);
    this.dx = 0; this.dy = 0;
    this.steer = 0; this.throttle = 0;
    return true;
  }

  move(e) {
    if (e.pointerId !== this.id) return false;
    this.dx = e.clientX - this.cx;
    this.dy = e.clientY - this.cy;
    const v = stickValues(this.dx, this.dy, this.radius);
    this.steer = v.steer;
    this.throttle = v.throttle;
    return true;
  }

  end(pointerId) {
    if (pointerId !== this.id) return false;
    this.clear();
    return true;
  }

  // Knob offset clamped to the ring (for drawing only).
  knob() {
    const len = Math.hypot(this.dx, this.dy);
    const k = len > this.radius ? this.radius / len : 1;
    return { x: this.dx * k, y: this.dy * k };
  }
}

export function detectTouch(win = globalThis) {
  try { return Boolean(win.matchMedia?.("(pointer: coarse)").matches); } catch { return false; }
}

// ---- DOM overlay ----
const MENU_ITEMS = [
  { id: "back", label: "Back to menu" },
  { id: "camera", label: "Change camera" },
  { id: "pause", label: "Pause" },
  { id: "handbrake", label: "Handbrake", hold: true },
  { id: "lookBehind", label: "Look back", hold: true },
];

// actions: { back(), camera(), pause() }. The overlay is created inside `root`.
export class TouchControls {
  constructor(root, actions, doc = document, win = window) {
    this.doc = doc; this.win = win; this.actions = actions;
    this.stick = new TouchStick();
    this.held = { handbrake: false, lookBehind: false };
    this.touchDevice = detectTouch(win);
    this.active = false;
    this.menuOpen = false;
    this.holdIds = new Map(); // pointerId -> item id
    const el = (cls, tag = "div") => { const e = doc.createElement(tag); e.className = cls; return e; };
    this.pad = el("touch-pad");
    this.pad.hidden = true;
    this.ring = el("touch-ring"); this.knob = el("touch-knob"); this.hint = el("touch-hint");
    this.ring.hidden = true; this.knob.hidden = true; this.hint.hidden = true;
    this.hint.textContent = "Touch and pull to drive";
    this.burger = el("touch-burger", "button");
    this.burger.type = "button";
    this.burger.setAttribute("aria-label", "Menu");
    this.burger.setAttribute("aria-expanded", "false");
    this.burger.innerHTML = "<span></span><span></span><span></span>";
    this.burger.hidden = true;
    this.menu = el("touch-menu"); this.menu.hidden = true;
    for (const item of MENU_ITEMS) {
      const b = el("touch-menu-item", "button");
      b.type = "button"; b.textContent = item.label; b.dataset.item = item.id;
      this.menu.appendChild(b);
      if (item.hold) {
        b.addEventListener("pointerdown", e => { e.preventDefault(); this.holdIds.set(e.pointerId, item.id); this.held[item.id] = true; b.classList.add("held"); try { b.setPointerCapture(e.pointerId); } catch {} });
        const up = e => { const id = this.holdIds.get(e.pointerId); if (!id) return; this.holdIds.delete(e.pointerId); this.held[id] = false; b.classList.remove("held"); };
        b.addEventListener("pointerup", up); b.addEventListener("pointercancel", up); b.addEventListener("lostpointercapture", up);
      } else {
        b.addEventListener("click", () => { this.setMenu(false); this.actions[item.id]?.(); });
      }
    }
    this.burger.addEventListener("click", () => this.setMenu(!this.menuOpen));
    for (const e of [this.pad, this.burger, this.menu]) e.addEventListener("contextmenu", ev => ev.preventDefault());
    // Double-tap zoom: the pad swallows touchstart; the buttons keep theirs (a prevented
    // touchstart would also suppress the click) and use touch-action: manipulation.
    this.pad.addEventListener("touchstart", ev => ev.preventDefault(), { passive: false });
    this.pad.addEventListener("pointerdown", e => this.down(e));
    this.pad.addEventListener("pointermove", e => this.move(e));
    this.pad.addEventListener("pointerup", e => this.up(e));
    this.pad.addEventListener("pointercancel", e => this.up(e));
    this.pad.addEventListener("lostpointercapture", e => this.up(e));
    root.append(this.pad, this.ring, this.knob, this.hint, this.burger, this.menu);
    // Any touch marks the device as touch-capable (a desktop with a coarse pointer media query
    // is covered by detectTouch).
    win.addEventListener("pointerdown", e => { if (e.pointerType === "touch") this.touchDevice = true; }, true);
  }

  size() { return [this.win.innerWidth, this.win.innerHeight]; }

  down(e) {
    const [w, h] = this.size();
    if (!this.stick.begin(e, w, h)) return;
    e.preventDefault();
    try { this.pad.setPointerCapture(e.pointerId); } catch {}
    this.hint.classList.add("gone");
    this.draw();
  }

  move(e) { if (this.stick.move(e)) { e.preventDefault(); this.draw(); } }

  up(e) { if (this.stick.end(e.pointerId)) this.draw(); }

  setMenu(open) {
    this.menuOpen = Boolean(open) && this.active;
    this.menu.hidden = !this.menuOpen;
    this.burger.setAttribute("aria-expanded", String(this.menuOpen));
    this.burger.classList.toggle("open", this.menuOpen);
  }

  draw() {
    const s = this.stick;
    this.ring.hidden = this.knob.hidden = !s.active;
    if (!s.active) return;
    const k = s.knob();
    const d = s.radius * 2;
    this.ring.style.width = this.ring.style.height = `${d}px`;
    this.ring.style.transform = `translate(${s.cx - s.radius}px, ${s.cy - s.radius}px)`;
    this.knob.style.transform = `translate(${s.cx + k.x - 28}px, ${s.cy + k.y - 28}px)`;
  }

  // Called every frame: show the overlay only on a touch device while a race is live.
  sync(live) {
    const on = this.touchDevice && Boolean(live);
    this.doc.body.classList.toggle("touch-ui", this.touchDevice);
    if (on === this.active) return;
    this.active = on;
    this.pad.hidden = !on;
    this.burger.hidden = !on;
    this.hint.hidden = !on;
    if (!on) { this.setMenu(false); this.clear(); }
  }

  // Blur, visibility change, pause: drop every held touch.
  clear() {
    this.stick.clear();
    this.held.handbrake = this.held.lookBehind = false;
    this.holdIds.clear();
    for (const b of this.menu.children) b.classList?.remove("held");
    this.draw();
  }

  get input() {
    return { steer: this.stick.steer, throttle: this.stick.throttle, handbrake: this.held.handbrake, lookBehind: this.held.lookBehind };
  }
}
