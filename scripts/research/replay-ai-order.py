#!/usr/bin/env python3
"""Record the original per-step call order of the race cars (change
upstream-cpp-frontier, tasks 2.2 and 2.3; docs/re/ai.md section 1 and
docs/re/race-finish.md section 2 in the workspace root).

Real code: the race car set-up `0x411130` (with `Car_RegisterRacer` 0x40f160,
`Car_InitCallbacks` 0x410d60 up to its callback table and `Sched_Insert`
0x414c30 into the queues `[0x606ad0]` even / `[0x606acc]` every step), the
controller rebuild of `Race_Init` `0x406710` (0x406520: class A 0x4056b0 for
humans, class B 0x405910 for AI racers), then `Sched_Step` 0x414ff0 with
`Sched_Run` 0x414d30, the controller tick `0x406720`, class B `0x4058a0`, the
helper `0x40ca80` / sub-tick `0x40b4d0` / helper slot 0 `0x40ca20`, the class A
tick `0x405690`, and the queue's no-op callbacks `0x408360` / `0x516950`.

Leaves: stubbed and logged as `(step, VA, car index)`; car index -1 for the
global calls of `Sched_Step`. The leaves are the car callbacks
(`Car_TrackLocate` 0x49af70, `Car_ReadInputs` 0x4991e0, `Car_DynamicsTick`
0x49fd30, `Car_GroundContactTick` 0x49bd40, `Car_TrackProgressTick` 0x4169b0,
`Car_IntegratePosition` 0x49b7a0, `Car_IntegrateOrientation` 0x49b8e0,
`Car_CollideTick` 0x498ff0, `Car_ContactEffectsTick` 0x410280), the AI
functions (`AI_TargetSpeed` 0x40b650, `AI_Drive` 0x40bfe0), the reaction
script step 0x40ab80 (cdecl on `car+0xe3c`) and the globals of `Sched_Step`
(0x4b0fa0, 0x416140, `CarCollision_BeginPass` 0x498220, 0x417800, 0x417010,
0x415fc0, 0x4a8120, 0x479e90, 0x443640, 0x43f660, 0x470bb0, 0x48edf0). The
no-op callbacks are logged too (they run for real).

Cars: record 0 the human player (`res+8 = 1`, `FUN_004eb710` kind 1), then
1 or 3 AI racers (`res+8 = 2`, the front-end kind of `FUN_004ebba0` for
opponents, key 0x220 `CAR.TYPE` -> `0x658094` = `res+8`; table built at
0x4b44f4). No objects, no cops/pursuit (`[0x657414] = 0`), single player.

Synthetic: no game data is read (only nfs5.exe runs), so the fixture
`tests/fixtures/sched-order.tsv` is in this repo.

Steps: `g_SchedStep` from 0 (as after `Race_Init`); logged are steps 0..7 and
0x1bc..0x1c5 (the green light at 0x1c0 sets `[0x606ac0]`).
"""
import argparse
from pathlib import Path
import sys

from unicorn.x86_const import UC_X86_REG_EIP

sys.path.insert(0, str(Path(__file__).resolve().parent))
import vehicle_harness as vh  # noqa: E402
from ai_harness import AiMachine  # noqa: E402

RACE_CARS, ROLE_FLAGS, INIT_CALLBACKS = 0x411130, 0x40f160, 0x410d60
CONTROLLERS_REBUILD, SCHED_STEP = 0x406710, 0x414ff0
QUEUE_EVEN, QUEUE_EVERY = 0x606ad0, 0x606acc
G_STEP, G_RUNNING, G_CARS, G_OBJECTS = 0x606ac4, 0x606ac0, 0x658080, 0x65807c
G_PURSUIT, G_RECORDS, RECORD_SIZE = 0x657414, 0x65808c, 0x580
G_CAR_LIST = 0x5e8b34
ALLOC_TAGGED = 0x531ca0           # (tag, size, flags) cdecl

LEAVES = {
    0x49af70: 'Car_TrackLocate', 0x4991e0: 'Car_ReadInputs', 0x49fd30: 'Car_DynamicsTick',
    0x49bd40: 'Car_GroundContactTick', 0x4169b0: 'Car_TrackProgressTick',
    0x49b7a0: 'Car_IntegratePosition', 0x49b8e0: 'Car_IntegrateOrientation',
    0x498ff0: 'Car_CollideTick', 0x410280: 'Car_ContactEffectsTick',
    0x40b650: 'AI_TargetSpeed', 0x40bfe0: 'AI_Drive',
}
GLOBAL_LEAVES = {
    0x4b0fa0: 'step_4b0fa0', 0x416140: 'Race_OrderClear', 0x498220: 'CarCollision_BeginPass',
    0x417800: 'Race_Order_417800', 0x417010: 'Race_EndCheck', 0x415fc0: 'Race_Places',
    0x4a8120: 'audio_4a8120', 0x479e90: 'step_479e90', 0x443640: 'step_443640',
    0x43f660: 'step_43f660', 0x470bb0: 'step_470bb0', 0x48edf0: 'step_48edf0',
    0x4a6240: 'countdown_4a6240',
}
# Run for real, logged at entry (cdecl car argument).
REAL_LOGGED = {0x408360: 'noop_408360', 0x516950: 'noop_516950'}
SCRIPT_STEP = 0x40ab80            # cdecl (block = car+0xe3c, step)
# Set-up stubs (cdecl, return 0): loaders and model set-up not needed for the order.
SETUP_STUBS = (0x49c3a0, 0x49c4c0, 0x49c460, 0x49c6c0, 0x49ca30, 0x406ef0, 0x406d50)
# Car_InitCallbacks: after the callback table (0x410ea7) jump to the early epilogue
# (0x410edf, same frame) and skip the R3D car model set-up.
JUMPS = {0x410ea7: 0x410edf}
LOG_STEPS = set(range(0, 8)) | set(range(0x1bc, 0x1c6))
RUNS = [('p1_ai1', 1), ('p1_ai3', 3)]


class OrderMachine(AiMachine):
    def __init__(self, module, data):
        stubs = {ALLOC_TAGGED: lambda m: m.alloc(m.arg(1))}
        for va in SETUP_STUBS:
            stubs[va] = lambda m: 0
        for va in LEAVES:
            stubs[va] = (lambda v: lambda m: m.log(v, m.arg(0)))(va)
        for va in GLOBAL_LEAVES:
            stubs[va] = (lambda v: lambda m: m.log(v, None))(va)
        stubs[SCRIPT_STEP] = lambda m: m.log(SCRIPT_STEP, m.arg(0) - 0xe3c)
        super().__init__(module, data, stubs=stubs)
        self.events = []
        self.cars = []
        self.step = 0

    def log(self, va, car):
        idx = -1 if car is None else self.cars.index(car)
        self.events.append((self.step, va, idx))
        return 0

    def _guard(self, uc, address, size, user):
        if address in JUMPS:
            uc.reg_write(UC_X86_REG_EIP, JUMPS[address])
            return
        if address in REAL_LOGGED:
            self.log(address, self.arg(0))
        super()._guard(uc, address, size, user)


def record(module, data, name, n_ai):
    m = OrderMachine(module, data)
    n = 1 + n_ai
    for addr, val in ((G_CARS, n), (G_OBJECTS, 0), (G_PURSUIT, 0), (G_STEP, 0), (G_RUNNING, 0),
                      (0x657424, 0), (0x6573e8, 0), (0x6573ec, 0), (0x657420, 0),
                      (0x656858, 0), (0x65741c, 0)):
        m.put_u32(addr, val)
    m.uc.mem_write(G_RECORDS, bytes(RECORD_SIZE * 8))
    for i in range(n):
        rec = G_RECORDS + i * RECORD_SIZE
        m.put_i32(rec + 0, 0)                  # car name index (0x5d61e8 table)
        m.put_i32(rec + 8, 1 if i == 0 else 2)  # CAR.TYPE: human / AI racer
    for q in (QUEUE_EVEN, QUEUE_EVERY):
        m.put_u32(q, m.alloc(8 + 16 * 64))
    m.call(RACE_CARS, budget=20_000_000)
    m.cars = [m.get_u32(G_CAR_LIST + 4 * i) for i in range(n)]
    flags = [m.get_u32(c + 0x52c) for c in m.cars]
    m.call(CONTROLLERS_REBUILD, budget=5_000_000)
    rows = []
    for step in range(0x1c6):
        m.step = step
        m.events = []
        m.call(SCHED_STEP, budget=5_000_000)
        if step in LOG_STEPS:
            for seq, (s, va, car) in enumerate(m.events):
                label = LEAVES.get(va) or GLOBAL_LEAVES.get(va) or REAL_LOGGED.get(va) or 'Ai_ScriptStep'
                rows.append([('run', name), ('step', s), ('seq', seq), ('va', f'{va:06x}'),
                             ('name', label), ('car', car)])
    return rows, flags


def main():
    p = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    p.add_argument('--game-dir', type=Path, default=vh.ROOT / 'local/game')
    p.add_argument('--out', type=Path, default=vh.ROOT / 'iterations/012-campaign-fidelity/crates/'
                   'nfs-assets/tests/fixtures/sched-order.tsv')
    args = p.parse_args()
    module, data = vh.load_module('nfs5.exe', args.game_dir)
    rows, notes = [], []
    for name, n_ai in RUNS:
        r, flags = record(module, data, name, n_ai)
        rows += r
        notes.append(f'{name}: car+0x52c = ' + ', '.join(f'{f:#x}' for f in flags))
    vh.write_tsv(args.out, rows, ['replay-ai-order.py: original call order per step (x87 CW 0x27f)']
                 + notes)
    print(f'{args.out}: {len(rows)} rows; ' + '; '.join(notes))


if __name__ == '__main__':
    main()
