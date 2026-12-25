"""Record the career car setup screen (carsetup.lay) of nfs5.exe: parts list and tuning.

Runs the original code unchanged in Unicorn (career_harness.CareerMachine):

Parts (`Parts.InstallList`, FEPartsCarSetupInventoryAccessor, vtable 0x5ba350):
- the list object is built as its constructor 0x5165b0 leaves it (vtable 0x5ba350, no
  selection, `+0x1c` allow-none 1, `+0x24` a fake `OwnedCars.Car` accessor whose slot +0x8c
  returns the car, `+0x28` an empty vector of 8-byte {part*, installed} entries);
- refresh 0x5166e0 (deselect +0x40, the installed parts `+0x758` without the kind-10 "Body",
  the fitting spares 0x517f70, exchange sort by `Part_Less` 0x49c350, set count +0x60);
- select 0x4bc240 (slot +0x2c), deselect 0x4bc610 (+0x40), GetSelected 0x516bd0 (+0x6c), row
  height 0x516af0 (+0x68, category string 0x518d60), total height 0x516ac0 (+0x64);
- the INSTALLPART 0x4f1c90 / UNINSTALLPART 0x4f1c40 callbacks on a CBL-shaped object (`+0x284`
  car, `+0x288` the list): GetSelected, `Part_Install` 0x518510 / `Part_Uninstall` 0x518740,
  refresh;
- owned cars from `OwnedCar_Construct` 0x4ee3b0, spares bought with 0x5183c0 (cash through the
  `Player_AddCash` 0x5012e0 callback);
- the required-parts check 0x4f0220 (allocation 0x59f020 stubbed as the heap; strings
  0x4e06d0(id) stubbed to "<id>"; the dialog 0x5135b0 stubbed with a fake object whose slot
  +0x34 does nothing): return value and the message buffer 0x690ae0.

Tuning:
- `FEdaCarSetup` 0x4f29a0 builds the 17 `FEFloatAccessor`s (ctor 0x4b9a40, vtable 0x5b4f44);
- every index of every accessor through select (+0x2c), then get 0x4b9c40 (st0 as a double),
  text 0x4b9ab0 (+0x30, `sprintf` 0x5a0fbf run), and `0x4a5400` (16.16) of the float the CBL
  stores; out-of-range selects; set 0x4b9c10, step 0x4bc640 (+0x4c);
- on owned cars: defaults 0x4ef500, load 0x4ef4c0, save 0x4ef4e0, the CBL copies 0x4f1080
  (accessors <- car+0x6d0) and 0x4f14b0 (car+0x6d0 <- accessors) with the `FEAccessor_Find`
  stub returning the 17 objects by name;
- `FE_WriteCarConfig` 0x4eeda0 (game type 4 or 0, player 0) with the int-key writer 0x4edc00
  run (it appends {key, player, value} to the stream); the other writers 0x4edb90 / 0x4edc30 /
  0x4edc80 are stubbed (log only), `_rand` 0, 0x5024e0 0, 0x51ae80 a zeroed block, the
  accessors `Game.GameType`, `Car.Transmission`, `Camera_1..4` 0, 1, 1..4. Each stream entry
  with key >= 0x21e is then applied by `Fe_ApplyRecord` 0x4b4b80 (key table built by
  0x4b0ff0) to player 0's race resource 0x65808c, pre-filled with 0x7f7f7f7f at
  res+0xf0..+0x147. Dumped: the 17 tuning keys in accessor order and the 22 res words.
  The stream consumer loop (0x4b4dfe and others, which call 0x4b4b80 per entry) is not run.

    PYTHON scripts/research/replay-career-car-setup.py --game-dir local/game --data synthetic \
        --out iterations/012-campaign-fidelity/crates/nfs-game/tests/fixtures/career-car-setup-synthetic.tsv
    PYTHON scripts/research/replay-career-car-setup.py --game-dir local/game --data local/game \
        --out local/fixtures/career-car-setup-car.tsv

Format: `car`, `part` table lines, then rows `step op args ret state`: `state` is the
FNV-1a 64 of "<spares ids>|<car installed ids>|<car +0x6d0..+0x757 words hex>" of the op's
car ('-' when the op has no car). List entries are `I<i>` (installed index of the car) or
`S<k>` (index in the spares `[0x69a0ec]`) with `:<installed flag>`.
"""
import argparse
import math
import random
import struct
import sys
from pathlib import Path

from unicorn.x86_const import UC_X86_REG_ECX, UC_X86_REG_FP0, UC_X86_REG_FPSW

sys.path.insert(0, str(Path(__file__).resolve().parent))
from career_harness import (CAR_RECORD, OWNED_CAR, PART_RECORD, CareerMachine, fnv64,  # noqa: E402
                            records, synthetic_catalogue, synthetic_parts)
from vehicle_harness import load_module  # noqa: E402

G_YEAR, G_CASH, G_PARTS_N, G_PARTS = 0x5db764, 0x691d90, 0x628f80, 0x628f84
SPARES, SPARE_LIST, REGISTRY, CHEATS = 0x69a0ec, 0x69a0e8, 0x69188c, 0x65b940
CONSTRUCT, ADD_CASH, BUY = 0x4ee3b0, 0x5012e0, 0x5183c0
LIST_VTBL, REFRESH, GET_SELECTED, ROW_H, TOTAL_H = 0x5ba350, 0x5166e0, 0x516bd0, 0x516af0, 0x516ac0
SELECT, DESELECT = 0x4bc240, 0x4bc610
INSTALLPART, UNINSTALLPART, REQUIRED = 0x4f1c90, 0x4f1c40, 0x4f0220
CARSETUP_DA, ACC_SET, ACC_GET, ACC_TEXT, ACC_STEP, FIXED = 0x4f29a0, 0x4b9c10, 0x4b9c40, 0x4b9ab0, 0x4bc640, 0x4a5400
DEFAULTS, LOAD, SAVE, TO_ACC, FROM_ACC = 0x4ef500, 0x4ef4c0, 0x4ef4e0, 0x4f1080, 0x4f14b0
WRITE_CONFIG, KEY_TABLE_INIT, APPLY_RECORD = 0x4eeda0, 0x4b0ff0, 0x4b4b80
W_STR, W_VAR, W_ARR = 0x4edb90, 0x4edc30, 0x4edc80
S_GAMETYPE, S_TRANSMISSION = 0x5cd698, 0x5da708
S_CAMERAS = (0x5d7ad8, 0x5d7acc, 0x5d7ac0, 0x5d7ab4)
MSG = 0x690ae0
RES0, RES_LO, RES_HI = 0x65808c, 0xf0, 0x148
# The 17 accessor names in FEdaCarSetup order (0x4f29a0 slots +4..+0x44).
NAMES = [0x5da844, 0x5da838, 0x5da82c, 0x5da820, 0x5da814, 0x5da808, 0x5da7fc, 0x5da7ec, 0x5da7dc,
         0x5da7d4, 0x5da7cc, 0x5da7c4, 0x5da7bc, 0x5da7b4, 0x5da7ac, 0x5da7a4, 0x5da79c]
TUNING_KEYS = [0x22f, 0x230, 0x231, 0x232, 0x234, 0x235, 0x236, 0x237, 0x238,
               0x22e, 0x228, 0x229, 0x22a, 0x22b, 0x22c, 0x22d, 0x227]


def st0(uc):
    """ST(0) as a float (Unicorn's FP0..7 are the physical registers)."""
    top = (uc.reg_read(UC_X86_REG_FPSW) >> 11) & 7
    mant, exp = uc.reg_read(UC_X86_REG_FP0 + top)
    sign = -1.0 if exp & 0x8000 else 1.0
    exp &= 0x7fff
    if exp == 0 and mant == 0:
        return sign * 0.0
    if exp == 0x7fff or mant & 0x7ff:
        raise RuntimeError('ST0 is not a double')
    return sign * math.ldexp(mant, exp - 16383 - 63)


def s32(v):
    return v - (1 << 32) if v & 0x80000000 else v


def f32bits(x):
    return struct.unpack('<I', struct.pack('<f', x))[0]


def bits_f32(b):
    return struct.unpack('<f', struct.pack('<I', b))[0]


class Rec:
    def __init__(self, m, cars, parts):
        self.m = m
        self.cars, self.parts = cars, parts
        m.put_u32(G_PARTS_N, len(parts))
        self.part_base = m.data_block(b''.join(parts))
        self.car_base = m.data_block(b''.join(cars))
        m.put_u32(G_PARTS, self.part_base)
        m.global_vector(SPARES, [])
        m.global_vector(SPARE_LIST, [])
        m.global_vector(REGISTRY, [])
        m.put_u32(G_CASH, 50_000_000)
        m.put_u32(G_YEAR, 2000)
        m.put_u32(CHEATS, 0)
        self.owned, self.lists, self.cbls = [], [], []
        self.rows = []
        self.step = 0
        # strings and the dialog of 0x4f0220
        self.strings = {}
        m.stubs[0x4e06d0] = lambda mm: self.string(mm.arg(0))
        m.stubs[0x59f020] = lambda mm: mm.alloc(mm.arg(0))
        # Small-block pool refill 0x59eeb0(class, 0) (FEAccessor name strings, 0x403470): one
        # zeroed node of (class + 1) * 8 bytes becomes the free-list head of the class.
        m.stubs[0x59eeb0] = lambda mm: mm.put_u32(mm.get_u32(0x5e4fe8) + 0x28 + 0xc + 4 * mm.arg(0),
                                                  mm.alloc(8 * mm.arg(0) + 16))
        dialog = m.fake_object({0x34: (lambda _m: 0, 0)})
        m.stubs[0x5135b0] = lambda _m: dialog
        m.pops[0x5135b0] = 8
        # FE_WriteCarConfig
        m.casts[S_GAMETYPE] = m.fake_object({0x28: (lambda _m: 0, 0)})
        m.casts[S_TRANSMISSION] = m.fake_object({0x28: (lambda _m: 1, 0)})
        for k, s in enumerate(S_CAMERAS):
            m.casts[s] = m.fake_object({0x28: (lambda _m, v=k + 1: v, 0)})
        m.stubs[0x5a17c9] = lambda _m: 0
        m.stubs[0x5024e0] = lambda _m: 0
        mission = m.data_block(bytes(0x40))
        m.stubs[0x51ae80] = lambda _m: mission
        for w in (W_STR, W_VAR, W_ARR):
            m.stubs[w] = lambda _m: 0
        self.driver = m.data_block(b'Player\0')
        self.stream = m.alloc(0x4000)
        self.stream_ptr = m.alloc(4)
        self.packet = m.alloc(16)
        m.call(KEY_TABLE_INIT, budget=2_000_000)
        m.call(0x5a0f5d)          # CRT start-up `_cfltcvt_init` (sprintf's %f conversion pointers)
        # FEAccessor base constructor 0x4b7b30(name, a, b, c) (thiscall, ret 0x10): the original
        # also inserts the accessor into the global name map [0x65b3a8]; replaced by the field
        # stores it makes (vtable 0x5b4bbc, +4 name string 0, +8 a, +0xc b, +0x10 c).
        def accessor_base(mm):
            this = mm.uc.reg_read(UC_X86_REG_ECX)
            mm.put_u32(this, 0x5b4bbc)
            mm.put_u32(this + 4, 0)
            for k in range(3):
                mm.put_u32(this + 8 + 4 * k, mm.arg(1 + k))
            return this
        m.stubs[0x4b7b30] = accessor_base
        m.pops[0x4b7b30] = 0x10
        # The 17 accessors.
        da = m.alloc(0x48)
        m.call(CARSETUP_DA, regs={'ecx': da}, budget=5_000_000)
        self.acc = [m.get_u32(da + 4 + 4 * k) for k in range(17)]
        for name, a in zip(NAMES, self.acc):
            m.casts[name] = a

    def string(self, sid):
        if sid not in self.strings:
            self.strings[sid] = self.m.data_block(f'<{s32(sid)}>'.encode() + b'\0')
        return self.strings[sid]

    # -- state ------------------------------------------------------------
    def items(self, va):
        return self.m.vector_items(self.m.get_u32(va))

    def installed(self, car):
        return self.m.vector_items(self.m.get_u32(self.owned[car] + 0x758))

    def ids(self, ptrs):
        return ','.join(str(self.m.i16(p)) for p in ptrs) or '-'

    def state(self, car):
        if car is None:
            return '-'
        obj = self.owned[car]
        tun = ''.join(f'{self.m.get_u32(obj + o):08x}' for o in range(0x6d0, 0x758, 4))
        s = f'{self.ids(self.items(SPARES))}|{self.ids(self.installed(car))}|{tun}'
        return f'{fnv64(s.encode()):016x}'

    def record(self, op, args, ret, car=None):
        self.rows.append([self.step, op, ','.join(str(a) for a in args) or '-', ret, self.state(car)])
        self.step += 1

    def slot(self, car, p):
        inst = self.installed(car)
        if p in inst:
            return f'I{inst.index(p)}'
        spares = self.items(SPARES)
        if p in spares:
            return f'S{spares.index(p)}'
        raise RuntimeError(f'part {p:#x} in neither list')

    # -- cars, spares -----------------------------------------------------------
    def new_car(self, k):
        m = self.m
        obj = m.alloc(OWNED_CAR)
        m.call(CONSTRUCT, self.car_base + CAR_RECORD * k, 1, 2, 3, 4, 5, 6, regs={'ecx': obj}, budget=20_000_000)
        self.owned.append(obj)
        car = len(self.owned) - 1
        lst = m.alloc(0x40)
        m.put_u32(lst, LIST_VTBL)
        m.uc.mem_write(lst + 0x1c, b'\x01\x01')
        m.put_u32(lst + 0x24, m.fake_object({0x8c: (lambda _m, o=obj: o, 0)}))
        m.put_u32(lst + 0x28, m.vector([]))
        self.lists.append(lst)
        cbl = m.alloc(0x300)
        m.put_u32(cbl + 0x284, obj)
        m.put_u32(cbl + 0x288, lst)
        self.cbls.append(cbl)
        self.record('newcar', [k], len(self.owned), car=car)

    def buy(self, k, year):
        self.m.call(BUY, self.part_base + PART_RECORD * k, year, ADD_CASH, budget=20_000_000)
        self.record('buy', [k, year], self.m.get_i32(G_CASH)[0])

    # -- the list ----------------------------------------------------------------
    def entries(self, car):
        m = self.m
        out = []
        for e in m.vector_items(m.get_u32(self.lists[car] + 0x28)):
            out.append(f'{self.slot(car, m.get_u32(e))}:{m.get_bytes(e + 4, 1)[0]}')
        return out

    def list_text(self, car):
        m = self.m
        lst = self.lists[car]
        ents = self.entries(car)
        heights = [s32(m.call(ROW_H, r, regs={'ecx': lst})) for r in range(len(ents))]
        total = s32(m.call(TOTAL_H, regs={'ecx': lst}))
        count = m.get_i32(lst + 0x14)[0]
        sel = -1 if m.get_bytes(lst + 0x1d, 1)[0] else m.get_i32(lst + 0x18)[0]
        return f'{"/".join(ents) or "-"};{",".join(map(str, heights)) or "-"};{total};{count};{sel}'

    def refresh(self, car):
        self.m.call(REFRESH, regs={'ecx': self.lists[car]}, budget=20_000_000)
        self.record('refresh', [car], self.list_text(car), car=car)

    def selected(self, car):
        m = self.m
        out = m.alloc(8)
        m.put_u32(out, 0xdeadbeef)
        m.put_bytes(out + 4, b'\x77')
        m.call(GET_SELECTED, out, out + 4, regs={'ecx': self.lists[car]})
        p = m.get_u32(out)
        if p == 0:
            return '-'
        return f'{self.slot(car, p)}:{m.get_bytes(out + 4, 1)[0]}'

    def select(self, car, row):
        lst = self.lists[car]
        self.m.call(SELECT, row & 0xffffffff, regs={'ecx': lst}, budget=1_000_000)
        sel = -1 if self.m.get_bytes(lst + 0x1d, 1)[0] else self.m.get_i32(lst + 0x18)[0]
        self.record('select', [car, row], f'{sel};{self.selected(car)}', car=car)

    def deselect(self, car):
        self.m.call(DESELECT, regs={'ecx': self.lists[car]})
        self.record('deselect', [car], self.selected(car), car=car)

    def install(self, car, uninstall=False):
        self.m.call(UNINSTALLPART if uninstall else INSTALLPART, regs={'ecx': self.cbls[car]}, budget=20_000_000)
        self.record('uninstall' if uninstall else 'install', [car], self.list_text(car), car=car)

    def required(self, car):
        m = self.m
        m.put_bytes(MSG, bytes(0x200))
        r = m.call(REQUIRED, regs={'ecx': self.owned[car]}, budget=20_000_000) & 0xff
        self.record('required', [car], f'{r};{m.cstr(MSG, 0x400)}', car=car)

    # -- tuning --------------------------------------------------------------
    def acc_index(self, k):
        a = self.acc[k]
        return -1 if self.m.get_bytes(a + 0x1d, 1)[0] else self.m.get_i32(a + 0x18)[0]

    def acc_value(self, k):
        """get 0x4b9c40 (ST0 after the call), text 0x4b9ab0, 16.16 0x4a5400 of the stored float."""
        m = self.m
        a = self.acc[k]
        v = self.get_double(a)
        text = m.cstr(m.call(ACC_TEXT, 0, regs={'ecx': a}), 64)
        f = struct.unpack('<f', struct.pack('<f', v))[0]
        fx = s32(m.call(FIXED, f32bits(f)))
        return f'{self.acc_index(k)}:{struct.pack(">d", v).hex()}:{f32bits(f):08x}:{text}:{fx}'

    def get_double(self, a):
        """0x4b9c40 returns in ST0 (x87, 53-bit precision): read it back after the call."""
        self.m.call(ACC_GET, regs={'ecx': a})
        return st0(self.m.uc)

    def acc_select(self, k, i):
        self.m.call(SELECT, i & 0xffffffff, regs={'ecx': self.acc[k]})
        self.record('index', [k, i], self.acc_value(k))

    def acc_set(self, k, f):
        self.m.call(ACC_SET, f32bits(f), regs={'ecx': self.acc[k]})
        self.record('set', [k, f'{f32bits(f):08x}'], self.acc_value(k))

    def acc_step(self, k, d):
        self.m.call(ACC_STEP, d & 0xffffffff, regs={'ecx': self.acc[k]})
        self.record('step', [k, d], self.acc_value(k))

    def fixed(self, f):
        self.record('fixed', [f'{f32bits(f):08x}'], s32(self.m.call(FIXED, f32bits(f))))

    def accessors_text(self):
        return '/'.join(str(self.acc_index(k)) for k in range(17))

    def car_op(self, op, car):
        m = self.m
        obj = self.owned[car]
        if op in ('default', 'load', 'save'):
            m.call({'default': DEFAULTS, 'load': LOAD, 'save': SAVE}[op], regs={'ecx': obj})
            self.record(op, [car], '-', car=car)
        elif op == 'toacc':
            m.call(TO_ACC, regs={'ecx': self.cbls[car]}, budget=5_000_000)
            self.record(op, [car], self.accessors_text(), car=car)
        elif op == 'fromacc':
            m.call(FROM_ACC, regs={'ecx': self.cbls[car]}, budget=5_000_000)
            self.record(op, [car], self.accessors_text(), car=car)

    def poke(self, car, k, f, saved=False):
        o = (0x714 if saved else 0x6d0) + 4 * k
        self.m.put_u32(self.owned[car] + o, f32bits(f))
        self.record('poke', [car, f'{o:x}', f'{f32bits(f):08x}'], '-', car=car)

    def config(self, car, gt):
        m = self.m
        m.put_u32(self.stream_ptr, self.stream)
        m.call(WRITE_CONFIG, 0, self.stream_ptr, 1, self.driver, gt, 0, 0, 0,
               regs={'ecx': self.owned[car]}, budget=20_000_000)
        end = m.get_u32(self.stream_ptr)
        for o in range(RES_LO, RES_HI, 4):
            m.put_u32(RES0 + o, 0x7f7f7f7f)
        keys = {}
        for p in range(self.stream, end, 12):
            key, player, value = struct.unpack('<III', m.get_bytes(p, 12))
            keys[key] = s32(value)
            if key >= 0x21e:
                m.put_bytes(self.packet, struct.pack('<III', key, player, value))
                m.call(APPLY_RECORD, self.packet)
        tuning = ','.join(str(keys[k]) for k in TUNING_KEYS)
        res = ','.join(f'{m.get_u32(RES0 + o):08x}' for o in range(RES_LO, RES_HI, 4))
        self.record('config', [car, gt], f'{tuning};{res}', car=car)


def play(r, seed, n_cars, n_ops):
    rng = random.Random(seed)
    m = r.m
    parts = r.parts
    # accessors: every index, out-of-range, 16.16
    for k in range(17):
        n = m.get_i32(r.acc[k] + 0x14)[0]
        for i in [-3, -1] + list(range(n)) + [n, n + 7]:
            r.acc_select(k, i)
    for k in range(17):
        a = r.acc[k]
        lo, hi, st = (bits_f32(m.get_u32(a + o)) for o in (0x24, 0x28, 0x2c))
        for _ in range(24):
            f = rng.choice((rng.uniform(lo - 2 * st, hi + 2 * st), lo + st * rng.randint(0, 40) + st * 0.5,
                            lo + st * rng.randint(0, 40), 0.0, -0.0, hi, lo))
            r.acc_set(k, struct.unpack('<f', struct.pack('<f', f))[0])
        for _ in range(12):
            r.acc_step(k, rng.choice((-1, 1, 1, -1, 5, -30, 30, 0)))
    for _ in range(60):
        r.fixed(struct.unpack('<f', struct.pack('<f', rng.uniform(-100, 100)))[0])
    for f in (0.0, -0.0, 1.0 / 65536, -1.0 / 65536, 0.99999 / 65536, -0.99999 / 65536, 32767.99, -32768.0):
        r.fixed(struct.unpack('<f', struct.pack('<f', f))[0])
    # cars
    order = list(range(len(r.cars)))
    rng.shuffle(order)
    for k in order[:n_cars]:
        r.new_car(k)
    for car in range(len(r.owned)):
        r.refresh(car)
        r.required(car)
        r.config(car, 4)
    # A screen visit per car: the CBL constructor 0x4f18d0 copies the tuning into the
    # accessors (0x4f1080) and refreshes the list; leaving (CBL dtor 0x4f1a00) commits 0x4f14b0.
    car = None
    for _ in range(n_ops):
        if car is None or rng.random() < 0.08:
            if car is not None:
                r.car_op('fromacc', car)
            car = rng.randrange(len(r.owned))
            r.car_op('toacc', car)
            r.refresh(car)
        x = rng.random()
        rec = r.cars[order[car]]
        market = [struct.unpack_from('<h', rec, 0x32e + 2 + 2 * j)[0]
                  for j in range(struct.unpack_from('<h', rec, 0x32e)[0])]
        if x < 0.12:
            fit = [k for k, p in enumerate(parts) if struct.unpack_from('<h', p, 0)[0] in market]
            k = rng.choice(fit) if fit and rng.random() < 0.85 else rng.randrange(len(parts))
            r.buy(k, rng.choice((1950, 1975, 2000)))
        elif x < 0.16:
            r.refresh(car)
        elif x < 0.24:
            n = len(m.vector_items(m.get_u32(r.lists[car] + 0x28)))
            r.select(car, rng.choice((rng.randrange(n) if n else 0, -1, n, rng.randrange(max(n, 1)))))
        elif x < 0.26:
            r.deselect(car)
        elif x < 0.54:
            n = len(m.vector_items(m.get_u32(r.lists[car] + 0x28)))
            if n and rng.random() < 0.9:
                r.select(car, rng.randrange(n))
            sel = r.selected(car)
            wrong = rng.random() < 0.08
            # The screen offers install for a spare row, uninstall for an installed one.
            r.install(car, uninstall=(sel.endswith(':1') != wrong))
        elif x < 0.60:
            r.required(car)
        elif x < 0.66:
            r.car_op(rng.choice(('default', 'load', 'save')), car)
        elif x < 0.74:
            r.car_op('toacc', car)
        elif x < 0.80:
            k = rng.randrange(17)
            a = r.acc[k]
            if rng.random() < 0.5:
                r.acc_step(k, rng.choice((-1, 1, 3, -3)))
            else:
                lo, hi = bits_f32(m.get_u32(a + 0x24)), bits_f32(m.get_u32(a + 0x28))
                r.acc_set(k, struct.unpack('<f', struct.pack('<f', rng.uniform(lo, hi)))[0])
        elif x < 0.86:
            r.car_op('fromacc', car)
        elif x < 0.90:
            k = rng.randrange(17)
            a = r.acc[k]
            lo, hi = bits_f32(m.get_u32(a + 0x24)), bits_f32(m.get_u32(a + 0x28))
            r.poke(car, k, struct.unpack('<f', struct.pack('<f', rng.uniform(lo - 1, hi + 1)))[0],
                   saved=rng.random() < 0.5)
        else:
            r.config(car, rng.choice((4, 4, 0)))
    for car in range(len(r.owned)):
        r.car_op('toacc', car)
        r.config(car, 4)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('--game-dir', type=Path)
    ap.add_argument('--data', required=True, help="'synthetic' or a game dir with FEData/Data")
    ap.add_argument('--seed', type=int, default=7)
    ap.add_argument('--out', type=Path, required=True)
    a = ap.parse_args()
    module, data = load_module('nfs5.exe', a.game_dir)
    m = CareerMachine(module, data)
    if a.data == 'synthetic':
        parts = synthetic_parts()
        cars = synthetic_catalogue(parts, n=12)
        # name string ids +4 (the required-parts message names the missing stock parts)
        parts = [q[:4] + struct.pack('<i', 2500 + k) + q[8:] for k, q in enumerate(parts)]
        n_cars, n_ops = 8, 400
    else:
        d = Path(a.data) / 'FEData/Data'
        parts = records((d / 'nfs5.prt').read_bytes(), PART_RECORD)
        cars = records((d / 'nfs5.car').read_bytes(), CAR_RECORD)
        n_cars, n_ops = 24, 3000
    r = Rec(m, cars, parts)
    play(r, a.seed, n_cars, n_ops)
    lines = ['# replay-career-car-setup.py: the car setup screen of nfs5.exe run in Unicorn (Parts.InstallList',
             '# 0x5166e0 / 0x516bd0 / 0x516af0, INSTALLPART 0x4f1c90, UNINSTALLPART 0x4f1c40, required parts 0x4f0220,',
             '# FEFloatAccessor 0x4b9a40 / 0x4b9c10 / 0x4b9c40 / 0x4b9ab0, 0x4ef500 / 0x4ef4c0 / 0x4ef4e0, 0x4f1080,',
             '# 0x4f14b0, 0x4a5400, FE_WriteCarConfig 0x4eeda0 tuning keys and Fe_ApplyRecord 0x4b4b80).',
             f'# data: {"synthetic (no game data)" if a.data == "synthetic" else "nfs5.car + nfs5.prt of the user"}']
    lines += [f'car\t{k}\t{c.hex()}' for k, c in enumerate(cars)]
    lines += [f'part\t{k}\t{q.hex()}' for k, q in enumerate(parts)]
    lines.append('\t'.join(['step', 'op', 'args', 'ret', 'state']))
    lines += ['\t'.join(str(v) for v in row) for row in r.rows]
    a.out.parent.mkdir(parents=True, exist_ok=True)
    a.out.write_text('\n'.join(lines) + '\n', encoding='utf-8')
    print(f'{len(r.rows)} ops -> {a.out}')


if __name__ == '__main__':
    main()
