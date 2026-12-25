import test from "node:test";
import assert from "node:assert/strict";
import { normalizePath, ServerSource, FilesSource, HandleSource, opfsSource } from "./game-source.js";

const fakeFile = (rel, text) => {
  const bytes = new TextEncoder().encode(text);
  return {
    name: rel.split("/").pop(), webkitRelativePath: rel, size: bytes.length,
    arrayBuffer: async () => bytes.buffer.slice(0),
    slice: (s, e) => ({ arrayBuffer: async () => bytes.slice(s, e).buffer }),
  };
};
const fakeDir = (name, tree) => ({
  kind: "directory", name,
  async *entries() {
    for (const [k, v] of Object.entries(tree)) {
      yield [k, typeof v === "string"
        ? { kind: "file", name: k, getFile: async () => fakeFile(k, v) }
        : fakeDir(k, v)];
    }
  },
  getDirectoryHandle: async n => { if (!tree[n] || typeof tree[n] === "string") throw new Error("nf"); return fakeDir(n, tree[n]); },
});
const text = u8 => new TextDecoder().decode(u8);

test("normalizePath folds separators and dots", () => {
  assert.equal(normalizePath("\\FEData\\.\\Data//nfs5.car"), "FEData/Data/nfs5.car");
  assert.equal(normalizePath("./a/b"), "a/b");
});

test("FilesSource strips the picked root, folds case, no basename collision", async () => {
  const s = new FilesSource([
    fakeFile("app/FEData/Data/nfs5.car", "car"),
    fakeFile("app/GameData/CarModel/356a/356a.crp", "crp"),
    fakeFile("app/GameData/Track/Data/nfs5.car", "decoy"),
  ]);
  assert.equal(s.label, "app");
  assert.ok(s.has("fedata/data/NFS5.CAR"));
  assert.equal(s.resolve("fedata/data/NFS5.CAR"), "FEData/Data/nfs5.car");
  assert.equal(text(await s.read("fedata/data/nfs5.car")), "car");
  assert.equal(s.has("nfs5.car"), false); // basename alone selects nothing
  await assert.rejects(() => s.read("nfs5.car"));
  assert.equal(text(await s.readRange("FEData/Data/nfs5.car", 1, 2)), "ar");
  assert.equal(await s.size("FEData/Data/nfs5.car"), 3);
});

test("FilesSource keeps paths when roots differ or files are flat", () => {
  const s = new FilesSource([fakeFile("a/x.txt", "1"), fakeFile("b/y.txt", "2")]);
  assert.deepEqual(s.list().sort(), ["a/x.txt", "b/y.txt"]);
  const flat = new FilesSource([{ ...fakeFile("z.bin", "z"), webkitRelativePath: "" }]);
  assert.deepEqual(flat.list(), ["z.bin"]);
});

test("HandleSource walks nested directories", async () => {
  const root = fakeDir("Game", { "fe.txt": "fe", GameData: { Music: { "zzzymus.viv": "0123456789" } } });
  const s = await HandleSource.create(root);
  assert.equal(s.kind, "handle");
  assert.equal(s.label, "Game");
  assert.deepEqual(s.list().sort(), ["GameData/Music/zzzymus.viv", "fe.txt"]);
  assert.equal(text(await s.readRange("gamedata/music/ZZZYMUS.viv", 2, 4)), "234");
  assert.equal(await s.size("FE.TXT"), 2);
});

test("opfsSource reads the game directory or returns null", async () => {
  const root = fakeDir("", { game: { "a.txt": "a" } });
  const s = await opfsSource(root);
  assert.equal(s.kind, "opfs");
  assert.ok(s.has("A.TXT"));
  assert.equal(await opfsSource(fakeDir("", {})), null);
});

test("ServerSource fetches /game/<encoded path>, ranges and whole-file fallback", async () => {
  const calls = [];
  const body = new TextEncoder().encode("0123456789");
  const fetchFn = async (url, opts = {}) => {
    calls.push([url, opts.headers?.Range]);
    if (url === "/api/game-files") return { ok: true, json: async () => ["FEData/Controls/a b.txt", "x.bin"] };
    if (url.endsWith("x.bin") && opts.headers?.Range) return { ok: true, status: 200, arrayBuffer: async () => body.buffer.slice(0) };
    return { ok: true, status: 200, arrayBuffer: async () => body.buffer.slice(0) };
  };
  const s = await ServerSource.probe(fetchFn);
  assert.equal(s.kind, "server");
  await s.read("fedata/controls/A B.txt");
  assert.equal(calls.at(-1)[0], "/game/FEData/Controls/a%20b.txt");
  assert.equal(text(await s.readRange("x.bin", 3, 5)), "345");
  const before = calls.length;
  assert.equal(text(await s.readRange("x.bin", 0, 1)), "01");
  assert.equal(calls.length, before); // served from the cached whole file
});

test("ServerSource.probe is null without a listing", async () => {
  assert.equal(await ServerSource.probe(async () => ({ ok: false })), null);
  assert.equal(await ServerSource.probe(async () => { throw new Error("offline"); }), null);
  assert.equal(await ServerSource.probe(async () => ({ ok: true, json: async () => [] })), null);
});
