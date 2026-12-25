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
