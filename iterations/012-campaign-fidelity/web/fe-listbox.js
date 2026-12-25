// Pure logic of the original career-screen controls (no DOM): NFS5.ListBox rows and scrollbar
// [VA 0x4c53a0, 0x4c5460, 0x4daf10, 0x4c5810], CarSettingButton repeat [VA 0x4c1f40..0x4c1fb0],
// CarSettingSlider value mapping (approximation) and PANEL offsets. Drawing is in frontend.js.
//
// List accessor contract (host.accessor(name) of a LISTBOX):
//   listRows()    -> [{ h: 14|27, kind: "header"|"item", text, expanded?: bool (header),
//                       sub?: string (category band text, present when the row starts a
//                       category: drawn in the first 13 px, the item in the remaining 14),
//                       right?: string (price or status), dim?: bool, selectable?: bool }]
//   listStyle     -> "tree" (Parts.AllParts) | "basket" (Parts.ShoppingList) | "setup"
//   selectedRow() -> index or -1
//   selectRow(i)  (the host handles header toggles etc.)
// Slider accessor: { index(), count(), select(i) }. Button accessor: { step(n) }.

export const LB_BAR_W = 16;
export const LB_ARROW_H = 13;
export const LB_THUMB_MIN = 16;
export const REPEAT_MS = 150; // CarSettingButton auto-repeat and scrollbar arrow repeat

export function rowTotal(rows) {
  let sum = 0;
  for (const r of rows) sum += r.h;
  return sum;
}

// Box size [VA 0x4c53a0]: visible height = total, clamped to maxHeight; the bar is on when
// total >= maxHeight (rows then use width - 16).
export function listboxLayout(rows, maxHeight, width) {
  const total = rowTotal(rows);
  const hasBar = rows.length > 0 && total >= maxHeight;
  return { total, visibleH: hasBar ? maxHeight : total, hasBar, rowW: hasBar ? width - LB_BAR_W : width };
}

// Scroll positions [VA 0x4c5460]: k = count - (fewest bottom rows whose heights sum >= visible);
// the scrollbar's slider count is k + 2 (0 without a bar). Scrolling goes one row at a time,
// first row 0..k.
export function scrollRange(rows, visibleH, hasBar) {
  if (!hasBar || rows.length === 0) return { maxFirst: 0, sliderCount: 0 };
  let sum = 0, n = 0;
  for (let i = rows.length - 1; i >= 0 && sum < visibleH; i--) { sum += rows[i].h; n++; }
  const k = Math.max(0, rows.length - n);
  return { maxFirst: k, sliderCount: k + 2 };
}

export function clampFirst(first, range) {
  return Math.max(0, Math.min(range.maxFirst, Math.round(first) || 0));
}

// Rows drawn from `first`: [{ index, y }] while the running height is below the visible height.
export function visibleRows(rows, first, visibleH) {
  const out = [];
  let cum = 0;
  for (let i = first; i < rows.length && cum < visibleH; i++) {
    out.push({ index: i, y: cum });
    cum += rows[i].h;
  }
  return out;
}

// Row under a y offset (from the top of the box), or -1.
export function rowAt(rows, first, visibleH, dy) {
  if (dy < 0 || dy >= visibleH) return -1;
  for (const v of visibleRows(rows, first, visibleH)) {
    if (dy >= v.y && dy < v.y + rows[v.index].h) return v.index;
  }
  return -1;
}

// Scrollbar rectangles [VA 0x4daf10]: bar (x, y, 16, h), arrows 16x13 at both ends, thumb at
// x+1, width 14, height max(16, h-26-sliderCount).
export function listboxBar(x, y, h, sliderCount, first) {
  const room0 = h - 2 * LB_ARROW_H;
  const thumbH = Math.max(LB_THUMB_MIN, room0 - sliderCount);
  const room = Math.max(0, room0 - thumbH);
  const thumbY = y + LB_ARROW_H + (sliderCount > 0 ? Math.floor((first * room) / sliderCount) : 0);
  return {
    x, y, w: LB_BAR_W, h,
    up: { x, y, w: LB_BAR_W, h: LB_ARROW_H },
    down: { x, y: y + h - LB_ARROW_H, w: LB_BAR_W, h: LB_ARROW_H },
    thumb: { x: x + 1, y: thumbY, w: LB_BAR_W - 2, h: thumbH },
    room, sliderCount,
  };
}

// "up", "down", "thumb", "track" or null (outside the bar).
export function barHit(bar, x, y) {
  if (!bar || x < bar.x || x >= bar.x + bar.w || y < bar.y || y >= bar.y + bar.h) return null;
  if (y < bar.y + LB_ARROW_H) return "up";
  if (y >= bar.y + bar.h - LB_ARROW_H) return "down";
  const t = bar.thumb;
  return y >= t.y && y < t.y + t.h ? "thumb" : "track";
}

// First row for a thumb dragged so that its top follows the pointer (grab = pointer y - thumb top).
export function firstForThumb(bar, range, y, grab) {
  if (bar.room <= 0) return 0;
  const frac = (y - grab - (bar.y + LB_ARROW_H)) / bar.room;
  return clampFirst(frac * bar.sliderCount, range);
}

// Track click jumps: the thumb centres on the pointer (original: "bar click jumps").
export function firstForTrackClick(bar, range, y) {
  return firstForThumb(bar, range, y, bar.thumb.h / 2);
}

// ---- CarSettingSlider (approximation: the original FESlider drag mapping 0x4d0e30 is not read)
// Knob position = index / (count - 1) over the free travel (width - knobW).
export function sliderKnobX(index, count, width, knobW) {
  if (count <= 1) return 0;
  const i = Math.max(0, Math.min(count - 1, index));
  return Math.round(((width - knobW) * i) / (count - 1));
}

// Index for a pointer x relative to the bar's left edge; the knob centres on the pointer.
export function sliderIndexAt(dx, count, width, knobW) {
  if (count <= 1) return 0;
  const room = Math.max(1, width - knobW);
  const frac = Math.max(0, Math.min(1, (dx - knobW / 2) / room));
  return Math.round(frac * (count - 1));
}

// ---- CarSettingButton auto-repeat [VA 0x4c1f40 press, 0x4c1f80 timer, 0x4c1fb0 release]:
// step at once, then every 150 ms while held. Timers are injected so this is testable.
export function makeRepeater(fire, { set = setTimeout, clear = clearTimeout, ms = REPEAT_MS } = {}) {
  let timer = null;
  let active = false;
  const tick = () => {
    if (!active) return;
    fire();
    timer = set(tick, ms);
  };
  return {
    start() { this.stop(); active = true; fire(); timer = set(tick, ms); },
    stop() { active = false; if (timer !== null) clear(timer); timer = null; },
    get active() { return active; },
  };
}

// ---- PANEL: the sub-layout's controls are offset by the panel's pos.
export function panelOffset(attrs) {
  const parts = String(attrs?.pos ?? "").split(",").map(p => parseInt(p, 10));
  return parts.length === 2 && parts.every(Number.isFinite) ? parts : [0, 0];
}

export function offsetPoint(off, x, y) {
  return [x - (off?.[0] ?? 0), y - (off?.[1] ?? 0)];
}
