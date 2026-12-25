// Original front end: screens built from FEData layouts, drawn on a 640x480 canvas over the
// 3D view (the room). Evidence and control semantics: docs/re/frontend.md (workspace root).
import {
  FE_WIDTH, FE_HEIGHT, backdropLayoutName, attrInt, attrPair, parseColor, cssColor,
  fitViewport, toLayoutPoint, inRect, transitionState, nextLevels, backLevels,
  scrollbarGeometry, scrollbarHit, scrollForThumbDrag, scrollStep, clampScroll,
} from "./fe-core.js";
import {
  LB_BAR_W, LB_ARROW_H, listboxLayout, scrollRange, clampFirst, visibleRows, rowAt, listboxBar, barHit,
  firstForThumb, firstForTrackClick, sliderKnobX, sliderIndexAt, makeRepeater, panelOffset,
} from "./fe-listbox.js";
import { FeAssets, makeCanvas } from "./fe-assets.js";
import {
  wallMap, smallMap, WALL_CENTER, WALL_SIZE, WALL_BEZEL, SCAN_PERIOD, WALL_TICKS_PER_SECOND, wallCycle, tileCount, splineCycle, SPLINE_YELLOW, SPLINE_WHITE,
} from "./fe-trackmap.js";

const TRANSITION_DELAY_MS = 3 * 1000 / 60;

export class FrontEnd {
  // host: { api (wasm fe_* functions), readFile(path), onAction(name, control) -> handled?,
  //         onRoom(roomId, carAccessor|null), accessor(name) -> string, requestFrame() }
  constructor(canvas, host) {
    this.canvas = canvas;
    this.ctx = canvas.getContext("2d");
    this.host = host;
    this.topCtx = host.topCanvas?.getContext("2d") ?? null;
    this.assets = new FeAssets(host.api, host.readFile);
    this.levels = [];
    this.popups = [];
    this.screen = null;
    this.hover = null;
    this.pressed = null;
    this.visible = false;
    this.view = fitViewport(1, 1);
    canvas.addEventListener("pointermove", e => this.pointer("move", e));
    canvas.addEventListener("pointerdown", e => this.pointer("down", e));
    canvas.addEventListener("pointerup", e => this.pointer("up", e));
    canvas.addEventListener("pointerleave", () => { this.hover = null; });
    canvas.addEventListener("pointercancel", () => { this.endListDrag(); this.endCtlDrag(); });
    canvas.addEventListener("wheel", e => this.wheel(e), { passive: true });
    this.logoPacks = new Map();
  }

  async init() {
    await this.assets.loadStrings(0);
    this.bottombar = await this.prepare("bottombar");
  }

  // Load a layout and everything it draws (art, fonts) so that drawing never waits.
  async prepare(name, depth = 0) {
    const sections = await this.assets.layout(name);
    if (!sections) return null;
    const screenAttrs = sections.find(s => s.index === 0)?.attrs ?? {};
    // Section 0 only carries screen attributes; it is never drawn [VA 0x5284a0].
    const controls = sections.filter(s => s.index !== 0);
    for (const c of controls) {
      const a = c.attrs;
      if (a.shapepathname) c.shapes = await this.assets.pack(a.shapepathname);
      if (c.type === "COMBOBOXSLIDER" || c.type === "COLORBOX") c.arrow = await this.assets.pack("weeicons.fsh");
      if (c.type === "LISTBOX" || c.type === "CARSETTINGBUTTON") c.arrow = await this.assets.pack("weeicons.fsh");
      if (c.type === "PANEL" && a.filename && depth < 2) {
        // Sub-layout (carsetup.lay -> gearratio.lay), drawn at the panel's pos; its controls are
        // copied so that two panels of the same file keep separate state.
        const sub = await this.prepare(a.filename, depth + 1);
        if (sub) c.sub = { ...sub, controls: sub.controls.map(x => ({ ...x })) };
      }
      if (c.type === "EXTRACIRCLE") c.extra = await this.assets.pack("extracircle.fsh");
      if (c.type === "HUD") c.hudArt = await this.assets.pack("hud.fsh"); // FEData/Art [VA 0x4cb650]
      if (c.type === "CARLOGO") await this.loadLogoPack(this.host.carLogo?.(a.accessor)?.pack);
      c.fonts = {};
      for (const font of CONTROL_FONTS[c.type] ?? []) c.fonts[font] = await this.assets.font(font);
      if (a.fontpathname) c.fonts.own = await this.assets.font(a.fontpathname);
    }
    return { name, screenAttrs, controls };
  }

  // Car logo packs (finallogos1/2) are per car, loaded when a car first needs them.
  async loadLogoPack(pack) {
    if (!pack) return;
    const key = pack.toLowerCase();
    if (this.logoPacks.has(key)) return;
    this.logoPacks.set(key, null);
    this.logoPacks.set(key, await this.assets.pack(`${pack}.fsh`));
    this.host.requestFrame?.();
  }

  closeList() {
    const c = this.openList;
    if (c?.list && !c.list.closing) {
      c.list.closing = true;
      c.list.opened = performance.now();
    }
    this.openList = null;
  }

  // Build the shown screens from the levels: level 0 is the screen (room, backdrop and
  // callback list come from it [VA 0x4d2570]), higher levels are pop-ups over it.
  async refresh() {
    this.closeList();
    const names = this.levels.map(level => level[level.length - 1]);
    const layouts = [];
    for (const name of names) {
      const layout = this.cache?.get(name) ?? await this.prepare(name);
      if (!layout) return false;
      layouts.push(layout);
    }
    this.cache = new Map(layouts.map(l => [l.name, l]));
    const base = layouts[0];
    if (!base.backdrop) {
      const backdropName = backdropLayoutName(base.screenAttrs.screen || "ID_SCREEN");
      base.backdrop = backdropName ? await this.prepare(backdropName) : null;
    }
    const now = performance.now();
    const previous = [this.screen, ...(this.popups ?? [])];
    for (const l of layouts) if (!previous.includes(l)) l.started = now;
    this.screen = base;
    this.popups = layouts.slice(1);
    this.loading = null;
    this.hover = null;
    this.visible = true;
    const car = base.controls.find(c => c.type === "3DCAR");
    await this.host.onRoom?.(base.screenAttrs.room || "ID_TESTROOM", car ? (car.attrs.accessor || "zMergedList.Car") : null);
    this.host.requestFrame?.();
    return true;
  }

  // The screen whose controls take input: the top pop-up, else the screen.
  get top() {
    return this.popups?.length ? this.popups[this.popups.length - 1] : this.screen;
  }

  // Screen change [VA 0x4d2100]: fesfx id 0, except the start-up screen (A322).
  async goto(name, offset = 0, silent = false) {
    if (!silent) this.host.onSound?.(0);
    this.levels = nextLevels(this.levels ?? [], name.toLowerCase(), offset);
    return this.refresh();
  }

  async back() {
    const levels = backLevels(this.levels ?? []);
    this.host.onSound?.(levels ? 1 : 4); // level pop / nothing to go back to [VA 0x4d5fb0]
    if (!levels) return false;
    this.levels = levels;
    return this.refresh();
  }

  async start(name = "gamesetup") {
    this.levels = [];
    this.cache = null;
    this.screen = null;
    this.popups = [];
    return this.goto(name, 1, true);
  }

  // Loading screen [VA 0x4a4a70]: `era<N>.fsh` (start-up: `loadscrn.fsh` [VA 0x4dd600]) or,
  // while a race loads, `era<N>tr.fsh` plus the track picture from FEData/TrackArt.
  // N = 0 outside Evolution, 1..3 for Classic/Golden/Modern in Evolution.
  async showLoading({ pack = "loadscrn.fsh", track = null, reverse = false } = {}) {
    const tiles = await this.assets.pack(pack);
    const art = track ? await this.assets.pack(`${track}.fsh`, "FEData/TrackArt") : null;
    this.loading = { tiles, art, reverse };
    this.visible = true;
    this.renderLoading();
  }

  renderLoading() {
    const { ctx, view, loading } = this;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.fillStyle = "#000";
    ctx.fillRect(0, 0, this.canvas.width, this.canvas.height);
    ctx.setTransform(view.scale, 0, 0, view.scale, view.x, view.y);
    for (const [i, x, y] of loadingTileLayout()) drawShape(ctx, loading.tiles?.[i], x, y);
    // Track picture and its name at |+8|,|+10| of their shape headers; then the start/finish
    // marker, shape 3 when the flag at 0x657430 is set (Hypothesis: reverse), else 2.
    const art = loading.art;
    if (art) {
      for (const i of [0, 1, loading.reverse ? 3 : 2]) {
        const shape = art[i];
        if (shape) drawShape(ctx, shape, Math.abs(shape.cx), Math.abs(shape.cy));
      }
    }
  }

  hideLoading() {
    this.loading = null;
    this.hide();
  }

  hide() {
    this.visible = false;
    this.loading = null;
    this.ctx.clearRect(0, 0, this.canvas.width, this.canvas.height);
  }

  resize(width, height) {
    if (this.canvas.width !== width || this.canvas.height !== height) {
      this.canvas.width = width;
      this.canvas.height = height;
    }
    const top = this.host.topCanvas;
    if (top && (top.width !== width || top.height !== height)) {
      top.width = width;
      top.height = height;
    }
    this.view = fitViewport(width, height);
  }

  // All drawn layers of the current screen, back to front [VA 0x4d2f30]:
  // backdrop layout, the screen's layout, the bottom bar. Within a layout the last section
  // is drawn first [VA 0x528760].
  layers() {
    if (!this.screen) return [];
    const out = [];
    for (const layout of [this.screen.backdrop, this.screen, this.bottombar, ...(this.popups ?? [])]) {
      if (!layout) continue;
      for (let i = layout.controls.length - 1; i >= 0; i--) {
        const control = layout.controls[i];
        // Controls shown/hidden by the callback list (e.g. FECallBackList update 0x50cc30).
        if (this.host.controlVisible?.(control.attrs.name, control) === false) continue;
        if (this.controlHidden(control)) continue;
        if (control.type === "PANEL") {
          // PANEL: the sub-layout's controls, offset by pos (also in hit testing, `control.off`).
          const off = panelOffset(control.attrs);
          const sub = control.sub?.controls ?? [];
          for (let j = sub.length - 1; j >= 0; j--) {
            const inner = sub[j];
            if (this.host.controlVisible?.(inner.attrs.name, inner) === false || this.controlHidden(inner)) continue;
            inner.off = off;
            out.push({ layout, control: inner });
          }
          continue;
        }
        out.push({ layout, control });
      }
    }
    return out;
  }

  // Hidden by host.controlState (original hide 0x50d910) or, for the career-screen controls and
  // PANEL, by `state=hidden` in the layout.
  controlHidden(control) {
    if (this.host.controlState?.(control.attrs.name, control)?.hidden) return true;
    return CAREER_CONTROLS.has(control.type) && (control.attrs.state || "").toLowerCase() === "hidden";
  }

  // TrackArt packs (`<track>Sp.fsh`, `<track>SpSm.fsh`) as shape lists; null while loading.
  trackPack(file) {
    if (!file) return null;
    const key = file.toLowerCase();
    if (!this.trackPacks) this.trackPacks = new Map();
    if (!this.trackPacks.has(key)) {
      this.trackPacks.set(key, null);
      this.assets.pack(`${file}.fsh`, "FEData/TrackArt").then(pack => {
        this.trackPacks.set(key, pack ?? []);
        this.host.requestFrame?.();
      });
    }
    return this.trackPacks.get(key);
  }

  // The ID_TRACK room's photo wall shows the track pictures [VA 0x4ea390, 0x4ea660, 0x4ea9b0]:
  // tiles of `<track>Sp.fsh` in turn (map first, flags on the map only), turning after 512
  // ticks. The 3D wall is not drawn (A101); the picture is drawn flat in a bezel centred in the
  // porthole, the turn as a card flip, the scanlines scrolling (A220).
  drawTrackWall(ctx, now) {
    if (this.screen?.name !== "location") return;
    const info = this.host.trackPicture?.(this.screen.name);
    const pack = info && this.trackPack(info.sp);
    const wall = pack && wallMap(pack, info.direction);
    if (!wall) return;
    const key = `${info.sp}|${info.direction}`;
    if (this.wallKey !== key) { this.wallKey = key; this.wallStart = now; }
    const ticks = (now - this.wallStart) * WALL_TICKS_PER_SECOND / 1000;
    const { from, to, turn } = wallCycle(ticks, tileCount(pack));
    const [cx, cy] = WALL_CENTER, [w, h] = WALL_SIZE;
    const x = cx - w / 2, y = cy - h / 2, pad = WALL_BEZEL;
    // Bezel: three nested bands, dark / grey / dark, as in the reference frame.
    ctx.fillStyle = "#33414a"; ctx.fillRect(x - pad, y - pad, w + 2 * pad, h + 2 * pad);
    ctx.fillStyle = "#7d8a91"; ctx.fillRect(x - pad + 2, y - pad + 2, w + 2 * pad - 4, h + 2 * pad - 4);
    ctx.fillStyle = "#26323a"; ctx.fillRect(x - 3, y - 3, w + 6, h + 6);
    ctx.fillStyle = "#000"; ctx.fillRect(x, y, w, h);
    ctx.save();
    ctx.beginPath(); ctx.rect(x, y, w, h); ctx.clip();
    const drawTile = (index, scaleX) => {
      const tile = pack[index];
      if (!tile?.canvas || scaleX === 0) return;
      ctx.save();
      ctx.translate(cx, y);
      ctx.scale(scaleX * (wall.flipX ? -1 : 1), 1);
      ctx.translate(-w / 2, 0);
      ctx.scale(w / tile.width, h / tile.height);
      ctx.drawImage(tile.canvas, 0, 0);
      if (index === 0 && wall.flag) ctx.drawImage(wall.flag.shape.canvas, wall.flag.x, wall.flag.y);
      ctx.restore();
    };
    if (turn <= 0) drawTile(from, 1);
    else if (turn < 0.5) drawTile(from, Math.cos(turn * Math.PI));
    else drawTile(to, -Math.cos(turn * Math.PI));
    // Scanlines: black lines scrolling down one period per 128 ticks (material parameters 13/14
    // advance with the clock / 128 [VA 0x4ea7a4]; the period and direction are guessed).
    ctx.fillStyle = "rgba(0,0,0,0.85)";
    const offset = ((ticks / 128) % 1) * SCAN_PERIOD;
    for (let ly = y - SCAN_PERIOD + offset; ly < y + h; ly += SCAN_PERIOD) ctx.fillRect(x, Math.round(ly), w, 1);
    ctx.restore();
    this.host.requestFrame?.();
  }

  // Shape pixels multiplied by an [r, g, b] colour, alpha kept: the vertex colour of the
  // original's draw call [VA 0x4d87c0]; black stays black (cached).
  modulateShape(shape, rgb) {
    const key = rgb.join(",");
    shape.tints ??= new Map();
    let out = shape.tints.get(key);
    if (!out) {
      out = makeCanvas(shape.width, shape.height);
      const src = shape.canvas.getContext("2d").getImageData(0, 0, shape.width, shape.height);
      const px = src.data;
      for (let i = 0; i < px.length; i += 4) {
        px[i] = (px[i] * rgb[0]) / 255;
        px[i + 1] = (px[i + 1] * rgb[1]) / 255;
        px[i + 2] = (px[i + 2] * rgb[2]) / 255;
      }
      out.getContext("2d").putImageData(src, 0, 0);
      shape.tints.set(key, out);
    }
    return out;
  }

  render(now = performance.now()) {
    if (!this.visible) return;
    if (this.loading) return this.renderLoading();
    const { ctx, view } = this;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, this.canvas.width, this.canvas.height);
    // Bars outside the 4:3 frame stay transparent so the room shows at the sides (A14).
    ctx.setTransform(view.scale, 0, 0, view.scale, view.x, view.y);
    ctx.imageSmoothingEnabled = view.scale % 1 !== 0;
    const elapsed = now - (this.screen?.started ?? now) - TRANSITION_DELAY_MS;
    let wallDrawn = false;
    for (const { layout, control } of this.layers()) {
      if (!wallDrawn && layout === this.screen) {
        wallDrawn = true;
        if (this.host.experimentalOriginalPort) this.drawTrackWall(ctx, now);
      }
      const draw = CONTROL_DRAW[control.type];
      if (!draw) continue;
      const fromScreen = layout === this.screen || this.popups?.includes(layout);
      const t = transitionState(fromScreen ? control.attrs.transon : "FADE", elapsed);
      ctx.save();
      ctx.globalAlpha = t.alpha;
      ctx.translate(t.dx + (control.off?.[0] ?? 0), t.dy + (control.off?.[1] ?? 0));
      draw(ctx, control, this, now);
      ctx.restore();
    }
    // Open (or closing) drop-down lists on top, on their own canvas above the 3D cars.
    const top = this.topCtx ?? ctx;
    if (this.topCtx) {
      top.setTransform(1, 0, 0, 1, 0, 0);
      top.clearRect(0, 0, this.host.topCanvas.width, this.host.topCanvas.height);
      top.setTransform(view.scale, 0, 0, view.scale, view.x, view.y);
      top.imageSmoothingEnabled = view.scale % 1 !== 0;
    }
    for (const { control } of this.layers()) {
      if (control.list) drawComboList(top, control, this, now);
    }
    if (elapsed < 600) this.host.requestFrame?.();
  }

  // Interactive controls in hit-test order (front first).
  hitTest(x, y) {
    const layers = this.layers();
    for (let i = layers.length - 1; i >= 0; i--) {
      const { control, layout } = layers[i];
      // Only the top screen (a pop-up when one is open) and the bottom bar take input.
      if (layout !== this.top && layout !== this.bottombar) continue;
      const rect = CONTROL_HIT[control.type]?.(control, this, layout);
      const [lx, ly] = [x - (control.off?.[0] ?? 0), y - (control.off?.[1] ?? 0)];
      if (rect && inRect(rect, lx, ly) && !this.disabled(control, layout)) return control;
    }
    return null;
  }

  disabled(control, layout) {
    // RACE follows canplaygame of the screen: 0 off, 1 on [VA 0x4d8250].
    if (control.type === "BOTTOMBARBUTTON" && control.attrs.callback === "PLAYGAME") {
      const can = attrInt(this.screen?.screenAttrs ?? {}, "canplaygame", 0);
      // 2: enabled by the callback list (virtual +0xa4 of the screen's list [VA 0x4d8250]; not read,
      // Hypothesis: the career garage is not empty, A328).
      if (can === 2) return !this.host.canPlayGame?.();
      return can !== 1;
    }
    if (control.attrs.state === "disabled") return true;
    // Enabled/disabled per frame by the screen (original enable 0x50d880).
    if (this.host.controlState?.(control.attrs.name, control)?.disabled) return true;
    return layout === this.screen?.backdrop;
  }

  pointer(type, event) {
    if (!this.visible) return;
    const rect = this.canvas.getBoundingClientRect();
    const scale = this.canvas.width / Math.max(rect.width, 1);
    const [x, y] = toLayoutPoint(this.view, (event.clientX - rect.left) * scale, (event.clientY - rect.top) * scale);
    // An open list takes the pointer first [VA 0x4c6af0].
    if (this.openList) {
      const c = this.openList;
      const L = comboList(c, this, performance.now());
      const g = L && scrollbarGeometry(L, LIST_ROW_H);
      if (L && this.listPointer(type, event, c, L, g, x, y)) { this.host.requestFrame?.(); return; }
      const inList = L && x >= L.x && x < L.x + L.w && y >= L.y && y < L.y + L.full;
      const row = inList ? L.scroll + Math.floor((y - L.y) / LIST_ROW_H) : -1;
      const entry = L?.items[row];
      const selectable = inList && row < L.items.length && !entry?.sep;
      if (type === "move") c.list.hoverRow = selectable ? row : -1;
      if (type === "up") {
        if (selectable) {
          L.acc?.select?.(entry?.index ?? row);
          this.host.onChange?.(c.attrs.accessor, c);
          this.closeList();
        } else {
          const g = comboGeometry(c, this);
          const onBar = inRect({ x: g.x, y: g.y, w: g.w, h: g.h }, x, y);
          this.closeList();
          if (onBar) { this.host.requestFrame?.(); return; }
        }
      }
      if (type !== "up") { this.host.requestFrame?.(); return; }
    }
    if (this.careerPointer(type, event, x, y)) { this.host.requestFrame?.(); return; }
    const hit = this.hitTest(x, y);
    if (type === "move") {
      if (hit !== this.hover) { this.hover = hit; this.hoverStarted = performance.now(); }
    } else if (type === "down") {
      this.pressed = hit;
    } else if (type === "up") {
      if (hit && hit === this.pressed) this.activate(hit, x);
      else if (!hit && !this.pressed) this.host.onCarClick?.(x, y, this.screen);
      this.pressed = null;
    }
    this.canvas.style.cursor = hit ? "pointer" : "default";
    this.host.requestFrame?.();
  }

  // Scrollbar and touch-drag handling of an open list (web plumbing, A321). Returns true when
  // the event was consumed (no row select, no close).
  listPointer(type, event, c, L, g, x, y) {
    const st = c.list;
    const drag = this.sbDrag;
    if (type === "down") {
      this.endListDrag();
      const part = scrollbarHit(g, x, y);
      if (part) {
        this.sbDrag = { part, grab: y - g.thumbY, y, pointerId: event.pointerId };
        try { this.canvas.setPointerCapture?.(event.pointerId); } catch { /* not capturable */ }
        if (part !== "thumb") this.repeatStep(c, part, true);
        return true;
      }
      if (event.pointerType === "touch" && x >= L.x && x < L.x + L.w && y >= L.y && y < L.y + L.full) {
        this.bodyDrag = { y, scroll: st.scroll ?? 0, moved: false };
      }
      return false;
    }
    if (type === "move") {
      if (drag) {
        drag.y = y;
        if (drag.part === "thumb" && g) st.scroll = scrollForThumbDrag(g, y, drag.grab);
        return true;
      }
      const body = this.bodyDrag;
      if (body && g && (body.moved || Math.abs(y - body.y) > 6)) {
        body.moved = true;
        st.hoverRow = -1;
        st.scroll = clampScroll(g, body.scroll - (y - body.y) / LIST_ROW_H);
        return true;
      }
      return false;
    }
    if (type === "up") {
      const moved = this.bodyDrag?.moved;
      if (drag || moved) { this.endListDrag(); return true; }
      this.endListDrag();
      return scrollbarHit(g, x, y) !== null; // a stray release on the bar never selects
    }
    return false;
  }

  // Arrow and track press repeat: first step at once, then 350 ms, then every 60 ms while the
  // pointer stays on the same part (a track page stops once the thumb reaches the pointer).
  repeatStep(c, part, first) {
    const drag = this.sbDrag;
    if (!drag || drag.part !== part) return;
    const L = comboList(c, this, performance.now());
    const g = L && scrollbarGeometry(L, LIST_ROW_H);
    if (!g) return;
    if (!first && part.startsWith("track") && scrollbarHit(g, g.x + 1, drag.y) !== part) return;
    c.list.scroll = clampScroll(g, (c.list.scroll ?? 0) + scrollStep(g, part));
    this.host.requestFrame?.();
    drag.timer = setTimeout(() => this.repeatStep(c, part, false), first ? 350 : 60);
  }

  endListDrag() {
    if (this.sbDrag) {
      clearTimeout(this.sbDrag.timer);
      try { this.canvas.releasePointerCapture?.(this.sbDrag.pointerId); } catch { /* already released */ }
    }
    this.sbDrag = null;
    this.bodyDrag = null;
  }

  // ---- career-screen controls (ListBox, CarSettingButton, CarSettingSlider) ----
  // Returns true when the event was consumed.
  careerPointer(type, event, x, y) {
    const drag = this.ctlDrag;
    if (type === "move" && drag) {
      const [lx, ly] = [x - (drag.c.off?.[0] ?? 0), y - (drag.c.off?.[1] ?? 0)];
      drag.y = ly;
      if (drag.kind === "thumb") this.listSetFirst(drag.c, firstForThumb(drag.bar, drag.range, ly, drag.grab));
      else if (drag.kind === "slider") this.sliderSet(drag.c, lx);
      return true;
    }
    if (type === "up" && drag) {
      this.endCtlDrag();
      return true;
    }
    if (type === "move") {
      const hit = this.hitTest(x, y);
      if (hit?.type === "LISTBOX") {
        const L = listboxState(hit, this);
        const [lx, ly] = [x - (hit.off?.[0] ?? 0), y - (hit.off?.[1] ?? 0)];
        hit.lb.hoverRow = L && lx < L.x + L.layout.rowW ? rowAt(L.rows, hit.lb.first, L.layout.visibleH, ly - L.y) : -1;
        hit.lb.barHover = L?.layout.hasBar ? barHit(L.bar, lx, ly) : null;
      }
      for (const c of this.screen?.controls ?? []) if (c.lb && c !== hit) { c.lb.hoverRow = -1; c.lb.barHover = null; }
      return false;
    }
    if (type !== "down") return false;
    const hit = this.hitTest(x, y);
    if (!hit) return false;
    const [lx, ly] = [x - (hit.off?.[0] ?? 0), y - (hit.off?.[1] ?? 0)];
    const acc = this.host.accessor?.(hit.attrs.accessor);
    if (hit.type === "CARSETTINGBUTTON") {
      const step = attrInt(hit.attrs, "step", 1);
      const rep = makeRepeater(() => { acc?.step?.(step); this.host.onChange?.(hit.attrs.accessor, hit); this.host.requestFrame?.(); });
      this.ctlDrag = { kind: "button", c: hit, rep };
      this.capture(event);
      rep.start();
      return true;
    }
    if (hit.type === "CARSETTINGSLIDER") {
      this.ctlDrag = { kind: "slider", c: hit };
      this.capture(event);
      this.sliderSet(hit, lx);
      return true;
    }
    if (hit.type === "LISTBOX") {
      const L = listboxState(hit, this);
      if (!L) return true;
      const part = L.layout.hasBar ? barHit(L.bar, lx, ly) : null;
      if (part === "up" || part === "down") {
        const dir = part === "up" ? -1 : 1;
        const rep = makeRepeater(() => this.listSetFirst(hit, hit.lb.first + dir));
        this.ctlDrag = { kind: "arrow", c: hit, part, rep };
        this.capture(event);
        rep.start();
      } else if (part === "thumb") {
        this.ctlDrag = { kind: "thumb", c: hit, bar: L.bar, range: L.range, grab: ly - L.bar.thumb.y, y: ly };
        this.capture(event);
      } else if (part === "track") {
        this.listSetFirst(hit, firstForTrackClick(L.bar, L.range, ly));
      } else {
        // Row click on press (selectmode 0): select, then notify; no sound (`disablesound=`).
        const row = rowAt(L.rows, hit.lb.first, L.layout.visibleH, ly - L.y);
        const r = L.rows[row];
        if (row >= 0 && r?.selectable !== false) {
          L.acc?.selectRow?.(row);
          this.host.onChange?.(hit.attrs.accessor, hit);
        }
        this.ctlDrag = { kind: "row", c: hit };
      }
      this.pressed = null;
      return true;
    }
    return false;
  }

  capture(event) {
    try { this.canvas.setPointerCapture?.(event.pointerId); } catch { /* not capturable */ }
  }

  endCtlDrag() {
    const d = this.ctlDrag;
    d?.rep?.stop();
    this.ctlDrag = null;
  }

  listSetFirst(c, first) {
    const L = listboxState(c, this);
    if (L) c.lb.first = clampFirst(first, L.range);
  }

  sliderSet(c, lx) {
    const acc = this.host.accessor?.(c.attrs.accessor);
    const count = acc?.count?.() ?? 0;
    if (!acc?.select || count < 2) return;
    const [x] = attrPair(c.attrs, "pos");
    const i = sliderIndexAt(lx - x, count, attrInt(c.attrs, "width", 90), SLIDER_KNOB_W);
    if (i !== acc.index?.()) { acc.select(i); this.host.onChange?.(c.attrs.accessor, c); }
  }

  wheel(event) {
    // Web plumbing: the original ListBox has no mouse wheel; it scrolls the list under the pointer.
    if (!this.openList && this.hover?.type === "LISTBOX") {
      this.listSetFirst(this.hover, (this.hover.lb?.first ?? 0) + Math.sign(event.deltaY));
      this.host.requestFrame?.();
      return;
    }
    const c = this.openList;
    if (!c?.list) return;
    const L = comboList(c, this, performance.now());
    const rows = Math.floor(L.full / LIST_ROW_H);
    c.list.scroll = Math.max(0, Math.min(L.items.length - rows, (c.list.scroll ?? 0) + Math.sign(event.deltaY)));
    this.host.requestFrame?.();
  }

  // ComboBox click [VA 0x4c6af0]: on the label part run callback/destination, else step the
  // accessor; on the value part open the list (0.125 s), scrolled to the current item.
  comboClick(control, x) {
    const g = comboGeometry(control, this);
    const a = control.attrs;
    const acc = this.host.accessor?.(a.accessor);
    if (g.labelW && x < g.x + g.labelW) {
      if (a.callback || a.destination) return false;
      acc?.step?.(1);
      this.host.onChange?.(a.accessor, control);
      return true;
    }
    const items = acc?.items?.() ?? [];
    const rows = Math.floor(Math.min(items.length * LIST_ROW_H, attrInt(a, "selectionboxmaxheight", 160)) / LIST_ROW_H);
    const current = Math.max(0, acc?.index?.() ?? 0);
    control.list = { opened: performance.now(), closing: false, hoverRow: -1,
      scroll: Math.max(0, Math.min(items.length - rows, current - Math.floor(rows / 2))) };
    this.openList = control;
    return true;
  }

  // GOTOBUTTON: callback first, then destination with its stack offset [VA 0x4c9470].
  async activate(control, x = 0) {
    const a = control.attrs;
    if ((control.type === "COMBOBOXSLIDER" || control.type === "COLORBOX") && this.comboClick(control, x)) return;
    this.host.onSound?.(5); // button click [VA 0x4c9470]
    const callback = (a.callback || "").toUpperCase();
    // GOBACK: a screen's callback list may refuse to leave (car setup 0x4f1ce0) before the pop.
    if (callback === "GOBACK") return this.host.onAction?.("GOBACK", control, this) === true ? undefined : this.back();
    if (callback && this.host.onAction?.(callback, control, this) === true) return;
    if (a.destination) {
      const dest = a.destination.toLowerCase();
      if (this.host.onAction?.(`GOTO:${dest}`, control, this) === true) return;
      await this.goto(dest, attrInt(a, "offset", 0));
    }
  }
}

// 45 loading-screen tiles over 640x480: 20 of 32 px, 10 of 64 px, 3 rows of 5 of 128 px
// [VA 0x4a4a70; data Art/era*.fsh, loadscrn.fsh].
export function loadingTileLayout() {
  const out = [];
  let i = 0;
  for (let x = 0; x < 640; x += 32) out.push([i++, x, 0]);
  for (let x = 0; x < 640; x += 64) out.push([i++, x, 32]);
  for (let y = 96; y < 480; y += 128) for (let x = 0; x < 640; x += 128) out.push([i++, x, y]);
  return out;
}

// ---- drawing ---------------------------------------------------------------------------

export function textWidth(font, text) {
  if (!font) return 0;
  let w = 0;
  for (const ch of text) w += (font.glyphs.get(ch.charCodeAt(0)) ?? font.glyphs.get(32))?.advance ?? 0;
  return w;
}

export function drawText(ctx, fe, font, text, x, y, color) {
  if (!font || !text) return;
  const atlas = fe.assets.tintedAtlas(font, cssColor(color));
  let pen = x;
  for (const ch of text) {
    const g = font.glyphs.get(ch.charCodeAt(0)) ?? font.glyphs.get(32);
    if (!g) continue;
    if (g.w > 0 && g.h > 0 && ch !== " ") ctx.drawImage(atlas, g.x, g.y, g.w, g.h, pen + g.xo, y + g.yo, g.w, g.h);
    pen += g.advance;
  }
}

// PICTURE: shape `shapeIndex` at `pos`, native size; flip bit 0 mirrors x, bit 1 mirrors y.
function drawShape(ctx, shape, x, y, flip = 0) {
  if (!shape?.canvas) return;
  ctx.save();
  ctx.translate(x + (flip & 1 ? shape.width : 0), y + (flip & 2 ? shape.height : 0));
  ctx.scale(flip & 1 ? -1 : 1, flip & 2 ? -1 : 1);
  ctx.drawImage(shape.canvas, 0, 0);
  ctx.restore();
}

function drawPicture(ctx, c) {
  const [x, y] = attrPair(c.attrs, "pos");
  drawShape(ctx, c.shapes?.[attrInt(c.attrs, "shapeindex", 0)], x, y, attrInt(c.attrs, "flip", 0));
}

// NFS5.HUD (FEHudDisplayControl, display.lay): preview of the selected HUD layout drawn from
// FEData/Art/hud.fsh [VA 0x4cb970]; the draw list comes from host.hudPreview(sizes).
function drawHudPreview(ctx, c, fe) {
  const [x, y] = attrPair(c.attrs, "pos");
  const art = c.hudArt;
  if (!art) return;
  const draws = fe.host.hudPreview?.(i => [art[i]?.width ?? 0, art[i]?.height ?? 0]) ?? [];
  for (const d of draws) {
    const sh = art[d.shape];
    if (sh?.canvas) ctx.drawImage(sh.canvas, x + d.x, y + d.y, d.w, d.h);
  }
}

function buttonState(c, fe, layout) {
  if (fe.disabled(c, layout ?? fe.screen)) return "disabled";
  if (fe.hover === c) return "hover";
  return "normal";
}

// GOTOBUTTON [data GoToButton.ctr; VA 0x4c90c0].
function drawGotoButton(ctx, c, fe) {
  const a = c.attrs;
  const [x, y] = attrPair(a, "pos");
  const w = attrInt(a, "width", 157);
  const h = attrInt(a, "height", 18);
  const state = buttonState(c, fe);
  const color = parseColor(state === "hover" ? a.hovercolor : state === "disabled" ? a.disabledcolor : a.maincolor,
    state === "hover" ? 0xffffbb00 : state === "disabled" ? 0x30ff0000 : 0xffbc0000);
  if (attrInt(a, "dropshadow", 1) === 1) {
    ctx.fillStyle = "rgba(0,0,0,0.5)"; // shadow box offset 4,4 [VA 0x520f00]; colour: A17
    ctx.fillRect(x + 4, y + 4, w, h);
  }
  // Stems: 1 px lines at the left/right edge from the top, stem + height long [VA 0x4c90c0].
  ctx.fillStyle = cssColor(color);
  const left = attrInt(a, "stemleftheight", 0);
  const right = attrInt(a, "stemrightheight", 0);
  if (left > 0) ctx.fillRect(x, y, 1, left + h);
  if (right > 0) ctx.fillRect(x + w - 1, y, 1, right + h);
  ctx.fillRect(x + 1, y + 1, w - 2, h - 2);
  // Glint (glintybox): a lighter top band stands in for the glint animator (A17).
  if (state !== "disabled") {
    const glint = ctx.createLinearGradient(0, y + 1, 0, y + h - 1);
    glint.addColorStop(0, "rgba(255,255,255,0.35)");
    glint.addColorStop(0.5, "rgba(255,255,255,0.05)");
    glint.addColorStop(1, "rgba(0,0,0,0.15)");
    ctx.fillStyle = glint;
    ctx.fillRect(x + 1, y + 1, w - 2, h - 2);
  }
  const medium = attrInt(a, "medium", 0);
  const text = fe.assets.string(a.stringid);
  const white = parseColor(state === "disabled" ? "0x30ffffff" : "0xffffffff");
  if (medium === 0) drawText(ctx, fe, c.fonts["UniversC11b.ffn"], text, x + 5, y + 2, white);
  else if (medium & 1) {
    const f = c.fonts["UniversC11m.ffn"];
    drawText(ctx, fe, f, text, x + Math.floor((w - textWidth(f, text)) / 2), y + 2, white);
  } else {
    const f = c.fonts["Univers8b.ffn"];
    drawText(ctx, fe, f, text, medium & 4 ? x + 5 : x + Math.floor((w - textWidth(f, text)) / 2), y + 2, white);
  }
  return { w, h, x, y };
}

// ---- ComboBoxSlider / ColorBox (FEComboBox, docs/re/frontend.md "Drop-down lists") ----
// host.accessor(name) returns {text(), items() -> [string], index(), select(i), step(d),
// color?() -> css} or null.

const LIST_OPEN_MS = 16 * 1000 / 128;   // 16 ticks at 128 Hz [VA 0x4c5460]
const LIST_ROW_H = 13;                   // Univers8b line height (Hypothesis)

function comboGeometry(c, fe) {
  const a = c.attrs;
  const [x, y] = attrPair(a, "pos");
  const w = attrInt(a, "width", 100);
  const h = attrInt(a, "height", 18);
  const small = attrInt(a, "usesmallfont", 0) === 1;
  const labelFont = c.fonts[small ? "Univers8b.ffn" : "UniversC11b.ffn"];
  const label = attrInt(a, "nolabel", 0) & 1 ? "" : fe.assets.string(a.stringid);
  // Divider at the end of the label (+0x1f0): label width plus the 5 px inset each side
  // (Hypothesis).
  const labelW = label ? 5 + textWidth(labelFont, label) + 5 : 0;
  return { x, y, w, h, label, labelFont, labelW };
}

function comboList(c, fe, now) {
  const st = c.list;
  if (!st) return null;
  const g = comboGeometry(c, fe);
  const acc = fe.host.accessor?.(c.attrs.accessor);
  // Car lists give rows {year, text, index} with separator rows {sep, text} between classes.
  const items = acc?.rows?.() ?? acc?.items?.() ?? [];
  const t = Math.min(1, Math.max(0, (now - st.opened) / LIST_OPEN_MS));
  const k = st.closing ? 1 - t : t;
  const full = Math.min(items.length * LIST_ROW_H, attrInt(c.attrs, "selectionboxmaxheight", 160));
  const boxW = attrInt(c.attrs, "selectionboxwidth", 0) || g.w;
  const dir = c.attrs.selectionboxslidedirection === "" ? 0 : attrInt(c.attrs, "selectionboxslidedirection", -1);
  const w = dir === 0 ? g.w : g.w + (boxW - g.w) * k;
  const x = dir < 0 ? g.x + g.w - w : g.x;
  return { x, y: g.y + g.h, w, h: full * k, full, items, acc, k, scroll: st.scroll ?? 0 };
}

function drawComboBox(ctx, c, fe, now) {
  const a = c.attrs;
  const g = comboGeometry(c, fe);
  const { x, y, w, h } = g;
  const disabled = fe.disabled(c, fe.screen);
  const open = Boolean(c.list);
  const hover = !disabled && (fe.hover === c || open);
  // Bar colours [VA 0x4c5810, 0x4d87b0, 0x4d87c0].
  const bar = parseColor(disabled ? "0x30ff0000" : hover ? "0xffffbb00" : "0xffbc0000");
  if (attrInt(a, "dropshadow", 1) === 1) {
    ctx.fillStyle = "rgba(0,0,0,0.5)"; // A17
    ctx.fillRect(x + 4, y + 4, w, h);
  }
  ctx.fillStyle = "#000"; // stems are black [VA 0x4d87e0]
  const left = attrInt(a, "stemleftheight", 0);
  const right = attrInt(a, "stemrightheight", 0);
  if (left > 0) ctx.fillRect(x, y, 1, h + left);
  if (right > 0) ctx.fillRect(x + w, y, 1, h + right);
  ctx.fillStyle = cssColor(bar);
  ctx.fillRect(x, y, w, h);
  if (!hover) {
    // Shading pass when not hovered [VA 0x521810]: a gradient stands in (A17).
    const shade = ctx.createLinearGradient(0, y, 0, y + h);
    shade.addColorStop(0, "rgba(255,255,255,0.30)");
    shade.addColorStop(0.5, "rgba(255,255,255,0.04)");
    shade.addColorStop(1, "rgba(0,0,0,0.18)");
    ctx.fillStyle = shade;
    ctx.fillRect(x, y, w, h);
  }
  ctx.strokeStyle = "#000";
  ctx.lineWidth = 1;
  ctx.strokeRect(x + 0.5, y + 0.5, w - 1, h - 1);
  if (g.labelW) ctx.fillRect(x + g.labelW, y, 1, h);
  drawText(ctx, fe, g.labelFont, g.label, x + 5, y + 2, parseColor("0xffffffff"));
  const acc = fe.host.accessor?.(a.accessor);
  // `usesmallfont=1` (display.lay): the value in the small font too, so it fits the 15 px bar
  // (Hypothesis: the original's small-font path is not read).
  // Hypothesis, behind the experimental feature (evidence gate).
  const smallValue = attrInt(a, "usesmallfont", 0) === 1 && fe.host.experimental?.();
  const valueFont = c.fonts[smallValue ? "Univers8b.ffn" : "UniversC11m.ffn"];
  const value = acc?.text?.() ?? "";
  const valueColor = parseColor(disabled ? "0x30000000" : "0xff000000");
  const valueW = textWidth(valueFont, value);
  const room = w - (g.labelW || 0) - 24 - (c.type === "COLORBOX" ? 30 : 0);
  if (valueW > room) {
    // The Quick Race car names are the 50-byte display names (A126): a value wider than the
    // bar is clipped to the area right of the divider, starting at its left end.
    ctx.save();
    ctx.beginPath();
    ctx.rect(x + (g.labelW || 0) + 2, y, room + 8, h);
    ctx.clip();
    drawText(ctx, fe, valueFont, value, x + (g.labelW || 0) + 5, y + 2, valueColor);
    ctx.restore();
  } else {
    drawText(ctx, fe, valueFont, value, x + w - 12 - valueW - (c.type === "COLORBOX" ? 30 : 0), y + 2, valueColor);
  }
  if (c.type === "COLORBOX" && acc?.color) {
    ctx.fillStyle = acc.color();
    ctx.fillRect(x + w - 40, y + 4, 20, 10);
    ctx.strokeRect(x + w - 40 + 0.5, y + 4 + 0.5, 19, 9);
  }
  const arrow = c.arrow?.[14]; // weeicons.fsh shape 14 "bard"
  if (arrow) drawShape(ctx, arrow, x + w - arrow.width - 3, y + Math.floor((h - arrow.height) / 2) + 1);
}

// The open list, drawn above everything (the control is brought to front, VA 0x528850).
function drawComboList(ctx, c, fe, now) {
  const L = comboList(c, fe, now);
  if (!L || L.h < 1) {
    if (c.list?.closing) c.list = null;
    return;
  }
  // Gouraud fill: 0xFFFFBB00 at the top to a blend with 0xB282A8B0 by height [VA 0x4d96b0].
  const grad = ctx.createLinearGradient(0, L.y, 0, L.y + L.h);
  grad.addColorStop(0, "rgba(255,187,0,1)");
  const m = L.full > 0 ? L.h / L.full : 0;
  grad.addColorStop(1, `rgba(${Math.round(255 + (130 - 255) * m)},${Math.round(187 + (168 - 187) * m)},${Math.round(0 + 176 * m)},${(1 + (0xb2 / 255 - 1) * m).toFixed(3)})`);
  ctx.fillStyle = grad;
  ctx.fillRect(L.x, L.y, L.w, L.h);
  ctx.save();
  ctx.beginPath();
  ctx.rect(L.x, L.y, L.w, L.h);
  ctx.clip();
  const font = c.fonts["Univers8b.ffn"];
  const current = L.acc?.index?.() ?? -1;
  const carRows = L.items.some(r => typeof r === "object");
  const yearW = 26;
  const textRight = L.x + L.w - (carRows && L.items.length * LIST_ROW_H > L.full ? 14 : 0);
  if (carRows) {
    // Year column: a darker strip left of the names (original car lists, A234).
    ctx.fillStyle = "rgba(120,70,0,0.28)";
    ctx.fillRect(L.x + 1, L.y, yearW, L.h);
    ctx.fillStyle = "rgba(0,0,0,0.85)";
    ctx.fillRect(L.x + 1 + yearW, L.y, 1, L.h);
  }
  for (let i = L.scroll, row = 0; i < L.items.length; i++, row++) {
    const ry = L.y + row * LIST_ROW_H;
    if (ry > L.y + L.h) break;
    const entry = L.items[i];
    if (entry?.sep) {
      // Class separator: a raised beige band with the class name centred.
      const band = ctx.createLinearGradient(0, ry, 0, ry + LIST_ROW_H);
      band.addColorStop(0, "#efe6c8");
      band.addColorStop(1, "#a89c76");
      ctx.fillStyle = band;
      ctx.fillRect(L.x + 1, ry + 1, textRight - L.x - 1, LIST_ROW_H - 2);
      ctx.fillStyle = "#000";
      ctx.fillRect(L.x + 1, ry, textRight - L.x - 1, 1);
      ctx.fillRect(L.x + 1, ry + LIST_ROW_H - 1, textRight - L.x - 1, 1);
      const tw = textWidth(font, entry.text);
      drawText(ctx, fe, font, entry.text, Math.floor((L.x + textRight) / 2 - tw / 2), ry + 1, parseColor("0xff000000"));
      continue;
    }
    const hovered = c.list && !c.list.closing && c.list.hoverRow === i;
    if (hovered) {
      ctx.fillStyle = "rgba(200,40,20,1)";
      ctx.fillRect(L.x + 1, ry, textRight - L.x - 1, LIST_ROW_H);
    } else if ((c.type === "COLORBOX" || carRows) && (entry?.index ?? i) === current) {
      ctx.fillStyle = carRows ? "rgba(200,40,20,0.55)" : "rgba(255,187,0,1)";
      ctx.fillRect(L.x + 1, ry, textRight - L.x - 1, LIST_ROW_H);
    }
    if (L.acc?.colorAt) {
      // ColorBox rows: colour swatches (row drawing vtbl +0x3c not read, A17).
      ctx.fillStyle = L.acc.colorAt(i);
      ctx.fillRect(L.x + 4, ry + 2, L.w - 8, LIST_ROW_H - 4);
      ctx.strokeStyle = "#000";
      ctx.strokeRect(L.x + 4.5, ry + 2.5, L.w - 9, LIST_ROW_H - 5);
    } else if (typeof entry === "object") {
      drawText(ctx, fe, font, entry.year, L.x + 4, ry + 1, parseColor(hovered ? "0xffffffff" : "0xffffe9a0"));
      drawText(ctx, fe, font, entry.text, L.x + yearW + 5, ry + 1, parseColor(hovered ? "0xffffffff" : "0xff000000"));
    } else {
      drawText(ctx, fe, font, entry, L.x + 1 + 3, ry + 1, parseColor(hovered ? "0xffffffff" : "0xff000000"));
    }
  }
  ctx.restore();
  if (L.items.length * LIST_ROW_H > L.full) {
    // Scrollbar when clamped to 160 px [VA 0x4db530]: light track with arrow buttons and a thumb,
    // drawn simplified (A17); geometry shared with the pointer hit test (A321).
    const sb = scrollbarGeometry(L, LIST_ROW_H);
    const { x: bx, w: bw, btn, thumbH, thumbY } = sb;
    ctx.fillStyle = "#c9dcf0";
    ctx.fillRect(bx, L.y, bw, L.h);
    ctx.fillStyle = "#e8b030";
    ctx.fillRect(bx, L.y, bw, btn);
    ctx.fillRect(bx, L.y + L.h - btn, bw, btn);
    ctx.fillStyle = "#000";
    ctx.beginPath();
    ctx.moveTo(bx + 6, L.y + 3); ctx.lineTo(bx + 9, L.y + 8); ctx.lineTo(bx + 3, L.y + 8); ctx.fill();
    ctx.beginPath();
    ctx.moveTo(bx + 6, L.y + L.h - 3); ctx.lineTo(bx + 9, L.y + L.h - 8); ctx.lineTo(bx + 3, L.y + L.h - 8); ctx.fill();
    ctx.fillStyle = "#f4c24a";
    ctx.fillRect(bx + 1, thumbY, bw - 2, thumbH);
    ctx.strokeStyle = "#000";
    ctx.strokeRect(bx + 1.5, thumbY + 0.5, bw - 3, thumbH - 1);
  }
  ctx.strokeStyle = "#000";
  ctx.strokeRect(L.x + 0.5, L.y + 0.5, L.w - 1, L.h - 1);
  if (L.k < 1) fe.host.requestFrame?.();
}

// AccessorWatch: accessor text in Univers8b, white; align 0 left, 1 centred, 2 right
// [data accessor Watch.ctr; VA 0x4bcf90].
function drawAccessorWatch(ctx, c, fe) {
  const [x, y] = attrPair(c.attrs, "pos");
  const font = c.fonts.own ?? c.fonts["Univers8b.ffn"];
  const text = fe.host.accessor?.(c.attrs.accessor)?.text?.() ?? "";
  const w = textWidth(font, text);
  const align = attrInt(c.attrs, "align", 0);
  drawText(ctx, fe, font, text, x - Math.floor((w / 2) * align), y, parseColor(c.attrs.forecolor, 0xffffffff));
}

// Word-wrapped accessor text, centred on the control's width when align is 1 (Evolution event
// description). Wrapping at spaces within `size`; line pitch = font line height.
export function wrapText(font, text, maxWidth) {
  const lines = [];
  let line = "";
  for (const word of text.split(/\s+/).filter(Boolean)) {
    const next = line ? `${line} ${word}` : word;
    if (line && textWidth(font, next) > maxWidth) { lines.push(line); line = word; } else line = next;
  }
  if (line) lines.push(line);
  return lines;
}

function drawWordWrapWatch(ctx, c, fe) {
  const [x, y] = attrPair(c.attrs, "pos");
  const [w] = attrPair(c.attrs, "size", [200, 40]);
  const font = c.fonts.own;
  const text = fe.host.accessor?.(c.attrs.accessor)?.text?.() ?? "";
  const align = attrInt(c.attrs, "align", 0);
  const color = parseColor(c.attrs.forecolor, 0xffffffff);
  wrapText(font, text, w).forEach((line, i) => {
    const lw = textWidth(font, line);
    const left = align === 1 ? x + Math.floor((w - lw) / 2) : align === 2 ? x + w - lw : x;
    drawText(ctx, fe, font, line, left, y + i * (font?.lineHeight ?? 12), color);
  });
}

// TrackSmall2dSpline (FETrackSmall2DSpline, class vtable 0x5b8128; update 0x4fcb40, draw
// 0x4fcd80): per race of the event the `<track>SpSm.fsh` shapes 0 (map), 1 and 2 (flags) are
// loaded; the map of the race at index t>>8 is drawn in yellow 0xffbb00 with a fading alpha, its
// flag (shape 2 when the race is reversed, else 1) in white, and below the list of "-" and the
// capital names at x 352/356, y 280 + 15 i, the current one yellow, the others white. The map
// is the shape's pixels modulated by the colour (the black shadow stays black). The shape
// positions are the header values (matches the reference); the bit that shifts the flag when
// race +0x3a5 is set (mirror?) is not ported (A221).
const LIST = { x: 352, nameX: 356, y: 280, pitch: 15 };
function drawTrackSpline(ctx, c, fe, now) {
  const info = fe.host.trackPicture?.(fe.screen?.name);
  if (!info?.races?.length) return;
  if (fe.splineKey !== info.key) { fe.splineKey = info.key; fe.splineStart = now; }
  const ticks = (now - fe.splineStart) * WALL_TICKS_PER_SECOND / 1000;
  const { index, alpha } = splineCycle(ticks, info.races.length);
  const race = info.races[index];
  const map = smallMap(fe.trackPack(race.sm), race.direction);
  if (map) {
    ctx.save();
    ctx.globalAlpha *= alpha / 255;
    ctx.drawImage(fe.modulateShape(map.map, SPLINE_YELLOW), map.x, map.y);
    if (map.flag) ctx.drawImage(fe.modulateShape(map.flag.shape, SPLINE_WHITE), map.flag.x, map.flag.y);
    ctx.restore();
  }
  const font = c.fonts["Univers8b.ffn"];
  info.races.forEach((r, i) => {
    const color = parseColor(i === index ? "0xffffbb00" : "0xffffffff");
    const y = LIST.y + i * LIST.pitch;
    drawText(ctx, fe, font, "-", LIST.x, y, color);
    drawText(ctx, fe, font, r.name, LIST.nameX, y, color);
  });
  fe.host.requestFrame?.();
}

// GouraudIndicatorBar (`carcompare.lay`): the value of `CarCompare.Data(<othersource>)` as a bar
// of `size` with the colours c0/c50/c100 as a gradient along the bar; `goingleft` grows it from
// the right end. The scale (100 = full) and the gradient are guesses (A231); the control's
// drawing function [FEGouraudIndicatorBar] is not decompiled.
function drawGouraudIndicatorBar(ctx, c, fe) {
  const a = c.attrs;
  // The garage condition bar names its accessor (`OwnedCars.Car(OVERALLDAMAGE)`); car compare uses othersource.
  const acc = fe.host.accessor?.(a.accessor || `CarCompare.Data(${a.othersource})`);
  if (!acc?.value) return;
  const [x, y] = attrPair(a, "pos");
  const [w, h] = attrPair(a, "size", [110, 6]);
  const len = Math.round(Math.max(0, Math.min(100, acc.value())) / 100 * w);
  if (len <= 0) return;
  const left = attrInt(a, "goingleft", 0) === 1;
  const x0 = left ? x + w - len : x;
  // The gradient belongs to the whole bar (c0 at `pos.x`, c100 at the far end), the value clips it:
  // original screenshot: the base end is light blue, the tip of a long bar orange (A231).
  const grad = ctx.createLinearGradient(x, 0, x + w, 0);
  grad.addColorStop(0, cssColor(parseColor(a.c0, 0xff0000ff)));
  grad.addColorStop(0.5, cssColor(parseColor(a.c50, 0xff0000ff)));
  grad.addColorStop(1, cssColor(parseColor(a.c100, 0xff0000ff)));
  ctx.fillStyle = grad;
  ctx.fillRect(x0, y, len, h);
}

// CarLogo: shapes 2*index and 2*index+1 of the car's logo pack side by side, centred
// vertically in the control [VA 0x4c1660, 0x4c1b70]; the glint sweep is not drawn (A17).
function drawCarLogo(ctx, c, fe) {
  const logo = fe.host.carLogo?.(c.attrs.accessor, c.attrs.othersource);
  const pack = logo && fe.logoPacks?.get(logo.pack.toLowerCase());
  if (!pack) {
    if (logo && !fe.logoPacks?.has(logo.pack.toLowerCase())) fe.loadLogoPack(logo.pack);
    return;
  }
  const [x, y] = attrPair(c.attrs, "pos");
  const a = pack[logo.shape];
  const b = pack[logo.shape + 1];
  if (!a) return;
  const total = a.width + (b && b.height > 1 ? b.width : 0);
  const align = attrInt(c.attrs, "align", 0);
  const left = x - (align === 1 ? total / 2 : align === 2 ? total : 0);
  // Centre 4 px below `pos`: measured on the original Quick Race screenshot ("turbo" centre at
  // y 429 for pos y 426; centring in the 100x60 box put it 26 px too low, under the bottom
  // bar). The draw function 0x4c1b70 is not in the decompile (A233).
  const top = y + 4 - Math.floor(a.height / 2);
  drawShape(ctx, a, left, top);
  if (b && b.height > 1) drawShape(ctx, b, left + a.width, top);
}

// ExtraCircle: 8 parts of extracircle.fsh at fixed positions [data extracircle.ctr].
const EXTRA_CIRCLE = [[313, 99], [387, 115], [452, 147], [505, 211], [504, 275], [434, 339], [320, 413], [320, 414]];
function drawExtraCircle(ctx, c) {
  EXTRA_CIRCLE.forEach(([x, y], i) => drawShape(ctx, c.extra?.[i], x, y));
}

// GouraudBox: quad with corner colours cUL/cUR/cBL/cBR [VA 0x4c9f30]; drawn as rows of
// horizontal gradients (corner offsets ignored, A17).
function drawGouraudBox(ctx, c) {
  const a = c.attrs;
  const [x, y] = attrPair(a, "pos");
  const [w, h] = attrPair(a, "size", [50, 50]);
  const ul = parseColor(a.cul, 0), ur = parseColor(a.cur, 0), bl = parseColor(a.cbl, 0), br = parseColor(a.cbr, 0);
  const mix = (p, q, t) => ({ a: p.a + (q.a - p.a) * t, r: p.r + (q.r - p.r) * t, g: p.g + (q.g - p.g) * t, b: p.b + (q.b - p.b) * t });
  for (let row = 0; row < h; row++) {
    const t = h > 1 ? row / (h - 1) : 0;
    const l = mix(ul, bl, t), r = mix(ur, br, t);
    const grad = ctx.createLinearGradient(x, 0, x + w, 0);
    grad.addColorStop(0, cssColor(l));
    grad.addColorStop(1, cssColor(r));
    ctx.fillStyle = grad;
    ctx.fillRect(x, y + row, w, 1);
  }
}

// GlintyLine: the line in its colour; the moving glint is not drawn (A17) [VA 0x51faa0].
function drawGlintyLine(ctx, c) {
  const [x, y] = attrPair(c.attrs, "pos");
  const [w, h] = attrPair(c.attrs, "size", [1, 1]);
  ctx.fillStyle = cssColor(parseColor(c.attrs.color, 0xff000000));
  ctx.fillRect(x, y, Math.max(1, w), Math.max(1, h));
}

function drawHeader(ctx, c, fe) {
  drawText(ctx, fe, c.fonts["Univers17b.ffn"], fe.assets.string(c.attrs.stringid), 6, 4, parseColor("0xffffffff"));
}

function drawLabel(ctx, c, fe) {
  // The cash label belongs to the career account box (FEBottomBarMenu binds ID_CASHBKGD and
  // ID_ACCOUNTTHINGY [VA 0x4d7fd0]); outside the career it is not shown.
  if (c.attrs.name === "ID_ACCOUNTTHINGY" && !fe.host.career?.()) return;
  const [x, y] = attrPair(c.attrs, "pos");
  const font = c.fonts.own;
  const text = c.attrs.name === "ID_ACCOUNTTHINGY" && fe.host.cashText ? fe.host.cashText() : fe.assets.string(c.attrs.stringid);
  const align = attrInt(c.attrs, "align", 0);
  const w = textWidth(font, text);
  // Same convention as the text parts: x - width/2 * align (0 left, 1 centred, 2 right).
  const left = x - Math.floor((w / 2) * align);
  drawText(ctx, fe, font, text, left, y, parseColor(c.attrs.forecolor, 0xffffffff));
}

function drawRectangle(ctx, c) {
  // `size=` given but empty (carcompare.lay section 14): nothing is drawn in the original
  // (reference screenshot), not the 50x50 template default (A234).
  if (c.attrs.size === "") return;
  const [x, y] = attrPair(c.attrs, "pos");
  const [w, h] = attrPair(c.attrs, "size", [50, 50]);
  ctx.fillStyle = cssColor(parseColor(c.attrs.color, 0x8000ff00));
  ctx.fillRect(x, y, w, h);
}

// BOTTOMBARBUTTON [data BottomBarButton.ctr]: animated icon at (0, picoffy), label in
// Univers11b at (icon width + space, 8); align=1 makes posx the right edge.
function bottomBarRect(c, fe) {
  const a = c.attrs;
  const icon = c.shapes?.[attrInt(a, "startframe", 0)];
  const font = c.fonts["Univers11b.ffn"];
  const text = fe.assets.string(a.stringid);
  const iconW = icon?.width ?? 0;
  const w = iconW + (text ? attrInt(a, "space", 0) + textWidth(font, text) : 0);
  const h = Math.max((icon?.height ?? 0) + attrInt(a, "picoffy", 0), 20);
  let x = attrInt(a, "posx", 0);
  if (attrInt(a, "align", 0) === 1) x -= w;
  return { x, y: attrInt(a, "posy", 0), w, h, iconW, text, font };
}

function animationFrame(start, end, ticks, ms) {
  if (end <= start || ticks <= 0) return start;
  const span = end - start + 1;
  return start + Math.floor((ms * 128 / 1000) / (ticks / span)) % span;
}

function drawBottomBarButton(ctx, c, fe, now) {
  const a = c.attrs;
  const r = bottomBarRect(c, fe);
  const disabled = fe.disabled(c, fe.bottombar);
  const hover = !disabled && fe.hover === c;
  const frame = hover
    ? animationFrame(attrInt(a, "hoverstartframe", 0), attrInt(a, "hoverendframe", 0), attrInt(a, "hovertotalticks", 0), now - (fe.hoverStarted ?? now))
    : animationFrame(attrInt(a, "startframe", 0), attrInt(a, "endframe", 0), attrInt(a, "totalticks", 0), now);
  ctx.save();
  if (disabled) ctx.globalAlpha *= 0.5; // disabled look of the icon not read (A17)
  drawShape(ctx, c.shapes?.[frame], r.x, r.y + attrInt(a, "picoffy", 0), attrInt(a, "flip", 0));
  ctx.restore();
  if (r.text) {
    const color = parseColor(disabled ? "0xff808080" : hover ? "0xffffbb00" : "0xffffffff");
    drawText(ctx, fe, r.font, r.text, r.x + r.iconW + attrInt(a, "space", 0), r.y + 8, color);
  }
  if (hover || frame !== attrInt(a, "startframe", 0) || attrInt(a, "totalticks", 0) > 0) fe.host.requestFrame?.();
}

// MOVIECIRCLE without movie playback: only the grid overlay inside the circle (A17); the
// porthole shows the room [VA 0x4cdae0, 0x4cdf40].
function drawMovieCircle(ctx, c) {
  const [x, y] = attrPair(c.attrs, "pos");
  const [w, h] = attrPair(c.attrs, "size", [416, 348]);
  const cx = x + w / 2, cy = y + h / 2 + 4, rx = 207, ry = 180;
  ctx.save();
  ctx.beginPath();
  ctx.ellipse(cx, cy, rx, ry, 0, 0, Math.PI * 2);
  ctx.clip();
  ctx.fillStyle = "rgba(255,255,255,0.3)";
  for (let i = 1; i <= 3; i++) {
    ctx.fillRect(cx - rx + (2 * rx * i) / 4, cy - ry, 1, 2 * ry);
    ctx.fillRect(cx - rx, cy - ry + (2 * ry * i) / 4, 2 * rx, 1);
  }
  ctx.restore();
}

// ---- Career screens: ListBox, Outline/GlintyRectangle, CarSettingButton/Slider -------------
// Controls enabled/hidden per frame by the screen (host.controlState) and panels.
const CAREER_CONTROLS = new Set(["LISTBOX", "CARSETTINGBUTTON", "CARSETTINGSLIDER", "PANEL", "OUTLINERECTANGLE", "GLINTYRECTANGLE"]);
const SLIDER_KNOB_W = 6;
const SLIDER_KNOB_H = 11;
const LB_BLACK = "#000";

// Rows, box layout, scroll range and bar of a ListBox, from its accessor (contract in
// fe-listbox.js). c.lb holds the UI state {first, hoverRow, barHover}.
function listboxState(c, fe) {
  const acc = fe.host.accessor?.(c.attrs.accessor);
  const rows = acc?.listRows?.() ?? [];
  c.lb ??= { first: 0, hoverRow: -1, barHover: null };
  const [x, y] = attrPair(c.attrs, "pos");
  const width = attrInt(c.attrs, "width", 100);
  const layout = listboxLayout(rows, attrInt(c.attrs, "selectionboxmaxheight", 130), width);
  const range = scrollRange(rows, layout.visibleH, layout.hasBar);
  c.lb.first = clampFirst(c.lb.first, range);
  const bar = layout.hasBar ? listboxBar(x + width - LB_BAR_W, y, layout.visibleH, range.sliderCount, c.lb.first) : null;
  return { acc, rows, x, y, width, layout, range, bar };
}

// Category band [VA 0x518de0]: black 1 px lines at the top and bottom of the 13 px band, name
// centred in Univers7b, light emboss (0x521400, drawn as a faint highlight: A17).
function drawBand(ctx, fe, font, x, y, w, text, alpha) {
  ctx.save();
  ctx.globalAlpha *= alpha;
  const g = ctx.createLinearGradient(0, y + 1, 0, y + 12);
  g.addColorStop(0, "rgba(255,255,255,0.35)");
  g.addColorStop(1, "rgba(255,255,255,0)");
  ctx.fillStyle = g;
  ctx.fillRect(x, y + 1, w, 11);
  ctx.fillStyle = LB_BLACK;
  ctx.fillRect(x, y, w, 1);
  ctx.fillRect(x, y + 12, w, 1);
  drawText(ctx, fe, font, text, Math.floor(x + w / 2 - textWidth(font, text) / 2), y + 2, parseColor("0xff000000"));
  ctx.restore();
}

// Header bar of the parts tree [VA 0x515620, gloss 0x521810]: red (or hover/selected colour)
// with a WeeIcons icon, gloss (top half white 0x80 -> 0, bottom half black 0 -> 0x91) and outline.
function drawHeaderBar(ctx, fe, c, row, x, y, w, hl, hlCss, font) {
  const icons = c.arrow ?? [];
  const idx = hl ? (row.expanded ? 5 : 4) : (row.expanded ? 11 : 3);
  const icon = icons[idx];
  const iconW = icon?.width ?? 0;
  ctx.fillStyle = hl ? hlCss : "#bc0000";
  ctx.fillRect(x, y, w, 13);
  const gloss = ctx.createLinearGradient(0, y + 1, 0, y + 12);
  gloss.addColorStop(0, "rgba(255,255,255,0.5)");
  gloss.addColorStop(0.5, "rgba(255,255,255,0)");
  gloss.addColorStop(0.5, "rgba(0,0,0,0)");
  gloss.addColorStop(1, "rgba(0,0,0,0.57)");
  ctx.fillStyle = gloss;
  ctx.fillRect(x + 1, y + 1, w - 2, 11);
  drawShape(ctx, icon, x, y);
  ctx.strokeStyle = LB_BLACK;
  ctx.lineWidth = 1;
  ctx.strokeRect(x + iconW + 0.5, y + 0.5, w - iconW - 1, 12);
  drawText(ctx, fe, font, row.text, x + iconW + 3 + 2, y + 1, parseColor("0xffffffff"));
}

function drawListBoxBar(ctx, c, fe, L) {
  const b = L.bar;
  const icons = c.arrow ?? [];
  const drag = fe.ctlDrag?.c === c ? fe.ctlDrag : null;
  ctx.fillStyle = cssColor(parseColor("0x80FEDD81"));
  ctx.fillRect(b.x, b.y, b.w, b.h);
  const state = part => (drag?.part === part || (drag?.kind === "thumb" && part === "thumb") ? 2 : c.lb.barHover === part ? 1 : 0);
  const upIdx = [19, 20, 21][state("up")], downIdx = [22, 23, 24][state("down")];
  drawShape(ctx, icons[upIdx], b.up.x, b.up.y);
  drawShape(ctx, icons[downIdx], b.down.x, b.down.y);
  const t = b.thumb;
  const g = ctx.createLinearGradient(0, t.y, 0, t.y + t.h);
  g.addColorStop(0, "#9cd1ff");
  g.addColorStop(1, "#feDD81");
  ctx.fillStyle = g;
  ctx.fillRect(t.x, t.y, t.w, t.h);
  ctx.strokeStyle = LB_BLACK;
  ctx.strokeRect(t.x + 0.5, t.y + 0.5, t.w - 1, t.h - 1);
  ctx.strokeRect(b.x + 0.5, b.y + 0.5, b.w - 1, b.h - 1);
}

// NFS5.ListBox [VA 0x4c5810 draw, row drawers 0x515620 / 0x515f50 / 0x516960]. Always open;
// no fill of its own. Row text Univers8b, bands Univers7b.
function drawListBox(ctx, c, fe) {
  const L = listboxState(c, fe);
  const font = c.fonts["Univers8b.ffn"];
  const bandFont = c.fonts["Univers7b.ffn"];
  const style = L.acc?.listStyle ?? "setup";
  const { x, y, layout } = L;
  const sel = L.acc?.selectedRow?.() ?? -1;
  const hover = c.lb.hoverRow;
  const rowW = layout.rowW;
  ctx.save();
  ctx.beginPath();
  ctx.rect(x, y, L.width, layout.visibleH);
  ctx.clip();
  for (const { index, y: dy } of visibleRows(L.rows, c.lb.first, layout.visibleH)) {
    const row = L.rows[index];
    let ry = y + dy;
    const selectable = row.selectable !== false;
    const hovered = selectable && index === hover;
    const hl = hovered || (selectable && index === sel);
    const hlCss = hovered ? "#ffbb00" : "#bc0000";
    const dimAlpha = style === "tree" ? 0x40 / 255 : 0.5;
    if (style === "tree") {
      ctx.fillStyle = LB_BLACK;
      ctx.fillRect(x + 7, ry, 1, row.h);
    }
    if (row.sub) {
      if (style === "tree") drawBand(ctx, fe, bandFont, x + 7, ry, rowW - 7, row.sub, 1);
      else drawBand(ctx, fe, bandFont, x, ry, rowW, row.sub, 1);
      ry += 13;
    }
    if (row.kind === "header") {
      drawHeaderBar(ctx, fe, c, row, x, ry, rowW, hl, hlCss, font);
      continue;
    }
    const itemH = row.sub ? row.h - 13 : row.h;
    const fillH = style === "setup" ? itemH : 13;
    const dim = !!row.dim;
    if (hl && !dim) { ctx.fillStyle = hlCss; ctx.fillRect(x, ry, rowW, fillH); }
    const text = hl && !dim ? parseColor("0xffffffff") : parseColor(dim ? "0x40000000" : "0xff000000");
    if (style === "tree") {
      ctx.fillStyle = LB_BLACK;
      ctx.fillRect(x + 7, ry + 7, 8, 1); // tick
      drawText(ctx, fe, font, row.text, x + 3 + 15, ry + 1, text);
      if (row.right) drawText(ctx, fe, font, row.right, 520 - textWidth(font, row.right), ry + 1, text);
    } else if (style === "basket") {
      drawText(ctx, fe, font, row.text, x + 4, ry + 1, text);
      if (row.right) drawText(ctx, fe, font, row.right, 524 - textWidth(font, row.right), ry + 1, text);
    } else {
      const base = hl && !dim ? text : parseColor("0xff000000");
      drawText(ctx, fe, font, row.text, x + 3, ry + 1, dim ? { ...base, a: Math.round(dimAlpha * 255) } : text);
      if (row.right) drawText(ctx, fe, font, row.right, 430, ry + 1, dim ? { ...base, a: Math.round(dimAlpha * 255) } : text);
    }
  }
  ctx.restore();
  if (L.bar) drawListBoxBar(ctx, c, fe, L);
}

// OutlineRectangle.ctr: four 1 px black lines around `size`.
function drawOutlineRectangle(ctx, c) {
  const [x, y] = attrPair(c.attrs, "pos");
  const [w, h] = attrPair(c.attrs, "size", [50, 50]);
  ctx.fillStyle = cssColor(parseColor(c.attrs.color, 0xff000000));
  ctx.fillRect(x, y, w, 1);
  ctx.fillRect(x, y + h - 1, w, 1);
  ctx.fillRect(x, y, 1, h);
  ctx.fillRect(x + w - 1, y, 1, h);
}

// GlintyRectangle.ctr: outline `width` x `height` in `col`. The moving glint (`animate`) is not
// ported: a static outline (approximation A17).
function drawGlintyRectangle(ctx, c) {
  const [x, y] = attrPair(c.attrs, "pos");
  const w = attrInt(c.attrs, "width", 50), h = attrInt(c.attrs, "height", 50);
  ctx.fillStyle = cssColor(parseColor(c.attrs.col, 0xff000000));
  ctx.fillRect(x, y, w, 1);
  ctx.fillRect(x, y + h - 1, w, 1);
  ctx.fillRect(x, y, 1, h);
  ctx.fillRect(x + w - 1, y, 1, h);
}

// CarSettingButton: WeeIcons shape nonselindex / selindex (hover) / seldownindex (pressed).
function drawCarSettingButton(ctx, c, fe) {
  const [x, y] = attrPair(c.attrs, "pos");
  const pressed = fe.ctlDrag?.c === c;
  const key = fe.disabled(c, fe.top) ? "nonselindex" : pressed ? "seldownindex" : fe.hover === c ? "selindex" : "nonselindex";
  drawShape(ctx, c.arrow?.[attrInt(c.attrs, key, 0)], x, y, attrInt(c.attrs, "flip", 0));
}

// CarSettingSlider: knob (WeeIcons 8 normal / 34 hover / 35 dragged, 6x11) at index/(count-1)
// of the bar width x height; the track rectangle is transparent (0x00000000).
function drawCarSettingSlider(ctx, c, fe) {
  const [x, y] = attrPair(c.attrs, "pos");
  const acc = fe.host.accessor?.(c.attrs.accessor);
  const count = acc?.count?.() ?? 0;
  if (count < 1) return;
  const idx = fe.ctlDrag?.c === c ? 35 : fe.hover === c ? 34 : 8;
  const kx = sliderKnobX(acc.index?.() ?? 0, count, attrInt(c.attrs, "width", 90), SLIDER_KNOB_W);
  drawShape(ctx, c.shapes?.[idx] ?? c.arrow?.[idx], x + kx, y);
}

const CONTROL_DRAW = {
  PICTURE: drawPicture,
  HUD: drawHudPreview,
  GOTOBUTTON: drawGotoButton,
  COMBOBOXSLIDER: drawComboBox,
  COLORBOX: drawComboBox,
  ACCESSORWATCH: drawAccessorWatch,
  CARLOGO: drawCarLogo,
  GOURAUDINDICATORBAR: drawGouraudIndicatorBar,
  EXTRACIRCLE: drawExtraCircle,
  GOURAUDBOX: drawGouraudBox,
  GLINTYLINE: drawGlintyLine,
  HEADER: drawHeader,
  LABEL: drawLabel,
  RECTANGLE: drawRectangle,
  BOTTOMBARBUTTON: drawBottomBarButton,
  MOVIECIRCLE: drawMovieCircle,
  LISTBOX: drawListBox,
  PANEL: () => {}, // its sub-layout controls are expanded in layers()
  OUTLINERECTANGLE: drawOutlineRectangle,
  GLINTYRECTANGLE: drawGlintyRectangle,
  CARSETTINGBUTTON: drawCarSettingButton,
  CARSETTINGSLIDER: drawCarSettingSlider,
  TRACKSMALL2DSPLINE: drawTrackSpline,
  WORDWRAPACCESSORWATCH: drawWordWrapWatch,
};

const CONTROL_FONTS = {
  GOTOBUTTON: ["UniversC11b.ffn", "UniversC11m.ffn", "Univers8b.ffn"],
  COMBOBOXSLIDER: ["UniversC11b.ffn", "UniversC11m.ffn", "Univers8b.ffn"],
  COLORBOX: ["UniversC11b.ffn", "UniversC11m.ffn", "Univers8b.ffn"],
  ACCESSORWATCH: ["Univers8b.ffn"],
  TRACKSMALL2DSPLINE: ["Univers8b.ffn"],
  HEADER: ["Univers17b.ffn"],
  LISTBOX: ["Univers8b.ffn", "Univers7b.ffn"],
  BOTTOMBARBUTTON: ["Univers11b.ffn"],
};

const CONTROL_HIT = {
  GOTOBUTTON: c => {
    const [x, y] = attrPair(c.attrs, "pos");
    return { x, y, w: attrInt(c.attrs, "width", 157), h: attrInt(c.attrs, "height", 18) };
  },
  COMBOBOXSLIDER: (c, fe) => {
    const g = comboGeometry(c, fe);
    return { x: g.x, y: g.y, w: g.w, h: g.h };
  },
  COLORBOX: (c, fe) => CONTROL_HIT.COMBOBOXSLIDER(c, fe),
  BOTTOMBARBUTTON: (c, fe) => bottomBarRect(c, fe),
  LISTBOX: (c, fe) => {
    const L = listboxState(c, fe);
    return { x: L.x, y: L.y, w: L.width, h: L.layout.visibleH };
  },
  CARSETTINGBUTTON: c => {
    const [x, y] = attrPair(c.attrs, "pos");
    return { x, y, w: 13, h: 13 };
  },
  CARSETTINGSLIDER: c => {
    const [x, y] = attrPair(c.attrs, "pos");
    return { x, y, w: attrInt(c.attrs, "width", 90), h: Math.max(attrInt(c.attrs, "height", 13), SLIDER_KNOB_H) };
  },
};

export const SUPPORTED_CONTROLS = Object.keys(CONTROL_DRAW);
export { FE_WIDTH, FE_HEIGHT };
