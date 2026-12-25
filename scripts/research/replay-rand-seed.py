"""Record the original random generator seeding: `Rand_Seed` 0x4a4780 (cdecl, one dword seed),
called by the race init 0x414eb0 with `RAND_SEED` [0x657a34], and the draws that follow it.

Executes nfs5.exe in Unicorn (render_harness.RenderMachine). Per case the globals start at the
given prior values (state [0x5d1028], multiplier [0x5d102c], last product [0x655a0c],
[0x655a10]), `Rand_Seed(seed)` runs, the four globals are read back, then the inline draw of
`Car_EngineDriveForce` 0x49e440 (the misfire roll, 0x49e461..0x49e496: `product = [0x5d102c] *
[0x5d1028]`, [0x655a0c] = product, [0x5d1028] = product & 0xffff, word = (product >> 8) & 0xffff
stored at [esp+0x2c]) is executed DRAWS times as a range. No game data: the fixture is
committed.

`--race-init-out` also records the race init 0x414eb0 itself, executed from its entry up to the
call of 0x4030b0 (0x414f03), so its real children `Rand_Seed` 0x4a4780 and the particle seed
0x44fd00 both run with the word they read from `RAND_SEED` [0x657a34]. The option is set the way
the front end sets it: a key stream `{37, value}` (as built from `fe.txt` and the command line by
0x4b6660) goes through the duplicate filter 0x4b6560 (the last entry of a key wins) and the
option applier 0x4b4b80. Cases: the `fe.txt` value 8165 alone, two command-line overrides after
it, a restart (race init again after draws), and the five 500-value input blocks of upstream run
851 (starts 0, 500, 0x7ffffe0c, 0x80000000, 0xfffffe0c, with its prior sentinels
`0xa5a50000 ^ value*37 ^ address`). Integers only: the fixture is committed.

    python scripts/research/replay-rand-seed.py \
        --out iterations/012-campaign-fidelity/crates/nfs-assets/tests/fixtures/rand-seed.tsv \
        --race-init-out iterations/012-campaign-fidelity/crates/nfs-assets/tests/fixtures/race-init-seed.tsv
"""
import argparse
from pathlib import Path
import random
import struct
import sys

from unicorn import UcError
from unicorn.x86_const import UC_X86_REG_EIP, UC_X86_REG_ESP, UC_X86_REG_FPCW

sys.path.insert(0, str(Path(__file__).resolve().parent))
import render_harness as rh  # noqa: E402

RAND_SEED = 0x4a4780
DRAW = (0x49e461, 0x49e496)
G_STATE, G_MUL, G_PRODUCT, G_655A10 = 0x5d1028, 0x5d102c, 0x655a0c, 0x655a10
SHIPPED = (0xf874af01, 1, 0, 0)
DRAWS = 32

RACE_INIT, RACE_INIT_STOP = 0x414eb0, 0x414f03   # stop at `call 0x4030b0`
STREAM_FILTER, OPTION_APPLY, ENTRY_SIZE = 0x4b6560, 0x4b4b80, 0x4b4cd0
RAND_SEED_OPTION, RAND_SEED_KEY = 0x657a34, 37
G_PART_STATE, G_PART_MUL = 0x5ceae0, 0x5ceae4
CELLS = (G_STATE, G_MUL, G_PRODUCT, G_655A10, G_PART_STATE, G_PART_MUL)
SHIPPED_CELLS = (0xf874af01, 1, 0, 0, 0xf874af01, 1)
FE_RAND_SEED = 8165
# Cleared by 0x414eb0 before the seeds (dwords; 0x656858 is a byte), and [0x606ab8] = 1.
CLEARED = (0x606a8c, 0x606a90, 0x606a98, 0x606a9c, 0x606aa0, 0x606ac0, 0x606ac4, 0x657e6c)
STREAM = rh.DATA + 0x1000
PACODE = 0x5b0000
UPSTREAM_851_STARTS = (0, 500, 0x7ffffe0c, 0x80000000, 0xfffffe0c)


def cases():
    seeds = [0, 1, 2, 3, 165, 250, 498, 499, 500, 501, 999, 1000, 8165, 8665, 12345,
             0x7fffffff, 0x80000000, 0x80000001, 0xfffffe0c, 0xffffffff]
    out = [(f'seed-{s}', s, SHIPPED) for s in seeds]
    # Prior values: a stale last product survives when seed % 500 == 0 (the loop is skipped).
    sentinel = (0x1234, 0x075bcd15, 0xdeadbeef, 0xcafef00d)
    for s in (0, 500, 1000, 1, 8165):
        out.append((f'prior-{s}', s, sentinel))
    rnd = random.Random(0x4a4780)
    for i in range(40):
        prior = tuple(rnd.getrandbits(32) for _ in range(4))
        out.append((f'random-{i}', rnd.getrandbits(32), prior))
    return out


def globals_(m):
    return tuple(m.get_u32(a) for a in (G_STATE, G_MUL, G_PRODUCT, G_655A10))


def draw(m):
    sp = rh.STACK_TOP - 0x2000
    m.uc.reg_write(UC_X86_REG_ESP, sp)
    m.uc.reg_write(UC_X86_REG_FPCW, m.fpcw)
    try:
        m.uc.emu_start(DRAW[0], DRAW[1], count=100)
    except UcError as error:
        raise RuntimeError(f'emulation failed at {m.uc.reg_read(UC_X86_REG_EIP):08x}: {error}')
    if m.uc.reg_read(UC_X86_REG_EIP) != DRAW[1]:
        raise RuntimeError('draw range did not finish')
    return m.get_u32(sp + 0x2c), m.get_u32(G_PRODUCT), m.get_u32(G_STATE)


def run(m, seed, prior):
    for a, v in zip((G_STATE, G_MUL, G_PRODUCT, G_655A10), prior):
        m.put_u32(a, v)
    m.call(RAND_SEED, seed)
    after = globals_(m)
    draws = [draw(m) for _ in range(DRAWS)]
    return after, draws


def apply_stream(m, entries):
    """Write a key stream `entries` (key, value) + terminator, filter it with 0x4b6560 and apply
    every remaining entry with 0x4b4b80, as 0x4b4da0 does (without the fe_out.txt write)."""
    words = [w for e in entries for w in e] + [0]
    for i, w in enumerate(words):
        m.put_u32(STREAM + 4 * i, w)
    m.call(STREAM_FILTER, STREAM)
    entry = STREAM
    while m.get_u32(entry):
        m.call(OPTION_APPLY, entry)
        entry += 4 * m.call(ENTRY_SIZE, entry)


def race_init(m):
    for a in CLEARED:
        m.put_u32(a, 0x5a5a5a5a)
    m.uc.mem_write(0x656858, b'\x5a')
    m.put_u32(0x606ab8, 0)
    sp = rh.STACK_TOP - 0x2000
    m.uc.reg_write(UC_X86_REG_ESP, sp)
    m.uc.reg_write(UC_X86_REG_FPCW, m.fpcw)
    try:
        m.uc.emu_start(RACE_INIT, RACE_INIT_STOP, count=100_000)
    except UcError as error:
        raise RuntimeError(f'emulation failed at {m.uc.reg_read(UC_X86_REG_EIP):08x}: {error}')
    if m.uc.reg_read(UC_X86_REG_EIP) != RACE_INIT_STOP:
        raise RuntimeError('race init range did not finish')
    if m.uc.reg_read(UC_X86_REG_ESP) != sp:
        raise RuntimeError('race init: stack not balanced at 0x414f03')
    if any(m.get_u32(a) for a in CLEARED) or m.get_bytes(0x656858, 1) != b'\0' \
            or m.get_u32(0x606ab8) != 1:
        raise RuntimeError('race init: reset globals not as read')
    return tuple(m.get_u32(a) for a in CELLS)


def race_init_cases():
    """(name, key stream, prior cells, draws before a second race init or None)."""
    fe = (RAND_SEED_KEY, FE_RAND_SEED)
    out = [('fe-txt', [fe], SHIPPED_CELLS, None),
           ('argv-12345', [fe, (36, 1), (RAND_SEED_KEY, 12345)], SHIPPED_CELLS, None),
           ('argv-500', [fe, (RAND_SEED_KEY, 500)], SHIPPED_CELLS, None),
           ('fe-txt-restart', [fe], SHIPPED_CELLS, 50)]
    for start in UPSTREAM_851_STARTS:
        for offset in range(500):
            value = (start + offset) & 0xffffffff
            prior = tuple((0xa5a50000 ^ (value * 37) ^ a) & 0xffffffff for a in CELLS)
            out.append((f'run851-{start:08x}+{offset}', [(RAND_SEED_KEY, value)], prior, None))
    return out


def record_race_init(m, out):
    # The duplicate filter's memmove 0x556370 tail-calls the integer copy kernel in PACODE.
    m.code.append((PACODE, PACODE + 0x2000))
    hx = lambda vs: ','.join(f'{v:08x}' for v in vs)  # noqa: E731
    lines = ['# replay-rand-seed.py --race-init-out: nfs5.exe race init 0x414eb0 from its entry to '
             '0x414f03 (Rand_Seed 0x4a4780 and particle seed 0x44fd00 run), RAND_SEED [0x657a34] '
             'set by the key stream through 0x4b6560 + 0x4b4b80; cells = [0x5d1028],[0x5d102c],'
             '[0x655a0c],[0x655a10],[0x5ceae0],[0x5ceae4] (hex); restart = draws of 0x49e461 '
             'before a second race init',
             'case	stream	option	prior	restart	after']
    rows = race_init_cases()
    for name, stream, prior, restart in rows:
        for a, v in zip(CELLS, prior):
            m.put_u32(a, v)
        m.put_u32(RAND_SEED_OPTION, 0xdeadbeef)
        apply_stream(m, stream)
        option = m.get_u32(RAND_SEED_OPTION)
        after = race_init(m)
        if restart is not None:
            for _ in range(restart):
                draw(m)
            after = race_init(m)
        lines.append('\t'.join([name, hx(w for e in stream for w in e), f'{option:08x}',
                                hx(prior), str(restart or 0), hx(after)]))
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text('\n'.join(lines) + '\n', encoding='utf-8')
    print(f'{out}: {len(rows)} rows')


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--game-dir', type=Path, default=None)
    ap.add_argument('--out', type=Path, required=True)
    ap.add_argument('--race-init-out', type=Path, default=None)
    args = ap.parse_args()
    m = rh.RenderMachine(args.game_dir)
    hx = lambda vs: ','.join(f'{v:08x}' for v in vs)  # noqa: E731
    lines = ['# replay-rand-seed.py: nfs5.exe 0x4a4780 Rand_Seed(seed), then the 0x49e461 draw '
             f'x{DRAWS}; globals = [0x5d1028],[0x5d102c],[0x655a0c],[0x655a10]; draws = '
             'word,product,state per draw (hex)',
             'case\tseed\tprior\tafter\twords\tproducts\tstates']
    rows = cases()
    for name, seed, prior in rows:
        after, draws = run(m, seed, prior)
        lines.append('\t'.join([name, f'{seed:08x}', hx(prior), hx(after),
                                hx(d[0] for d in draws), hx(d[1] for d in draws),
                                hx(d[2] for d in draws)]))
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text('\n'.join(lines) + '\n', encoding='utf-8')
    print(f'{args.out}: {len(rows)} rows')
    if args.race_init_out:
        record_race_init(m, args.race_init_out)


if __name__ == '__main__':
    main()
