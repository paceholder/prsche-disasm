"""Record the original part-damage helpers and the part wear update.

Runs unchanged in Unicorn (scripts/research/vehicle_harness.py, x87 control word 0x27f) on
synthetic cars:
- Car_DamageEngine 0x4938a0, Car_DamageTyres 0x493980, Car_DamageBrakes 0x493a10,
  Car_DamageGearbox 0x493aa0, Car_DamageAero 0x493b30 and Car_AlignmentNoise 0x493bc0: cdecl
  (car), result in ST0. They read only the zones car+0x4e4 (10 f32; 0x4938a0 starts from zone 1
  car+0x4e8), the 20 part-record pointers car+0x768 and, per record, kind +0x26 (word compare
  with 1 / 9 / 2 / 3 / 6, and 4/5/8 for the alignment), zone mask bytes +0x48..+0x51, condition
  +0x60 (f32) and wear +0x164 (f32), plus the f32 constants 1.5 [0x5b246c], 0.005 [0x5b3284] and
  0.0 [0x5b23f8]. Every write outside the stack is logged and must be absent.
- Car_PartWearApply 0x493cf0 (cdecl (car, flag)) with flag 1 (race init) and flag 0 (race end),
  each on fresh records: it may write only the records' wear +0x164 and the mirror
  car+0xc48..+0xc94 (car+0x768+0x4e0+4i, filled with 0xa5 noise before the call).
- the part/zone slice of Car_RaceInit 0x410730, 0x41083a..0x410890 (entered with ebp = car,
  stopped at 0x410890): zones car+0x4e4 = res+0xc8.., each slot's wear = res+0x78+4i, then
  0x493cf0(car, 1). Inputs: res+0xc8 = the case zones, res+0x78+4i = the case wear of slot
  (i + 1) % 20 (the records start with their own wear).

The 20 records live in the harness scratch area (stride 0x200, so +0x164 stays inside its
record). Cases: no parts, the upstream run 819 vector (zones 3, 2.5, 4; parts 0 and 2 kind 1,
cond 20, wear 5, zones 0+2; part 1 kind 9, cond 10, wear 32, zone 0), all 20 parts of one kind,
all 20 parts of kind 2, 3, 6, 4, 5, 8,
then random cars: kinds 0/1/9/2/3/4/5/6/7/8/10/11/0x101/0x104/0x109/0xffff, masks with n = 0, 1, several or all ten
zones (mask byte values 1, 2, 0x80, 0xff), conditions and wear in and out of 0..100, zones
including 0, 100 and fractions. Synthetic data only (no game content; the image is executed,
not copied).

    tools/.venv/bin/python scripts/research/replay-damage-parts.py --game-dir local/game \
        --out iterations/012-campaign-fidelity/crates/nfs-assets/tests/fixtures/damage-parts.tsv

Format (TSV, f32 as 8 hex digits of the bits, f64 as 16): `case`, `zones` (10 words, comma
separated), `parts` (20 records `kind:mask:cond:wear`, `;` separated; kind 4 hex digits, mask
the 10 bytes as 20 hex digits), `engine`, `tyres`, `brakes`, `gearbox`, `aero`, `alignment`
(ST0 widened to f64; with CW 0x27f the 53-bit result is exact), `wear_init` (the 20 wear words
after 0x493cf0 flag 1), `wear_end` and `mirror_end` (the wear words and car+0xc48.. after flag 0),
`race_init_zones` and `race_init_wear` (car+0x4e4 and the 20 wear words after the 0x410730 slice).
"""
import argparse
import math
from pathlib import Path
import random
import struct
import sys

from unicorn import UC_HOOK_MEM_WRITE
from unicorn.x86_const import (UC_X86_REG_EBP, UC_X86_REG_EIP, UC_X86_REG_ESP, UC_X86_REG_FP0,
                               UC_X86_REG_FPCW, UC_X86_REG_FPSW)

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import vehicle_harness as vh  # noqa: E402

DAMAGE_ENGINE, DAMAGE_TYRES = 0x4938a0, 0x493980
DAMAGE_BRAKES, DAMAGE_GEARBOX, DAMAGE_AERO, ALIGNMENT = 0x493a10, 0x493aa0, 0x493b30, 0x493bc0
PART_WEAR = 0x493cf0
MIRROR = 0xc48
RACE_INIT_PARTS, RACE_INIT_PARTS_END = 0x41083a, 0x410890
REC, REC_STRIDE = vh.SCRATCH, 0x200


def f32(x):
    return struct.unpack('<f', struct.pack('<f', x))[0]


def bits32(x):
    return f'{struct.unpack("<I", struct.pack("<f", x))[0]:08x}'


def bits64(x):
    return f'{struct.unpack("<Q", struct.pack("<d", x))[0]:016x}'


def st0(uc):
    """ST(0) as a float (Unicorn's FP0..7 are the physical registers)."""
    top = (uc.reg_read(UC_X86_REG_FPSW) >> 11) & 7
    mant, exp = uc.reg_read(UC_X86_REG_FP0 + top)
    sign = -1.0 if exp & 0x8000 else 1.0
    exp &= 0x7fff
    if exp == 0 and mant == 0:
        return sign * 0.0
    if exp == 0x7fff:
        raise RuntimeError('ST0 is inf/nan')
    if mant & 0x7ff:
        raise RuntimeError('ST0 has more than 53 mantissa bits')
    return sign * math.ldexp(mant, exp - 16383 - 63)


class Recorder:
    def __init__(self, game_dir):
        module, data = vh.load_module('nfs5.exe', game_dir)
        self.m = vh.Machine(module, data)
        self.writes = set()
        stack = (vh.STACK_TOP - 0x10000, vh.STACK_TOP)

        def on_write(_uc, _access, address, size, _value, _user):
            if not stack[0] <= address < stack[1]:
                self.writes.add(address)

        self.m.uc.hook_add(UC_HOOK_MEM_WRITE, on_write)
        self.rows = []

    def load(self, zones, parts):
        m = self.m
        m.reset_car()
        m.put(vh.CAR + 0x4e4, *zones)
        m.uc.mem_write(vh.CAR + MIRROR, b'\xa5' * 80)
        m.uc.mem_write(REC, bytes(20 * REC_STRIDE))
        for i, (kind, mask, cond, wear) in enumerate(parts):
            r = REC + i * REC_STRIDE
            m.put_u32(vh.CAR + vh.CAR_PARTS_PTR + 4 * i, r)
            m.uc.mem_write(r + 0x26, struct.pack('<H', kind))
            m.uc.mem_write(r + 0x48, bytes(mask))
            m.put(r + 0x60, cond)
            m.put(r + 0x164, wear)

    def run(self, case, zones, parts):
        """parts: 20 tuples (kind, mask[10], cond, wear)."""
        m = self.m
        self.load(zones, parts)
        self.writes.clear()
        out = []
        for fn in (DAMAGE_ENGINE, DAMAGE_TYRES, DAMAGE_BRAKES, DAMAGE_GEARBOX, DAMAGE_AERO, ALIGNMENT):
            m.call(fn, vh.CAR)
            out.append(st0(m.uc))
        if self.writes:
            raise RuntimeError(f'{case}: writes outside the stack {sorted(self.writes)[:4]}')
        allowed = {REC + i * REC_STRIDE + 0x164 + b for i in range(20) for b in range(4)}
        allowed |= {vh.CAR + MIRROR + b for b in range(80)}
        wear = []
        for flag in (1, 0):
            self.load(zones, parts)
            self.writes.clear()
            m.call(PART_WEAR, vh.CAR, flag)
            if not self.writes <= allowed:
                raise RuntimeError(f'{case}: 0x493cf0 wrote {sorted(self.writes - allowed)[:4]}')
            wear.append(','.join(f'{m.get_u32(REC + i * REC_STRIDE + 0x164):08x}' for i in range(20)))
            if flag == 0:
                wear.append(','.join(f'{m.get_u32(vh.CAR + MIRROR + 4 * i):08x}' for i in range(20)))
        self.load(zones, parts)
        m.uc.mem_write(vh.CAR + 0x4e4, bytes(40))
        m.put(vh.RES + 0xc8, *zones)
        m.put(vh.RES + 0x78, *[parts[(i + 1) % 20][3] for i in range(20)])
        sp = vh.STACK_TOP - 0x1000
        m.uc.reg_write(UC_X86_REG_ESP, sp)
        m.uc.reg_write(UC_X86_REG_EBP, vh.CAR)
        m.uc.reg_write(UC_X86_REG_FPCW, m.fpcw)
        m.uc.emu_start(RACE_INIT_PARTS, RACE_INIT_PARTS_END, count=1_000_000)
        if m.uc.reg_read(UC_X86_REG_EIP) != RACE_INIT_PARTS_END:
            raise RuntimeError(f'{case}: race init slice did not reach {RACE_INIT_PARTS_END:#x}')
        wear.append(','.join(f'{m.get_u32(vh.CAR + 0x4e4 + 4 * z):08x}' for z in range(10)))
        wear.append(','.join(f'{m.get_u32(REC + i * REC_STRIDE + 0x164):08x}' for i in range(20)))
        self.rows.append('\t'.join([
            case,
            ','.join(bits32(z) for z in zones),
            ';'.join(f'{k:04x}:{bytes(mk).hex()}:{bits32(c)}:{bits32(w)}' for k, mk, c, w in parts),
            *[bits64(v) for v in out], *wear]))
        return out[0], out[1]


def none_part():
    return (0, [0] * 10, 0.0, 0.0)


def mask_of(zs, byte=1):
    return [byte if j in zs else 0 for j in range(10)]


def play(rec, seed, count):
    rng = random.Random(seed)
    zero = [0.0] * 10

    rec.run('none-zero', zero, [none_part()] * 20)
    z = [f32(rng.uniform(0, 100)) for _ in range(10)]
    rec.run('none-random', z, [none_part()] * 20)

    zones = [3.0, 2.5, 4.0] + [0.0] * 7
    parts = [none_part()] * 20
    parts[0] = parts[2] = (1, mask_of({0, 2}), 20.0, 5.0)
    parts[1] = (9, mask_of({0}), 10.0, 32.0)
    engine, tyres = rec.run('upstream-819', zones, parts)
    assert abs(engine - 7.4333333) < 1e-6 and abs(tyres - 36.35) < 1e-5, (engine, tyres)

    for kind in (1, 9, 2, 3, 6, 4, 5, 8):
        z = [f32(rng.uniform(0, 100)) for _ in range(10)]
        ps = [(kind, mask_of(set(rng.sample(range(10), rng.randint(0, 10)))),
               f32(rng.uniform(0, 100)), f32(rng.uniform(0, 100))) for _ in range(20)]
        rec.run(f'all-kind-{kind}', z, ps)

    kinds = (0, 1, 1, 9, 9, 3, 2, 10, 0x101, 0x109, 0xffff, 4, 5, 6, 8, 7, 0x104, 11)
    zone_values = lambda: rng.choice((0.0, 0.0, 100.0, 12.5, 33.3, 50.0, 99.9, 1e-3,  # noqa: E731
                                      rng.uniform(0, 100), rng.uniform(0, 300)))
    for i in range(count):
        z = [f32(zone_values()) for _ in range(10)]
        ps = []
        for _ in range(20):
            kind = rng.choice(kinds)
            if kind in (1, 9, 2, 3, 4, 5, 6, 8) or rng.random() < 0.3:
                n = rng.choice((0, 1, 1, 2, 3, rng.randint(2, 10), 10))
                byte = rng.choice((1, 1, 1, 2, 0x80, 0xff))
                mask = mask_of(set(rng.sample(range(10), n)), byte)
                cond = rng.choice((0.0, 20.0, 50.0, 100.0, 200.0, 300.0, -10.0,
                                   rng.uniform(0, 100), rng.uniform(0, 100)))
                wear = rng.choice((0.0, 5.0, 100.0, rng.uniform(0, 100), rng.uniform(0, 100)))
                ps.append((kind, mask, f32(cond), f32(wear)))
            else:
                ps.append(none_part())
        rec.run(f'random-{i}', z, ps)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--game-dir', type=Path, default=vh.ROOT / 'local/game')
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--seed', type=int, default=4938)
    parser.add_argument('--count', type=int, default=400)
    args = parser.parse_args()
    rec = Recorder(args.game_dir)
    play(rec, args.seed, args.count)
    comments = [
        'Car_DamageEngine 0x4938a0, Car_DamageTyres 0x493980, Car_DamageBrakes 0x493a10, '
        'Car_DamageGearbox 0x493aa0, Car_DamageAero 0x493b30, Car_AlignmentNoise 0x493bc0, '
        'Car_PartWearApply 0x493cf0, Car_RaceInit 0x41083a..0x410890 in Unicorn (x87 CW 0x27f), '
        'scripts/research/replay-damage-parts.py; synthetic cars, '
        f'seed {args.seed}, {len(rec.rows)} cases.',
        'f32 as 8 hex digits of the bits, f64 as 16; parts are kind:mask:cond:wear.',
    ]
    header = 'case\tzones\tparts\tengine\ttyres\tbrakes\tgearbox\taero\talignment\twear_init\twear_end\tmirror_end\trace_init_zones\trace_init_wear'
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text('\n'.join([f'# {c}' for c in comments] + [header] + rec.rows) + '\n')
    print(f'{args.out}: {len(rec.rows)} cases')


if __name__ == '__main__':
    main()
