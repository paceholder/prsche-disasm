"""Record the career race wear chain of nfs5.exe: owned car -> race car -> owned car.

Runs the original code unchanged in one Unicorn machine (career_harness.CareerMachine), for a
game type 4 (Evolution) race of the player's owned car:

1. the owned car: `OwnedCar_Construct` 0x4ee3b0 on a catalogue record, then save-like changes
   made with the original parts code: market parts bought (`Part_Buy` 0x5183c0, from the car's
   market `Parts_BuildMarket` 0x517d10) and installed (`Part_Install` 0x518510), each installed
   copy given a wear `+0x164`, the object ten zone words `+0x6a8` (as earlier races leave them);
2. `FE_WriteCarConfig` 0x4eeda0 (game type 4, player): the keys `.PARTINDEX` 0x14b,
   `.PARTDAMAGE` 0x14c and `.DAMAGEZONES` 0x14d (config writers stubbed to log them, as
   replay-race-car-config.py);
3. the race car as `Cars_CreateAll` 0x411130 makes it: a zeroed 0x1254-byte object, the 20 ids
   `car+0xbf8` = -1, 20 slot copies of 0x168 bytes at `car+0x768`, the resources `car+0x558` =
   the first racer's block 0x65808c, whose `res+0x28` / `res+0x78` / `res+0xc8` get the three
   keys (the key reader that fills them is not run: a plain copy, an assumption stated here);
   `Car_LoadPartRecords` 0x49c4c0 (table [0x628f84], count [0x628f80]);
4. the part / zone slice of `Car_RaceInit` 0x410730 (0x41083a..0x410890, ebp = car): zones
   `car+0x4e4` = `res+0xc8`, slot wear = `res+0x78`, `Car_PartWearApply(car, 1)` 0x493cf0;
5. the race: the recorder raises the zones (`Car_ApplyImpact` only keeps maxima);
6. `Race_FinalResults` 0x416ac0 (param 0) with this car as the only human (list 0x5e8c00, count
   0x5e8bfc = 1), no AI ([0x65807c] = [0x5e8bf8] = 0), race mode [0x6573ec] = 0, laps 0, the car
   not finished (`+0xb50` = 0): its human branch runs `Car_PartWearApply(car, 0)` and copies the
   zones to `car+0xc98`;
7. the result block copy of `Sim_De_init` 0x4b68f0 (600 bytes `car+0xad4` -> `0x5e75a0`, done
   by the recorder as read: the rest of 0x4b68f0 tears the race down);
8. `Record_LoadZoneDamage` 0x4edd40 ([0x690ad8] = 0, [0x690adc] = the owned car).

Each owned car races `--races` times in a row (each race starts from what the last one left);
`--rounds` owned cars are built per catalogue record. Cars without a
"Body" part are skipped (0x4edd40 writes through NULL).

    PYTHON scripts/research/replay-career-race-wear.py --game-dir local/game --data synthetic \
        --out iterations/012-campaign-fidelity/crates/nfs-game/tests/fixtures/career-race-wear-synthetic.tsv
    PYTHON scripts/research/replay-career-race-wear.py --game-dir local/game --data local/game \
        --rounds 2 --out local/fixtures/career-race-wear-car.tsv

Synthetic tables: career_harness generators, every part record given a zone mask (`+0x48`) and
a toughness `+0x60` (f32) so the wear terms are not empty, and no geometry triples (`+0x8c` = 0).

Format: `car` / `part` table lines, then rows (f32 as 8 hex digits of the bits, lists `,`):
record, race (0/1), installed (`id:wear` joined by `/`, the owned list before the race), zones
(10, the owned words before), hit (10, the race car's zones at the end), part_index (20),
part_damage (20), damage_zones (10), init_zones (10, `car+0x4e4` after step 4), init_wear (20
slot `+0x164`), end_wear (20), mirror (20, `car+0xc48`), end_zones (10, `car+0xc98`), block_ids
(20, block `+0x124`), after (`id:wear` list of the owned car after 0x4edd40), after_zones (10).
"""
import argparse
import importlib.util
import random
import struct
import sys
from pathlib import Path

from unicorn.x86_const import UC_X86_REG_EBP, UC_X86_REG_EIP, UC_X86_REG_ESP, UC_X86_REG_FPCW

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from career_harness import (CAR_RECORD, PART_RECORD, CareerMachine, records,  # noqa: E402
                            synthetic_catalogue, synthetic_parts)
from vehicle_harness import STACK_TOP, f32, load_module  # noqa: E402


def _module(name, file):
    spec = importlib.util.spec_from_file_location(name, HERE / file)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


rcp = _module('replay_career_parts', 'replay-career-parts.py')
rrc = _module('replay_race_car_config', 'replay-race-car-config.py')

WRITE_CONFIG, LOAD_PARTS, PART_WEAR = 0x4eeda0, 0x49c4c0, 0x493cf0
RACE_INIT, RACE_INIT_END, FINAL_RESULTS, LOAD_ZONE_DAMAGE = 0x41083a, 0x410890, 0x416ac0, 0x4edd40
RES0 = 0x65808c
CAR_SIZE, RES_SIZE = 0x1254, 0x580
G_HUMANS, G_HUMAN_N, G_AI_N, G_AI_LIST_N, G_MODE, G_LAPS, G_FINISH_N = (
    0x5e8c00, 0x5e8bfc, 0x65807c, 0x5e8bf8, 0x6573ec, 0x6573f0, 0x5e8ae8)
BLOCK, G_PLAYER, G_CAR = 0x5e75a0, 0x690ad8, 0x690adc
MASKS = [(), (1,), (5,), (0, 1, 2), (4, 5, 6), (0, 2, 4, 6), (3, 7), (0, 1, 2, 4, 5, 6),
         tuple(range(8)), (0, 1, 2, 6), (3, 4, 5, 6, 7)]


def bits(m, addr, n):
    return ','.join(f'{m.get_u32(addr + 4 * k):08x}' for k in range(n))


def bits_of(values):
    return ','.join(f'{struct.unpack("<I", struct.pack("<f", v))[0]:08x}' for v in values)


def synthetic_tables(seed):
    rng = random.Random(seed)
    parts = []
    for p in synthetic_parts():
        r = bytearray(p)
        r[0x48:0x52] = bytes(10)
        for z in rng.choice(MASKS):
            r[0x48 + z] = rng.choice((1, 1, 1, 0x80, 0xff))
        struct.pack_into('<f', r, 0x60, rng.choice((65.0, 70.0, 82.0, 85.0, 90.0, 100.0, 100.0, -65.0)))
        struct.pack_into('<f', r, 0x164, 0.0)
        struct.pack_into('<h', r, 0x8c, 0)       # no geometry triples (the noise would index past res)
        parts.append(bytes(r))
    return synthetic_catalogue(parts), parts


class Chain(rcp.Parts):
    def __init__(self, m, cars, parts):
        super().__init__(m, cars, parts)
        self.out = []
        # FE_WriteCarConfig stubs and accessors as replay-race-car-config.py (its Recorder
        # would load the tables a second time).
        self.keys = {}
        self.name = m.data_block(b'Player\0')
        m.put_u32(rrc.CHEATS, 0)
        m.casts[rrc.S_GAMETYPE] = m.fake_object({0x28: (lambda _m: 4, 0)})
        m.casts[rrc.S_TRANSMISSION] = m.fake_object({0x28: (lambda _m: 1, 0)})
        for k, va in enumerate(rrc.S_CAMERAS):
            m.casts[va] = m.fake_object({0x28: (lambda _m, v=k + 1: v, 0)})
        m.stubs[0x5a17c9] = lambda _m: 0          # _rand
        m.stubs[0x5024e0] = lambda _m: 0          # player colour index
        mission = m.data_block(bytes(0x40))
        m.stubs[0x51ae80] = lambda _m: mission
        m.stubs[rrc.W_INT] = lambda mm: self._log(mm.arg(0), [mm.arg(3)])
        m.stubs[rrc.W_STR] = lambda mm: self._log(mm.arg(0), mm.cstr(mm.arg(3), 0x80))
        m.stubs[rrc.W_VAR] = lambda mm: self._log(mm.arg(0), [mm.arg(4 + k) for k in range(mm.arg(3))])
        m.stubs[rrc.W_ARR] = lambda mm: self._log(
            mm.arg(0), [mm.get_u32(mm.arg(4) + 4 * k) for k in range(mm.arg(3))])

    def _log(self, key, values):
        self.keys[key] = values
        return 0

    def body(self, car):
        return any(self.m.i16(q + 0x26) == 10 and self.m.cstr(q + 0x28, 8) == 'Body'
                   for q in self.installed(car))

    def inst_str(self, car):
        return '/'.join(f'{self.m.i16(q)}:{self.m.get_u32(q + 0x164):08x}' for q in self.installed(car)) or '-'

    def race(self, k, car, race, hit_rng):
        m = self.m
        obj = self.owned[car]
        before, zones0 = self.inst_str(car), bits(m, obj + 0x6a8, 10)
        # 2. FE_WriteCarConfig, game type 4, player.
        self.keys = {}
        m.call_thiscall(WRITE_CONFIG, obj, 0x1234, 0x2000, 1, self.name, 4, 0, 0, 0, budget=20_000_000)
        keys = self.keys
        ids = [v - (1 << 32) if v & 0x80000000 else v for v in keys[rrc.KEY_PARTINDEX]]
        dmg, zk = keys[rrc.KEY_PARTDAMAGE], keys[rrc.KEY_ZONES]
        # 3. The race car (0x411130) and its parts (0x49c4c0).
        rc = m.alloc(CAR_SIZE)
        m.put_i32(rc + 0xbf8, *([-1] * 20))
        for i in range(20):
            m.put_u32(rc + 0x768 + 4 * i, m.alloc(PART_RECORD))
        m.put_bytes(RES0, bytes(RES_SIZE))
        m.put_u32(rc + 0x558, RES0)
        m.put_i32(RES0 + 0x28, *ids)
        for i, v in enumerate(dmg):
            m.put_u32(RES0 + 0x78 + 4 * i, v)
        for i, v in enumerate(zk):
            m.put_u32(RES0 + 0xc8 + 4 * i, v)
        m.call(LOAD_PARTS, rc, budget=20_000_000)
        slots = [m.get_u32(rc + 0x768 + 4 * i) for i in range(20)]
        # 4. Car_RaceInit part / zone slice.
        sp = STACK_TOP - 0x1000
        m.uc.reg_write(UC_X86_REG_ESP, sp)
        m.uc.reg_write(UC_X86_REG_EBP, rc)
        m.uc.reg_write(UC_X86_REG_FPCW, m.fpcw)
        m.uc.emu_start(RACE_INIT, RACE_INIT_END, count=1_000_000)
        if m.uc.reg_read(UC_X86_REG_EIP) != RACE_INIT_END:
            raise RuntimeError('race init slice did not reach its end')
        init_zones = bits(m, rc + 0x4e4, 10)
        init_wear = ','.join(f'{m.get_u32(s + 0x164):08x}' for s in slots)
        # 5. The race: zones only rise.
        z = m.get(rc + 0x4e4, 10)
        hit = [f32(max(v, hit_rng.choice((v, v, 0.0, 4.0, 18.5, 40.0, 100.0, hit_rng.uniform(0, 100)))))
               for v in z]
        m.put(rc + 0x4e4, *hit)
        # 6. Race_FinalResults, human branch.
        for va, v in ((G_HUMAN_N, 1), (G_AI_N, 0), (G_AI_LIST_N, 0), (G_MODE, 0), (G_LAPS, 0), (G_FINISH_N, 0)):
            m.put_u32(va, v)
        m.put_u32(G_HUMANS, rc)
        m.call(FINAL_RESULTS, 0, budget=20_000_000)
        end_wear = ','.join(f'{m.get_u32(s + 0x164):08x}' for s in slots)
        mirror, end_zones = bits(m, rc + 0xc48, 20), bits(m, rc + 0xc98, 10)
        # 7. Result block (0x4b68f0 copy), 8. Record_LoadZoneDamage.
        m.put_bytes(BLOCK, m.get_bytes(rc + 0xad4, 600))
        block_ids = ','.join(str(v) for v in m.get_i32(BLOCK + 0x124, 20))
        m.put_u32(G_PLAYER, 0)
        m.put_u32(G_CAR, obj)
        m.call(LOAD_ZONE_DAMAGE, budget=20_000_000)
        self.out.append('\t'.join([
            str(k), str(race), before, zones0, bits_of(hit),
            ','.join(str(v) for v in ids), ','.join(f'{v:08x}' for v in dmg), ','.join(f'{v:08x}' for v in zk),
            init_zones, init_wear, end_wear, mirror, end_zones, block_ids,
            self.inst_str(car), bits(m, obj + 0x6a8, 10)]))


def play(p, seed, rounds, races):
    rng = random.Random(seed)
    m = p.m
    for k in [k for _ in range(rounds) for k in range(len(p.cars))]:
        p.new_car(k)
        car = len(p.owned) - 1
        if not p.body(car):
            continue
        first = struct.unpack_from('<h', p.cars[k], 0x1f8)[0]
        year = max(1950, min(2000, first + rng.choice((0, 1, 4))))
        p.year(year)
        # Save-like car: a few market upgrades bought and installed by the original code.
        out = m.vector([])
        m.call(rcp.MARKET, out, p.owned[car], year, budget=20_000_000)
        market = m.vector_items(out)
        for q in rng.sample(market, min(len(market), rng.choice((0, 1, 2, 4, 8)))):
            m.call(rcp.BUY, q, year, rcp.ADD_CASH, budget=20_000_000)
            spares = p.items(rcp.SPARES)
            m.call(rcp.INSTALL, spares[-1], p.owned[car], budget=20_000_000)
        if not p.body(car):
            continue
        for q in p.installed(car):
            m.put(q + 0x164, f32(rng.choice((0.0, 0.0, 3.5, 12.5, 40.0, 99.0, 100.0, rng.uniform(0, 100)))))
        m.put(p.owned[car] + 0x6a8, *[f32(rng.choice((0.0, 0.0, 6.25, 30.0, rng.uniform(0, 100))))
                                      for _ in range(10)])
        for race in range(races):
            p.race(k, car, race, rng)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('--game-dir', type=Path)
    ap.add_argument('--data', required=True, help="'synthetic' or a game dir with FEData/Data")
    ap.add_argument('--seed', type=int, default=24)
    ap.add_argument('--rounds', type=int, default=6, help='owned cars built per catalogue record')
    ap.add_argument('--races', type=int, default=3, help='races in a row per owned car')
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
    p = Chain(m, cars, parts)
    play(p, a.seed, a.rounds, a.races)
    lines = ['# replay-career-race-wear.py: 0x4ee3b0, 0x5183c0, 0x518510, 0x4eeda0 (type 4), 0x49c4c0,',
             '# 0x41083a..0x410890, 0x416ac0, 0x4edd40 of nfs5.exe in Unicorn (x87 CW 0x27f).',
             f'# data: {"synthetic (no game data)" if a.data == "synthetic" else "nfs5.car + nfs5.prt of the user"}']
    lines += [f'car\t{k}\t{c.hex()}' for k, c in enumerate(cars)]
    lines += [f'part\t{k}\t{q.hex()}' for k, q in enumerate(parts)]
    lines.append('\t'.join(['record', 'race', 'installed', 'zones', 'hit', 'part_index', 'part_damage',
                            'damage_zones', 'init_zones', 'init_wear', 'end_wear', 'mirror', 'end_zones',
                            'block_ids', 'after', 'after_zones']))
    lines += p.out
    a.out.parent.mkdir(parents=True, exist_ok=True)
    a.out.write_text('\n'.join(lines) + '\n', encoding='utf-8')
    print(f'{len(p.out)} rows -> {a.out}')


if __name__ == '__main__':
    main()
