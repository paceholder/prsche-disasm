// Compatibility check UI and page error capture (OpenSpec portable-package, A320).
import { parseManifest, checkCompat, formatReport, MESSAGES, KNOWN } from "./compat-check.js";

// Last page errors and console errors/warnings, for the copyable report.
const captured = [];
const keep = text => { captured.push(String(text).slice(0, 300)); if (captured.length > 50) captured.shift(); };
if (typeof window !== "undefined") {
  window.addEventListener("error", e => keep(`error: ${e.message} (${e.filename}:${e.lineno})`));
  window.addEventListener("unhandledrejection", e => keep(`rejection: ${e.reason?.message || e.reason}`));
  for (const level of ["error", "warn"]) {
    const original = console[level];
    console[level] = (...args) => {
      keep(`console.${level}: ${args.map(a => (a instanceof Error ? a.message : String(a))).join(" ")}`);
      original.apply(console, args);
    };
  }
}

// Manifest location: <meta name="nfs5-manifest" content="game-manifest.tsv"> (set by package-web.sh
// when a manifest was copied) or ?manifest=<url>. Empty: the check is skipped (no request at all).
function manifestUrl() {
  const q = new URLSearchParams(location.search).get("manifest");
  return q || document.querySelector('meta[name="nfs5-manifest"]')?.content || "";
}

export function pageErrors() { return captured.slice(); }

// Resolves when the game may start. KNOWN, no manifest and check failures resolve at once;
// otherwise the panel shows "Continue anyway". `blocking:false` shows the panel without waiting.
export async function runCompatCheck(source, { blocking = true } = {}) {
  const url = manifestUrl();
  if (!url) return null;
  let result;
  try {
    const res = await fetch(url, { cache: "no-store" });
    if (!res.ok) return null;
    result = await checkCompat(source, parseManifest(await res.text()));
  } catch (e) {
    console.warn("Compatibility check skipped:", e);
    return null;
  }
  if (result.mode === KNOWN) return result;
  const report = formatReport(result, { userAgent: navigator.userAgent, sourceKind: source.kind, errors: captured });
  const panel = document.querySelector("#compat");
  if (!panel) return result;
  panel.replaceChildren();
  const card = document.createElement("div");
  card.className = "overlay-card";
  const title = document.createElement("h1");
  title.textContent = result.mode === "PARTIAL" ? "Game version: partly matches" : "Game version: unknown";
  const message = document.createElement("p");
  message.textContent = MESSAGES[result.mode];
  const detail = document.createElement("p");
  detail.className = "note";
  detail.textContent = `Files that differ: ${result.differing} of ${result.total}; missing: ${result.missing.length}.`;
  const list = document.createElement("ul");
  for (const path of [...result.missing, ...result.sizeDiff.map(d => d.path), ...result.hashDiff.map(d => d.path)].slice(0, 12)) {
    const li = document.createElement("li");
    li.textContent = path;
    list.appendChild(li);
  }
  const area = document.createElement("textarea");
  area.readOnly = true;
  area.value = report;
  const copy = document.createElement("button");
  copy.type = "button";
  copy.className = "btn-subtle";
  copy.textContent = "Copy report";
  const go = document.createElement("button");
  go.type = "button";
  go.textContent = "Continue anyway";
  card.append(title, message, detail, list, area, copy, go);
  panel.appendChild(card);
  panel.hidden = false;
  copy.onclick = async () => {
    try { await navigator.clipboard.writeText(report); copy.textContent = "Copied"; }
    catch { area.select(); copy.textContent = "Selected: press Ctrl+C"; }
  };
  if (!blocking) {
    go.onclick = () => { panel.hidden = true; };
    return result;
  }
  await new Promise(resolve => { go.onclick = () => { panel.hidden = true; resolve(); }; });
  return result;
}
