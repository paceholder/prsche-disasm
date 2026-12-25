"""Record the original skid-mark trackers and strip store by executing nfs5.exe x86 code.

Runs unchanged in Unicorn (render_harness.RenderMachine), on a synthetic car and store:
  - `SkidTracker_Init` 0x478ea0 (half width from the tyre width) and `SkidTracker_Reset` 0x478f00
    (race init) for the four wheel trackers;
  - `SkidMarks_Clear` 0x479dd0 (with 0x478d90 bucket reset, 0x5327d0 sqrt) at every scenario start;
  - per 64 Hz step `Car_WheelEffects` 0x4a2880 on the car (per wheel thresholds/scales, surfaces
    6/9 and autobahn flag `w+0x80`), which calls `SkidTracker_Mark` 0x478f30, which calls
    `SkidTracker_Append` 0x479190, `SkidBucket_AllocStrip` 0x478c10, `SkidBucket_AllocStrips`
    0x479780, the vector constructor 0x401b00 with 0x479140 and the bucket lower-bound search
    0x47a300 (all unmodified);
  - `SkidMarks_Fade` 0x479e90 after the wheel effects on odd steps (32 Hz, `Sched_Step` 0x414ff0).

Stubs (everything else runs as shipped):
  - 0x47bad0 (quadtree leaf of a point at the store's depth, thiscall, 2 args): replaced by a
    synthetic 4x4 grid of 100 m cells over x, z in [-200, 200); returns the fake node pointer
    NODE + 0x40 * cell, which is also the bucket's sort key `+0x34` (buckets are sorted by it,
    as 0x479810 does on the real quadtree);
  - 0x44d320 (texture lookup, stdcall 2 args): returns its FourCC argument (recorded as the strip
    texture handle `+0x0c`);
  - 0x59eff0 malloc (cdecl): bump allocator over zeroed memory; 0x59f050 free (cdecl): no-op.
Globals: [0x6197e7] marks switch (1; 0 in `marks-off`), [0x6197ec] sample mask 7,
[0x628b60] vertex cap (12; 192 in the small-track scenario), [0x628b70] = [0x628b74] = store.
x87 control word 0x27f. No game data is read except nfs5.exe code: the fixture is committed.

    python3 scripts/research/replay-skid-marks.py --game-dir local/game \
        --out iterations/012-campaign-fidelity/crates/nfs-assets/tests/fixtures/skid-marks.tsv

Rows (all floats and words as hex of their bits):
  C scenario cap switch width          scenario start (cap [0x628b60], switch, tyre width f32)
  I scenario step dir(3) wheel0..3     inputs: each wheel `x,y,z,skid,surface,flag80`
  T scenario step wheel k:v ...        tracker dwords +4k (k = 0..11) that changed (all after init;
        every tracker starts at zero)
  B scenario step bucket y28,strips,free,fading,base,cursor   bucket fields when changed
        (strips = 1 when the 20 strips are allocated)
  S scenario step bucket strip header,owner,tex slots          strip when changed; owner = wheel
        index or -1 (none); slots = `i:x,y,z,colour` (or `i:colour` when only the colour
        changed) for every vertex slot changed since the last row, starting from a zeroed strip
        (header 1, owner -1, tex 0). The 4th vertex float is left uninitialised by 0x479190 and
        is not recorded.
"""
import argparse
import math
from pathlib import Path
import random
import struct
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import render_harness as rh  # noqa: E402
from unicorn.x86_const import UC_X86_REG_ESP  # noqa: E402

TRACKER_INIT, TRACKER_RESET, WHEEL_EFFECTS, CLEAR, FADE = 0x478ea0, 0x478f00, 0x4a2880, 0x479dd0, 0x479e90
QT_LEAF, TEX_LOOKUP, MALLOC, FREE = 0x47bad0, 0x44d320, 0x59eff0, 0x59f050
G_SWITCH, G_MASK, G_CAP, G_STORE, G_STORE2 = 0x6197e7, 0x6197ec, 0x628b60, 0x628b70, 0x628b74

REGION, REGION_SIZE = 0x2800000, 0x10000
CAR = REGION                      # 0x1000 bytes
STORE = REGION + 0x2000
BUCKETS = REGION + 0x3000         # 16 * 0x50
TRACKERS = REGION + 0x4000        # 4 * 0x40
QTREE = REGION + 0x5000
HEAP, HEAP_SIZE = 0x3000000, 0x800000
NODE = 0x5000000
GRID, CELL, ORIGIN = 4, 100.0, -200.0
WHEEL_BASE, WHEEL_STRIDE = 0x7b8, 0xc4


def f32(x):
    return struct.unpack('<f', struct.pack('<f', x))[0]


def fbits(x):
    return struct.unpack('<I', struct.pack('<f', x))[0]


def cell_of(x, z):
    ix = min(GRID - 1, max(0, int(math.floor((x - ORIGIN) / CELL))))
    iz = min(GRID - 1, max(0, int(math.floor((z - ORIGIN) / CELL))))
    return ix * GRID + iz


class Recorder:
    def __init__(self, game_dir):
        self.m = m = rh.RenderMachine(game_dir)
        m.uc.mem_map(REGION, REGION_SIZE)
        m.uc.mem_map(HEAP, HEAP_SIZE)
        self.heap = HEAP
        m.stubs[QT_LEAF] = ('quadtree_leaf', 2, self._leaf)
        m.stubs[TEX_LOOKUP] = ('texture', 2, lambda _m, args: args[1])
        m.stubs[MALLOC] = ('malloc', 0, self._malloc)
        m.stubs[FREE] = ('free', 0, lambda _m, _a: 0)

    def _arg0(self):
        return self.m.get_u32(self.m.uc.reg_read(UC_X86_REG_ESP) + 4)

    def _malloc(self, m, _args):
        size = self._arg0()
        va = self.heap
        self.heap = (self.heap + size + 15) & ~15
        if self.heap > HEAP + HEAP_SIZE:
            raise RuntimeError('heap exhausted')
        return va

    def _leaf(self, m, args):
        x, _y, z = struct.unpack('<3f', m.get_bytes(args[0], 12))
        return NODE + 0x40 * cell_of(x, z)

    def reset(self, cap, switch, width):
        m = self.m
        m.uc.mem_write(REGION, b'\0' * REGION_SIZE)
        m.uc.mem_write(HEAP, b'\0' * HEAP_SIZE)
        self.heap = HEAP
        m.put_bytes(G_SWITCH, [switch])
        m.put_u32(G_MASK, 7)
        m.put_u32(G_CAP, cap)
        m.put_u32(G_STORE, STORE)
        m.put_u32(G_STORE2, STORE)
        m.put_u32(STORE + 0x18, GRID * GRID)
        m.put_u32(STORE + 0x30, BUCKETS)
        m.put_u32(STORE + 0x34, 3)
        m.put_u32(STORE + 0x38, QTREE)
        for c in range(GRID * GRID):
            b = BUCKETS + 0x50 * c
            x0, z0 = ORIGIN + CELL * (c // GRID), ORIGIN + CELL * (c % GRID)
            m.put_bytes(b + 0x0c, struct.pack('<3f', x0, -50.0, z0))
            m.put_bytes(b + 0x18, struct.pack('<3f', x0 + CELL, 50.0, z0 + CELL))
            m.put_u32(b + 0x34, NODE + 0x40 * c)
        m.call(CLEAR)
        for i in range(4):
            t = TRACKERS + 0x40 * i
            m.call(TRACKER_INIT, fbits(width), ecx=t)
            m.call(TRACKER_RESET, ecx=t)
            m.put_u32(CAR + WHEEL_BASE + WHEEL_STRIDE * i, t)
        self.prev_tr = [None] * 4
        self.prev_bucket = {}
        self.prev_strip = {}

    def step(self, direction, wheels, fade):
        m = self.m
        m.put_bytes(CAR + 0x348, struct.pack('<3f', *direction))
        m.put_bytes(CAR + 0x35c, struct.pack('<f', 0.0))
        for i, (x, y, z, skid, surface, flag) in enumerate(wheels):
            w = CAR + WHEEL_BASE + WHEEL_STRIDE * i
            m.put_bytes(w + 0x40, struct.pack('<3f', x, y, z))
            m.put_u32(w + 0x80, flag)
            m.put_u32(w + 0x8c, surface)
            m.put_bytes(w + 0xb8, struct.pack('<f', skid))
        m.call(WHEEL_EFFECTS, CAR)
        if fade:
            m.call(FADE)

    def dump(self, tag):
        m = self.m
        out = []
        for i in range(4):
            words = struct.unpack('<12I', m.get_bytes(TRACKERS + 0x40 * i, 0x30))
            prev = self.prev_tr[i]
            changed = [k for k in range(12) if prev is None or prev[k] != words[k]]
            if changed:
                self.prev_tr[i] = words
                out.append(['T', *tag, str(i), ' '.join(f'{k}:{words[k]:x}' for k in changed)])
        cap = m.get_u32(G_CAP)
        owners = {TRACKERS + 0x40 * i: i for i in range(4)}
        for c in range(GRID * GRID):
            b = BUCKETS + 0x50 * c
            fields = (m.get_u32(b + 0x28), m.get_u32(b + 0x38), *(m.get_u32(b + o) for o in (0x3c, 0x44, 0x48, 0x4c)))
            strips = fields[1]
            flat = (fields[0], 1 if strips else 0, *fields[2:])
            if flat != self.prev_bucket.get(c):
                self.prev_bucket[c] = flat
                out.append(['B', *tag, str(c), ','.join(f'{v:08x}' for v in flat)])
            if not strips:
                continue
            for s in range(20):
                rec = struct.unpack('<5I', m.get_bytes(strips + 0x14 * s, 0x14))
                header, verts, colours, tex, owner = rec
                vbytes = m.get_bytes(verts, 16 * cap)
                cbytes = m.get_bytes(colours, 4 * cap)
                slots = [(struct.unpack_from('<3I', vbytes, 16 * k), struct.unpack_from('<I', cbytes, 4 * k)[0])
                         for k in range(cap)]
                prev = self.prev_strip.get((c, s), ((1, -1, 0), [((0, 0, 0), 0)] * cap))
                own = owners.get(owner, -1 if owner == 0 else None)
                if own is None:
                    raise RuntimeError(f'unknown owner {owner:08x}')
                head = (header, own, tex)
                changed = [k for k in range(cap) if prev[1][k] != slots[k]]
                if prev[0] == head and not changed:
                    continue
                self.prev_strip[(c, s)] = (head, slots)
                body = ' '.join(f'{k}:{slots[k][1]:x}' if prev[1][k][0] == slots[k][0] else
                                f'{k}:' + ','.join(f'{v:x}' for v in slots[k][0]) + f',{slots[k][1]:x}'
                                for k in changed)
                out.append(['S', *tag, str(c), str(s), f'{header:08x},{own},{tex:08x}', body])
        return out


# -- scenarios -------------------------------------------------------------------------------
OFFSETS = ((-0.75, 1.25), (0.75, 1.25), (-0.78, -1.2), (0.78, -1.2))   # (lateral, longitudinal)


def car_wheels(cx, cy, cz, heading, skids, surfaces, flags):
    """Wheel contact points of a car at (cx, cz) facing `heading` (radians, 0 = +z)."""
    s, c = math.sin(heading), math.cos(heading)
    out = []
    for i, (lat, lon) in enumerate(OFFSETS):
        x = cx + lon * s + lat * c
        z = cz + lon * c - lat * s
        out.append((f32(x), f32(cy), f32(z), f32(skids[i]), surfaces[i], flags[i]))
    return out


def unit_dir(angle):
    return (f32(math.sin(angle)), 0.0, f32(math.cos(angle)))


def straight(steps, x0, z0, heading, speed, skid_fn, surface_fn=lambda k, i: 0, flag_fn=lambda k, i: 0,
             y=12.25, slip=0.0):
    for k in range(steps):
        d = k * speed
        cx, cz = x0 + d * math.sin(heading), z0 + d * math.cos(heading)
        skids = [skid_fn(k, i) for i in range(4)]
        yield unit_dir(heading + slip), car_wheels(cx, y(k) if callable(y) else y, cz, heading, skids,
                                                   [surface_fn(k, i) for i in range(4)],
                                                   [flag_fn(k, i) for i in range(4)])


def circle(steps, cx, cz, radius, a0, rate, skid_fn, surface_fn=lambda k, i: 0, y=3.5, drift=0.35):
    for k in range(steps):
        a = a0 + rate * k
        x, z = cx + radius * math.sin(a), cz + radius * math.cos(a)
        heading = a + math.pi / 2 * (1 if rate > 0 else -1)
        yield unit_dir(heading + drift), car_wheels(x, y, z, heading, [skid_fn(k, i) for i in range(4)],
                                                    [surface_fn(k, i) for i in range(4)], [0] * 4)


def scenarios():
    out = []
    # Straight slide inside one cell: front skid ramps over 0.1, rear oscillates around 0.5.
    out.append(('asphalt-straight', 12, 1, 205.0, list(straight(
        180, 20.3, 10.7, 0.0, 0.31,
        lambda k, i: (0.004 * k if i < 2 else 0.5 + 0.35 * math.sin(k * 0.09)), y=12.25))))
    # Curved slide (drift angle between travel and heading), steady high skid, asphalt kinds 2 / 4.
    out.append(('asphalt-curve', 12, 1, 225.0, list(circle(
        200, 50.1, 50.3, 22.0, 0.1, 0.017,
        lambda k, i: 0.55 + 0.4 * abs(math.sin(k * 0.05 + i)), surface_fn=lambda k, i: 2 if k < 100 else 4))))
    # Surface changes while sliding; front and rear switch at different steps.
    seq = [0, 3, 5, 6, 1, 1, 9, 8, 12, 15, 7, 0, 6, 0]
    out.append(('surface-change', 12, 1, 195.0, list(straight(
        len(seq) * 17, -150.2, -80.4, 0.4, 0.27, lambda k, i: 0.62 if i < 2 else 0.81,
        surface_fn=lambda k, i: seq[min(len(seq) - 1, (k + (0 if i < 2 else 6)) // 17)],
        flag_fn=lambda k, i: 1 if (k + (0 if i < 2 else 6)) // 17 == 5 else 0,
        y=lambda k: 0.0004 + 0.00001 * k))))   # bucket +0x28 follows y while |y| < 0.001
    # Diagonal slide across the x = 0 and z = 0 cell boundaries (bucket changes mid strip).
    out.append(('bucket-cross', 12, 1, 205.0, list(straight(
        160, -21.3, -17.9, math.radians(52), 0.45, lambda k, i: 0.95, y=7.5))))
    # Ring overflow: short blips (3 on, 2 off) in one bucket, a quarter on water (surface 6).
    out.append(('ring-overflow', 12, 1, 215.0, list(straight(
        240, 130.2, 120.6, 1.1, 0.12, lambda k, i: 0.9 if (k + i) % 5 < 3 else 0.0,
        surface_fn=lambda k, i: 6 if (k // 40) % 4 == 3 and (k + i) % 5 < 3 else 0, y=1.0))))
    # Water marks (always mark, fading from the start), then dry for the fade to finish.
    out.append(('water-fade', 12, 1, 205.0, list(straight(
        260, -60.7, 140.2, 2.3, 0.2, lambda k, i: 0.0,
        surface_fn=lambda k, i: 6 if k < 60 else 0, y=2.0))))
    # Small tracks: 192 vertices per strip; one rear wheel slides long enough (> 96 pairs) to roll
    # the strip over, the others stay below their thresholds after a short start.
    out.append(('small-track-192', 192, 1, 205.0, list(straight(
        800, 6.3, 6.1, math.radians(45), 0.1,
        lambda k, i: (0.8 + 0.15 * math.sin(k * 0.03)) if i == 2 or k < 30 else 0.05, y=4.0, slip=0.2))))
    # Intensity above 1 (front skid > 1.0, rear > 1.0): the alpha product wraps.
    out.append(('intensity-wrap', 12, 1, 205.0, list(straight(
        96, 60.6, -140.3, -0.7, 0.33, lambda k, i: 0.9 + k * (0.025 if i < 2 else 0.02), y=5.0))))
    # Random mix: skids, surfaces, flags, a random walk with jumps.
    rnd = random.Random(0x478f30)
    steps, x, z, h = [], 10.0, 10.0, 0.0
    for k in range(200):
        if rnd.random() < 0.02:
            x, z = rnd.uniform(-190, 190), rnd.uniform(-190, 190)
        h += rnd.uniform(-0.15, 0.15)
        x += 0.3 * math.sin(h)
        z += 0.3 * math.cos(h)
        x, z = max(-195.0, min(195.0, x)), max(-195.0, min(195.0, z))
        skids = [rnd.choice((0.0, rnd.uniform(0, 1.3))) for _ in range(4)]
        surf = [rnd.choice((0, 0, 0, 1, 2, 3, 5, 6, 8, 9, 12, 15)) for _ in range(4)]
        flags = [rnd.choice((0, 0, 1)) for _ in range(4)]
        steps.append((unit_dir(h + rnd.uniform(-0.6, 0.6)), car_wheels(x, rnd.uniform(-3, 30), z, h, skids, surf, flags)))
    out.append(('random', 12, 1, 205.0, steps))
    # Marks switched off (SPECIALFX < 2): half width uses 0.9, nothing is marked.
    out.append(('marks-off', 12, 0, 205.0, list(straight(
        12, 0.5, 0.5, 0.0, 0.3, lambda k, i: 0.9, surface_fn=lambda k, i: 6 if i == 0 else 0))))
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--game-dir', type=Path, default=None)
    ap.add_argument('--out', type=Path, required=True)
    args = ap.parse_args()
    rec = Recorder(args.game_dir)
    lines = ['# replay-skid-marks.py: nfs5.exe 0x4a2880 -> 0x478f30 / 0x479190 / 0x478c10 / 0x479780, '
             '0x479e90 on odd steps, 0x479dd0 + 0x478ea0 + 0x478f00 at start; stubs 0x47bad0 (4x4 grid of '
             '100 m cells from -200), 0x44d320 (returns the FourCC), malloc/free; see the script header']
    total = 0
    for name, cap, switch, width, steps in scenarios():
        rec.reset(cap, switch, width)
        lines.append('\t'.join(['C', name, str(cap), str(switch), f'{fbits(width):08x}']))
        lines += ['\t'.join(r) for r in rec.dump((name, '-1'))]
        for k, (d, wheels) in enumerate(steps):
            fade = k % 2 == 1
            rec.step(d, wheels, fade)
            lines.append('\t'.join(['I', name, str(k), ','.join(f'{fbits(v):08x}' for v in d)] +
                                   [','.join([f'{fbits(w[0]):08x}', f'{fbits(w[1]):08x}', f'{fbits(w[2]):08x}',
                                              f'{fbits(w[3]):08x}', str(w[4]), str(w[5])]) for w in wheels]))
            lines += ['\t'.join(r) for r in rec.dump((name, str(k)))]
        total += len(steps)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text('\n'.join(lines) + '\n', encoding='utf-8')
    print(f'{args.out}: {total} steps, {len(lines)} lines, {args.out.stat().st_size} bytes')


if __name__ == '__main__':
    main()
