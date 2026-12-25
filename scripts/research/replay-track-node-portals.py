#!/usr/bin/env python3
"""Record the original TrackNodes_Step 0x4817d0 and TrackNodes_JunctionAhead
0x4816f0 on a SYNTHETIC node graph (change upstream-cpp-camera-support, task
4.1). No game data is involved, so the fixture is shipped in the repo.

What runs (Unicorn, original nfs5.exe code, harness: vehicle_harness.py):
  step   0x4817d0 thiscall (node, delta, branch), `ret 0xc`, result AX read
         as a sign-extended 16-bit value
  ahead  0x4816f0 thiscall (node, delta), `ret 8`, junction pointer or 0,
         recorded as (pointer - junction vector base) / 0x38, or -1

Synthetic layout (the graph of upstream run 849's native-fixture.cpp.in,
run_track_portal_cases): 20 nodes, section 0 = nodes 0..9, section 1 =
nodes 10..19; junction J0 at the end of node 9, J1 at node 10; every other
per-node end-junction byte is 0xff.
  object   +0x00 node count (20), +0x14 end-junction byte array,
           +0x18 section vector {begin, end, cap}, +0x1c junction vector
  section  0x28 bytes: end 0 at +0x00, end 1 at +0x10, each
           {node, section, weight f32, end flag (0 start / 1 end)}
  junction 0x38 bytes: 8 branch pointers (into the section end records)
           at +0x00, branch count at +0x20
  J0 branches: [section 1 end 0 (node 10, sec 1, flag 0),
                section 0 end 1 (node 9, sec 0, flag 1)]
  J1 branches: [section 0 end 1 (node 9, sec 0, flag 1),
                section 1 end 1 (node 19, sec -1, flag 1)]
Differences from upstream: its dead-end branch record {0, -1, 0, 1} is
section 1's end record here (node 19, section -1, flag 1), so the Rust port
can express the same graph through TrackNodes' public fields; both are
dead ends (negative section) with flag 1.
Rows where the unguarded original would read outside the graph (an unknown
section) are not recorded.

Columns: query, node, delta, branch (0 for ahead), out.
Run: tools/.venv/bin/python scripts/research/replay-track-node-portals.py
     [--game-dir DIR] [--out PATH]   (writes crates/nfs-assets/tests/fixtures/track-node-portals.tsv)
Deterministic: the recording runs twice and the results must agree.
"""
import argparse
from pathlib import Path
import struct
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from vehicle_harness import Machine, SCRATCH, load_module  # noqa: E402

STEP, AHEAD = 0x4817d0, 0x4816f0
OBJ = SCRATCH
SEGP = SCRATCH + 0x100
REGV = SCRATCH + 0x120
PORTV = SCRATCH + 0x130
SECT = SCRATCH + 0x200
PORTALS = SCRATCH + 0x400
DEFAULT_OUT = (Path(__file__).resolve().parents[2]
               / 'iterations/012-campaign-fidelity/crates/nfs-assets/tests/fixtures/track-node-portals.tsv')

UPSTREAM_AHEAD = [(5, 2), (8, 3), (11, -3), (1, -5), (18, 5)]
UPSTREAM_STEP = [(5, 2, -1), (8, 3, -1), (11, -3, -1), (1, -5, -1), (18, 5, -1), (8, 3, 0), (10, -2, 1)]
UPSTREAM_EXPECT_AHEAD = [-1, 0, 1, -1, -1]
UPSTREAM_EXPECT_STEP = [7, 11, 11, 0, 19, 11, 10]
NODES = (0, 9, 10, 19)
DELTAS = (-12, -8, -5, -3, -2, -1, 1, 2, 3, 5, 8, 12)


def build(m):
    u32 = lambda a, *v: m.uc.mem_write(a, struct.pack('<' + 'I' * len(v), *[x & 0xffffffff for x in v]))
    s_end = lambda s, e: SECT + 0x28 * s + 0x10 * e
    # sections: {node, section, weight, end}
    recs = {(0, 0): (0, 0, 1.0, 0), (0, 1): (9, 0, 1.0, 1),
            (1, 0): (10, 1, 1.0, 0), (1, 1): (19, -1, 1.0, 1)}
    for (s, e), (node, sec, w, flag) in recs.items():
        m.uc.mem_write(s_end(s, e), struct.pack('<iifi', node, sec, w, flag))
    portals = [[s_end(1, 0), s_end(0, 1)], [s_end(0, 1), s_end(1, 1)]]
    for i, br in enumerate(portals):
        base = PORTALS + 0x38 * i
        m.uc.mem_write(base, bytes(0x38))
        u32(base, *br)
        u32(base + 0x20, len(br))
    m.uc.mem_write(SEGP, bytes([0xff] * 20))
    m.uc.mem_write(SEGP + 9, bytes([0]))
    m.uc.mem_write(SEGP + 10, bytes([1]))
    u32(REGV, SECT, SECT + 2 * 0x28, SECT + 2 * 0x28)
    u32(PORTV, PORTALS, PORTALS + 2 * 0x38, PORTALS + 2 * 0x38)
    m.uc.mem_write(OBJ, bytes(0x40))
    u32(OBJ, 20)
    u32(OBJ + 0x14, SEGP, REGV, PORTV)


def cases():
    step = list(UPSTREAM_STEP) + [(n, d, b) for n in NODES for d in DELTAS for b in (-1, 0, 1)]
    ahead = list(UPSTREAM_AHEAD) + [(n, d) for n in NODES for d in DELTAS]
    seen = set()
    step = [c for c in step if not (c in seen or seen.add(c))]
    seen = set()
    ahead = [c for c in ahead if not (c in seen or seen.add(c))]
    return step, ahead


def record(game):
    module, data = load_module('nfs5.exe', game)
    m = Machine(module, data)
    build(m)
    step, ahead = cases()
    rows = []
    for n, d, b in step:
        r = m.call_thiscall(STEP, OBJ, n, d, b) & 0xffff
        rows.append(('step', n, d, b, r - 0x10000 if r >= 0x8000 else r))
    for n, d in ahead:
        r = m.call_thiscall(AHEAD, OBJ, n, d)
        rows.append(('ahead', n, d, 0, -1 if r == 0 else (r - PORTALS) // 0x38))
    return rows


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--game-dir', type=Path, default=None)
    ap.add_argument('--out', type=Path, default=DEFAULT_OUT)
    a = ap.parse_args()
    rows = record(a.game_dir)
    if record(a.game_dir) != rows:
        raise SystemExit('non-deterministic recording')
    got = {r[:4]: r[4] for r in rows}
    ok = True
    for (n, d, b), e in zip(UPSTREAM_STEP, UPSTREAM_EXPECT_STEP):
        v = got[('step', n, d, b)]
        ok &= v == e
        print(f'step  {(n, d, b)} -> {v} (upstream {e}) {"=" if v == e else "DIFFERS"}')
    for (n, d), e in zip(UPSTREAM_AHEAD, UPSTREAM_EXPECT_AHEAD):
        v = got[('ahead', n, d, 0)]
        ok &= v == e
        print(f'ahead {(n, d)} -> {v} (upstream {e}) {"=" if v == e else "DIFFERS"}')
    lines = ['# Original TrackNodes_Step 0x4817d0 / TrackNodes_JunctionAhead 0x4816f0 on a synthetic',
             '# 20-node graph (sections 0..9, 10..19; junctions J0/J1), recorded in Unicorn by',
             '# scripts/research/replay-track-node-portals.py (layout in its docstring).',
             '# step: out = node (i16 sign-extended); ahead: out = junction index or -1.',
             'query\tnode\tdelta\tbranch\tout']
    lines += ['\t'.join(str(v) for v in r) for r in rows]
    a.out.parent.mkdir(parents=True, exist_ok=True)
    a.out.write_text('\n'.join(lines) + '\n')
    print(f'{len(rows)} rows -> {a.out}; upstream expectations {"all match" if ok else "DIFFER"}')


if __name__ == '__main__':
    main()
