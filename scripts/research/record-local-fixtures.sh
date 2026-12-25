#!/usr/bin/env bash
# Regenerates the game-derived test fixtures from YOUR OWN copy of the game.
#
# The repository contains no data taken from the original game. Tests that compare this port
# with the original (SIM-derived car specs, AI track graphs, engine audio, cameras, the race-intro camera) replay
# recordings made by executing the original nfs5.exe in Unicorn against game files. The
# recordings are written to the gitignored local/fixtures/ and the tests skip when they are
# absent.
#
# Usage: scripts/research/record-local-fixtures.sh [--check]
#   GAME_DIR  game install (default: <repo>/local/game, must contain nfs5.exe and GameData/)
#   PYTHON    Python 3 with `unicorn==2.1.3` installed (default: python3)
#   --check   also compare against scripts/research/local-fixtures.sha256 (hashes of the data the
#             tests were verified with); a mismatch means the recorder or the game files differ
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
GAME_DIR="${GAME_DIR:-$ROOT/local/game}"
PYTHON="${PYTHON:-python3}"
OUT="$ROOT/local/fixtures"
HASHES="$ROOT/scripts/research/local-fixtures.sha256"
R="$ROOT/scripts/research"

[ -f "$GAME_DIR/nfs5.exe" ] || { echo "nfs5.exe not found in $GAME_DIR (set GAME_DIR)" >&2; exit 1; }
"$PYTHON" -c 'import unicorn' 2>/dev/null || { echo "$PYTHON needs the 'unicorn' package (pip install unicorn==2.1.3); set PYTHON" >&2; exit 1; }
mkdir -p "$OUT"

run() { echo "== $1"; "$PYTHON" "$R/$1" --game-dir "$GAME_DIR" "${@:2}"; }

run replay-vehicle-sim.py --out "$OUT/vehicle-sim.tsv"
run replay-vehicle-parts.py --data "$GAME_DIR" --out "$OUT/vehicle-parts.tsv"   # ~1.5 min
for s in tyre engine controls step ground keyboard; do run "replay-vehicle-$s.py" --out-dir "$OUT"; done
run replay-camera.py --out-dir "$OUT"
run replay-camera-anim.py --out-dir "$OUT"
run replay-camera.py --ceiling --polygons "$ROOT/local/derived/support" --out-dir "$OUT"   # ~10 min
run replay-look-input.py --out-dir "$OUT"
run replay-engine-audio.py --out-dir "$OUT"
run replay-ai-track.py --out "$OUT/ai-track-graph.tsv"
run replay-ai-query.py --out "$OUT/ai-track-query.tsv"
run replay-ai-ais.py --out "$OUT/ai-ais.tsv"
run replay-ai-planner.py --out "$OUT/ai-planner.tsv"
run replay-ai-loop.py --out "$OUT/ai-loop.tsv"
run replay-career-progress.py --table "$GAME_DIR/FEData/Data/nfs5.trn" --seeds 1,2,3 --out "$OUT/career-progress-trn.tsv"
run replay-career-garage.py --data "$GAME_DIR" --out "$OUT/career-garage-car.tsv"
run replay-career-parts.py --data "$GAME_DIR" --out "$OUT/career-parts-car.tsv"
run replay-career-parts-screen.py --data "$GAME_DIR" --out "$OUT/career-parts-screen-car.tsv"   # ~1 min
run replay-career-car-setup.py --data "$GAME_DIR" --out "$OUT/career-car-setup-car.tsv"   # ~3 min
run replay-career-market.py --data "$GAME_DIR" --out "$OUT/career-market-car.tsv"   # ~12 min
run replay-career-save.py --data "$GAME_DIR" --out "$OUT/career-save-car.tsv"
run replay-race-car-config.py --data "$GAME_DIR" --out "$OUT/race-car-config-car.tsv"
run replay-career-race-wear.py --data "$GAME_DIR" --rounds 2 --out "$OUT/career-race-wear-car.tsv"
run replay-car-deform.py --data "$GAME_DIR" --cars 356a,gt1,996 --out "$OUT/car-deform-cars.tsv"
run replay-sky-draw.py --tracks --out "$OUT/sky-draw-tracks.tsv"
run replay-sky-sun.py --tracks --out "$OUT/sky-sun-tracks.tsv"
run replay-flare-resolve.py --tracks --out "$OUT/flare-resolve-tracks.tsv"
run replay-lighthouse-anim.py --tracks --out "$OUT/scenery-anim-tracks.tsv"

# Road support: dump the type-1 support polygons with the Rust loader, then record the original.
# Needs a Rust toolchain (cargo) on PATH.
SUPPORT_TRACKS="autobahn alps monaco1 canyon castle forest coastal farmland"
mkdir -p "$ROOT/local/derived/support"
echo "== support_dump"
(cd "$ROOT/iterations/012-campaign-fidelity" && cargo run --release -q -p nfs-assets --example support_dump -- \
  "$GAME_DIR" "$ROOT/local/derived/support" $SUPPORT_TRACKS)
run replay-road-support.py --polygons "$ROOT/local/derived/support" --out-dir "$OUT"
run replay-car-launch.py --polygons "$ROOT/local/derived/support" --out-dir "$OUT"
run replay-bank-launch.py --polygons "$ROOT/local/derived/support" --out-dir "$OUT"   # ~15 min
run replay-reset-watch.py --polygons "$ROOT/local/derived/support" --out-dir "$OUT"   # ~50 min
run replay-car-env-map.py --tracks --polygons "$ROOT/local/derived/support" --out "$OUT/car-env-map-tracks.tsv"   # ~7 min
# Car lighting (change original-lighting): the support dumps carry the polygon colours.
run replay-car-light.py --tracks --polygons "$ROOT/local/derived/support" --out "$OUT/car-light-tracks.tsv"   # ~5 min
# Reads car-light-tracks.tsv and car-env-map-tracks.tsv (the light states it draws with).
run replay-car-draw.py --fixtures "$OUT" --out "$OUT/car-draw-cars.tsv"
# The D3D7 state of every car part draw and the draw order (change original-car-materials, wheel page).
run replay-car-wheel-draw.py --fixtures "$OUT" --out "$OUT/car-wheel-draw.tsv"
# Voice set-up of every slot of SND_coll, fesfx and sd1b (change upstream-cpp-audio-music 3.3).
run replay-voice-setup.py --banks "$OUT"

echo "wrote $(ls "$OUT" | wc -l | tr -d ' ') files to $OUT"
if [ "${1:-}" = "--check" ]; then
  [ -f "$HASHES" ] || { echo "no $HASHES" >&2; exit 1; }
  (cd "$OUT" && shasum -a 256 -c "$HASHES")
fi
