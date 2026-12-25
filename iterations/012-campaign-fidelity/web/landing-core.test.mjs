import test from "node:test";
import assert from "node:assert/strict";
import { missingRequired, makeZipPathMapper, REQUIRED_FILES } from "./landing-core.js";
import { FilesSource } from "./game-source.js";

const f = rel => ({ name: rel.split("/").pop(), webkitRelativePath: "root/" + rel, size: 1 });

test("missingRequired lists what a folder without GameData lacks", () => {
  const s = new FilesSource([f("FEData/Data/nfs5.car"), f("FEData/Data/nfs5.trk")]);
  const m = missingRequired(s);
  assert.ok(m.includes("GameData/"));
  assert.ok(m.includes("FEData/Data/nfs5.per"));
  assert.ok(!m.includes("FEData/Data/nfs5.car"));
});

test("missingRequired is empty for a complete layout", () => {
  const s = new FilesSource([...REQUIRED_FILES.map(f),
    f("GameData/Track/alps.crp"), f("GameData/CarModel/356a/356a.crp")]);
  assert.deepEqual(missingRequired(s), []);
});

test("zip mapper keeps game-rooted entries", () => {
  const m = makeZipPathMapper();
  assert.equal(m("FEData/Data/nfs5.car"), "FEData/Data/nfs5.car");
  assert.equal(m("FEData/"), null);
  assert.equal(m("__MACOSX/x"), null);
  assert.equal(m("GameData/../../evil"), null);
  assert.equal(m("fe.txt"), "fe.txt");
});

test("zip mapper strips one wrapper folder decided by the first file", () => {
  const m = makeZipPathMapper();
  assert.equal(m("app/FEData/Data/nfs5.car"), "FEData/Data/nfs5.car");
  assert.equal(m("app/GameData/Track/a.crp"), "GameData/Track/a.crp");
  assert.equal(m("app/.DS_Store"), null);
});

import { landingRoutes, storageCheck, GAME_STORAGE_BYTES } from "./landing-core.js";

test("routes follow feature detection: iPhone-like (no picker, OPFS) keeps folder input and zip", () => {
  const r = landingRoutes({ hasPicker: false, hasOpfs: true });
  assert.deepEqual([r.pick, r.zip, r.folder], [false, true, true]);
  assert.match(r.note, /this visit only/);
});

test("routes: desktop Chrome shows every route, no OPFS hides only the zip", () => {
  const d = landingRoutes({ hasPicker: true, hasOpfs: true });
  assert.deepEqual([d.pick, d.zip, d.folder], [true, true, true]);
  const n = landingRoutes({ hasPicker: false, hasOpfs: false });
  assert.deepEqual([n.pick, n.zip, n.folder], [false, false, true]);
});

test("storage check warns below about 520 MB but never on missing or implausible estimates", () => {
  assert.equal(storageCheck({ quota: 400 * 1024 * 1024, usage: 0 }).ok, false);
  assert.equal(storageCheck({ quota: 10 * GAME_STORAGE_BYTES, usage: 0 }).ok, true);
  assert.equal(storageCheck({}).ok, true);
  assert.equal(storageCheck(undefined).ok, true);
  assert.equal(storageCheck({ quota: 5 * 1024 * 1024, usage: 0 }).ok, true); // implausible
  assert.match(storageCheck({ quota: 400 * 1024 * 1024, usage: 0 }).text, /520 MB/);
});
