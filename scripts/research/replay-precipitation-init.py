"""Record the precipitation init of render init: `Precip_Ctor` 0x456ed0 for the snow and the
rain system, then `Weather_Fill` 0x459260 (both boxes, and the windscreen drop reset 0x4581a0 /
0x4583f0 it ends with).

Executes nfs5.exe in Unicorn (render_harness.RenderMachine) at x87 control word 0x27f. Per case:
the game generator 0x538040 (`[0x5de910..0x5de924]`) and the 16-bit particle LCG (`[0x5ceae0]`
state, `[0x5ceae4]` multiplier) start at given values; 0x456ed0 runs on a zeroed snow and a
zeroed rain system with the parameter block (0x15 dwords: box x/y/z, count, size, velocity, gust,
texture, flutter) of the engine's SNOW / RAIN constants with the case's count; the material and
mesh set-up at its end is stubbed (allocation 0x59ef90 returns 0, 0x537a50 and 0x4685e0 return).
Then the weather manager `[0x627e08]` = {+4 snow, +8 rain, +0xc drops} and the sky manager
`[0x627e48]` (weather cursor `+0x48` on two equal keys, node `+0x50` = 0, so both getters return
the key values exactly) are set; the drop object is built by its constructor 0x4577a0 (same
stubs) from a windscreen quad (0x457920: the render-init quad of 0x458c90, shuffled copies of
it, and synthetic quads), and 0x459260 runs.

Rows: the quad fields `+0x6710..+0x67b0` after the drop constructor, the ctor results (flutter phases, the sine table once, generator after each ctor), the
fill results per system (intensity, count, target, speed, last sine, phases, active flags and
positions of the live slots), the drop object (cached intensity, count, target, snow-only flag,
cleared vectors, flags and positions) and the generator and LCG state at the end. f32 as bits.
Synthetic input only: the fixture is committed.

    python scripts/research/replay-precipitation-init.py \
        --out iterations/012-campaign-fidelity/crates/nfs-assets/tests/fixtures/precipitation-init.tsv
"""
import argparse
from pathlib import Path
import random
import struct
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import render_harness as rh  # noqa: E402

PRECIP_CTOR, FILL, DROPS_CTOR = 0x456ed0, 0x459260, 0x4577a0
NEW, SET_08, MESH = 0x59ef90, 0x537a50, 0x4685e0
G_RNG, G_LCG, G_LCG_MUL = 0x5de910, 0x5ceae0, 0x5ceae4
G_WEATHER, G_SKY, G_ROAD = 0x627e08, 0x627e48, 0x628bc0
D = rh.DATA
WEATHER, SKY, CURSOR, KEYS, LENGTH, PARAMS = D + 0x1000, D + 0x1100, D + 0x1200, D + 0x1300, D + 0x1400, D + 0x1800
SNOW_SYS, RAIN_SYS, DROPS = D + 0x2000, D + 0xb000, D + 0x14000
SYS_SIZE, DROPS_SIZE = 0x8900, 0x6800
TEXTURE, QUAD = D + 0x1f00, D + 0x1e00

# Engine constants (nfs-assets precipitation.rs SNOW / RAIN), count replaced per case.
SNOW = dict(x=(-15.0, 15.0, 30.0), y=(-3.0, 10.0, 13.0), z=(1.0, 30.0, 30.0, 29.0), w=0.2, h=0.2,
            v=(0.01, -0.01, 0.0), g=(0.02, -0.02, 0.15), flutter=1)
RAIN = dict(x=(-15.0, 15.0, 30.0), y=(-3.0, 10.0, 13.0), z=(2.5, 15.0, 15.0, 12.5), w=0.2, h=0.5,
            v=(0.0, -0.8, 0.0), g=(0.0, -0.32, 0.0), flutter=0)
def bits_f(*ws):
    return tuple(struct.unpack('<f', struct.pack('<I', w))[0] for w in ws)


# Windscreen quads (4 points x, y, z, w) for the drop constructor 0x4577a0 -> 0x457920. The
# first is the render-init quad of Weather_Ctor 0x458c90 (local_110[10..0x19]).
P0 = bits_f(0x3f800000, 0x3fb33334, 0xbf0ccccd, 0x3f800000)
P1 = bits_f(0xbf800000, 0x3fb33334, 0xbf0ccccd, 0x3f800000)
P2 = bits_f(0xbf800000, 0x3f4ccccd, 0xbf733333, 0x3f800000)
P3 = bits_f(0x3f800000, 0x3f4ccccd, 0xbf733333, 0x3f800000)
QUADS = (
    (P0, P1, P2, P3),
    (P2, P0, P3, P1),                                          # shuffled: the sort restores it
    (P3, P2, P1, P0),
    ((0.9, 1.3, -0.5, 1.0), (-0.8, 1.35, -0.45, 1.0), (-1.1, 0.7, -1.0, 1.0), (0.95, 0.75, -0.9, 1.0)),
    ((0.3, 1.0, 0.2, 1.0), (-0.3, 1.05, 0.2, 1.0), (-0.35, 0.9, 0.1, 1.0), (0.32, 0.93, 0.12, 1.0)),
    ((0.6, 1.2, -0.7, 1.0), (-0.6, 1.25, -0.7, 1.0), (-0.6, 1.28, -0.8, 1.0), (0.6, 1.1, -0.8, 1.0)),  # 0.08 rules
)
COUNTS = (60, 140, 220, 300)
LEVELS = ((0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (0.5, 0.5), (0.3, 0.9), (1.0, 1.0), (0.01, 0.02),
          (0.6, 0.2), (0.5, 0.49), (0.51, 0.5), (1 / 60, 0.0), (0.123, 0.777), (float('nan'), 0.5))


def f32(x):
    return struct.unpack('<f', struct.pack('<f', x))[0]


def fb(x):
    return f'{struct.unpack("<I", struct.pack("<f", x))[0]:08x}'


def words(m, addr, n):
    return ','.join(f'{v:08x}' for v in struct.unpack(f'<{n}I', m.get_bytes(addr, 4 * n)))


def params(cfg, count):
    vals = list(cfg['x']) + list(cfg['y']) + list(cfg['z']) + [float(count), cfg['w'], cfg['h']]
    vals += list(cfg['v']) + list(cfg['g'])
    data = b''.join(struct.pack('<f', v) for v in vals)
    return data + struct.pack('<II', TEXTURE, cfg['flutter'])


def put_f(m, addr, *vals):
    m.put_bytes(addr, b''.join(struct.pack('<f', v) for v in vals))


def system_row(m, sys_addr):
    count = m.get_i32(sys_addr + 4)
    live = max(0, min(count, 401))
    flags = m.get_bytes(sys_addr + 0x83a0, live).hex()
    pos = ','.join(words(m, sys_addr + 0xc + 0x30 * i, 3) for i in range(live))
    return (f'intensity={words(m, sys_addr, 1)};count={count};target={m.get_i32(sys_addr + 8)};'
            f'speed={words(m, sys_addr + 0x8600, 1)};last_sine={words(m, sys_addr + 0x85b4, 1)};'
            f'phases={words(m, sys_addr + 0x8534, 8)};offsets={words(m, sys_addr + 0x8554, 24)};'
            f'flags={flags};pos={pos}')


def drops_row(m):
    count = m.get_i32(DROPS + 4)
    live = max(0, min(count, 201))
    pos = ','.join(words(m, DROPS + 0xc + 0x30 * i, 3) for i in range(live))
    return (f'intensity={words(m, DROPS, 1)};count={count};target={m.get_i32(DROPS + 8)};'
            f'snow_only={m.get_bytes(DROPS + 0x66fa, 1)[0]};vectors={words(m, DROPS + 0x67b4, 12)};'
            f'flags={m.get_bytes(DROPS + 0x4200, live).hex()};pos={pos}')


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--game-dir', type=Path, default=None)
    ap.add_argument('--out', type=Path, required=True)
    args = ap.parse_args()
    m = rh.RenderMachine(args.game_dir, fpcw=0x027f)
    m.stubs[NEW] = ('operator new', 0, lambda m_, a: 0)
    m.stubs[SET_08] = ('material set', 1, lambda m_, a: 0)
    m.stubs[MESH] = ('mesh set-up', 6, lambda m_, a: 0)
    m.put_u32(G_WEATHER, WEATHER)
    m.put_u32(G_SKY, SKY)
    m.put_u32(G_ROAD, LENGTH)
    m.put_i32(LENGTH, 16)
    m.put_u32(SKY + 0x48, CURSOR)
    m.put_i32(SKY + 0x50, 0)
    rows = []
    cid = 0
    for count in COUNTS:
        for li, (snow, rain) in enumerate(LEVELS):
            rnd = random.Random(0x459260 + cid)
            rng = [rnd.getrandbits(32) for _ in range(6)]
            if cid % 7 == 0:
                rng = [0xf22d0e56, 0x883126e9, 0xc624dd2f, 0x0702c49c, 0x9e353f7d, 0x6fdf3b64]
            lcg = rnd.getrandbits(16)
            quad = QUADS[cid % len(QUADS)]
            m.put_bytes(G_RNG, struct.pack('<6I', *rng))
            m.put_u32(G_LCG, lcg)
            m.put_u32(G_LCG_MUL, 123456789)
            rows.append(('case', cid, '-', f'count={count};snow={fb(snow)};rain={fb(rain)};'
                         f'rng={",".join(f"{v:08x}" for v in rng)};lcg={lcg:08x};'
                         f'quad={",".join(fb(v) for p in quad for v in p)}'))
            for name, sys_addr, cfg in (('snow', SNOW_SYS, SNOW), ('rain', RAIN_SYS, RAIN)):
                m.put_bytes(sys_addr, bytes(SYS_SIZE))
                m.put_bytes(PARAMS, params(cfg, count))
                m.call(PRECIP_CTOR, PARAMS, ecx=sys_addr, budget=5_000_000)
                extra = f';sine={words(m, sys_addr + 0x8658, 128)}' if cid == 0 and name == 'snow' else ''
                rows.append(('ctor', cid, name, f'phases={words(m, sys_addr + 0x8534, 8)};'
                             f'params={words(m, sys_addr + 0x8604, 0x15)};rng={words(m, G_RNG, 6)}' + extra))
            # Two equal keys (node 0 and 4), camera node 0: the getters return the values.
            m.put_bytes(KEYS, bytes(0x60))
            for k, node in enumerate((0, 4)):
                m.put_i32(KEYS + 0x30 * k, node)
                put_f(m, KEYS + 0x30 * k + 0x18, rain)
                put_f(m, KEYS + 0x30 * k + 0x20, snow)
            m.put_u32(CURSOR, KEYS)
            m.put_i32(CURSOR + 4, 2)
            m.put_i32(CURSOR + 8, 0)
            m.put_i32(CURSOR + 12, 1)
            m.put_bytes(DROPS, bytes(DROPS_SIZE))
            put_f(m, QUAD, *[v for p in quad for v in p])
            m.call(DROPS_CTOR, QUAD, TEXTURE, ecx=DROPS, budget=5_000_000)
            rows.append(('quad', cid, '-', f'fields={words(m, DROPS + 0x6710, 0x29)};'
                         f'count={m.get_i32(DROPS + 4)};target={m.get_i32(DROPS + 8)}'))
            put_f(m, DROPS + 0x67b4, *[float(i + 1) for i in range(12)])   # cleared by 0x4581a0
            m.put_u32(WEATHER, 0xdeadbeef)
            m.put_u32(WEATHER + 4, SNOW_SYS)
            m.put_u32(WEATHER + 8, RAIN_SYS)
            m.put_u32(WEATHER + 12, DROPS)
            m.call(FILL, budget=20_000_000)
            rows.append(('fill', cid, 'snow', system_row(m, SNOW_SYS)))
            rows.append(('fill', cid, 'rain', system_row(m, RAIN_SYS)))
            rows.append(('drops', cid, '-', drops_row(m)))
            rows.append(('end', cid, '-', f'rng={words(m, G_RNG, 6)};lcg={m.get_u32(G_LCG):08x};'
                         f'manager={m.get_u32(WEATHER):08x}'))
            cid += 1
    lines = ['# replay-precipitation-init.py: nfs5.exe 0x456ed0 (snow, rain) then 0x4577a0 (drop object, '
             'quad 0x457920) and 0x459260 with the drop reset 0x4581a0/0x4583f0 at CW 0x27f (synthetic; f32 as bits)', 'kind\tcase\tkey\tout']
    lines += ['\t'.join(str(c) for c in r) for r in rows]
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text('\n'.join(lines) + '\n', encoding='utf-8')
    print(f'{args.out}: {len(rows)} rows')


if __name__ == '__main__':
    main()
