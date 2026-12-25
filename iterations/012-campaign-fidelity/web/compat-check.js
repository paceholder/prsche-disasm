// Compatibility check of a game source against a manifest (OpenSpec portable-package, A320).
// Pure and node-testable. The manifest is names, sizes and hashes only, never game data:
// TSV `relpath<TAB>size<TAB>sha256` with `#` header lines (tools/game-fingerprint.py format).
// Never blocks: the result only informs.

export const KNOWN = "KNOWN";
export const PARTIAL = "PARTIAL";
export const UNKNOWN = "UNKNOWN";

export function parseManifest(text) {
  const meta = {};
  const files = [];
  for (const line of String(text).split(/\r?\n/)) {
    if (!line.trim()) continue;
    if (line.startsWith("#")) {
      const [key, ...rest] = line.slice(1).trim().split("\t");
      if (key) meta[key] = rest.join("\t");
      continue;
    }
    const [path, size, sha256] = line.split("\t");
    const n = Number(size);
    if (!path || !Number.isFinite(n)) continue;
    files.push({ path: path.replace(/\\/g, "/"), size: n, sha256: /^[0-9a-f]{64}$/i.test(sha256 || "") ? sha256.toLowerCase() : "" });
  }
  return { meta, files };
}

// Manifest entries the engine never reads are ignored (same list as the data archive).
const IGNORED = [
  /\.(exe|dll|asi|tmp)$/i,
  /^(Drivers|3DSetup|Support)\//i,
  /^FEData\/(Movies|Chron|Showcase|Controls)\//i,
  /(^|\/)(vssver\.scc|\.DS_Store)$/i,
];
export function isEngineFile(path) {
  if (!path.includes("/")) return path.toLowerCase() === "fe.txt"; // other root files are never read
  return !IGNORED.some(re => re.test(path));
}

// Core tables: a difference here means another game version.
export function isCoreFile(path) {
  return /^FEData\/Data\/nfs5[^/]*$/i.test(path) || /^FEData\/Locale\/festrings\.loc$/i.test(path);
}

// Small tables are compared by hash, everything else by size.
export function wantsHash(path, size) {
  return size <= 4 * 1024 * 1024 && (/(^|\/)nfs5[^/]*$/i.test(path) || /\.(loc|hud|ini)$/i.test(path));
}

export async function sha256Hex(bytes, subtle = globalThis.crypto?.subtle) {
  const digest = await subtle.digest("SHA-256", bytes);
  return [...new Uint8Array(digest)].map(b => b.toString(16).padStart(2, "0")).join("");
}

async function mapLimit(items, limit, fn) {
  let next = 0;
  const workers = Array.from({ length: Math.min(limit, items.length) }, async () => {
    while (next < items.length) {
      const i = next++;
      await fn(items[i], i);
    }
  });
  await Promise.all(workers);
}

export async function checkCompat(source, manifest, { hash = sha256Hex, onProgress = null } = {}) {
  const wanted = manifest.files.filter(f => isEngineFile(f.path));
  const missing = [], sizeDiff = [], hashDiff = [], errors = [];
  let done = 0;
  await mapLimit(wanted, 16, async f => {
    try {
      if (!source.has(f.path)) { missing.push(f.path); return; }
      if (wantsHash(f.path, f.size) && f.sha256) {
        const bytes = await source.read(f.path);
        if (bytes.length !== f.size) sizeDiff.push({ path: f.path, expected: f.size, actual: bytes.length });
        else {
          const actual = await hash(bytes);
          if (actual !== f.sha256) hashDiff.push({ path: f.path, expected: f.sha256, actual });
        }
      } else {
        const actual = await source.size(f.path);
        if (actual !== null && actual !== f.size) sizeDiff.push({ path: f.path, expected: f.size, actual });
      }
    } catch (e) {
      errors.push(`${f.path}: ${e?.message || e}`);
    }
    if (onProgress && ++done % 100 === 0) onProgress(done, wanted.length);
  });
  missing.sort(); sizeDiff.sort((a, b) => a.path.localeCompare(b.path)); hashDiff.sort((a, b) => a.path.localeCompare(b.path));
  const differing = missing.length + sizeDiff.length + hashDiff.length;
  const core = [...missing, ...sizeDiff.map(d => d.path), ...hashDiff.map(d => d.path)].filter(isCoreFile);
  let mode = KNOWN;
  if (differing > 0) mode = core.length > 0 || differing / Math.max(1, wanted.length) > 0.5 ? UNKNOWN : PARTIAL;
  return { mode, total: wanted.length, differing, missing, sizeDiff, hashDiff, core, errors, meta: manifest.meta };
}

export const MESSAGES = {
  [KNOWN]: "Known game version.",
  [PARTIAL]: "Version differs, may misbehave: some files differ from the tested version.",
  [UNKNOWN]: "Version differs, may misbehave: key tables or most files differ from the tested version.",
};

// Copyable text report (no game data: names, sizes, hashes). `extra` = {userAgent, sourceKind, errors}.
export function formatReport(result, extra = {}) {
  const lines = [
    `NFS5 compatibility: ${result.mode}`,
    `source: ${extra.sourceKind || "?"}`,
    `reference: ${result.meta?.["version.txt"] || result.meta?.game_dir || "?"}`,
    `engine files checked: ${result.total}, differing: ${result.differing}`,
  ];
  if (extra.userAgent) lines.push(`browser: ${extra.userAgent}`);
  const section = (title, items) => {
    if (!items.length) return;
    lines.push("", `${title} (${items.length}):`, ...items.slice(0, 60));
    if (items.length > 60) lines.push(`... and ${items.length - 60} more`);
  };
  section("missing", result.missing);
  section("size differs (path expected actual)", result.sizeDiff.map(d => `${d.path}\t${d.expected}\t${d.actual}`));
  section("hash differs (path expected actual)", result.hashDiff.map(d => `${d.path}\t${d.expected}\t${d.actual}`));
  section("check errors", result.errors);
  section("page errors", extra.errors || []);
  return lines.join("\n");
}
