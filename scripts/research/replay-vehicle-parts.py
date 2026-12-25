"""Record the original part loading and part modifiers of the car derivation.

Runs unchanged in Unicorn (scripts/research/vehicle_harness.py, x87 control word 0x27f):

1. `Car_LoadPartRecords` 0x49c4c0 (cdecl, car): `.GEOMCONFIG` res+0x32c..0x50c set to -1; each of
   the 20 part slots `car+0x768+4i` reset (kind +0x26, zone mask +0x48..+0x50, wear +0x164,
   +0x54, +0xc0 = +0xc4 = 1.0, +0xc8, +0xea, +0xec, +0xf0..+0x163); for a non-zero id
   `res+0x28+4i` the record with that id is copied from the parts table [0x628f84] (count
   [0x628f80]; linear search), the id stored at `car+0xbf8+4i` and the record's geometry
   triples (+0x8c count, +0x8e (a, b, value)) written to res+0x32c[a*60 + b];
2. `Sim_Load` from 0x49c82f (after the file read) through `Sim_DeriveFields` 0x49cb50 with the
   loaded parts (part block 0x49cd0d..0x49d20c, gated by res+0x2a8 not 959/928/GT2/GT3).

Dumped per case: the 0x1c4-byte carSpecs, `car+0x10d8` (mu after the parts / mu before), the
`.GEOMCONFIG` overrides (index=value for entries != -1) and the ids at car+0xbf8. Checked in the
recorder: a slot with a non-zero id holds the table record byte for byte; an empty slot has
kind 0 (the slots start filled with 0xa5 noise, so the reset is exercised).

Tuning: `qr` = the Quick Race car (fe.txt defaults, tyre pressures 30, res+0xc = 1,
`Tuning::quick_race`), `fe` = the vehicle-sim default (pressures 35, res+0xc = 0).

Data:
- --data synthetic (committed fixture): 12 synthetic `.sim` files and 160 synthetic part
  records (all kinds 0..10 and 0x101, names Engine / Turbo / Supercharged / Supercharger /
  Gear Box / Shifter / ..., effect fields, geometry triples); 300 cases with random families
  (including GT1/GT2/GT3/935/959/928 in both cases), random slot fills with holes and
  duplicates, both tunings. No game content.
- --data <game dir> (local fixture): every catalogue record of FEData/Data/nfs5.car whose `.sim`
  (+0xb1) is in GameData/Simulation/CarData, family +0x115 as res+0x2a8, Quick Race tuning:
  (a) the stock list in `Part_Less` order (what `FE_WriteCarConfig` passes), (b) the stock list
  with each market part (+0x32e/+0x330) put in place of the first stock part of its kind (or
  appended), (c) the stock list reversed (tyres before springs).

    PYTHON scripts/research/replay-vehicle-parts.py --game-dir local/game --data synthetic \
        --out iterations/012-campaign-fidelity/crates/nfs-assets/tests/fixtures/sim-parts-synthetic.tsv
    PYTHON scripts/research/replay-vehicle-parts.py --game-dir local/game --data local/game \
        --out local/fixtures/vehicle-parts.tsv

Format: `sim <k> <hex>` and `part <k> <hex>` lines (synthetic only), then rows: case, sim (the
file name or `#k`), family, tuning, ids (20, `,`), specs (113 words as 8 hex digits, `,`),
mu_ratio (8 hex), geom (`idx=value` pairs `,`, or `-`), ids_bf8 (20, `,`).
"""
import argparse
import random
import struct
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import vehicle_harness as vh  # noqa: E402

LOAD_PARTS = 0x49c4c0
G_PARTS_N, G_PARTS = 0x628f80, 0x628f84
REC, REC_STRIDE = vh.SCRATCH, 0x200
TABLE = 0x3000000
PART = 0x168
QR = {'flag_c': 1, 'front_tyre_pressure_13c': 30 << 16, 'rear_tyre_pressure_140': 30 << 16}


class Recorder:
    def __init__(self, game_dir, parts):
        module, data = vh.load_module('nfs5.exe', game_dir)
        self.m = m = vh.Machine(module, data, stubs={0x4dba70: self._missing})
        m.uc.mem_map(TABLE, (len(parts) * PART + 0xfff) & ~0xfff or 0x1000)
        self.parts = parts
        self.by_id = {}
        for p in parts:
            self.by_id.setdefault(struct.unpack_from('<h', p, 0)[0], p)
        m.uc.mem_write(TABLE, b''.join(parts))
        self.rows = []

    def _missing(self, _m):
        raise RuntimeError('Part %d not found')

    def run(self, case, sim_name, raw_sim, family, tuning, ids):
        m = self.m
        ids = list(ids) + [0] * (20 - len(ids))
        m.reset_car()
        m.set_globals()
        m.put_u32(G_PARTS_N, len(self.parts))
        m.put_u32(G_PARTS, TABLE)
        vh.write_tuning(m, family, QR if tuning == 'qr' else {})
        m.put_i32(vh.RES + 0x28, *ids)
        m.uc.mem_write(REC, b'\xa5' * (20 * REC_STRIDE))
        for i in range(20):
            m.put_u32(vh.CAR + vh.CAR_PARTS_PTR + 4 * i, REC + i * REC_STRIDE)
        m.call(LOAD_PARTS, vh.CAR)
        for i, pid in enumerate(ids):
            slot = m.get_bytes(REC + i * REC_STRIDE, PART)
            if pid:
                assert slot == self.by_id[pid], (case, i, pid)
            else:
                assert slot[0x26:0x28] == b'\0\0', (case, i)
        geom = m.get_i32(vh.RES + 0x32c, 120)
        bf8 = m.get_i32(vh.CAR + 0xbf8, 20)
        m.put_bytes(vh.SPECS, bytes(raw_sim) + bytes(vh.SPECS_SIZE - vh.SIM_FILE_SIZE))
        frame = [0, vh.CAR, 0] + [0] * (0x64 // 4) + [vh.EXIT, vh.CAR]
        m.enter_mid(vh.SIM_LOAD_TAIL, frame, {'esi': vh.CAR, 'edi': 0, 'ebx': 0})
        specs = m.get_bytes(vh.SPECS, vh.SPECS_SIZE)
        ratio = m.get_u32(vh.CAR + 0x10d8)
        words = struct.unpack('<113I', specs)
        self.rows.append('\t'.join([
            case, sim_name, family or '-', tuning, ','.join(str(v) for v in ids),
            ','.join(f'{w:08x}' for w in words), f'{ratio:08x}',
            ','.join(f'{k}={v}' for k, v in enumerate(geom) if v != -1) or '-',
            ','.join(str(v) for v in bf8)]))


# -- synthetic data ---------------------------------------------------------------------------
NAMES = {0: [''], 1: ['Engine', 'Turbo', 'Supercharged', 'Supercharger', 'Exhaust', 'Engine (Standard)',
                      'engine', 'Turbo '],
         2: ['Brakes'], 3: ['Gear Box', 'Shifter', 'Gear box'], 4: ['Springs'], 5: ['Shocks'],
         6: ['Spoiler', 'Front Dam'], 7: ['Body', 'Hood'], 8: ['Sway Bars'], 9: [''],
         10: ['Body', 'Rims', 'Roof'], 0x101: ['Engine']}


def f32(x):
    return struct.unpack('<f', struct.pack('<f', x))[0]


def synthetic_sim(rng, k):
    s = bytearray(vh.SIM_FILE_SIZE)
    put = lambda off, v: struct.pack_into('<f', s, off, v)  # noqa: E731
    s[0:8] = f'SYN{k:02d}'.encode().ljust(8, b'\0')
    put(0x40, rng.uniform(700, 1600))
    put(0x44, rng.uniform(2100, 2700))
    struct.pack_into('<i', s, 0x4c, rng.choice((0, 0, 1, 2)))
    gears = rng.choice((4, 5, 6))
    struct.pack_into('<i', s, 0x50, gears)
    struct.pack_into('<i', s, 0x54, rng.randint(3, 9))
    put(0x58, rng.uniform(80, 95))
    put(0x5c, rng.choice((0.0, 0.0, rng.uniform(20, 50))))
    put(0x60, -rng.uniform(3, 4))
    r = rng.uniform(3, 4)
    for g in range(gears):
        put(0x68 + 4 * g, r)
        r *= rng.uniform(0.62, 0.8)
    put(0x80, rng.uniform(3, 4.6))
    put(0x84, rng.choice((155.0, 165.0, 195.0, 225.0, 285.0)))
    put(0x88, rng.choice((40.0, 50.0, 60.0, 70.0, 80.0)))
    put(0x8c, rng.choice((15.0, 16.0, 17.0, 18.0)))
    put(0x90, rng.uniform(90, 210))
    put(0x94, rng.uniform(5000, 8000))
    put(0x98, rng.uniform(5, 30))
    peak = rng.uniform(80, 520)
    for j in range(21):
        x = j / 20
        put(0x9c + 4 * j, max(0.0, peak * (0.4 + 1.6 * x - 1.3 * x * x) + rng.uniform(-3, 3)))
    put(0xf0, rng.uniform(35, 58))
    put(0xf4, rng.uniform(1.0, 2.9))
    put(0xf8, rng.uniform(10, 60))
    put(0xfc, rng.uniform(20, 40))
    put(0x100, rng.uniform(-0.1, 0.1))
    put(0x104, rng.uniform(5, 12))
    put(0x108, rng.uniform(55, 70))
    put(0x10c, rng.uniform(0, 300))
    put(0x110, rng.uniform(0, 300))
    put(0x114, rng.uniform(80, 98))
    put(0x118, rng.uniform(80, 98))
    put(0x11c, rng.uniform(0.5, 3))
    for off in (0x120, 0x124, 0x128, 0x12c):
        put(off, rng.uniform(0, 200))
    put(0x130, rng.uniform(0.5, 1.5))
    put(0x134, rng.uniform(0.01, 0.1))
    put(0x138, rng.uniform(0.01, 0.1))
    for off in (0x13c, 0x140, 0x144):
        put(off, rng.uniform(0, 2))
    return bytes(s)


def synthetic_part(rng, k):
    r = bytearray(PART)
    put = lambda off, v: struct.pack_into('<f', r, off, v)  # noqa: E731
    struct.pack_into('<h', r, 0, 2000 + k)
    kind = rng.choice(list(NAMES) + [1, 1, 3, 3, 9, 9, 4, 5, 6, 8])
    struct.pack_into('<h', r, 0x26, kind)
    name = rng.choice(NAMES[kind]).encode()
    r[0x28:0x28 + len(name)] = name
    for z in range(10):
        if rng.random() < 0.3:
            r[0x48 + z] = rng.choice((1, 1, 0xff))
    put(0x54, rng.choice((0.0, 0.0, rng.uniform(-100, 30))))
    put(0x58, rng.choice((0.0, 0.0, 1.0, -20.0, rng.uniform(-5, 5))))
    put(0x60, rng.uniform(60, 100))
    if kind == 3:
        put(0xc0, rng.uniform(3, 4.6))
    elif kind == 6:
        put(0xc0, rng.uniform(-20, 40))
        put(0xc4, rng.uniform(-20, 40))
    else:
        put(0xc0, rng.choice((1.0, rng.uniform(0, 3))))
        put(0xc4, rng.choice((1.0, rng.uniform(0, 3), rng.uniform(100, 200))))
    struct.pack_into('<i', r, 0xc8, rng.choice((0, 1, 2)))
    struct.pack_into('<h', r, 0xea, rng.randint(3, 6))
    struct.pack_into('<h', r, 0xec, rng.choice((-2, 0, 4, 6, 8)))
    put(0xf0, -rng.uniform(3, 4))
    x = rng.uniform(3, 4)
    for g in range(rng.randint(4, 6)):
        put(0xf8 + 4 * g, x)
        x *= rng.uniform(0.62, 0.8)
    peak = rng.choice((0.0, rng.uniform(5, 160), rng.uniform(50, 320)))
    for j in range(21):
        put(0x110 + 4 * j, max(0.0, peak * (0.5 + j / 20 - 0.6 * (j / 20) ** 2)))
    n = rng.choice((0, 0, 1, 2, 3))
    struct.pack_into('<h', r, 0x8c, n)
    for t in range(n):
        struct.pack_into('<hhh', r, 0x8e + 6 * t, rng.randint(0, 1), rng.randint(0, 59), rng.randint(-1, 12))
    put(0x164, rng.choice((0.0, rng.uniform(0, 100))))
    return bytes(r)


FAMILIES = ['356', '993', '993t', 'GT1', 'gt1', 'GT2', 'Gt3', '935', '959', '928', 'GT2 ', 'boxster', '']


def play_synthetic(rec, sims, parts, rng, count):
    ids = [struct.unpack_from('<h', p, 0)[0] for p in parts]
    for k, raw in enumerate(sims):
        rec.run(f'sim{k}-none', f'#{k}', raw, '356', 'qr', [])
    for c in range(count):
        k = rng.randrange(len(sims))
        n = rng.choice((1, 2, 5, 10, 17, 20, 20))
        slots = [0] * 20
        for i in rng.sample(range(20), n):
            slots[i] = rng.choice(ids)
        if rng.random() < 0.3:                      # sorted fill from slot 0
            slots = sorted(s for s in slots if s) + [0] * slots.count(0)
        rec.run(f'syn{c}', f'#{k}', sims[k], rng.choice(FAMILIES), rng.choice(('qr', 'qr', 'fe')), slots)


# -- game data --------------------------------------------------------------------------------
def part_less(a, b):
    ca, cb = struct.unpack_from('<h', a, 0x26)[0], struct.unpack_from('<h', b, 0x26)[0]
    if ca != cb:
        return ca < cb
    pa, pb = struct.unpack_from('<i', a, 0x5c)[0], struct.unpack_from('<i', b, 0x5c)[0]
    if pa == pb:
        return struct.unpack_from('<h', a, 0)[0] < struct.unpack_from('<h', b, 0)[0]
    return pa < pb


def sorted_parts(lst):
    lst = list(lst)
    for i in range(len(lst)):
        for j in range(i + 1, len(lst)):
            if part_less(lst[j], lst[i]):
                lst[i], lst[j] = lst[j], lst[i]
    return lst


def cstr(b, off, n):
    return b[off:off + n].split(b'\0')[0].decode('latin1')


def play_game(rec, game_dir):
    d = Path(game_dir)
    cars = vh_records((d / 'FEData/Data/nfs5.car').read_bytes(), 0x670)
    sim_dir = d / 'GameData/Simulation/CarData'
    sims = {p.name.lower(): p for p in sim_dir.glob('*.sim')}
    for k, c in enumerate(cars):
        sim = cstr(c, 0xb1, 0x64)
        path = sims.get(sim.lower() + '.sim')
        if not sim or path is None:
            continue
        raw = path.read_bytes()
        family = cstr(c, 0x115, 0x40)
        stock = [rec.by_id[i] for i in rec_ids(c, 0x3bc, 0x3be) if i in rec.by_id]
        inst = sorted_parts(stock)
        ident = lambda lst: [struct.unpack_from('<h', p, 0)[0] for p in lst][:20]  # noqa: E731
        rec.run(f'r{k}-stock', path.name, raw, family, 'qr', ident(inst))
        for mid in rec_ids(c, 0x32e, 0x330):
            mp = rec.by_id.get(mid)
            if mp is None:
                continue
            kind = mp[0x26:0x28]
            lst = list(inst)
            at = next((i for i, p in enumerate(lst) if p[0x26:0x28] == kind), None)
            if at is None:
                lst.append(mp)
            else:
                lst[at] = mp
            rec.run(f'r{k}-m{mid}', path.name, raw, family, 'qr', ident(lst))
        rec.run(f'r{k}-rev', path.name, raw, family, 'qr', ident(inst[::-1]))


def rec_ids(c, count_off, ids_off):
    n = max(0, struct.unpack_from('<h', c, count_off)[0])
    return [struct.unpack_from('<h', c, ids_off + 2 * j)[0] for j in range(n)]


def vh_records(blob, size):
    return [blob[i:i + size] for i in range(0, len(blob) - size + 1, size)]


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('--game-dir', type=Path, default=vh.ROOT / 'local/game')
    ap.add_argument('--data', required=True, help="'synthetic' or a game dir with FEData/Data")
    ap.add_argument('--seed', type=int, default=49)
    ap.add_argument('--count', type=int, default=300)
    ap.add_argument('--out', type=Path, required=True)
    a = ap.parse_args()
    lines = ['# replay-vehicle-parts.py: Car_LoadPartRecords 0x49c4c0, Sim_Load 0x49c82f.. and',
             '# Sim_DeriveFields 0x49cb50 (part block 0x49cd0d..0x49d20c) of nfs5.exe in Unicorn, x87 CW 0x27f.']
    if a.data == 'synthetic':
        rng = random.Random(a.seed)
        sims = [synthetic_sim(rng, k) for k in range(12)]
        parts = [synthetic_part(rng, k) for k in range(160)]
        rec = Recorder(a.game_dir, parts)
        play_synthetic(rec, sims, parts, rng, a.count)
        lines.append(f'# data: synthetic (no game data), seed {a.seed}')
        lines += [f'sim\t{k}\t{s.hex()}' for k, s in enumerate(sims)]
        lines += [f'part\t{k}\t{p.hex()}' for k, p in enumerate(parts)]
    else:
        parts = vh_records((Path(a.data) / 'FEData/Data/nfs5.prt').read_bytes(), PART)
        rec = Recorder(a.game_dir, parts)
        play_game(rec, a.data)
        lines.append('# data: nfs5.car, nfs5.prt and the .sim files of the user (part table read from the game)')
    lines.append('\t'.join(['case', 'sim', 'family', 'tuning', 'ids', 'specs', 'mu_ratio', 'geom', 'ids_bf8']))
    lines += rec.rows
    a.out.parent.mkdir(parents=True, exist_ok=True)
    a.out.write_text('\n'.join(lines) + '\n', encoding='utf-8')
    print(f'{len(rec.rows)} cases -> {a.out}')


if __name__ == '__main__':
    main()
