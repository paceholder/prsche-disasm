// Landing page (OpenSpec portable-package, A320): where the game files come from on a static host.
// Routes: remembered directory handle (File System Access API, Chrome/Edge), one-time zip import
// into OPFS, session-only webkitdirectory. All browser storage is wrapped in try/catch.
import { HandleSource, FilesSource, opfsSource } from "./game-source.js";
import { missingRequired, landingRoutes, storageCheck } from "./landing-core.js";

const DB_NAME = "nfs5-portable";
const STORE = "handles";
const KEY = "gameDir";

function idb() {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open(DB_NAME, 1);
    req.onupgradeneeded = () => req.result.createObjectStore(STORE);
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

async function idbRun(mode, fn) {
  const db = await idb();
  try {
    return await new Promise((resolve, reject) => {
      const tx = db.transaction(STORE, mode);
      const req = fn(tx.objectStore(STORE));
      tx.oncomplete = () => resolve(req?.result);
      tx.onerror = () => reject(tx.error);
    });
  } finally {
    db.close();
  }
}

export async function saveHandle(handle) {
  try { await idbRun("readwrite", s => s.put(handle, KEY)); return true; } catch { return false; }
}
export async function loadHandle() {
  try { return (await idbRun("readonly", s => s.get(KEY))) || null; } catch { return null; }
}
export async function forgetHandle() {
  try { await idbRun("readwrite", s => s.delete(KEY)); } catch {}
}

const supportsPicker = () => typeof window.showDirectoryPicker === "function";
const supportsOpfs = () => !!(navigator.storage && navigator.storage.getDirectory);

// Shows the landing page and calls `onSource(source)` once the user supplied a game folder.
// `onSource` returns the list of missing required files (the page stays up and shows them) or [].
export async function showLanding({ onSource, reason = "" }) {
  const root = document.querySelector("#landing");
  if (!root) return;
  document.body.classList.add("static-host");
  root.hidden = false;
  const $ = sel => root.querySelector(sel);
  const status = $("#landingStatus");
  const missingBox = $("#landingMissing");
  const say = text => { status.textContent = text; };
  const showMissing = list => {
    missingBox.hidden = list.length === 0;
    missingBox.replaceChildren();
    if (!list.length) return;
    const head = document.createElement("p");
    head.textContent = "Files missing in the chosen folder (choose the folder that contains GameData and FEData):";
    const ul = document.createElement("ul");
    for (const item of list.slice(0, 40)) {
      const li = document.createElement("li");
      li.textContent = item;
      ul.appendChild(li);
    }
    missingBox.append(head, ul);
  };
  const submit = async source => {
    const missing = await onSource(source);
    showMissing(missing || []);
    if (!missing?.length) root.hidden = true;
  };
  const guard = fn => async (...args) => {
    try { await fn(...args); } catch (e) {
      if (e?.name !== "AbortError") say(`Error: ${e?.message || e}`);
    }
  };

  // Routes by feature detection, never by user agent (A321): a working route is never hidden.
  const routes = landingRoutes({ hasPicker: supportsPicker(), hasOpfs: supportsOpfs() });
  $("#landingBrowserNote").textContent = routes.note;
  if (reason) say(reason);

  // Remembered folder (needs a click when the permission has to be asked again).
  const rememberedBox = $("#landingRemembered");
  const useHandle = guard(async handle => {
    let perm = await handle.queryPermission({ mode: "read" });
    if (perm !== "granted") perm = await handle.requestPermission({ mode: "read" });
    if (perm !== "granted") { say("Folder access was not granted."); return; }
    say("Reading the file list...");
    await submit(await HandleSource.create(handle));
  });
  if (supportsPicker()) {
    const handle = await loadHandle();
    if (handle) {
      rememberedBox.hidden = false;
      $("#landingRememberedName").textContent = `game folder remembered: ${handle.name}`;
      $("#landingUseRemembered").onclick = () => useHandle(handle);
      $("#landingForget").onclick = async () => { await forgetHandle(); rememberedBox.hidden = true; };
      try {
        if ((await handle.queryPermission({ mode: "read" })) === "granted") await useHandle(handle);
      } catch {}
    }
  }

  // Route 1: directory picker, remembered in IndexedDB.
  const pick = $("#landingPick");
  pick.hidden = !routes.pick;
  if (!routes.pick) {
    // Without the handle route its explanation goes too; the folder input is the way to a folder.
    const pickRoute = pick.closest(".route");
    if (pickRoute) pickRoute.hidden = true;
    const folderLabel = $("#landingFolder")?.closest("label");
    if (folderLabel?.firstChild) folderLabel.firstChild.textContent = "Choose the game folder (the one that contains GameData and FEData), this visit only: ";
  }
  pick.onclick = guard(async () => {
    const handle = await window.showDirectoryPicker({ mode: "read" });
    const saved = await saveHandle(handle);
    say(saved ? `Folder "${handle.name}" remembered in this browser.` : "The folder could not be remembered (storage unavailable).");
    await submit(await HandleSource.create(handle));
  });

  // Route 2: zip into OPFS, once.
  const zipBox = $("#landingZipBox");
  zipBox.hidden = !routes.zip;
  const progress = $("#landingProgress");
  const importedBox = $("#landingImported");
  const refreshImported = guard(async () => {
    if (!supportsOpfs()) return;
    const existing = await opfsSource(await navigator.storage.getDirectory());
    importedBox.hidden = !existing;
    if (existing) {
      $("#landingUseImported").onclick = guard(() => submit(existing));
    }
  });
  await refreshImported();
  $("#landingResetImported").onclick = guard(async () => {
    await new Promise(resolve => {
      const w = new Worker("./zip-worker.js", { type: "module" });
      w.onmessage = () => { w.terminate(); resolve(); };
      w.postMessage({ type: "reset" });
    });
    say("Imported copy removed.");
    await refreshImported();
  });
  $("#landingZip").onchange = guard(async event => {
    const file = event.target.files[0];
    if (!file) return;
    try { await navigator.storage.persist?.(); } catch {}
    try {
      const check = storageCheck(await navigator.storage.estimate?.());
      if (!check.ok && !window.confirm(check.text)) { say("Import cancelled."); return; }
      if (check.text && check.ok) say(check.text);
    } catch {}
    progress.hidden = false;
    progress.value = 0;
    say("Unpacking into browser storage...");
    const worker = new Worker("./zip-worker.js", { type: "module" });
    const result = await new Promise(resolve => {
      worker.onmessage = ({ data }) => {
        if (data.type === "progress") {
          progress.value = data.total ? data.bytes / (data.total * 1.3) : 0;
          say(`Files unpacked: ${data.files}`);
        } else resolve(data);
      };
      worker.onerror = e => resolve({ type: "error", message: e.message || "worker error" });
      worker.postMessage({ type: "import", file });
    });
    worker.terminate();
    progress.hidden = true;
    if (result.type === "error") { say(result.message); return; }
    say(`Done: ${result.files} files.`);
    await refreshImported();
    const imported = await opfsSource(await navigator.storage.getDirectory());
    if (imported) await submit(imported);
  });

  // Route 3: webkitdirectory, session only.
  $("#landingFolder").onchange = guard(async event => {
    const list = Array.from(event.target.files || []);
    if (!list.length) return;
    await submit(new FilesSource(list));
  });
}

export { missingRequired };
