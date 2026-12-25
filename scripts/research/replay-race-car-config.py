"""Record the race car configuration of nfs5.exe: owned-car object -> FE_WriteCarConfig keys.

Runs unchanged in Unicorn (career_harness.CareerMachine: bump heap, fake FE accessors):

- `OwnedCar_Construct` 0x4ee3b0 (-> 0x4eeba0 -> `OwnedCar_ResetParts` 0x4ee9a0) on a catalogue
  record: the object the front end builds for the Quick Race car (`FE_WriteCarGaugeKeys`
  0x4eb710, merged-list entry that is not an owned car) and for each opponent
  (`FEOpponentCarAccessor_Apply` 0x4f4fa0): the stock parts from the parts table [0x628f84]
  (count [0x628f80]), installed copies sorted by `Part_Less` 0x49c350;
- optionally (`worn` rows) the installed copies get a wear `+0x164` and the object ten zone
  words `+0x6a8` (what a career car carries);
- `FE_WriteCarConfig` 0x4eeda0 (thiscall on the object) with game type `param_5` 0..11 and
  `param_3` 1 (player) / 2 (opponent). The four config writers 0x4edc00 / 0x4edb90 / 0x4edc30 /
  0x4edc80 (cdecl stream appenders) are stubbed to log their (key, values); `_rand` 0x5a17c9
  returns 0; `0x5024e0` (player colour pick) returns 0; `0x51ae80` (Factory Driver mission,
  type 9 player only) returns a zeroed block; the accessors `Game.GameType`,
  `Car.Transmission`, `Camera_1..4` return 0, 1, 1..4; the cheat bits [0x65b940] are 0.

Dumped per row: `.PARTINDEX` (key 0x14b, 20 ids), `.PARTDAMAGE` (0x14c, 20 wear words),
`.DAMAGEZONES` (0x14d, 10 words) and `.AISPECNAME` (0x13f, string).

Tables: --data synthetic (career_harness generators; stock lists patched to 0..25 ids so the
20-slot cut is covered, families "M00".."M22"; committed fixture) or --data <game dir> (the
user's FEData/Data/nfs5.car + nfs5.prt; local fixture).

    PYTHON scripts/research/replay-race-car-config.py --game-dir local/game --data synthetic \
        --out iterations/012-campaign-fidelity/crates/nfs-game/tests/fixtures/race-car-config-synthetic.tsv
    PYTHON scripts/research/replay-race-car-config.py --game-dir local/game --data local/game \
        --out local/fixtures/race-car-config-car.tsv

Format: `car <index> <hex>` / `part <index> <hex>` lines (the tables), then rows: record,
worn (`-` or 25 seed-derived wear words and 10 zone words as f32 hex, `,` separated, wear
first, applied to the installed list in order), game_type, who (1/2), part_index (20 ints, `,`),
part_damage (20 f32 hex), damage_zones (10 f32 hex), ai_spec.
"""
import argparse
import random
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from career_harness import (CAR_RECORD, PART_RECORD, CareerMachine, records,  # noqa: E402
                            synthetic_catalogue, synthetic_parts)
from vehicle_harness import load_module  # noqa: E402

CONSTRUCT, WRITE_CONFIG = 0x4ee3b0, 0x4eeda0
G_PARTS_N, G_PARTS, REGISTRY, CHEATS = 0x628f80, 0x628f84, 0x69188c, 0x65b940
S_GAMETYPE, S_TRANSMISSION = 0x5cd698, 0x5da708
S_CAMERAS = (0x5d7ad8, 0x5d7acc, 0x5d7ac0, 0x5d7ab4)
W_INT, W_STR, W_VAR, W_ARR = 0x4edc00, 0x4edb90, 0x4edc30, 0x4edc80
KEY_AISPEC, KEY_PARTINDEX, KEY_PARTDAMAGE, KEY_ZONES = 0x13f, 0x14b, 0x14c, 0x14d


def bits32(x):
    return f'{struct.unpack("<I", struct.pack("<f", x))[0]:08x}'


class Recorder:
    def __init__(self, m, cars, parts):
        self.m = m
        self.cars = cars
        m.put_u32(G_PARTS_N, len(parts))
        m.put_u32(G_PARTS, m.data_block(b''.join(parts)))
        base = m.data_block(b''.join(cars))
        self.car_ptrs = [base + CAR_RECORD * k for k in range(len(cars))]
        m.global_vector(REGISTRY, [])
        m.put_u32(CHEATS, 0)
        self.keys = {}
        self.name = m.data_block(b'Player\0')    # param_4: the driver name string
        m.casts[S_GAMETYPE] = m.fake_object({0x28: (lambda _m: 0, 0)})
        m.casts[S_TRANSMISSION] = m.fake_object({0x28: (lambda _m: 1, 0)})
        for k, s in enumerate(S_CAMERAS):
            m.casts[s] = m.fake_object({0x28: (lambda _m, v=k + 1: v, 0)})
        m.stubs[0x5a17c9] = lambda _m: 0          # _rand
        m.stubs[0x5024e0] = lambda _m: 0          # player colour index
        mission = m.data_block(bytes(0x40))
        m.stubs[0x51ae80] = lambda _m: mission    # Factory Driver mission (type 9, player)
        m.stubs[W_INT] = lambda mm: self._log(mm.arg(0), [mm.arg(3)])
        m.stubs[W_STR] = lambda mm: self._log(mm.arg(0), mm.cstr(mm.arg(3), 0x80))
        m.stubs[W_VAR] = lambda mm: self._log(mm.arg(0), [mm.arg(4 + k) for k in range(mm.arg(3))])
        m.stubs[W_ARR] = lambda mm: self._log(
            mm.arg(0), [mm.get_u32(mm.arg(4) + 4 * k) for k in range(mm.arg(3))])
        self.rows = []

    def _log(self, key, values):
        self.keys[key] = values
        return 0

    def run(self, k, worn, who, game_types):
        m = self.m
        obj = m.alloc(0x760)
        m.call_thiscall(CONSTRUCT, obj, self.car_ptrs[k], 1, 2, 3, 4, 5, 6, budget=20_000_000)
        worn_text = '-'
        if worn is not None:
            wear, zones = worn
            inst = m.vector_items(m.get_u32(obj + 0x758))
            for p, w in zip(inst, wear):
                m.put(p + 0x164, w)
            m.put(obj + 0x6a8, *zones)
            worn_text = ','.join(bits32(v) for v in wear + zones)
        for gt in game_types:
            self.keys = {}
            m.call_thiscall(WRITE_CONFIG, obj, 0x1234, 0x2000, who, self.name, gt, 0, 0, 0, budget=20_000_000)
            ids = [v - (1 << 32) if v & 0x80000000 else v for v in self.keys[KEY_PARTINDEX]]
            self.rows.append('\t'.join([
                str(k), worn_text, str(gt), str(who),
                ','.join(str(v) for v in ids),
                ','.join(f'{v:08x}' for v in self.keys[KEY_PARTDAMAGE]),
                ','.join(f'{v:08x}' for v in self.keys[KEY_ZONES]),
                self.keys[KEY_AISPEC] or '-']))


def synthetic_tables(seed):
    parts = synthetic_parts()
    cars = [bytearray(c) for c in synthetic_catalogue(parts)]
    rng = random.Random(seed)
    ids = [struct.unpack_from('<h', p, 0)[0] for p in parts]
    for k, c in enumerate(cars):
        fam = f'M{k % 23:02d}'.encode()
        c[0x115:0x115 + 0x40] = fam.ljust(0x40, b'\0')
        n = rng.choice((0, 1, 5, 17, 19, 20, 21, 25))
        stock = [rng.choice(ids) for _ in range(n)]
        struct.pack_into('<h', c, 0x3bc, n)
        c[0x3be:0x3be + 2 * 25] = bytes(50)
        for j, pid in enumerate(stock):
            struct.pack_into('<h', c, 0x3be + 2 * j, pid)
    return [bytes(c) for c in cars], parts


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('--game-dir', type=Path)
    ap.add_argument('--data', required=True, help="'synthetic' or a game dir with FEData/Data")
    ap.add_argument('--seed', type=int, default=4)
    ap.add_argument('--out', type=Path, required=True)
    a = ap.parse_args()
    module, data = load_module('nfs5.exe', a.game_dir)
    m = CareerMachine(module, data)
    if a.data == 'synthetic':
        cars, parts = synthetic_tables(a.seed)
    else:
        d = Path(a.data) / 'FEData/Data'
        parts = records((d / 'nfs5.prt').read_bytes(), PART_RECORD)
        cars = records((d / 'nfs5.car').read_bytes(), CAR_RECORD)
    rec = Recorder(m, cars, parts)
    rng = random.Random(a.seed)
    f32 = lambda x: struct.unpack('<f', struct.pack('<f', x))[0]  # noqa: E731
    for k in range(len(cars)):
        rec.run(k, None, 1, range(12))
        rec.run(k, None, 2, (0, 4))
        wear = [f32(rng.choice((0.0, -3.0, 12.5, 100.0, rng.uniform(0, 100)))) for _ in range(25)]
        zones = [f32(rng.choice((0.0, 50.0, rng.uniform(0, 100)))) for _ in range(10)]
        rec.run(k, (wear, zones), 1, (0, 1, 2, 3, 4, 5, 9))
    lines = ['# replay-race-car-config.py: OwnedCar_Construct 0x4ee3b0 + FE_WriteCarConfig 0x4eeda0 of',
             '# nfs5.exe run in Unicorn (keys 0x14b .PARTINDEX, 0x14c .PARTDAMAGE, 0x14d .DAMAGEZONES, 0x13f).',
             f'# data: {"synthetic (no game data)" if a.data == "synthetic" else "nfs5.car + nfs5.prt of the user"}']
    lines += [f'car\t{k}\t{c.hex()}' for k, c in enumerate(cars)]
    lines += [f'part\t{k}\t{p.hex()}' for k, p in enumerate(parts)]
    lines.append('\t'.join(['record', 'worn', 'game_type', 'who', 'part_index', 'part_damage',
                            'damage_zones', 'ai_spec']))
    lines += rec.rows
    a.out.parent.mkdir(parents=True, exist_ok=True)
    a.out.write_text('\n'.join(lines) + '\n', encoding='utf-8')
    print(f'{len(rec.rows)} rows -> {a.out}')


if __name__ == '__main__':
    main()
