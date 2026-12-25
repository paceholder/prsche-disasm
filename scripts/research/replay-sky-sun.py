"""Record the original sun position: `Sky_SunPosition` 0x461090 (cdecl: offset a, offset b,
rotation, height, curvature, out*, scale), the call the lens-flare object 0x460780 makes with
the fields `+0xcdc`, `+0xce0`, `+0x3c`, `+0x48`, `+0x44`, `+0xce4` of `Sky/<track>.bin`.

Executes nfs5.exe in Unicorn (render_harness.RenderMachine; SinTurns 0x5327e0 / CosTurns
0x5327f0 run for real, FPU control word 0x027f as the game's). Writes `out` (x, y, z, w) as f32
bits.

- `--synthetic`: a fixed set of argument tuples (0 / quarter turns, negative offsets, large
  scales, random values); no game data, the fixture can be committed.
- `--tracks`: the six fields of every GameData/Track/Sky/*.bin (game data: local/fixtures).
- `--band`: the overhead band of `SunFlare_Init` 0x460780 (0x4607c8..0x460829, run as is from
  `mov ecx, [eax+0x104]` to the join after the `+0x140` store): the sun is shown (`+0x140 = 1`)
  unless both offsets `+0xcdc`, `+0xce0` are strictly inside the f32 constants -0.02 (0x5b3f54)
  and 0.02 (0x5b3f50). Small and special offsets (f32 neighbours of +-0.02, zeros, denormals,
  NaN, infinities, random small values); no game data. Writes `shown` (0/1).

    python scripts/research/replay-sky-sun.py --synthetic \
        --out iterations/012-campaign-fidelity/crates/nfs-assets/tests/fixtures/sky-sun.tsv
    python scripts/research/replay-sky-sun.py --game-dir local/game --tracks \
        --out local/fixtures/sky-sun-tracks.tsv
    python scripts/research/replay-sky-sun.py --band \
        --out iterations/012-campaign-fidelity/crates/nfs-assets/tests/fixtures/sky-sun-band.tsv
"""
import argparse
from pathlib import Path
import random
import struct
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import render_harness as rh  # noqa: E402
from unicorn.x86_const import (UC_X86_REG_EAX, UC_X86_REG_EBX, UC_X86_REG_ESI,  # noqa: E402
                               UC_X86_REG_FPCW)

SUN_POSITION = 0x461090
BAND_START, BAND_END = 0x4607c8, 0x460829
OUT = rh.DATA + 0x100
FLARE, OWNER, CONFIG = rh.DATA + 0x1000, rh.DATA + 0x2000, rh.DATA + 0x3000


def u32f(v):
    return struct.unpack('<I', struct.pack('<f', v))[0]


def run(m, args):
    a, b, rot, height, curv, scale = args
    m.put_bytes(OUT, bytes(16))
    m.call(SUN_POSITION, a, b, rot, height, curv, OUT, scale)
    return struct.unpack('<4I', m.get_bytes(OUT, 16))


def run_band(m, a, b):
    """0x4607c8..0x460829 of SunFlare_Init: esi = flare object, eax = owner (param_1), whose
    +0x104 points at the sky config with the offsets at +0xcdc / +0xce0. Returns +0x140."""
    m.put_bytes(FLARE + 0x140, b'\xcc')
    m.put_u32(OWNER + 0x104, CONFIG)
    m.put_u32(CONFIG + 0xcdc, a)
    m.put_u32(CONFIG + 0xce0, b)
    uc = m.uc
    uc.reg_write(UC_X86_REG_ESI, FLARE)
    uc.reg_write(UC_X86_REG_EAX, OWNER)
    uc.reg_write(UC_X86_REG_EBX, 0)
    uc.reg_write(UC_X86_REG_FPCW, m.fpcw)
    uc.emu_start(BAND_START, BAND_END, count=64)
    return m.get_bytes(FLARE + 0x140, 1)[0]


def band():
    f = lambda v: u32f(v)  # noqa: E731
    lim = f(0.02)
    vals = [0, 0x80000000, 1, 0x80000001, 0x007fffff, 0x807fffff, lim - 1, lim, lim + 1,
            lim | 0x80000000, (lim - 1) | 0x80000000, (lim + 1) | 0x80000000, f(0.01), f(-0.01),
            f(0.019999), f(-0.019999), f(0.0200001), f(1e-3), f(-1e-3), f(26.0), f(-26.0),
            0x7f800000, 0xff800000, 0x7fc00000, 0xffc00000, 0x7f800001]
    out = [(a, b) for a in vals for b in (0, lim - 1, lim, 0x80000000 | lim, 0x7fc00000)]
    rnd = random.Random(0x460780)
    for _ in range(40):
        out.append((f(rnd.uniform(-0.04, 0.04)), f(rnd.uniform(-0.04, 0.04))))
    return [(f'band-{i}', t) for i, t in enumerate(out)]


def synthetic():
    rnd = random.Random(0x461090)
    out = [(0.0, 0.0, 0.0, 125.0, 0.0002, 0.1), (2.0, 3.0, 0.25, 10.0, 0.0, 1.0),
           (-5.5, 7.25, 0.62, 44.4, 0.0002, 0.236), (1500.0, -750.0, 0.999, 125.0, 0.0002, 1.5),
           (0.0, 0.0, -0.25, 75.0, 0.0004, 0.1), (100.0, 100.0, 0.5, 200.0, 0.001, 3.0)]
    for _ in range(60):
        out.append((rnd.uniform(-800, 800), rnd.uniform(-800, 800), rnd.uniform(-1.5, 1.5),
                    rnd.uniform(0, 300), rnd.uniform(0, 0.002), rnd.uniform(0.01, 4)))
    # Small offsets around the overhead band of 0x460780 (|offset| near 0.02).
    for a, b in ((0.02, 0.0), (0.0, -0.02), (0.019999, 0.019999), (0.0200001, 0.0), (1e-3, -1e-3),
                 (-0.02, 0.02), (1e-6, 1e-6)):
        out.append((a, b, rnd.uniform(-1.5, 1.5), rnd.uniform(0, 300), rnd.uniform(0, 0.002),
                    rnd.uniform(0.01, 4)))
    return [(f'synthetic-{i}', tuple(u32f(v) for v in t)) for i, t in enumerate(out)]


def tracks(game_dir):
    out = []
    for p in sorted((game_dir / 'GameData/Track/Sky').iterdir(), key=lambda p: p.name.lower()):
        if p.suffix.lower() != '.bin':
            continue
        d = p.read_bytes()
        if len(d) < 0xce8 or struct.unpack_from('<I', d, 0)[0] < 6:
            continue
        f = lambda o: struct.unpack_from('<I', d, o)[0]  # noqa: E731
        out.append((p.stem.lower(), (f(0xcdc), f(0xce0), f(0x3c), f(0x48), f(0x44), f(0xce4))))
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--game-dir', type=Path, default=None)
    ap.add_argument('--out', type=Path, required=True)
    g = ap.add_mutually_exclusive_group(required=True)
    g.add_argument('--synthetic', action='store_true')
    g.add_argument('--tracks', action='store_true')
    g.add_argument('--band', action='store_true')
    args = ap.parse_args()
    m = rh.RenderMachine(args.game_dir)
    if args.band:
        cases = band()
        lines = ['# replay-sky-sun.py --band: nfs5.exe 0x460780 SunFlare_Init overhead band '
                 '(0x4607c8..0x460829; offsets +0xcdc, +0xce0 as f32 bits -> +0x140 shown)',
                 'case\targs\tshown']
        for name, (a, b) in cases:
            lines.append(f'{name}\t{a:08x},{b:08x}\t{run_band(m, a, b)}')
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text('\n'.join(lines) + '\n', encoding='utf-8')
        print(f'{args.out}: {len(cases)} rows')
        return
    cases = synthetic() if args.synthetic else tracks(args.game_dir or rh.ROOT / 'local/game')
    lines = ['# replay-sky-sun.py: nfs5.exe 0x461090 Sky_SunPosition (a, b, rotation, height, '
             'curvature, scale -> x, y, z, w; f32 bits)', 'case\targs\tout']
    for name, a in cases:
        r = run(m, a)
        lines.append(f'{name}\t{",".join(f"{v:08x}" for v in a)}\t{",".join(f"{v:08x}" for v in r)}')
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text('\n'.join(lines) + '\n', encoding='utf-8')
    print(f'{args.out}: {len(cases)} rows')


if __name__ == '__main__':
    main()
