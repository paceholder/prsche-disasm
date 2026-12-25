// Module worker: streams a game zip into the origin private file system (OPFS), directory "game".
// Messages in:  {type:"import", file}  or {type:"reset"}
// Messages out: {type:"progress", files, bytes, total}, {type:"done", files, bytes}, {type:"error", message, quota}
import { Unzip, UnzipInflate } from "./vendor/fflate-0.8.2.js";
import { makeZipPathMapper } from "./landing-core.js";

async function openFile(root, rel) {
  const parts = rel.split("/");
  let dir = root;
  for (const part of parts.slice(0, -1)) dir = await dir.getDirectoryHandle(part, { create: true });
  return dir.getFileHandle(parts.at(-1), { create: true });
}

async function importZip(file) {
  const opfs = await navigator.storage.getDirectory();
  try { await opfs.removeEntry("game", { recursive: true }); } catch {}
  const root = await opfs.getDirectoryHandle("game", { create: true });
  const map = makeZipPathMapper();
  const unzip = new Unzip();
  unzip.register(UnzipInflate);
  let files = 0, bytes = 0, failure = null;
  const pending = [];
  unzip.onfile = entry => {
    const rel = map(entry.name);
    if (!rel) return; // directory or ignored: the entry is never started
    let access = null, at = 0;
    const ready = openFile(root, rel).then(async handle => { access = await handle.createSyncAccessHandle(); });
    const chain = [ready];
    pending.push(ready);
    entry.ondata = (err, chunk, final) => {
      if (err) { failure = err; return; }
      // Chunks arrive in order; each write waits for the handle to open.
      const step = chain[chain.length - 1].then(() => {
        access.write(chunk, { at });
        at += chunk.length;
        bytes += chunk.length;
        if (final) { access.flush(); access.close(); files += 1; }
      });
      chain.push(step);
      pending.push(step);
      step.catch(e => { failure = failure || e; });
    };
    entry.start();
  };
  const reader = file.stream().getReader();
  let last = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) { unzip.push(new Uint8Array(0), true); break; }
    unzip.push(value, false);
    // Back-pressure: let the OPFS writes catch up before the next chunk.
    if (pending.length > 256) { await Promise.all(pending.splice(0)); }
    if (failure) throw failure;
    const now = performance.now();
    if (now - last > 200) { last = now; postMessage({ type: "progress", files, bytes, total: file.size }); }
  }
  await Promise.all(pending);
  if (failure) throw failure;
  postMessage({ type: "done", files, bytes });
}

self.onmessage = async ({ data }) => {
  try {
    if (data.type === "reset") {
      const opfs = await navigator.storage.getDirectory();
      try { await opfs.removeEntry("game", { recursive: true }); } catch {}
      postMessage({ type: "reset-done" });
    } else if (data.type === "import") {
      await importZip(data.file);
    }
  } catch (e) {
    try {
      const opfs = await navigator.storage.getDirectory();
      await opfs.removeEntry("game", { recursive: true });
    } catch {}
    const quota = e?.name === "QuotaExceededError";
    postMessage({ type: "error", quota, message: quota
      ? "Not enough browser storage (about 520 MB free space is needed)."
      : String(e?.message || e) });
  }
};
