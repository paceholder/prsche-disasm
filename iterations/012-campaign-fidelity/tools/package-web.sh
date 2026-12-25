#!/bin/sh
# Build the browser engine as a folder to copy to any static web host (OpenSpec portable-package, A320).
#   tools/package-web.sh [--manifest <game-manifest.tsv>] [--skip-build] <out-dir>
#   tools/package-web.sh --verify-only <dir>      only run the game-data check on a folder
# Same build as the playtest builds: wasm32 release with the cargo feature experimental-original-port,
# wasm-bindgen --out-name viewer_impl. The folder holds the web files, package/viewer_impl* and a README,
# never game data. --manifest copies a game manifest (names, sizes, sha256; private distribution only)
# next to index.html and turns the compatibility check on.
set -eu
HERE=$(cd "$(dirname "$0")/.." && pwd)
export PATH="/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH"
MANIFEST=""; SKIP_BUILD=0; VERIFY_ONLY=0; OUT=""
while [ $# -gt 0 ]; do
  case "$1" in
    --manifest) MANIFEST="$2"; shift 2 ;;
    --skip-build) SKIP_BUILD=1; shift ;;
    --verify-only) VERIFY_ONLY=1; shift ;;
    -h|--help) sed -n '2,8p' "$0"; exit 0 ;;
    *) OUT="$1"; shift ;;
  esac
done
[ -n "$OUT" ] || { sed -n '2,8p' "$0"; exit 1; }

# Fails when the folder holds anything game-derived.
verify() {
  dir="$1"; bad=0
  found=$(find "$dir" \( -iname '*.fsh' -o -iname '*.viv' -o -iname '*.crp' -o -iname '*.tpg' -o -iname '*.sim' \
    -o -iname '*.bnk' -o -iname '*.mad' -o -iname '*.exe' -o -iname '*.dll' -o -iname '*.asi' \
    -o -iname '*.scn' -o -iname '*.edg' -o -iname '*.jnc' -o -iname '*.spl' \) -print)
  [ -z "$found" ] || { echo "package-web: game-derived files:"; echo "$found"; bad=1; }
  found=$(find "$dir" -size +50M -print)
  [ -z "$found" ] || { echo "package-web: files over 50 MB:"; echo "$found"; bad=1; }
  found=$(find "$dir" \( -name local -o -name assets -o -name game -o -name GameData -o -name FEData \) -print)
  [ -z "$found" ] || { echo "package-web: dev-only or game folders:"; echo "$found"; bad=1; }
  [ "$bad" = 0 ] || { echo "package-web: FAILED verification of $dir"; return 1; }
  echo "package-web: $dir contains no game data"
}

if [ "$VERIFY_ONLY" = 1 ]; then verify "$OUT"; exit $?; fi

cd "$HERE"
if [ "$SKIP_BUILD" = 0 ]; then
  cargo build --release --target wasm32-unknown-unknown --lib -p porsche-viewer --features experimental-original-port
fi
WASM=target/wasm32-unknown-unknown/release/porsche_viewer.wasm
[ -f "$WASM" ] || { echo "package-web: $WASM missing (build first)"; exit 1; }

rm -rf "$OUT"; mkdir -p "$OUT"
cp -R web/. "$OUT/"
rm -f "$OUT"/*.test.mjs "$OUT"/verify-*.cjs
wasm-bindgen "$WASM" --target web --out-dir "$OUT/package" --out-name viewer_impl
rm -f "$OUT"/package/*.d.ts   # TypeScript declarations are not needed at run time
cp tools/package-README.md "$OUT/README.md"

# Static host: no dev-server probe (no 404 in the console).
sed -i '' 's|<meta name="nfs5-host" content="auto" />|<meta name="nfs5-host" content="static" />|' "$OUT/index.html"
grep -q 'name="nfs5-host" content="static"' "$OUT/index.html" || { echo "package-web: index.html meta not patched"; exit 1; }
if [ -n "$MANIFEST" ]; then
  cp "$MANIFEST" "$OUT/game-manifest.tsv"
  sed -i '' 's|<meta name="nfs5-manifest" content="" />|<meta name="nfs5-manifest" content="game-manifest.tsv" />|' "$OUT/index.html"
  grep -q 'content="game-manifest.tsv"' "$OUT/index.html" || { echo "package-web: manifest meta not patched"; exit 1; }
fi

verify "$OUT"
echo "package-web: built $OUT ($(du -sh "$OUT" | cut -f1))"
