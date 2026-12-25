"""Record the weather key lookup of the sky manager: the cursor lookup 0x45a560 (key pair and
weight, thiscall on a cursor `{keys, count, i, next}`) and the two getters `0x45cfd0` (snow,
field `+0x20` via 0x45a940) and `0x45d000` (rain, field `+0x18` via 0x45a8e0), which read the
cursor from `+0x48` and the camera node from `+0x50` of the sky manager.

Executes nfs5.exe in Unicorn (render_harness.RenderMachine) at x87 control word 0x27f (53-bit
precision, round to nearest) on synthetic cursors. The grid is the one of upstream run 875
(`iterations/v2/001-original-recovery/runs/875-route-keyframe-samples/native-fixture.cpp.in`):
key layouts {0,4,8,13,15}, {0,1,1,5,15}, {-3,1,1,9,9}, {7,7,7,7,7}; key counts 1/2/5; every start
index; road lengths `*[0x628bc0]` 15/16/32; positions -17, -1, 0, 1, 4, 7, 8, 13, 15, 16, 33. Key
`k` holds `+0x20 = 0x3f800001 + k * 0x0102a3b1` and `+0x18 = 0xbfa74c83 - k * 0x00acd1e3` (run 875).

Per case and function the row holds ST0 after the return (53-bit at this control word, written
as the f64 bits; the low 11 bits of the 64-bit mantissa are checked to be zero) and the cursor
indices after the call. Synthetic input only: the fixture is committed.

    python scripts/research/replay-weather-keys.py \
        --out iterations/012-campaign-fidelity/crates/nfs-formats/tests/fixtures/weather-keys.tsv
"""
import argparse
from pathlib import Path
import struct
import sys

from unicorn.x86_const import UC_X86_REG_FP0, UC_X86_REG_FPSW, UC_X86_REG_FPTAG

sys.path.insert(0, str(Path(__file__).resolve().parent))
import render_harness as rh  # noqa: E402

LOOKUP, SNOW, RAIN = 0x45a560, 0x45cfd0, 0x45d000
ROAD = 0x628bc0                      # pointer to the road length (node count)
CURSOR, KEYS, LENGTH, MANAGER = rh.DATA + 0x100, rh.DATA + 0x200, rh.DATA + 0x400, rh.DATA + 0x800
LAYOUTS = ((0, 4, 8, 13, 15), (0, 1, 1, 5, 15), (-3, 1, 1, 9, 9), (7, 7, 7, 7, 7))
SIZES = (1, 2, 5)
PERIODS = (15, 16, 32)
POSITIONS = (-17, -1, 0, 1, 4, 7, 8, 13, 15, 16, 33)
FUNCS = (('lookup', LOOKUP), ('snow', SNOW), ('rain', RAIN))


def snow_bits(k):
    return (0x3f800001 + k * 0x0102a3b1) & 0xffffffff


def rain_bits(k):
    return (0xbfa74c83 - k * 0x00acd1e3) & 0xffffffff


def st0_bits(uc):
    """ST0 as f64 bits; requires a 53-bit mantissa (control word 0x27f)."""
    top = (uc.reg_read(UC_X86_REG_FPSW) >> 11) & 7
    mant, exp = uc.reg_read(UC_X86_REG_FP0 + top)
    sign = exp & 0x8000
    e = exp & 0x7fff
    if e == 0 and mant == 0:
        return 0x8000000000000000 if sign else 0
    if e == 0x7fff:   # infinity (span 0 after the wrap) or the default NaN
        frac = 0 if mant == 1 << 63 else 0x8000000000000
        return (0x8000000000000000 if sign else 0) | 0x7ff0000000000000 | frac
    if mant & 0x7ff:
        raise RuntimeError(f'ST0 wider than 53 bits: {mant:016x}')
    value = mant * 2.0 ** (e - 16383 - 63)
    return struct.unpack('<Q', struct.pack('<d', -value if sign else value))[0]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--game-dir', type=Path, default=None)
    ap.add_argument('--out', type=Path, required=True)
    args = ap.parse_args()
    m = rh.RenderMachine(args.game_dir, fpcw=0x027f)
    m.put_u32(ROAD, LENGTH)
    m.put_u32(MANAGER + 0x48, CURSOR)
    rows = []
    for li, layout in enumerate(LAYOUTS):
        for k, node in enumerate(layout):
            o = KEYS + 0x30 * k
            m.put_bytes(o, bytes(0x30))
            m.put_i32(o, node)
            m.put_u32(o + 0x18, rain_bits(k))
            m.put_u32(o + 0x20, snow_bits(k))
        for size in SIZES:
            for start in range(size):
                for period in PERIODS:
                    m.put_i32(LENGTH, period)
                    for pos in POSITIONS:
                        for name, entry in FUNCS:
                            m.put_u32(CURSOR, KEYS)
                            m.put_i32(CURSOR + 4, size)
                            m.put_i32(CURSOR + 8, start)
                            m.put_i32(CURSOR + 12, (start + 1) % size)
                            m.put_i32(MANAGER + 0x50, pos)
                            m.uc.reg_write(UC_X86_REG_FPSW, 0)
                            m.uc.reg_write(UC_X86_REG_FPTAG, 0xffff)
                            if entry == LOOKUP:
                                m.call(entry, pos & 0xffffffff, ecx=CURSOR)
                            else:
                                m.call(entry, ecx=MANAGER)
                            if (m.uc.reg_read(UC_X86_REG_FPSW) >> 11) & 7 != 7:
                                raise RuntimeError('x87 stack depth after the call is not 1')
                            rows.append((li, size, start, period, pos, name,
                                         f'{st0_bits(m.uc):016x}', m.get_i32(CURSOR + 8), m.get_i32(CURSOR + 12)))
    lines = ['# replay-weather-keys.py: nfs5.exe 0x45a560 key lookup, 0x45cfd0 snow and 0x45d000 rain '
             'getters at CW 0x27f (run 875 grid; ST0 as f64 bits; cursor i/next after the call)']
    for li, layout in enumerate(LAYOUTS):
        lines.append('layout\t' + str(li) + '\t' + ','.join(str(n) for n in layout))
    lines.append('fields\t' + ','.join(f'{snow_bits(k):08x}' for k in range(5)) + '\t'
                 + ','.join(f'{rain_bits(k):08x}' for k in range(5)))
    lines.append('kind\tlayout\tsize\tstart\tperiod\tpos\tfunc\tst0\ti\tnext')
    lines += ['case\t' + '\t'.join(str(c) for c in r) for r in rows]
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text('\n'.join(lines) + '\n', encoding='utf-8')
    print(f'{args.out}: {len(rows)} rows')


if __name__ == '__main__':
    main()
