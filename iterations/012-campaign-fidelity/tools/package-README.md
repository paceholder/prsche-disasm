# NFS Porsche Unleashed, browser engine package

This folder holds the web engine only: HTML, JavaScript, the WebAssembly build (`package/`) and
this README. It contains no game data. You supply your own copy of the game in your browser.

## Host it
Copy the whole folder to any static web host (a router, a NAS, `python3 -m http.server`, nginx).
No server code is needed.

- Desktop: open it in Chrome or Edge (WebGPU is required; the folder picker needs the File System
  Access API). Phones: Chrome on Android and iOS (WebKit) have no
  folder picker that can be remembered, so choose the game folder for the current visit or import
  the zip once (kept in the browser); drive with the on-screen stick, the hamburger button opens
  camera, pause and back-to-menu. Landscape works best.
- The page must be a secure context for WebGPU and the folder picker: `https://...`, or
  `http://localhost` / `http://127.0.0.1`. A plain `http://192.168.x.x` address will not work;
  put https in front of it (that is up to you).

## Give it the game
Open the page and choose one of:
1. Pick the game folder (the one that contains `GameData` and `FEData`). The browser remembers it
   and asks for permission again on the next visit (one click).
2. Import a data zip once (the route to keep on phones). It is unpacked into the browser's private
   storage (about 520 MB free space needed; the page warns, never blocks) and works offline afterwards. The
   browser may delete that storage when space runs low; import again if so.
3. Fallback: the plain folder chooser, valid for the current tab only.

The files are read locally by the browser; nothing is uploaded.

## Version check
If `game-manifest.tsv` sits next to `index.html`, the page compares your files with it and says
KNOWN, PARTIAL or UNKNOWN. It never blocks: choose "Continue anyway". The copyable report lists
differing files and recent page errors, useful when something breaks with another game version.

## For whoever builds the package
These steps run in the private workspace that holds the game, not in this folder.
- Data zip (option 2 above): `python3 tools/make-data-archive.py <game folder> <out.zip>` writes a
  data-only zip (no executables, no drivers, no unused movies; `--keep-unused` keeps everything).
- Manifest for the version check: `python3 tools/make-game-manifest.py <game folder> game-manifest.tsv`,
  then `tools/package-web.sh --manifest game-manifest.tsv <out-dir>` copies it into the package.
- Another game version: ask the friend to run `python3 tools/game-fingerprint.py <their game folder> fingerprint.tsv`
  (the file holds names, sizes and hashes only, no game data) and send it back; compare it with
  the manifest of the version this engine was built against.

## Private use only
The engine is a study project. This package is for private use with your own legally owned copy
of the game. Do not publish it together with game files or a game archive.
