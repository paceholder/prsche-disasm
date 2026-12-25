// Run: node --test web/*.test.mjs
import assert from "node:assert/strict";
import test from "node:test";
import { CareerHost, STORAGE_KEY, money } from "./career-host.js";

// A fake of the wasm Career: just enough state to check the host's wiring.
class FakeCareer {
  constructor() { this.s = { year: 1950, era: 0x209, cash: 11000, career_started: false, era_complete: [0, 0, 0], cur: 0 }; this.ev = []; this.list = 0; }
  static load(trn, car, prt, image) {
    if (image[0] === 0xff) throw new Error("bad");
    const c = new FakeCareer(); c.s = JSON.parse(new TextDecoder().decode(image)); return c;
  }
  save() { return new TextEncoder().encode(JSON.stringify(this.s)); }
  state_json() { return JSON.stringify(this.s); }
  tournaments_json(list) { return JSON.stringify([{ index: 0, id: 1, current: this.s.cur === 0, short_name: 100, title: 101, description: 102, restriction: 103, entry_fee: 1500, completed: 2, overall_prize: [12000], allowed_cars: [7], races: [{ track: 1, done: true }, { track: 2, done: false }], list }]); }
  current_tournament_json() { return JSON.parse(this.tournaments_json(0)) && JSON.stringify(JSON.parse(this.tournaments_json(0))[0]); }
  dealer_json() { return JSON.stringify([{ index: 3, car_id: 7, price: 9000 }, { index: 5, car_id: 8, price: 12000 }]); }
  garage_json() { return JSON.stringify([{ index: 0, car_id: 7, record: 3, value: 8500, price_paid: 9000, condition: 97.4, colours: [0, 0, 0, 0, 0, 0], available: true }, { index: 1, car_id: 8, record: 5, value: 1, price_paid: 2, condition: 50, colours: [0, 0, 0, 0, 0, 0], available: true }]); }
  drain_events_json() { const e = this.ev; this.ev = []; return JSON.stringify(e); }
  select_list(l) { this.list = l; this.ev.push({ kind: "race_list_refresh" }); }
  select_tournament(i) { this.s.cur = i; }
  launch_tournament_race(car, abandon) { return car === 7 ? '{"ok":true}' : '{"ok":false,"string":813}'; }
  buy_dealer_car(i) { if (this.s.cash < 9000) return '{"ok":false,"string":802}'; this.s.cash -= 9000; return '{"ok":true}'; }
  cancel_launch() { this.s.running_tourn = -1; this.s.cash += 1500; }
  apply_race_results(pos, aborted, cars) { this.applied = { pos, aborted, cars: [...cars] }; this.s.running_tourn = -1; return JSON.stringify({ ok: true, place: cars[0] ?? 0, gained: 700 }); }
  set_year(y) { this.s.year = y; }
  add_cash(d) { this.s.cash += d; }
  set_career_started() { this.s.career_started = true; }
  race_car_config_json(pos) { return pos === 0 ? JSON.stringify({ part_index: [5, 6], part_damage: [12.5, 0], damage_zones: [3] }) : "null"; }
  apply_race_damage(pos, zones, ids, wear) { this.damage = { pos, zones: [...zones], ids: [...ids], wear: [...wear] }; return pos === 0; }
}

const files = { trn: new Uint8Array(1), car: new Uint8Array(1), prt: new Uint8Array(1) };
const strings = { 100: "Short", 102: "Desc", 470: "Era", 471: "Classic club", 813: "Not allowed", 802: "No cash", 521: "Classic" };
const memory = () => { const m = new Map(); return { getItem: k => m.get(k) ?? null, setItem: (k, v) => m.set(k, v), removeItem: k => m.delete(k), m }; };
const make = (extra = {}) => new CareerHost({ Career: FakeCareer, files, strings, ...extra });

test("money formats thousands", () => assert.equal(money(1234567), "1,234,567"));

test("new career selects the first list and shows the cash box", () => {
  const h = make();
  assert.equal(h.isCareer(), true);
  assert.equal(h.cashText(), "11,000");
  assert.equal(h.loaded, false);
});

test("mutations persist to storage and a new host loads them", () => {
  const storage = memory();
  const h = make({ storage });
  assert.deepEqual(h.buyDealerCar(0), { ok: true });
  assert.ok(storage.m.has(STORAGE_KEY));
  const h2 = make({ storage });
  assert.equal(h2.loaded, true);
  assert.equal(h2.cash(), 2000);
});

test("refusals carry the original string id and text", () => {
  const h = make();
  h.addCash(-5000);
  assert.deepEqual(h.buyDealerCar(0), { ok: false, string: 802, text: "No cash" });
  assert.deepEqual(h.launchRace(8), { ok: false, string: 813, text: "Not allowed" });
  assert.deepEqual(h.launchRace(7), { ok: true });
});

test("corrupt or unavailable storage falls back to a new career", () => {
  const bad = memory(); bad.setItem(STORAGE_KEY, btoa("\xff"));
  assert.equal(make({ storage: bad }).loaded, false);
  const throwing = { getItem() { throw new Error("x"); }, setItem() { throw new Error("x"); }, removeItem() { throw new Error("x"); } };
  const h = make({ storage: throwing });
  assert.equal(h.persist(), false);
  h.reset(); // must not throw
});

test("EventType accessor selects lists and forwards side effects", () => {
  const events = []; let changes = 0;
  const h = make({ onEvent: e => events.push(e.kind), onChange: () => changes++ });
  const a = h.accessor("Tournament.EventType(SHORT)");
  assert.deepEqual(a.items(), ["Era", "Classic club", "", ""]);
  a.step(1);
  assert.equal(a.index(), 1);
  assert.equal(h.career.list, 1);
  assert.ok(events.includes("race_list_refresh"));
  assert.ok(changes > 0);
});

test("Tournament.Tournament fields and remaining races", () => {
  const h = make();
  assert.equal(h.accessor("Tournament.Tournament(ENTRYFEE)").text(), "1,500");
  assert.equal(h.accessor("Tournament.Tournament(PRIZEMONEY)").text(), "12,000");
  assert.equal(h.accessor("Tournament.Tournament(SHORT)").text(), "Short");
  assert.equal(h.accessor("Tournament.Tournament(TIMESCOMPLETED)").text(), "2");
  assert.deepEqual(h.remainingRaces().map(r => r.index), [1]);
  assert.deepEqual(h.eligibleCars().map(c => c.car_id), [7]);
  assert.equal(h.accessor("Bogus"), null);
});

test("SETTYPECAREERMODE routes careerfirst once, then tournament", () => {
  const h = make();
  assert.deepEqual(h.callback("SETTYPECAREERMODE"), { screen: "careerfirst" });
  assert.deepEqual(h.callback("SETTYPECAREERMODE"), { screen: "tournament" });
  assert.equal(h.callback("NOPE"), undefined);
});

test("era tabs mark the current and open eras", () => {
  const h = make();
  h.setYear(1975); h.career.s.era = 0x20a;
  assert.deepEqual(h.eraTabs().map(t => [t.current, t.open]), [[false, true], [true, true], [false, false]]);
});

test("event info accessors read the tournament record (ported from fe-tournament.js, Tourn_DataAccessor 0x506600)", () => {
  const tracks = [{ id: 1, name_string: 301, difficulty: 1, small_pack: "coastalSpSm" }, { id: 2, name_string: 302, difficulty: 0, small_pack: "alpsSm" }];
  const h = make({ tracks, strings: { ...strings, 101: "911 Cup", 103: "Any 911", 451: "intermediate", 321: "COTE", 322: "ALPS" } });
  const text = sel => h.accessor(`Tournament.Tournament${sel ? `(${sel})` : ""}`).text();
  assert.deepEqual(["ENTRYFEE", "PRIZEMONEY", "TIMESCOMPLETED", "CARRESTRICTION", "DESCRIPTION", "SHORT", "DIFFICULTY", ""].map(text),
    ["1,500", "12,000", "2", "Any 911", "Desc", "Short", "intermediate", "911 Cup"]);
  assert.equal(h.accessor("Track1.Track"), null);
  // Tournament.RemainingTracks: the first race of the fake is done, so only the second is listed.
  assert.deepEqual(h.raceViews().map(r => r.name), ["ALPS"]);
  assert.deepEqual(h.trackPicture("tournament").races[0], { sm: "alpsSm", direction: 0, name: "ALPS" });
  assert.equal(h.trackPicture("location"), null);
});

const cars = [3, 5].map(i => ({ index: i, display_name: `Car ${i}`, short_name: `c${i}`, model: `M${i}`, group: 520 + i, colours: [[0xff0000ff, 1, 2, 3], [0xff00ff00, 4, 5, 6]], interiors: [0x11, 0x22] }));

test("dealership accessors list the dealer cars, price and colours (FEGenericCarAccessor 0x4f2ee0)", () => {
  const h = make({ cars, strings: { ...strings, 523: "class A", 525: "class B" } });
  const car = h.accessor("DealerCar.Car(SHORT)");
  assert.deepEqual(car.items(), ["Car 3", "Car 5"]);
  assert.equal(h.accessor("Tournament.Data(DEALERCARPRICE)").text(), "9,000");
  const colour = h.accessor("DealerCar.Colour");
  colour.step(1);
  assert.equal(colour.index(), 1);
  car.step(1); // a new car resets the colours
  assert.equal(car.text(), "Car 5");
  assert.equal(h.accessor("DealerCar.Car(CLASSLISTING)").text(), "class B");
  assert.equal(h.accessor("Tournament.Data(DEALERCARPRICE)").text(), "12,000");
  assert.equal(h.accessor("DealerCar.Colour").index(), 0);
  assert.equal(h.roomCar("DealerCar.Car").record.index, 5);
  h.callback("DEALERCARDEC");
  assert.equal(h.currentDealerCar().index, 3);
});

test("BUYCAR sends the selected record and colour words, selects the new car", () => {
  const sent = [];
  const h = make({ cars });
  const orig = h.career.buy_dealer_car.bind(h.career);
  h.career.buy_dealer_car = (i, c) => { sent.push([i, c]); return orig(i, c); };
  h.accessor("DealerCar.Colour").step(1);
  h.accessor("DealerCar.IntColour").step(1);
  assert.deepEqual(h.callback("BUYCAR"), { ok: true });
  assert.deepEqual(sent[0], [3, [0xff00ff00 | 0, 4, 5, 0x22, 0, 0]]);
  assert.equal(h.cashText(), "2,000");
  assert.equal(h.callback("BUYCAR").text, "No cash");
});

test("owned car accessors read the selected garage car (FEOwnedCarAccessor 0x4f5a60)", () => {
  const h = make({ cars });
  const a = sel => h.accessor(`OwnedCars.Car${sel ? `(${sel})` : ""}`);
  assert.deepEqual(a("SHORT").items(), ["Car 3", "Car 5"]);
  assert.deepEqual(["CURRENTVALUE", "PURCHASEPRICE", "OVERALLDAMAGE", ""].map(s => a(s).text()), ["8,500", "9,000", "97", "Car 3"]);
  assert.equal(a("OVERALLDAMAGE").value(), 97.4);
  a("SHORT").step(1);
  assert.equal(h.currentOwnedCar().car_id, 8);
  assert.equal(a("CURRENTVALUE").text(), "1");
  assert.equal(h.roomCar("OwnedCars.Car").record.index, 5);
  assert.equal(h.canRace(), true);
});

test("running race and race results feed", () => {
  const h = make({ tracks: [{ id: 2, internal_name: "alps" }] });
  assert.equal(h.runningRace(), null);
  h.career.s.running_tourn = 0; h.career.s.running_race = 1;
  const r = h.runningRace();
  assert.equal(r.index, 1);
  assert.equal(r.track.internal_name, "alps");
  // slots are sorted by grid index; slot 0 is the player
  const res = h.applyRaceResults(1, { cars: [{ index: 1, place: 2, time: 90 }, { index: 0, place: 1, time: 80 }] });
  assert.deepEqual(h.career.applied, { pos: 1, aborted: false, cars: [1, 80, 0, 2, 90, 0] });
  assert.equal(res.gained, 700);
  h.applyRaceResults(0, null, true);
  assert.deepEqual(h.career.applied, { pos: 0, aborted: true, cars: [] });
  h.career.s.running_tourn = 0; h.cancelLaunch();
  assert.equal(h.runningRace(), null);
});

test("buying a dealer car plays fesfx 11, a refusal plays nothing, a sale plays 10 (A322)", () => {
  const played = [];
  const h = make({ onSound: id => played.push(id) });
  assert.equal(h.buyDealerCar(3, [0, 0, 0, 0, 0, 0]).ok, true);
  assert.deepEqual(played, [11]);
  h.career.s.cash = 0;
  assert.equal(h.buyDealerCar(3, [0, 0, 0, 0, 0, 0]).ok, false);
  assert.deepEqual(played, [11]);
  h.carSold();
  assert.deepEqual(played, [11, 10]);
});

test("race keys of a garage car and the race damage hand-back", () => {
  const storage = memory();
  const h = make({ storage });
  assert.deepEqual(h.raceCarConfig(0), { part_index: [5, 6], part_damage: [12.5, 0], damage_zones: [3] });
  assert.equal(h.raceCarConfig(4), null);
  assert.equal(h.applyRaceDamage(0, null), false);
  const ok = h.applyRaceDamage(0, { ids: [5, -1], wear: [20.25, 0], zones: [1.5, 2] });
  assert.equal(ok, true);
  assert.deepEqual(h.career.damage, { pos: 0, zones: [1.5, 2], ids: [5, -1], wear: [20.25, 0] });
  assert.ok(storage.m.has(STORAGE_KEY), "persisted");
  // Older wasm builds without the exports: no keys, nothing applied.
  delete FakeCareer.prototype.race_car_config_json;
  delete FakeCareer.prototype.apply_race_damage;
  assert.equal(make().raceCarConfig(0), null);
  assert.equal(make().applyRaceDamage(0, { ids: [], wear: [], zones: [] }), false);
});

test("parts market accessors: rows, names, basket, total and the 810 refusal", () => {
  const view = {
    rows: [
      { kind: "header", group: 0, expanded: true, h: 14 },
      { kind: "market", model: "356", name_id: 5100, category: 1, cat_string: 2554, price: 698, h: 27, in_basket: false },
      { kind: "header", group: 1, expanded: true, h: 14 },
      { kind: "spare", model: "356", name_id: 5100, category: 1, cat_string: 2554, price: 300, h: 27, in_basket: true },
    ],
    selected: 1, basket: [{ buy: false, model: "356", name_id: 5100, category: 1, cat_string: 2554, price: 300, h: 27 }],
    basket_selected: -1, total: 300,
    buttons: { desc: true, buy: true, sell: false, clear: true, remove: false, purchase: true, part_desc: true },
  };
  const calls = [];
  FakeCareer.prototype.parts_enter = function (pos) { calls.push(["enter", pos]); };
  FakeCareer.prototype.parts_screen_json = function () { return JSON.stringify(view); };
  FakeCareer.prototype.parts_select = function (pos, row) { calls.push(["select", pos, row]); };
  FakeCareer.prototype.parts_basket_select = function (row) { calls.push(["bselect", row]); };
  FakeCareer.prototype.parts_callback = function (pos, name) { calls.push([name, pos]); return name === "PURCHASECALLBACK" ? '{"ok":false,"string":810}' : '{"ok":true}'; };
  FakeCareer.prototype.parts_json = function () { return '{"installed":[1],"spares":[5]}'; };
  const cars = [{ index: 3, display_name: "'56 356 A" }];
  const h = make({ cars, strings: { ...strings, 2550: "PARTS AVAILABLE FOR %s", 2551: "PARTS INVENTORY", 2554: "ENGINE", 5100: "Standard Flywheel", 5600: "A flywheel.", 810: "No credits" } });
  h.enterParts();
  assert.deepEqual(calls[0], ["enter", 0]);
  const all = h.accessor("Parts.AllParts");
  assert.equal(all.listStyle, "tree");
  const rows = all.listRows();
  assert.equal(rows[0].text, "PARTS AVAILABLE FOR '56 356 A");
  assert.equal(rows[1].text, "356 Standard Flywheel");
  assert.equal(rows[1].sub, "ENGINE");
  assert.equal(rows[1].right, "698");
  assert.equal(rows[2].text, "PARTS INVENTORY");
  assert.equal(rows[3].dim, true);
  assert.equal(all.selectedRow(), 1);
  assert.equal(all.text(), "356 Standard Flywheel");
  assert.equal(h.accessor("Parts.AllParts(DESC)").text(), "A flywheel.");
  assert.equal(h.accessor("Parts.ShoppingList(TOTAL)").text(), "300");
  assert.equal(h.accessor("Parts.ShoppingList").listRows()[0].right, "300");
  all.selectRow(2);
  assert.deepEqual(calls.at(-1), ["select", 0, 2]);
  assert.equal(h.partsButtons().ID_BUYPARTBUTTON, true);
  assert.equal(h.partsButtons().ID_SELLPARTBUTTON, false);
  assert.deepEqual(h.callback("BUYPARTCALLBACK"), { ok: true });
  assert.deepEqual(h.callback("PURCHASECALLBACK"), { ok: false, string: 810, text: "No credits" });
  assert.deepEqual(h.partsState(), { installed: [1], spares: [5] });
});

test("car setup accessors: install list, buttons, tuning steps and the 650 refusal", () => {
  const view = {
    rows: [
      { installed: true, model: "356", name_id: 5100, category: 1, cat_string: 2554, price: 300, h: 27 },
      { installed: false, model: "356", name_id: 5101, category: 1, cat_string: 2554, price: 200, h: 14 },
    ],
    selected: 1,
    buttons: { parts_desc: true, install_visible: true, uninstall_visible: false, uninstall_enabled: true, gear_panel: false, test_drive: true },
    tuning: [{ name: "FDownForce", index: 50, count: 101, text: "50" }],
    missing: [],
  };
  const calls = [];
  let missing = "[5100]";
  FakeCareer.prototype.setup_enter = function (pos) { calls.push(["enter", pos]); };
  FakeCareer.prototype.setup_screen_json = function () { return JSON.stringify(view); };
  FakeCareer.prototype.setup_select = function (row) { calls.push(["select", row]); };
  FakeCareer.prototype.setup_callback = function (pos, name) { calls.push([name, pos]); return true; };
  FakeCareer.prototype.setup_tuning = function (name, step, v) { calls.push(["tune", name, step, v]); return true; };
  FakeCareer.prototype.setup_missing_json = function () { return missing; };
  const cars = [{ index: 3, display_name: "'56 356 A" }];
  const h = make({ cars, strings: { ...strings, 2552: "INSTALLED", 2565: "UNINSTALLED", 2554: "ENGINE", 5100: "Flywheel", 5101: "Light Flywheel", 5601: "Lighter.", 650: "Missing:" } });
  h.enterSetup();
  assert.deepEqual(calls[0], ["enter", 0]);
  const list = h.accessor("Parts.InstallList");
  assert.equal(list.listStyle, "setup");
  const rows = list.listRows();
  assert.equal(rows[0].text, "356 Flywheel");
  assert.equal(rows[0].right, "INSTALLED");
  assert.equal(rows[0].sub, "ENGINE");
  assert.equal(rows[1].right, "UNINSTALLED");
  assert.equal(rows[1].dim, true);
  assert.equal(list.selectedRow(), 1);
  assert.equal(h.accessor("Parts.InstallList(DESC)").text(), "Lighter.");
  list.selectRow(0);
  assert.deepEqual(calls.at(-1), ["select", 0]);
  const c = h.setupControls();
  assert.deepEqual(c.ID_UNINSTALLBUTTON, { hidden: true, disabled: false });
  assert.equal(c.ID_INSTALLBUTTON.hidden, false);
  const fd = h.accessor("FDownForce");
  assert.equal(fd.index(), 50);
  assert.equal(fd.count(), 101);
  assert.equal(fd.text(), "50");
  fd.step(1);
  assert.deepEqual(calls.at(-2), ["tune", "FDownForce", true, 1]);
  assert.deepEqual(calls.at(-1), ["LEAVE", 0]);
  assert.deepEqual(h.callback("INSTALLPART"), { ok: true });
  assert.deepEqual(h.leaveSetup(), { ok: false, string: 650, text: "Missing:   Flywheel" });
  missing = "[]";
  assert.deepEqual(h.leaveSetup(), { ok: true });
});
