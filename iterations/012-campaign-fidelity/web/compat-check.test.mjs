import test from "node:test";
import assert from "node:assert/strict";
import { webcrypto } from "node:crypto";
import { parseManifest, checkCompat, isEngineFile, wantsHash, formatReport, sha256Hex, KNOWN, PARTIAL, UNKNOWN } from "./compat-check.js";
import { FilesSource } from "./game-source.js";

const hash = bytes => sha256Hex(bytes, webcrypto.subtle);
const enc = s => new TextEncoder().encode(s);
const fakeFile = (rel, text) => { const b = enc(text); return { name: rel, webkitRelativePath: "r/" + rel, size: b.length, arrayBuffer: async () => b.buffer.slice(0), slice: (s, e) => ({ arrayBuffer: async () => b.slice(s, e).buffer }) }; };

async function manifestFor(files) {
  const lines = ["# game_dir\tapp", "# version.txt\t3.5"];
  for (const [p, t] of Object.entries(files)) lines.push(`${p}\t${enc(t).length}\t${await hash(enc(t))}`);
  return parseManifest(lines.join("\n"));
}
const base = { "FEData/Data/nfs5.car": "car", "FEData/Data/nfs5.trk": "trk", "FEData/Locale/festrings.loc": "loc",
  "GameData/Track/alps.crp": "crp1", "nfs5.exe": "MZ", "FEData/Movies/a.vid": "mov", "version.txt": "3.5" };
const source = over => new FilesSource(Object.entries({ ...base, ...over }).filter(([, v]) => v !== null).map(([p, t]) => fakeFile(p, t)));

test("parseManifest reads headers and rows", async () => {
  const m = await manifestFor({ "a/b.txt": "x" });
  assert.equal(m.meta.game_dir, "app");
  assert.equal(m.files.length, 1);
  assert.equal(m.files[0].size, 1);
});

test("engine file filter and hash policy", () => {
  assert.ok(!isEngineFile("nfs5.exe") && !isEngineFile("Drivers/x.dll") && !isEngineFile("FEData/Movies/a.vid") && !isEngineFile("version.txt"));
  assert.ok(isEngineFile("fe.txt") && isEngineFile("GameData/Track/alps.crp"));
  assert.ok(wantsHash("FEData/Data/nfs5.car", 100) && !wantsHash("GameData/Music/zzzymus.viv", 100) && !wantsHash("FEData/Data/nfs5.car", 1e9));
});

test("KNOWN when everything matches (extra files and ignored entries do not matter)", async () => {
  const m = await manifestFor(base);
  const r = await checkCompat(source({ "extra.bin": "x", "nfs5.exe": null }), m, { hash });
  assert.equal(r.mode, KNOWN);
  assert.equal(r.total, 3 + 0 + 1 - 0); // car, trk, loc, crp
});

test("PARTIAL when a non-core file differs", async () => {
  const m = await manifestFor(base);
  const r = await checkCompat(source({ "GameData/Track/alps.crp": "different size" }), m, { hash });
  assert.equal(r.mode, PARTIAL);
  assert.equal(r.sizeDiff[0].path, "GameData/Track/alps.crp");
});

test("UNKNOWN when a core table hash differs, and the report lists it", async () => {
  const m = await manifestFor(base);
  const r = await checkCompat(source({ "FEData/Data/nfs5.car": "xyz" }), m, { hash });
  assert.equal(r.mode, UNKNOWN);
  assert.deepEqual(r.hashDiff.map(d => d.path), ["FEData/Data/nfs5.car"]);
  const text = formatReport(r, { sourceKind: "files", userAgent: "UA", errors: ["boom"] });
  assert.match(text, /UNKNOWN/);
  assert.match(text, /nfs5\.car/);
  assert.match(text, /boom/);
});

test("UNKNOWN when most files are missing", async () => {
  const m = await manifestFor(base);
  const r = await checkCompat(source({ "GameData/Track/alps.crp": null, "FEData/Data/nfs5.trk": null }), m, { hash });
  assert.equal(r.mode, UNKNOWN);
  assert.ok(r.missing.includes("FEData/Data/nfs5.trk"));
});

test("big pak: size only, no read", async () => {
  const text = "p".repeat(10);
  let reads = 0;
  const src = { has: () => true, read: async () => { reads++; return enc(text); }, size: async () => 10 };
  const m = parseManifest(`GameData/Music/zzzymus.viv\t10\t${"a".repeat(64)}`);
  const r = await checkCompat(src, m, { hash });
  assert.equal(r.mode, KNOWN);
  assert.equal(reads, 0);
});
