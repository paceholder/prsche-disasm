// Pure helpers of the landing page (OpenSpec portable-package, A320): required files and the
// zip entry to relative path mapping. No game data.

// Files without which the engine cannot start; checked case-insensitively.
export const REQUIRED_FILES = [
  "FEData/Data/nfs5.car",
  "FEData/Data/nfs5.trk",
  "FEData/Data/nfs5.per",
  "FEData/Data/nfs5.trn",
  "FEData/Locale/festrings.loc",
];
export const REQUIRED_DIRS = ["GameData", "FEData"];

// Missing required items of a source (empty list = can start). Never throws.
export function missingRequired(source) {
  const missing = [];
  const lower = source.list().map(p => p.toLowerCase());
  for (const dir of REQUIRED_DIRS) {
    if (!lower.some(p => p.startsWith(dir.toLowerCase() + "/"))) missing.push(`${dir}/`);
  }
  for (const rel of REQUIRED_FILES) {
    if (!source.has(rel) && !missing.includes(`${rel.split("/")[0]}/`)) missing.push(rel);
  }
  if (!lower.some(p => p.startsWith("gamedata/track/") && p.endsWith(".crp"))
    && !missing.includes("GameData/")) missing.push("GameData/Track/*.crp");
  if (!lower.some(p => p.startsWith("gamedata/carmodel/") && p.endsWith(".crp"))
    && !missing.includes("GameData/")) missing.push("GameData/CarModel/*.crp");
  return missing;
}

const TOP_LEVEL = new Set(["fedata", "gamedata"]);

// Maps zip entry names to relative game paths. Directories, __MACOSX and unsafe names give null.
// When the first file sits inside one wrapper folder (not FEData/GameData), that folder is stripped
// from every entry.
export function makeZipPathMapper() {
  let strip = null;
  return name => {
    const raw = String(name).replace(/\\/g, "/");
    if (raw.endsWith("/")) return null;
    const parts = raw.split("/").filter(p => p !== "" && p !== ".");
    if (parts.length === 0 || parts.includes("..") || parts[0] === "__MACOSX") return null;
    if (strip === null) strip = parts.length > 1 && !TOP_LEVEL.has(parts[0].toLowerCase());
    const out = strip ? parts.slice(1) : parts;
    if (out.length === 0 || out.some(p => p === ".DS_Store")) return null;
    return out.join("/");
  };
}

// ---- Phones (OpenSpec mobile-support, A321) ----
// Space the unpacked game needs in the origin's private storage (about 520 MB).
export const GAME_STORAGE_BYTES = 520 * 1024 * 1024;
// Below this a reported quota is not believed (some browsers report tiny or rounded values).
const PLAUSIBLE_QUOTA_BYTES = 100 * 1024 * 1024;

// Which routes to offer, decided by feature detection only (never by user agent): the handle
// route needs showDirectoryPicker, the zip route needs OPFS, the plain folder input
// (webkitdirectory) is always offered because it works on desktop and on iOS.
export function landingRoutes({ hasPicker = false, hasOpfs = false } = {}) {
  return {
    pick: Boolean(hasPicker),
    zip: Boolean(hasOpfs),
    folder: true,
    note: hasPicker
      ? "Works in Chrome and Edge."
      : "This browser cannot remember a folder. Choosing a folder works for this visit only; the zip import is kept in the browser.",
  };
}

// estimate: navigator.storage.estimate() result. Never blocks: {ok:false} only means "ask the
// user whether to continue"; a missing or implausible estimate is ok (iOS reports unreliably).
export function storageCheck(estimate, needed = GAME_STORAGE_BYTES) {
  const quota = estimate?.quota, usage = estimate?.usage ?? 0;
  if (!Number.isFinite(quota) || quota < PLAUSIBLE_QUOTA_BYTES) return { ok: true, text: "" };
  const free = Math.max(0, quota - usage);
  const mb = n => Math.round(n / (1024 * 1024));
  if (free < needed) {
    return { ok: false, text: `The browser reports only about ${mb(free)} MB of storage free; the game needs about ${mb(needed)} MB. The report can be wrong on phones. Continue anyway?` };
  }
  return { ok: true, text: `Browser storage: about ${mb(free)} MB free, ${mb(needed)} MB needed.` };
}
