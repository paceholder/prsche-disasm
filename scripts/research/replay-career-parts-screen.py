"""Record the parts market screen (parts.lay) logic of nfs5.exe in Unicorn.

Runs the original code unchanged (career_harness.CareerMachine) on accessor objects built in
emulator memory with their real vtables:

- `FEPartsAllPartsAccessor` (vtable 0x5ba270, 0xbc bytes): the fields its constructor 0x515160
  sets are written directly (base list 0x4bc1f0: count +0x14 = 0, selection +0x18 = 0,
  +0x1c = 1, deselected +0x1d = 1; +0x24 the `OwnedCars.Car` accessor, +0x28 the basket,
  +0x2c / +0x2d collapsed, +0x30 market car 0, +0x38 empty market vector, +0x3c 0, +0xb8 the
  career year at construction). The constructor itself is not run (it loads WeeIcons.fsh).
  The `OwnedCars.Car` accessor is a fake object whose slot +0x8c returns the chosen owned car
  (or 0).
- `FEPartsShoppingBasket` (vtable 0x5ba2e0, 0x28 bytes; +0x24 an empty vector of entries, as
  its constructor 0x515df0 leaves it).
- the parts screen callback list (`ID_BUYPARTSCBL`, vtable 0x5ba694) only as a block with
  +0x284 = AllParts and +0x288 = basket, enough for the callbacks BUY 0x519550, SELL 0x5195a0,
  CLEAR 0x519600, REMOVE 0x519610, PURCHASE 0x519650 and the update 0x519410 (base update
  0x50cc30 stubbed; `0x50d880(name, enabled, ...)` stubbed to record the button states).

Recorded through these objects: Refresh 0x5153a0 (slot +8, Parts_BuildMarket 0x517d10,
Parts_ListSpares 0x518b80, SetCount 0x4bc310), Select 0x515440 (slot +0x2c, base 0x4bc240),
row model 0x5152e0, RowHeight 0x515b80 (slot +0x68), selected part 0x515580, collapse 0x515ca0;
basket Add 0x5160e0 (exchange sort with Part_Less 0x49c350), Remove 0x516290, Clear 0x5162f0,
Refresh 0x515f30, row height 0x516080, TOTAL 0x516500 (slot +0x18), Purchase 0x516350
(Parts_BuySpare 0x5183c0, Parts_SellSpare 0x5182c0, Player_AddCash 0x5012e0). The refusal
popup of Purchase is stubbed: string lookup 0x4e06d0 (records the id), popup constructor
0x5135b0 (thiscall, 8 bytes) returning a fake object whose slot +0x34 records the refusal.

The screen entry `enter` follows the part of the CBL constructor 0x5192c0 that touches the
parts state: the real 0x515ca0 on AllParts, then, when the current car differs from
[0x69a128], the real Clear 0x5162f0 and [0x69a128] = car (the comparison is done here).

Owned cars are built by the original 0x4ee3b0 (as replay-career-parts.py); spares are seeded
with the real Parts_BuySpare. After every op the recorder runs a front-end frame: AllParts
Refresh, basket Refresh, CBL update 0x519410 (the game refreshes and updates the screen every
frame; the callbacks are only invoked when their button is enabled, as the UI does).

    PYTHON scripts/research/replay-career-parts-screen.py --game-dir local/game --data synthetic \
        --out iterations/012-campaign-fidelity/crates/nfs-game/tests/fixtures/career-parts-screen-synthetic.tsv
    PYTHON scripts/research/replay-career-parts-screen.py --game-dir local/game --data local/game \
        --out local/fixtures/career-parts-screen-car.tsv

Format: `car`, `part` table lines as replay-career-parts.py, then op rows (after the frame):
step, op, args, ret, rows (per row of the count via 0x5152e0: h<header>, m<parts-table index>,
s<spares index>, ? when the model leaves the row unset), heights ('.' = 14, '+' = 27 per row,
'?' not asked), sel (`has:index`), selpart (0x515580: `M<k>:1` / `S<k>:0` / '-'), basket
(`M<k>+` buy, `S<k>-` sell, in order; '-' empty), bsel (`has:index:count`), bheights,
total (TOTAL at the career year), cash, spares (FNV-1a 64 of `id:condition` joined by '/'),
buttons (PARTSDESC BUY SELL CLEAR REMOVE PURCHASE PARTDESCRIP as 0/1), cache (market car index
or '-', +0xb8 year, +0x3c count, list count +0x14).
"""
import argparse
import random
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from career_harness import (CAR_RECORD, OWNED_CAR, PART_RECORD, CareerMachine, fnv64,  # noqa: E402
                            records, synthetic_catalogue, synthetic_parts)
from vehicle_harness import load_module  # noqa: E402

G = {'year': 0x5db764, 'cash': 0x691d90, 'parts_n': 0x628f80, 'parts': 0x628f84}
SPARES, SPARE_LIST, REGISTRY, BASKET_CAR, FE_ROOT = 0x69a0ec, 0x69a0e8, 0x69188c, 0x69a128, 0x628c70
CONSTRUCT, ADD_CASH, BUY_SPARE = 0x4ee3b0, 0x5012e0, 0x5183c0
VT_ALLPARTS, VT_BASKET = 0x5ba270, 0x5ba2e0
MODEL, SELPART, COLLAPSE = 0x5152e0, 0x515580, 0x515ca0
ADD, REMOVE, CLEAR, BASKET_ROW_H = 0x5160e0, 0x516290, 0x5162f0, 0x516080
CB_BUY, CB_SELL, CB_CLEAR, CB_REMOVE, CB_PURCHASE, CB_UPDATE = 0x519550, 0x5195a0, 0x519600, 0x519610, 0x519650, 0x519410
TOTAL_KEY = 0x5dce04       # "TOTAL"
BUTTONS = ['ID_PARTSDESC', 'ID_BUYPARTBUTTON', 'ID_SELLPARTBUTTON', 'ID_CLEARLIST', 'ID_REMOVEFROMLIST',
           'ID_PURCHASEPART', 'ID_PARTDESCRIPBUTTON']
SENTINEL = 0x7eadbeef
B = 20_000_000


class Screen:
    def __init__(self, m, cars, parts, year):
        self.m = m
        self.cars, self.parts = cars, parts
        m.put_u32(G['parts_n'], len(parts))
        self.part_base = m.data_block(b''.join(parts))
        self.car_base = m.data_block(b''.join(cars))
        m.global_vector(SPARES, [])
        m.global_vector(SPARE_LIST, [])
        m.global_vector(REGISTRY, [])
        m.put_u32(G['parts'], self.part_base)
        m.put_u32(G['cash'], 5_000_000)
        m.put_u32(G['year'], year)
        m.put_u32(BASKET_CAR, 0)
        m.put_u32(FE_ROOT, 0)          # no FE root: 0x4b7f70 in the base select returns false
        self.owned = []
        self.car = 0                   # what OwnedCars.Car slot +0x8c returns
        self.rows = []
        self.step = 0
        self.out = m.alloc(0x40)
        # stubs
        self.buttons = {}
        self.refusals = []
        m.stubs[0x50cc30] = lambda _m: 0
        m.pops[0x50d880] = 0xc

        def button(mm):
            name = mm.cstr(mm.arg(0), 40)
            self.buttons[name] = mm.arg(1) & 0xff
            return 0
        m.stubs[0x50d880] = button

        def string(mm):
            self.refusals.append(mm.arg(0))
            return 0x5dce04         # any readable string
        m.stubs[0x4e06d0] = string
        popup = m.fake_object({0x34: (lambda _m: self.refusals.append('shown') or 0, 0)})
        m.stubs[0x5135b0] = lambda _m: popup
        m.pops[0x5135b0] = 8
        accessor = m.fake_object({0x8c: (lambda _m: self.car, 0)})
        # FEPartsShoppingBasket
        self.basket = b = m.alloc(0x28)
        m.put_u32(b, VT_BASKET)
        self.base_list(b)
        hdr = m.alloc(12)
        m.put_u32(b + 0x24, hdr)
        # FEPartsAllPartsAccessor
        self.all = a = m.alloc(0xbc)
        m.put_u32(a, VT_ALLPARTS)
        self.base_list(a)
        m.put_u32(a + 0x24, accessor)
        m.put_u32(a + 0x28, b)
        m.put_u32(a + 0x38, m.vector([]))
        m.put_u32(a + 0xb8, year)
        # CBL block
        self.cbl = c = m.alloc(0x2a4)
        m.put_u32(c + 0x284, a)
        m.put_u32(c + 0x288, b)

    def base_list(self, o):
        m = self.m
        m.put_u32(o + 0x10, 0)
        m.put_u32(o + 0x14, 0)
        m.put_u32(o + 0x18, 0)
        m.put_bytes(o + 0x1c, b'\x01\x01')
        m.put_u32(o + 0x20, 0)

    # -- helpers -------------------------------------------------------------
    def vcall(self, obj, slot, *args):
        return self.m.call(self.m.get_u32(self.m.get_u32(obj) + slot), *args, regs={'ecx': obj}, budget=B)

    def items(self, va):
        return self.m.vector_items(self.m.get_u32(va))

    def part_str(self, p):
        return f'{self.m.i16(p)}:{self.m.get(p + 0x164)[0]!r}'

    def spares(self):
        return '/'.join(self.part_str(p) for p in self.items(SPARES)) or '-'

    def ref(self, p):
        if self.part_base <= p < self.part_base + PART_RECORD * len(self.parts):
            assert (p - self.part_base) % PART_RECORD == 0
            return f'M{(p - self.part_base) // PART_RECORD}'
        sp = self.items(SPARES)
        return f'S{sp.index(p)}' if p in sp else 'X'

    def model(self, r):
        m, o = self.m, self.out
        m.put_u32(o, SENTINEL)
        m.put_u32(o + 4, SENTINEL)
        m.call(MODEL, r, o, o + 4, o + 8, o + 12, regs={'ecx': self.all}, budget=B)
        t, i = m.get_u32(o), m.get_u32(o + 4)
        if t == SENTINEL:
            return None
        if t == 0:
            return f'h{i}'
        if t == 1:
            return self.ref(m.vector_items(m.get_u32(self.all + 0x38))[i])
        assert t == 2
        return self.ref(self.items(SPARE_LIST)[i])

    def has_sel(self, o):
        return 0 if self.m.get_bytes(o + 0x1d, 1)[0] else 1

    def frame(self):
        self.vcall(self.all, 0x08)
        self.vcall(self.basket, 0x08)
        self.buttons = {}
        self.m.call(CB_UPDATE, regs={'ecx': self.cbl}, budget=B)
        assert list(self.buttons) == BUTTONS, self.buttons

    def heights(self, rows, fn):
        out = ''
        for r, row in enumerate(rows):
            if row is None:
                out += '?'
                continue
            h = fn(r)
            assert h in (14, 27), h
            out += '.' if h == 14 else '+'
        return out

    def record(self, op, args, ret='-'):
        self.frame()
        m = self.m
        count = m.get_i32(self.all + 0x14)[0]
        rows = [self.model(r) for r in range(count)]
        heights = self.heights(rows, lambda r: self.vcall(self.all, 0x68, r))
        o = self.out
        p = m.call(SELPART, o + 0x10, o + 0x14, regs={'ecx': self.all}, budget=B)
        selpart = f'{self.ref(p)}:{m.get_bytes(o + 0x10, 1)[0]}' if p else '-'
        entries = m.vector_items(m.get_u32(self.basket + 0x24))
        basket = [f'{self.ref(m.get_u32(e))}{"+" if m.get_bytes(e + 4, 1)[0] else "-"}' for e in entries]
        assert all(m.get_u32(e + 8) == 0 for e in entries)
        bheights = self.heights(entries, lambda r: m.call(BASKET_ROW_H, r, regs={'ecx': self.basket}, budget=B))
        total = struct.unpack('<i', struct.pack('<I', self.vcall(self.basket, 0x18, TOTAL_KEY)))[0]
        car30 = m.get_u32(self.all + 0x30)
        cache = (f'{self.owned.index(car30) if car30 else "-"}:{m.get_i32(self.all + 0xb8)[0]}:'
                 f'{m.get_i32(self.all + 0x3c)[0]}:{count}')
        self.rows.append([
            self.step, op, ','.join(str(x) for x in args) or '-', ret,
            ','.join(r or '?' for r in rows) or '-', heights or '-',
            f'{self.has_sel(self.all)}:{m.get_i32(self.all + 0x18)[0]}', selpart,
            ','.join(basket) or '-',
            f'{self.has_sel(self.basket)}:{m.get_i32(self.basket + 0x18)[0]}:{m.get_i32(self.basket + 0x14)[0]}',
            bheights or '-', total, m.get_i32(G['cash'])[0], f'{fnv64(self.spares().encode()):016x}',
            ''.join(str(self.buttons[b]) for b in BUTTONS), cache])
        self.step += 1

    # -- ops -------------------------------------------------------------------
    def new_car(self, k):
        m = self.m
        obj = m.alloc(OWNED_CAR)
        m.call(CONSTRUCT, self.car_base + CAR_RECORD * k, 1, 2, 3, 4, 5, 6, regs={'ecx': obj}, budget=B)
        self.owned.append(obj)
        self.record('newcar', [k])

    def stock(self, k):
        self.m.call(BUY_SPARE, self.part_base + PART_RECORD * k, self.m.get_i32(G['year'])[0], ADD_CASH, budget=B)
        self.record('stock', [k])

    def year(self, y):
        self.m.put_u32(G['year'], y)
        self.record('year', [y])

    def cash(self, v):
        self.m.put_u32(G['cash'], v)
        self.record('cash', [v])

    def set_car(self, i):
        self.car = self.owned[i] if i >= 0 else 0
        self.record('car', [i])

    def enter(self):
        m = self.m
        m.call(COLLAPSE, regs={'ecx': self.all}, budget=B)
        if self.car != m.get_u32(BASKET_CAR):
            m.call(CLEAR, regs={'ecx': self.basket}, budget=B)
            m.put_u32(BASKET_CAR, self.car)
        self.record('enter', [])

    def select(self, r):
        self.vcall(self.all, 0x2c, r)
        self.record('select', [r])

    def bselect(self, r):
        self.vcall(self.basket, 0x2c, r)
        self.record('bselect', [r])

    def callback(self, op, va):
        self.m.call(va, regs={'ecx': self.cbl}, budget=B)
        self.record(op, [])

    def purchase(self):
        self.refusals = []
        self.m.call(CB_PURCHASE, regs={'ecx': self.cbl}, budget=B)
        assert self.refusals in ([], [810, 'shown']), self.refusals
        self.record('purchase', [], f'refused:{self.refusals[0]}' if self.refusals else 'ok')


YEARS = (1950, 1956, 1965, 1970, 1975, 1982, 1989, 1993, 1997, 2000, 2000, 2000)


def play(s, seed, ops):
    rng = random.Random(seed)
    nparts = len(s.parts)
    order = list(range(len(s.cars)))
    rng.shuffle(order)
    s.year(1989)
    s.enter()
    for k in order[:3]:
        s.new_car(k)
    for _ in range(4):
        s.stock(rng.randrange(nparts))
    s.set_car(0)
    s.enter()
    for _ in range(ops):
        r = rng.random()
        count = s.m.get_i32(s.all + 0x14)[0]
        rows = [s.model(k) for k in range(count)]
        hdr = [k for k in range(count) if rows[k] in ('h0', 'h1')]
        market = [k for k in range(count) if rows[k][0] == 'M']
        spare = [k for k in range(count) if rows[k][0] == 'S']
        b = s.buttons
        if r < 0.015 and len(s.owned) < 6:
            s.new_car(order[len(s.owned)])
        elif r < 0.05:
            s.stock(rng.randrange(nparts))
        elif r < 0.08:
            s.year(rng.choice(YEARS))
        elif r < 0.10:
            s.set_car(rng.randrange(-1, len(s.owned)))
        elif r < 0.12:
            s.enter()
        elif r < 0.16:
            s.cash(rng.choice((0, 300, 2000, 20000, 100000, 5_000_000)))
        elif r < 0.24:
            # a header, or past the count (row 0)
            s.select(rng.choice(hdr) if rng.random() < 0.9 else count + rng.randint(1, 3))
        elif r < 0.30:
            s.select(rng.randrange(count))
        elif r < 0.50:
            if b['ID_BUYPARTBUTTON']:
                s.callback('buy', CB_BUY)
            else:
                s.select(rng.choice(market or hdr))
        elif r < 0.64:
            if b['ID_SELLPARTBUTTON']:
                s.callback('sell', CB_SELL)
            else:
                s.select(rng.choice(spare or hdr))
        elif r < 0.71:
            bc = s.m.get_i32(s.basket + 0x14)[0]
            s.bselect(rng.randrange(bc + 2))
        elif r < 0.75:
            if b['ID_REMOVEFROMLIST'] or rng.random() < 0.2:
                s.callback('remove', CB_REMOVE)
            else:
                s.bselect(rng.randrange(s.m.get_i32(s.basket + 0x14)[0] + 1))
        elif r < 0.76:
            s.callback('clear', CB_CLEAR)
        elif r < 0.80:
            nb = s.m.get_i32(s.basket + 0x14)[0]
            if nb >= 3 or rng.random() < 0.1:
                s.purchase()
            else:
                s.select(rng.choice(market + spare or hdr))
        else:
            s.select(rng.choice(market + spare or hdr))

def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('--game-dir', type=Path)
    ap.add_argument('--data', required=True, help="'synthetic' or a game dir with FEData/Data")
    ap.add_argument('--seed', type=int, default=7)
    ap.add_argument('--ops', type=int, default=900)
    ap.add_argument('--out', type=Path, required=True)
    a = ap.parse_args()
    module, data = load_module('nfs5.exe', a.game_dir)
    m = CareerMachine(module, data)
    if a.data == 'synthetic':
        parts = synthetic_parts()
        cars = synthetic_catalogue(parts, n=12)
    else:
        d = Path(a.data) / 'FEData/Data'
        parts = records((d / 'nfs5.prt').read_bytes(), PART_RECORD)
        cars = records((d / 'nfs5.car').read_bytes(), CAR_RECORD)
    s = Screen(m, cars, parts, 1950)
    play(s, a.seed, a.ops)
    lines = ['# replay-career-parts-screen.py: the parts market screen (parts.lay) accessors and callbacks',
             '# of nfs5.exe run in Unicorn (FEPartsAllPartsAccessor, FEPartsShoppingBasket, BUYPARTS CBL).',
             f'# data: {"synthetic (no game data)" if a.data == "synthetic" else "nfs5.car + nfs5.prt of the user"}']
    lines += [f'car\t{k}\t{c.hex()}' for k, c in enumerate(cars)]
    lines += [f'part\t{k}\t{q.hex()}' for k, q in enumerate(parts)]
    lines.append('\t'.join(['step', 'op', 'args', 'ret', 'rows', 'heights', 'sel', 'selpart', 'basket', 'bsel',
                            'bheights', 'total', 'cash', 'spares', 'buttons', 'cache']))
    lines += ['\t'.join(str(v) for v in r) for r in s.rows]
    a.out.parent.mkdir(parents=True, exist_ok=True)
    a.out.write_text('\n'.join(lines) + '\n', encoding='utf-8')
    print(f'{len(s.rows)} ops -> {a.out}')


if __name__ == '__main__':
    main()
