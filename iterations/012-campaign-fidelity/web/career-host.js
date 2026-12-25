// JS host of the original Evolution career (OpenSpec original-career-screens 2.1, A326).
// Owns the wasm `Career` instance (nfs-game::career, exported by porsche-viewer with the
// experimental-original-port feature), persists it to localStorage and offers the accessor and
// callback surface the original screens expect (docs/re/career-screens.md). No DOM; the wasm
// class, the game file bytes and the storage are injected, so it is tested with a fake.

import { FE_SOUND } from "./game-audio.js";

export const STORAGE_KEY = "nfs5.career.v1";
// Era list ids (festrings 0x209..0x20b) and the club lists, `Tourn_SelectList` order 0..3.
export const ERAS = [0x209, 0x20a, 0x20b];
export const CLUB_LISTS = [0x20c, 0x20d, 0x20e];
// Tournament.EventType(SHORT) values 470..473 select lists 0..3 [VA 0x505d50].
export const EVENT_TYPE_STRINGS = [470, 471, 472, 473];
// Tournament.DIFFICULTY: 450 + track record +0x78 [VA 0x506600].
export const DIFFICULTY_BASE = 450;

// The 17 FEdaCarSetup tuning accessors (0x4f29a0), bound by name in carsetup.lay / gearratio.lay.
export const TUNING_NAMES = new Set(["FDownForce", "RDownForce", "BrakeBias", "RideHeight", "Suspension", "SteeringToe",
  "ShockRate", "FTirePressure", "RTirePressure", "Gear0", "Gear1", "Gear2", "Gear3", "Gear4", "Gear5", "Gear6", "Gear7"]);

export function money(n) {
  return String(Math.trunc(n)).replace(/\B(?=(\d{3})+(?!\d))/g, ",");
}

// Packed car colour (LE u32 of the bytes A, R, G, B) -> CSS, as fe-quickrace.js carColourCss.
function cssColour(packed) {
  const u = packed >>> 0;
  return `rgb(${(u >> 8) & 255},${(u >> 16) & 255},${(u >>> 24) & 255})`;
}

function toBase64(bytes) {
  let s = "";
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}
function fromBase64(text) {
  const s = atob(text);
  const out = new Uint8Array(s.length);
  for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i);
  return out;
}

export class CareerHost {
  // Career: the wasm class; files: {trn, car, prt} Uint8Array; storage: a Storage-like object or
  // null; strings: id -> text; tracks: fe_track_catalog_json() (track pictures, difficulty);
  // onEvent: called with each drained career side effect.
  constructor({ Career, files, storage = null, strings = {}, tracks = [], cars = [], onEvent = () => {}, onChange = () => {}, onSound = () => {} }) {
    this.Career = Career;
    this.tracks = tracks;
    this.carRecords = new Map(cars.map(c => [c.index, c])); // nfs5.car catalogue by record index
    this.dealerPos = 0; // DealerCar.Car: position in the dealer list
    this.colour = 0; // DealerCar.Colour / DealerCar.IntColour
    this.intColour = 0;
    this.ownedPos = 0; // OwnedCars.Car: position in the available garage cars (shared by every screen)
    this.files = files;
    this.storage = storage;
    this.strings = strings;
    this.onEvent = onEvent;
    this.onChange = onChange;
    this.onSound = onSound; // front-end sound id (fesfx.bnk slot), A322
    this.career = null;
    this.eventType = 0; // selected Tournament.EventType tab
    this.loaded = false; // true when the career came from storage
    this.open();
  }

  open() {
    const { trn, car, prt } = this.files;
    const image = this.readImage();
    if (image) {
      try {
        this.career = this.Career.load(trn, car, prt, image);
        this.loaded = true;
      } catch (e) {
        this.career = null; // corrupt or old save: start a new career, keep nothing
      }
    }
    if (!this.career) {
      this.career = new this.Career(trn, car, prt);
      this.career.select_list(0);
      this.loaded = false;
    }
    this.pump();
  }

  readImage() {
    try {
      const text = this.storage?.getItem(STORAGE_KEY);
      return text ? fromBase64(text) : null;
    } catch (e) { return null; }
  }

  persist() {
    try { this.storage?.setItem(STORAGE_KEY, toBase64(this.career.save())); return true; } catch (e) { return false; }
  }

  // New career (the old one is dropped from storage).
  reset() {
    try { this.storage?.removeItem(STORAGE_KEY); } catch (e) { /* storage unavailable */ }
    this.career = null;
    this.eventType = 0;
    this.open();
    this.persist();
    this.onChange();
  }

  // Side effects the original runs outside the career state (car lists, sounds, ...).
  pump() {
    for (const e of JSON.parse(this.career.drain_events_json())) this.onEvent(e);
  }

  // After every mutation: forward effects, save, notify the screens.
  commit() {
    this.partsCache = null;
    this.setupCache = null;
    this.pump();
    this.persist();
    this.onChange();
  }

  str(id) { return this.strings[String(id)] ?? ""; }

  // ---- reads ----
  isCareer() { return true; } // host.career(): the cash box (ID_ACCOUNTTHINGY) is shown
  state() { return JSON.parse(this.career.state_json()); }
  cash() { return this.state().cash; }
  cashText() { return money(this.cash()); }
  year() { return this.state().year; }
  era() { return this.state().era; }
  currentTournament() { return JSON.parse(this.career.current_tournament_json()); }
  dealerCars() { return JSON.parse(this.career.dealer_json()); }
  garage() { return JSON.parse(this.career.garage_json()); }
  // The list id of the selected Tournament.EventType tab.
  listId() { return this.eventType === 0 ? this.era() : CLUB_LISTS[this.eventType - 1]; }
  tournaments() { return JSON.parse(this.career.tournaments_json(this.listId())); }

  // Bottom-bar era tabs (0x4d83f0): an era is open when it is the current one or earlier.
  eraTabs() {
    const s = this.state();
    return ERAS.map((id, k) => ({ id, name: this.str(id), current: id === s.era, complete: !!s.era_complete[k], open: id <= s.era }));
  }

  // Races of the current tournament not done yet, by index (Tournament.RemainingTracks).
  remainingRaces() {
    const t = this.currentTournament();
    return t ? t.races.map((r, i) => ({ ...r, index: i })).filter(r => !r.done) : [];
  }

  // Cars the current tournament accepts (Tourn_CarAllowed) that the player owns and may drive.
  eligibleCars() {
    const t = this.currentTournament();
    if (!t) return [];
    return this.garage().filter(c => c.available && t.allowed_cars.includes(c.car_id));
  }

  // ---- accessors: `Class.Name(FIELD)` ----
  accessor(name) {
    if (TUNING_NAMES.has(name)) return this.tuningAccessor(name);
    const m = /^([A-Za-z]+\.[A-Za-z]+)(?:\(([A-Z]+)\))?$/.exec(name || "");
    if (!m) return null;
    const [, base, sel] = m;
    if (base === "Tournament.EventType") {
      return {
        items: () => EVENT_TYPE_STRINGS.map(id => this.str(id)),
        index: () => this.eventType,
        text: () => this.str(EVENT_TYPE_STRINGS[this.eventType]),
        select: i => this.selectEventType(i),
        step: d => this.selectEventType((this.eventType + d + 4) % 4),
      };
    }
    if (base === "Tournament.Tournament") {
      return {
        items: () => this.tournaments().map(t => this.str(t.short_name)),
        index: () => this.tournaments().findIndex(t => t.current),
        text: () => this.tournamentText(sel),
        select: i => this.selectTournament(i),
        step: d => {
          const n = this.tournaments().length;
          if (n) this.selectTournament((Math.max(0, this.tournaments().findIndex(t => t.current)) + d + n) % n);
        },
      };
    }
    if (base === "OwnedCars.Car") return this.ownedCarAccessor(sel);
    if (base === "DealerCar.Car") return this.dealerCarAccessor(sel);
    if (base === "DealerCar.Colour" || base === "DealerCar.IntColour") return this.dealerColourAccessor(base === "DealerCar.IntColour");
    if (base === "Parts.AllParts") return this.allPartsAccessor(sel);
    if (base === "Parts.ShoppingList") return this.shoppingListAccessor(sel);
    if (base === "Parts.InstallList") return this.installListAccessor(sel);
    if (base === "Tournament.Data" && sel === "DEALERCARPRICE") {
      return { text: () => { const d = this.currentDealerCar(); return d ? money(d.price) : ""; } };
    }
    return null;
  }

  // ---- car lists ----
  carName(index) { const r = this.carRecords.get(index); return r ? (r.display_name || r.short_name || "") : ""; }

  // The dealer list (dealer list 0x691a00 from Career_RebuildCarLists 0x4f3e40) and its selected car.
  currentDealerCar() {
    const d = this.dealerCars();
    return d.length ? d[Math.min(this.dealerPos, d.length - 1)] : null;
  }

  // DealerCar.Car: SHORT/no field the display name (0x4f0a50), CLASSLISTING the class (group) text.
  // Hypothesis: CLASSLISTING shows the record's group string (+0x1ac) next to the "class" label.
  dealerCarAccessor(sel) {
    const items = () => this.dealerCars().map(d => this.carName(d.index));
    const text = () => {
      const d = this.currentDealerCar();
      if (!d) return "";
      return sel === "CLASSLISTING" ? this.str(this.carRecords.get(d.index)?.group ?? 0) : this.carName(d.index);
    };
    const set = i => { const n = this.dealerCars().length; if (n) { this.dealerPos = ((i % n) + n) % n; this.colour = 0; this.intColour = 0; } };
    return { items, index: () => this.dealerPos, text, select: set, step: d => set(this.dealerPos + d) };
  }

  // DealerCar.Colour / IntColour (colour accessors 0x4f0b10..0x4f0bb0): the record's colour list.
  dealerColourAccessor(interior) {
    const rec = () => this.carRecords.get(this.currentDealerCar()?.index);
    const words = () => (interior ? (rec()?.interiors ?? []).map(w => [w]) : (rec()?.colours ?? []));
    const pos = () => (interior ? this.intColour : this.colour);
    const set = i => { const n = words().length; if (n) { const v = ((i % n) + n) % n; if (interior) this.intColour = v; else this.colour = v; } };
    const css = i => cssColour(words()[i]?.[0] ?? 0);
    return { items: () => words().map(() => ""), index: pos, text: () => "", select: set, step: d => set(pos() + d), color: () => css(pos()), colorAt: css };
  }

  // The garage cars the player may pick (Garage_Available 0x501ac0) and the selected one.
  ownedCars() { return this.garage().filter(c => c.available); }
  // RACE gate of the tournament screens (canplaygame=2): at least one car to race.
  canRace() { return this.ownedCars().length > 0; }
  currentOwnedCar() {
    const o = this.ownedCars();
    return o.length ? o[Math.min(this.ownedPos, o.length - 1)] : null;
  }

  // OwnedCars.Car (FEOwnedCarAccessor 0x4f5a60; field table in docs/re/career-screens.md).
  ownedCarAccessor(sel) {
    const items = () => this.ownedCars().map(c => this.carName(c.record));
    const car = () => this.currentOwnedCar();
    const num = () => {
      const c = car();
      if (!c) return 0;
      switch (sel) {
        case "CURRENTVALUE": return c.value;
        case "PURCHASEPRICE": return c.price_paid;
        case "OVERALLDAMAGE": return c.condition; // OwnedCar_Condition 0x4ef960
        case "MILEAGE": return c.mileage;
        default: return 0;
      }
    };
    const text = () => {
      const c = car();
      if (!c) return "";
      if (["CURRENTVALUE", "PURCHASEPRICE", "MILEAGE"].includes(sel)) return money(num());
      if (sel === "OVERALLDAMAGE") return String(Math.round(num()));
      if (sel === "CLASSLISTING") return this.str(this.carRecords.get(c.record)?.group ?? 0);
      return this.carName(c.record);
    };
    const set = i => { const n = this.ownedCars().length; if (n) { this.ownedPos = ((i % n) + n) % n; this.commit(); } };
    return { items, index: () => Math.min(this.ownedPos, Math.max(0, this.ownedCars().length - 1)), text, value: num, select: set, step: d => set(this.ownedPos + d) };
  }

  // The car the room shows for a 3DCAR accessor: {record, colour, interior} or null.
  roomCar(accessor) {
    if (/^DealerCar\./.test(accessor)) {
      const d = this.currentDealerCar();
      const rec = d && this.carRecords.get(d.index);
      return rec ? { record: rec, colour: rec.colours?.[this.colour]?.[0], interior: rec.interiors?.[this.intColour] } : null;
    }
    if (/^OwnedCars\./.test(accessor)) {
      const c = this.currentOwnedCar();
      const rec = c && this.carRecords.get(c.record);
      // Stored colour words: body word first (DEALER_COLOUR_WORDS), interior fourth.
      return rec ? { record: rec, colour: c.colours[0] >>> 0 || rec.colours?.[0]?.[0], interior: c.colours[3] >>> 0 || rec.interiors?.[0] } : null;
    }
    return null;
  }

  trackById(id) { return this.tracks.find(t => t.id === id) ?? null; }

  // One entry per race of the current tournament for the spline control: small map pack,
  // direction (race reverse flag, nfs5.trn race +4 [VA 0x4fcdfc]) and the capital-letter name
  // (name_string + 0x14 [VA 0x4fcfb5]).
  raceViews() {
    const t = this.currentTournament();
    // Tournament.RemainingTracks: the races not done yet (done races drop out of the list).
    return (t?.races ?? []).filter(r => !r.done).map(r => {
      const tr = this.trackById(r.track);
      return tr ? { sm: tr.small_pack, direction: r.reverse ? 1 : 0, name: this.str(tr.name_string + 0x14) } : null;
    }).filter(Boolean);
  }

  // Track picture of the event panel (frontend.js `trackPicture`).
  trackPicture(screen) {
    const t = screen === "tournament" ? this.currentTournament() : null;
    return t ? { key: `${t.index}:${t.races_left}`, races: this.raceViews() } : null;
  }

  tournamentText(sel) {
    const t = this.currentTournament();
    if (!t) return "";
    switch (sel) {
      case "SHORT": return this.str(t.short_name);
      case "DESCRIPTION": return this.str(t.description);
      case "ENTRYFEE": return money(t.entry_fee);
      case "CARRESTRICTION": return this.str(t.restriction);
      case "PRIZEMONEY": return money(t.overall_prize[0] ?? 0);
      case "TIMESCOMPLETED": return String(t.completed);
      case "DIFFICULTY": {
        const tr = this.trackById(t.races[0]?.track);
        return tr ? this.str(DIFFICULTY_BASE + tr.difficulty) : "";
      }
      default: return this.str(t.title);
    }
  }

  // ---- callbacks and writes (each returns what the screen needs and persists) ----
  selectEventType(i) {
    this.eventType = Math.max(0, Math.min(3, i | 0));
    this.career.select_list(this.eventType);
    this.commit();
  }

  selectTournament(i) {
    const t = this.tournaments()[i];
    if (t) { this.career.select_tournament(t.index); this.commit(); }
  }

  // RACE on the tournament screen (FE_LaunchRace checks): {ok} or {ok:false, string, text}.
  // string 858 (another tournament partly played) asks the player; retry with abandon = true.
  launchRace(carId, abandon = false) {
    const r = JSON.parse(this.career.launch_tournament_race(carId, abandon));
    this.commit();
    return r.ok ? r : { ...r, text: this.str(r.string) };
  }

  // The race a successful launchRace started: the running tournament's `running_race` entry
  // (Tourn_SetRunning 0x503940) with its track record, or null.
  runningRace() {
    const st = this.state();
    if (st.running_tourn < 0 || st.running_race < 0) return null;
    const t = JSON.parse(this.career.current_tournament_json());
    if (!t || t.index !== st.running_tourn) return null;
    const race = t.races[st.running_race];
    return race ? { tournament: t, index: st.running_race, race, track: this.trackById(race.track) } : null;
  }

  // The race did not load: the entry fee comes back and the running race is cleared.
  cancelLaunch() { this.career.cancel_launch(); this.commit(); }

  // Race_ApplyResults 0x4edf00 for the finished (or abandoned) running race. `results` is the
  // viewer's race_results() object; slot = grid index, slot 0 = the player. The per-car "no bonus"
  // flag is not tracked by the engine yet (A329), so the podium bonus is always granted.
  // Returns {ok, place, points, gained, overall_prize, rank, finished, cash, races_left, ...}.
  applyRaceResults(garagePos, results, aborted = false) {
    const cars = aborted ? [] : [...(results?.cars ?? [])].sort((a, b) => a.index - b.index)
      .flatMap(c => [c.place | 0, c.time | 0, 0]);
    const r = JSON.parse(this.career.apply_race_results(garagePos | 0, aborted, cars));
    this.commit();
    return r;
  }

  // Race keys of garage car `garagePos` for the race (FE_WriteCarConfig 0x4eeda0, game type 4):
  // {part_index[20], part_damage[20], damage_zones[10]} or null. Older wasm builds lack it.
  raceCarConfig(garagePos) {
    if (typeof this.career?.race_car_config_json !== "function") return null;
    return JSON.parse(this.career.race_car_config_json(garagePos | 0));
  }

  // Record_LoadZoneDamage 0x4edd40: the race's {ids, wear, zones} (viewer race_damage()) back into
  // garage car `garagePos`; runs before applyRaceResults, also for a race that was left.
  applyRaceDamage(garagePos, damage) {
    if (!damage || typeof this.career?.apply_race_damage !== "function") return false;
    const ok = this.career.apply_race_damage(garagePos | 0, Float32Array.from(damage.zones),
      Int32Array.from(damage.ids), Float32Array.from(damage.wear));
    this.commit();
    return ok;
  }

  // BUYCAR on the dealership: {ok} or {ok:false, string 802 | 61, text}.
  // `index` and the colour words default to the dealership selection. The six words are the
  // `DealerCar` accessor slots 0x74..0x88 (A328: body words 0..2, interior, two zero words).
  buyDealerCar(index, colours) {
    const d = this.currentDealerCar();
    if (index === undefined) index = d?.index ?? 0;
    if (!colours) {
      const rec = this.carRecords.get(index);
      const body = rec?.colours?.[this.colour] ?? [0, 0, 0, 0];
      colours = [body[0], body[1], body[2], rec?.interiors?.[this.intColour] ?? 0, 0, 0].map(w => w | 0);
    }
    const r = JSON.parse(this.career.buy_dealer_car(index, colours));
    if (r.ok) {
      this.ownedPos = Math.max(0, this.ownedCars().length - 1);
      this.onSound(FE_SOUND.BOUGHT); // Garage_BuyDealerCar 0x501cf0: after the car is added; refusals are silent
    }
    this.commit();
    return r.ok ? r : { ...r, text: this.str(r.string) };
  }

  // ---- parts market (parts.lay / partsdesc.lay; nfs-game::career::parts_screen, recorded) ----
  // The garage position of the OwnedCars.Car selection (-1 without a car).
  ownedGaragePos() { return this.currentOwnedCar()?.index ?? -1; }

  // Screen entry (0x5192c0): collapse both groups, clear the basket when the car changed.
  enterParts() {
    if (typeof this.career?.parts_enter !== "function") return;
    this.career.parts_enter(this.ownedGaragePos());
    this.partsCache = null;
  }

  // Both lists after the refresh (cached until the next change).
  partsView() {
    if (typeof this.career?.parts_screen_json !== "function") return null;
    if (!this.partsCache) this.partsCache = JSON.parse(this.career.parts_screen_json(this.ownedGaragePos()));
    return this.partsCache;
  }

  // "<model> <name>" as the rows draw it ("%s %s", part +0x08, string(part +0x04)).
  partName(p) { return `${p.model} ${this.str(p.name_id)}`.trim(); }

  // fe-listbox.js rows: a category band (`sub`) on the first row of a category (27 px rows).
  partRow(p, extra = {}) {
    return { h: p.h, kind: "item", text: this.partName(p), right: String(p.price), sub: p.h > 14 ? this.str(p.cat_string) : undefined, ...extra };
  }

  // Parts.AllParts: market header "PARTS AVAILABLE FOR %s" (2550, the car's display name),
  // the market parts (inflated price), "PARTS INVENTORY" (2551), the spares (value); spares in
  // the basket are greyed. (DESC): the selected part's description (name id + 500).
  allPartsAccessor(sel) {
    const view = () => this.partsView();
    const selectedPart = () => { const v = view(); return v && v.selected >= 0 ? v.rows[v.selected] : null; };
    if (sel === "DESC") return { text: () => { const p = selectedPart(); return p?.name_id ? this.str(p.name_id + 500) : ""; } };
    return {
      listStyle: "tree",
      listRows: () => (view()?.rows ?? []).map(r => {
        if (r.kind === "header") {
          const car = this.currentOwnedCar();
          const text = r.group === 0 ? this.str(2550).replace("%s", car ? this.carName(car.record) : "") : this.str(2551);
          return { h: r.h, kind: "header", text, expanded: r.expanded };
        }
        if (r.kind === "none") return { h: r.h, kind: "item", text: "", selectable: false };
        return this.partRow(r, { dim: r.kind === "spare" && r.in_basket });
      }),
      selectedRow: () => view()?.selected ?? -1,
      selectRow: i => { this.career.parts_select(this.ownedGaragePos(), i | 0); this.partsCache = null; this.onChange(); },
      text: () => { const p = selectedPart(); return p?.name_id ? this.partName(p) : ""; },
    };
  }

  // Parts.ShoppingList: buys at -price, sells at +value; (TOTAL) the net cash change.
  shoppingListAccessor(sel) {
    const view = () => this.partsView();
    if (sel === "TOTAL") return { text: () => String(view()?.total ?? 0) };
    return {
      listStyle: "basket",
      listRows: () => (view()?.basket ?? []).map(p => this.partRow(p)),
      selectedRow: () => view()?.basket_selected ?? -1,
      selectRow: i => { this.career.parts_basket_select(i | 0); this.partsCache = null; this.onChange(); },
      text: () => "",
    };
  }

  // Button states of the update 0x519410 (control name -> enabled).
  partsButtons() {
    const b = this.partsView()?.buttons;
    if (!b) return null;
    return { ID_BUYPARTBUTTON: b.buy, ID_SELLPARTBUTTON: b.sell, ID_CLEARLIST: b.clear, ID_REMOVEFROMLIST: b.remove,
      ID_PURCHASEPART: b.purchase, ID_PARTDESCRIPBUTTON: b.part_desc, ID_PARTSDESC: b.desc };
  }

  // BUY / SELL / REMOVE / CLEAR / PURCHASE: {ok} or {ok:false, string 810, text}.
  partsCallback(name) {
    const r = JSON.parse(this.career.parts_callback(this.ownedGaragePos(), name));
    this.commit();
    return r.ok ? r : { ...r, text: this.str(r.string) };
  }

  // Installed and spare part ids of the selected garage car (web state, tests).
  partsState() {
    if (typeof this.career?.parts_json !== "function") return null;
    return JSON.parse(this.career.parts_json(this.ownedGaragePos()));
  }

  // ---- car setup (carsetup.lay / carsetupdesc.lay / gearratio.lay; nfs-game::career::car_setup, recorded) ----
  enterSetup() {
    if (typeof this.career?.setup_enter !== "function") return;
    this.career.setup_enter(this.ownedGaragePos());
    this.setupCache = null;
  }

  setupView() {
    if (typeof this.career?.setup_screen_json !== "function") return null;
    if (!this.setupCache) this.setupCache = JSON.parse(this.career.setup_screen_json(this.ownedGaragePos()));
    return this.setupCache;
  }

  // Parts.InstallList: installed parts and fitting spares, "INSTALLED" (2552) or "UNINSTALLED"
  // (2565, dimmed); (DESC) the description (name id + 500).
  installListAccessor(sel) {
    const view = () => this.setupView();
    const selected = () => { const v = view(); return v && v.selected >= 0 ? v.rows[v.selected] : null; };
    if (sel === "DESC") return { text: () => { const p = selected(); return p ? this.str(p.name_id + 500) : ""; } };
    return {
      listStyle: "setup",
      listRows: () => (view()?.rows ?? []).map(p => ({ h: p.h, kind: "item", text: this.partName(p),
        right: this.str(p.installed ? 2552 : 2565), dim: !p.installed, sub: p.h > 14 ? this.str(p.cat_string) : undefined })),
      selectedRow: () => view()?.selected ?? -1,
      selectRow: i => { this.career.setup_select(i | 0); this.setupCache = null; this.onChange(); },
      text: () => { const p = selected(); return p ? this.partName(p) : ""; },
    };
  }

  // A tuning accessor (FEFloatAccessor 0x4b9a40): index/count for the sliders, text for the
  // AccessorWatch values, step for the CARSETTINGBUTTONs.
  tuningAccessor(name) {
    const t = () => this.setupView()?.tuning?.find(x => x.name === name);
    const write = (step, v) => {
      this.career.setup_tuning(name, step, v | 0);
      this.career.setup_callback(this.ownedGaragePos(), "LEAVE"); // the car block follows (0x4f14b0, A334)
      this.setupCache = null;
      this.commit();
    };
    return {
      index: () => t()?.index ?? 0,
      count: () => t()?.count ?? 1,
      text: () => t()?.text ?? "",
      select: i => write(false, i),
      step: d => write(true, d),
    };
  }

  // Control states of the update 0x4f1ac0: {name: {hidden, disabled}} plus the gear panel.
  setupControls() {
    const b = this.setupView()?.buttons;
    if (!b) return null;
    return {
      ID_PARTSDESC: { disabled: !b.parts_desc },
      ID_INSTALLBUTTON: { hidden: !b.install_visible },
      ID_UNINSTALLBUTTON: { hidden: !b.uninstall_visible, disabled: !b.uninstall_enabled },
      ID_TESTDRIVECARSETUP: { disabled: !b.test_drive },
      gearPanel: b.gear_panel,
    };
  }

  // INSTALLPART / UNINSTALLPART / SAVESETTINGS / LOADSETTINGS / DEFAULTSETTINGS.
  setupCallback(name) {
    const ok = this.career.setup_callback(this.ownedGaragePos(), name);
    this.setupCache = null;
    this.partsCache = null;
    this.commit();
    return { ok };
  }

  // Leaving the screen (GOBACK, 0x4f1ce0): refused with 650 + the part names while a stock
  // part has no installed counterpart (0x4f0220); else the accessors go into the car.
  leaveSetup() {
    const missing = JSON.parse(this.career.setup_missing_json?.(this.ownedGaragePos()) ?? "[]");
    if (missing.length) {
      const names = missing.map(id => this.str(id)).join(", ");
      // "%s  " of 650, then " name", ", name" (0x4f0220, recorded).
      return { ok: false, string: 650, text: `${this.str(650)}   ${names}` };
    }
    this.career.setup_callback(this.ownedGaragePos(), "LEAVE");
    this.commit();
    return { ok: true };
  }

  // Named callbacks of the career screens that this host serves. Unknown names return undefined.
  callback(name, arg) {
    switch (name) {
      case "BUYCAR": return this.buyDealerCar(arg?.index, arg?.colours);
      case "DEALERCARINC": this.dealerCarAccessor().step(1); this.onChange(); return {};
      case "DEALERCARDEC": this.dealerCarAccessor().step(-1); this.onChange(); return {};
      case "PLAYGAME": return this.launchRace(arg?.carId ?? -1, !!arg?.abandon);
      case "BUYPARTCALLBACK": case "SELLPARTCALLBACK": case "REMOVEITEMCALLBACK":
      case "CLEARLISTCALLBACK": case "PURCHASECALLBACK":
        return this.partsCallback(name);
      case "INSTALLPART": case "UNINSTALLPART": case "SAVESETTINGS": case "LOADSETTINGS": case "DEFAULTSETTINGS":
        return this.setupCallback(name);
      case "SETTYPECAREERMODE": { // FE_SetTypeCareerMode 0x510b50: careerfirst once, then tournament
        const first = !this.state().career_started;
        if (first) { this.career.set_career_started(); this.commit(); }
        return { screen: first ? "careerfirst" : "tournament" };
      }
      default: return undefined;
    }
  }

  // A sale was completed by the caller (Garage_SellCar 0x502190 plays 10 after cash += offer; selling
  // is not wired into this host yet, so this only exposes the sound).
  carSold() { this.onSound(FE_SOUND.SOLD); }

  // Year cheats (JUMPBACKAYEAR / JUMPFWDAYEAR / CHEATCASH, 0x50fd50..0x50fd90).
  setYear(y) { this.career.set_year(y); this.commit(); }
  addCash(d) { this.career.add_cash(d); this.commit(); }
}
