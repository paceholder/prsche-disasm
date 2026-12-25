// One resource source for every game-file read of the web engine (OpenSpec portable-package, A320).
// Tooling only: no game behaviour. Files are addressed by exact relative path (forward slashes,
// case-insensitive), never by base name, so a picked folder cannot pull files from other folders.
//
// Interface of every source:
//   kind          "server" | "files" | "handle" | "opfs"
//   label         short text for the UI ("local/game", folder name, ...)
//   list()        relative paths as spelled by the source
//   has(rel)      true when rel exists
//   resolve(rel)  the source's own spelling of rel, or null
//   read(rel)     Promise<Uint8Array> of the whole file (throws when missing)
//   readRange(rel, start, end)  Promise<Uint8Array> of bytes start..end inclusive (clamped)
//   size(rel)     Promise<number|null> byte size when cheaply known

export function normalizePath(path) {
  const parts = String(path ?? "").replace(/\\/g, "/").split("/").filter(p => p !== "" && p !== ".");
  return parts.join("/");
}

export class IndexedSource {
  constructor(kind, label, entries) {
    this.kind = kind;
    this.label = label;
    this.index = new Map(); // lower-case normalised path -> entry
    for (const entry of entries) {
      const path = normalizePath(entry.path);
      if (!path) continue;
      const key = path.toLowerCase();
      if (!this.index.has(key)) this.index.set(key, { ...entry, path });
    }
    this.paths = [...this.index.values()].map(e => e.path);
  }

  list() { return this.paths.slice(); }

  resolve(rel) { return this.index.get(normalizePath(rel).toLowerCase())?.path ?? null; }

  has(rel) { return this.index.has(normalizePath(rel).toLowerCase()); }

  entry(rel) {
    const entry = this.index.get(normalizePath(rel).toLowerCase());
    if (!entry) throw new Error(`нет файла ${normalizePath(rel)}`);
    return entry;
  }

  async read(rel) { return this._read(this.entry(rel)); }

  async readRange(rel, start, end) { return this._readRange(this.entry(rel), start, end); }

  async size(rel) { return this._size(this.entry(rel)); }

  async _size() { return null; }

  async _readRange(entry, start, end) {
    const all = await this._read(entry);
    return all.subarray(start, end + 1);
  }
}

// The dev server (`scripts/serve-web.py`): file list from /api/game-files, bytes from /game/<path>.
export class ServerSource extends IndexedSource {
  constructor(files, fetchFn = (...a) => fetch(...a), base = "/game/") {
    super("server", "local/game", files.map(path => ({ path })));
    this.fetchFn = fetchFn;
    this.base = base;
    this.whole = new Map(); // archives the server returned whole for a Range request
  }

  // Null when there is no server listing (static host, offline).
  static async probe(fetchFn = (...a) => fetch(...a), base = "/game/") {
    try {
      const res = await fetchFn("/api/game-files");
      if (!res.ok) return null;
      const files = await res.json();
      return Array.isArray(files) && files.length > 0 ? new ServerSource(files, fetchFn, base) : null;
    } catch {
      return null;
    }
  }

  url(entry) { return this.base + entry.path.split("/").map(encodeURIComponent).join("/"); }

  async _read(entry) {
    const resp = await this.fetchFn(this.url(entry));
    if (!resp.ok) throw new Error(`${entry.path}: HTTP ${resp.status}`);
    return new Uint8Array(await resp.arrayBuffer());
  }

  async _readRange(entry, start, end) {
    const cached = this.whole.get(entry.path);
    if (cached) return cached.subarray(start, end + 1);
    const resp = await this.fetchFn(this.url(entry), { headers: { Range: `bytes=${start}-${end}` } });
    if (!resp.ok) throw new Error(`${entry.path}: HTTP ${resp.status}`);
    const data = new Uint8Array(await resp.arrayBuffer());
    if (resp.status === 206) return data;
    this.whole.set(entry.path, data); // no range support: keep the whole file
    return data.subarray(start, end + 1);
  }

  async _size(entry) {
    try {
      const resp = await this.fetchFn(this.url(entry), { method: "HEAD" });
      const n = Number(resp.headers.get("content-length"));
      return resp.ok && Number.isFinite(n) ? n : null;
    } catch {
      return null;
    }
  }
}

// A list of File objects from `<input webkitdirectory>` or a drop. The picked root folder name
// (first segment of webkitRelativePath, shared by every file) is stripped.
export class FilesSource extends IndexedSource {
  constructor(files, label) {
    const list = Array.from(files || []);
    const rels = list.map(f => normalizePath(f.webkitRelativePath || f.name));
    const roots = new Set(rels.map(r => r.split("/")[0]));
    const strip = list.length > 0 && roots.size === 1 && rels.every(r => r.includes("/"));
    super("files", label || (strip ? [...roots][0] : "файлы"),
      list.map((file, i) => ({ path: strip ? rels[i].slice(rels[i].indexOf("/") + 1) : rels[i], file })));
  }

  async _read(entry) { return new Uint8Array(await entry.file.arrayBuffer()); }

  async _readRange(entry, start, end) {
    return new Uint8Array(await entry.file.slice(start, end + 1).arrayBuffer());
  }

  async _size(entry) { return entry.file.size; }
}

// Depth-first listing of a FileSystemDirectoryHandle (File System Access API or OPFS).
async function walkDirectory(dir, prefix, out) {
  for await (const [name, handle] of dir.entries()) {
    const path = prefix ? `${prefix}/${name}` : name;
    if (handle.kind === "directory") await walkDirectory(handle, path, out);
    else out.push({ path, handle });
  }
  return out;
}

// A FileSystemDirectoryHandle from showDirectoryPicker (kind "handle") or the OPFS root (kind "opfs").
export class HandleSource extends IndexedSource {
  constructor(entries, label, kind = "handle", rootHandle = null) {
    super(kind, label, entries);
    this.rootHandle = rootHandle;
  }

  static async create(dirHandle, { kind = "handle", label } = {}) {
    const entries = await walkDirectory(dirHandle, "", []);
    return new HandleSource(entries, label || dirHandle.name || kind, kind, dirHandle);
  }

  async _file(entry) { return entry.handle.getFile(); }

  async _read(entry) { return new Uint8Array(await (await this._file(entry)).arrayBuffer()); }

  async _readRange(entry, start, end) {
    return new Uint8Array(await (await this._file(entry)).slice(start, end + 1).arrayBuffer());
  }

  async _size(entry) { return (await this._file(entry)).size; }
}

// The game copy imported into the origin private file system (one-time zip import).
export async function opfsSource(root, dirName = "game") {
  let dir;
  try { dir = await root.getDirectoryHandle(dirName); } catch { return null; }
  const source = await HandleSource.create(dir, { kind: "opfs", label: "OPFS" });
  return source.list().length ? source : null;
}
