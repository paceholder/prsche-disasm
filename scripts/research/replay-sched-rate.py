"""Record the scheduler rate query 0x414b10 by executing nfs5.exe.

`Sched_RateQuery(1, row, dist, phase, &steps_per_second, &steps_per_call, &dt, flag)` runs
unchanged in Unicorn (vehicle_harness.Machine, x87 control word 0x27f). Callers: the ground
tick 0x49bd40 (row 3, `+0x78`, `car+0`, `+0x10b8`) and the controller tick 0x406720 (row 0).
Sweep: rows 0..3, distances 0..1000 (`+0x78` is capped at 1000 by 0x417190), phase values,
`g_SchedStep` 0x606ac4 below and above 16, flag 0/1. Synthetic inputs, fixture in the engine
repo: crates/nfs-assets/tests/fixtures/sched-rate.tsv.

    PYTHON scripts/research/replay-sched-rate.py --game-dir local/game \
        --out iterations/012-campaign-fidelity/crates/nfs-assets/tests/fixtures/sched-rate.tsv
"""
import argparse
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from vehicle_harness import CAR, Machine, f32, load_module, write_tsv  # noqa: E402

RATE_QUERY = 0x414b10
STEP = 0x606ac4
OUT = CAR + 0x100     # three result dwords


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('--game-dir', type=Path)
    ap.add_argument('--out', type=Path, required=True)
    a = ap.parse_args()
    module, data = load_module('nfs5.exe', a.game_dir)
    m = Machine(module, data)
    dists = sorted({f32(x) for x in
                    [0.0, 0.5, 15.99, 16.0, 47.9, 63.99, 64.0, 80.0, 95.9, 95.999, 96.0, 96.01,
                     111.0, 127.99, 128.0, 128.01, 140.0, 159.99, 160.0, 200.0, 239.5, 240.0,
                     300.0, 303.99, 304.0, 319.9, 320.0, 500.0, 999.0, 1000.0]
                    + [k * 37.1 for k in range(28)]})
    phases = [0, 1, 3, 0x100, 0x101, 0x102, 0x103, 0x13f]
    steps = [0, 15, 16, 17, 32, 33, 34, 35, 36, 38, 0x1c0, 0x1c2, 0x1c4, 0x1c6, 0x3a7, 100001]
    rows = []
    for row in range(4):
        for flag in (0, 1):
            for dist in dists:
                for phase in phases:
                    for step in steps:
                        if flag and (phase not in (0, 0x101) or dist not in (0.0, 200.0)):
                            continue
                        m.put_u32(STEP, step)
                        m.put_i32(OUT, -7, -7, -7)
                        dist_bits = struct.unpack('<I', struct.pack('<f', dist))[0]
                        ret = m.call(RATE_QUERY, 1, row, dist_bits, phase, OUT, OUT + 4,
                                     OUT + 8, flag) & 0xff
                        rows.append([
                            ('row', row), ('dist', dist), ('phase', phase), ('step', step),
                            ('flag', flag), ('steps_per_second', m.get_i32(OUT)[0]),
                            ('steps_per_call', m.get_i32(OUT + 4)[0]),
                            ('dt', m.get(OUT + 8)[0]), ('fires', ret),
                        ])
    write_tsv(a.out, rows, comments=[
        'replay-sched-rate.py: Sched_RateQuery 0x414b10 unchanged (x87 CW 0x27f); '
        'args (1, row, dist, phase, out, out, out, flag); g_SchedStep 0x606ac4 = step',
    ])
    print(f'{len(rows)} rows -> {a.out}')


if __name__ == '__main__':
    main()
