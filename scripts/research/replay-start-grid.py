"""Record the start grid slot 0x410580 by executing nfs5.exe.

`0x410580(car, start_node, &node, &offset)` (called by the start placement 0x410730) picks the
grid node and the lateral offset of a racer from its grid value `[0x658200 + 0x580·+0x520]`:

- REVERSE `[0x657430]` on a circuit (LINEAR_TRACK `[0x657494]` = 0) first mirrors the start,
  `start = step(0, -start)`; the direction is -1 with REVERSE;
- nodes ahead: FEGAME_TYPE `[0x6573e8]` 3 with DERBY `[0x657400]`:
  `(racers - grid - 1)·(0xea / NUMCARS [0x658080]) + 1`; else more than 2 racers
  (`[0x5e8ae8]`): `(racers - grid)·3 + 1`; else 1; node = step(start, ahead·dir);
- side: `grid & 1`, flipped when `+0xeac · [0x5e753c]` = -1 (0x5e753c = 1 from 0x40e670,
  `+0xeac` = -1 with REVERSE, 0x406d50);
- lateral: when node 1 has lanes (`0x40e650`: `[nodes + 0x88]` != 0), `-0.5·+0x48` (left) or
  `0.5·+0x4c` (right) of the grid node; otherwise from the lane counts `+0x38/+0x3c`:
  `t = wr·r + wl·l`, `c = t/2 - wl·l`, `lane = t/(r + l)`, `c ∓ lane`; then `(lateral, 0.5, 0)`.

Runs 0x410580 and 0x40e650 unchanged in Unicorn (vehicle_harness.Machine, x87 CW 0x27f). The
node step 0x4817d0 (thiscall, `ret 0xc`) is stubbed: `(a + b) mod 64`, logged. Synthetic
node lanes and widths, so the fixture lives in the engine repo:
crates/nfs-assets/tests/fixtures/start-grid.tsv.

    PYTHON scripts/research/replay-start-grid.py --game-dir local/game \
        --out iterations/012-campaign-fidelity/crates/nfs-assets/tests/fixtures/start-grid.tsv
"""
import argparse
import random
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from vehicle_harness import CAR, Machine, f32, load_module, write_tsv  # noqa: E402
from unicorn.x86_const import UC_X86_REG_ESP  # noqa: E402

SLOT = 0x410580
TRACK, NODES, N_NODES, NODE_STRIDE = CAR + 0x7f00, CAR + 0x8000, 64, 0x50
OUT_NODE, OUT_VEC = CAR + 0x7e00, CAR + 0x7e10
REVERSE, LINEAR, GAME_TYPE, DERBY = 0x657430, 0x657494, 0x6573e8, 0x657400
RACERS, NUMCARS, GRID, GRID_STRIDE, SIDE_SIGN = 0x5e8ae8, 0x658080, 0x658200, 0x580, 0x5e753c


class Step:
    def __init__(self, m):
        self.m = m
        self.calls = []
        m.stubs[0x4817d0] = self

    def __call__(self, m):
        sp = m.uc.reg_read(UC_X86_REG_ESP)
        a, b = m.get_i32(sp + 4, 2)
        self.calls.append((a, b))
        ret = m.get_u32(sp)
        m.put_u32(sp + 12, ret)                 # callee pops 3 arguments
        m.uc.reg_write(UC_X86_REG_ESP, sp + 12)
        return (a + b) % N_NODES


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('--game-dir', type=Path)
    ap.add_argument('--out', type=Path, required=True)
    a = ap.parse_args()
    module, data = load_module('nfs5.exe', a.game_dir)
    m = Machine(module, data)
    step = Step(m)
    rnd = random.Random(7)
    rows = []
    case = 0
    for reverse in (0, 1):
        for linear in (0, 1):
            for lanes_mode in ('widths', 'counts'):
                for game_type, derby in ((0, 0), (3, 0), (3, 1), (2, 1)):
                    for racers in range(1, 9):
                        for grid in range(racers):
                            m.reset_car()
                            m.put_u32(TRACK + 0xc, NODES)
                            for k in range(N_NODES):
                                nd = NODES + k * NODE_STRIDE
                                lanes = (0, 0) if lanes_mode == 'counts' and k == 1 else \
                                    (rnd.randint(1, 3), rnd.randint(1, 3))
                                m.put_i32(nd + 0x38, *lanes)
                                m.put(nd + 0x48, f32(rnd.uniform(2.5, 6.0)),
                                      f32(rnd.uniform(2.5, 6.0)))
                            m.put_u32(0x628bc0, TRACK)
                            numcars = rnd.choice([racers, 4, 6, 8])
                            for g, v in ((REVERSE, reverse), (LINEAR, linear),
                                         (GAME_TYPE, game_type), (DERBY, derby),
                                         (RACERS, racers), (NUMCARS, numcars), (SIDE_SIGN, 1)):
                                m.put_i32(g, v)
                            idx = rnd.randint(0, 7)
                            m.put_i32(CAR + 0x520, idx)
                            m.put_i32(GRID + GRID_STRIDE * idx, grid)
                            m.put_i32(CAR + 0xeac, -1 if reverse else 1)
                            start = rnd.randint(2, 60)
                            step.calls = []
                            m.put_i32(OUT_NODE, -99)
                            m.call(SLOT, CAR, start, OUT_NODE, OUT_VEC)
                            node = m.get_i32(OUT_NODE)[0]
                            nd = NODES + node * NODE_STRIDE
                            calls = ';'.join(f'{x},{y}' for x, y in step.calls)
                            vec = m.get(OUT_VEC, 3)
                            rows.append([
                                ('case', case), ('reverse', reverse), ('linear', linear),
                                ('game_type', game_type), ('derby', derby), ('racers', racers),
                                ('numcars', numcars), ('grid', grid), ('start', start),
                                ('node1_lanes', m.get_i32(NODES + NODE_STRIDE + 0x38)[0]),
                                ('lanes_l', m.get_i32(nd + 0x38)[0]),
                                ('lanes_r', m.get_i32(nd + 0x3c)[0]),
                                ('width_l', m.get(nd + 0x48)[0]), ('width_r', m.get(nd + 0x4c)[0]),
                                ('steps', calls), ('node', node),
                                ('lateral', vec[0]), ('up', vec[1]), ('fwd', vec[2]),
                            ])
                            case += 1
    write_tsv(a.out, rows, comments=[
        'replay-start-grid.py: 0x410580 with 0x40e650 unchanged (x87 CW 0x27f); node step '
        '0x4817d0 stubbed to (a + b) mod 64, its calls in `steps` (a,b;...); lanes/widths of '
        'the returned node; out = (lateral, up, fwd)',
    ])
    print(f'{len(rows)} rows -> {a.out}')


if __name__ == '__main__':
    main()
