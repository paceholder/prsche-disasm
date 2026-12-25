"""Record the original voice set-up from patch tags by executing nfs5.exe x86 code.

Runs unchanged in Unicorn:
- Audio_PlayPatchLayers 0x5907b0: layer loop and selection by velocity (tags 1/2) and note (tags 3/4),
  group detune jitter from the first layer's tag 0x24;
- Audio_DecodePatchRecord 0x599100 (+ the token readers 0x599760 / 0x59bd90): tag stream -> record;
- Audio_StartLayerVoice 0x590420: record + play params -> voice record (0x70 bytes at [0x6b4a00]);
- its leaves 0x589f40 / 0x589e80 (pitch), 0x589d70 (send), 0x589df0 (gain), 0x5990c0 (jitter),
  0x598ff0 (library PRNG, state .data 0x5e347c, never seeded: the recorder keeps the state across
  calls from the original initial words), 0x5903d0 (group id).
Stubbed (backend, not the set-up law): the locks 0x5896d0 / 0x5896f0, the sample candidate step
0x58a970 (one candidate) and 0x58a4b0, the voice allocator 0x5898f0 (next free slot), the backend
hand-off 0x598f20 (success) and the handle lookup 0x589d20.

Two inputs:
  --synthetic OUT_DIR  synthetic tag streams and play params (fixed LCG): voice-setup-synth.tsv
                       (engine repo, no game data besides the executable);
  --banks OUT_DIR      the shipped banks SND_coll.bnk, fesfx.bnk and sd1b.bnk (from sd1b.viv), every
                       slot with several play params: voice-setup-banks.tsv (game-derived, private:
                       local/fixtures).

    python3 scripts/research/replay-voice-setup.py --game-dir local/game \
        --synthetic iterations/012-campaign-fidelity/crates/nfs-assets/tests/fixtures \
        --banks local/fixtures

Rows: `play <source> <slot> <params...>` then one `voice <fields...>` row per started voice, then
`prng <6 state words>` after the play. `source` is `blob:<hex>` (synthetic patch bytes, the tag
stream at offset 0) or a bank name (the PT header of the slot).
"""
import argparse
import hashlib
import json
from pathlib import Path
import struct

from unicorn import Uc, UcError, UC_ARCH_X86, UC_MODE_32, UC_HOOK_CODE
from unicorn.x86_const import UC_X86_REG_EAX, UC_X86_REG_ESP, UC_X86_REG_EIP

ROOT = Path(__file__).resolve().parents[2]
PLAY_LAYERS = 0x5907b0
G_CHANNELS, G_CHANNEL_COUNT, G_HOOK_COUNT, G_MASTER = 0x6b4a00, 0x6b49a4, 0x6b49a2, 0x6b499d
PRNG_STATE = 0x5e347c
CH, PARAMS, BLOB = 0x2000000, 0x2008000, 0x3000000
STACK_TOP, EXIT = 0x2110000, 0x2200000
N_CHANNELS = 16
HANDLE_BASE = 0x1000

# Voice record fields written by 0x590420: (name, offset, struct format).
FIELDS = [
    ('cents', 0x68, '<h'), ('range', 0x66, '<h'), ('mul', 0x6a, '<H'), ('rate', 0x6e, '<H'),
    ('pitch', 0x6c, '<H'), ('level', 0x3c, '<b'), ('gain', 0x3d, '<B'), ('pan', 0x3e, '<b'),
    ('control', 0x3f, '<b'), ('spread', 0x43, '<b'), ('volume', 0x2c, '<i'), ('env', 0x34, '<i'),
    ('env_ticks', 0x38, '<i'), ('env_step', 0x30, '<i'), ('idx4a', 0x4a, '<B'), ('idx4b', 0x4b, '<B'),
    ('pan_word', 0x14, '<h'), ('pan_aux', 0x16, '<h'), ('send', 0x44, '<b'), ('send2', 0x45, '<b'),
    ('b40', 0x40, '<B'), ('b42', 0x42, '<B'), ('b48', 0x48, '<B'), ('b49', 0x49, '<B'),
    ('w4c', 0x4c, '<H'), ('w64', 0x64, '<h'), ('desc_pan', 0x1f, '<b'),
]


def load_module(module_name, game_dir):
    modules = [json.loads(line) for line in
               (ROOT / 'research/binary-index/static/binaries.jsonl').read_text().splitlines()]
    module, = [m for m in modules if m['file'] == module_name]
    data = (game_dir / module['path']).read_bytes()
    if hashlib.sha256(data).hexdigest() != module['sha256']:
        raise RuntimeError('original SHA256 mismatch')
    return module, data


class Machine:
    def __init__(self, module, data):
        uc = Uc(UC_ARCH_X86, UC_MODE_32)
        base = int(module['image_base'], 16)
        end = max(s['rva'] + max(s['vsize'], s['raw_size']) for s in module['sections'])
        uc.mem_map(base, (end + 0xfff) & ~0xfff)
        for s in module['sections']:
            uc.mem_write(base + s['rva'], data[s['raw_offset']:s['raw_offset'] + s['raw_size']])
        for addr, size in ((CH, 0x8000), (PARAMS, 0x1000), (BLOB, 0x1000000),
                           (STACK_TOP - 0x10000, 0x10000), (EXIT, 0x1000)):
            uc.mem_map(addr, size)
        uc.mem_write(G_CHANNELS, struct.pack('<I', CH))
        uc.mem_write(G_CHANNEL_COUNT, struct.pack('<I', N_CHANNELS))
        uc.mem_write(G_HOOK_COUNT, bytes([0]))
        uc.mem_write(G_MASTER, bytes([0x7f]))  # master volume, set to 0x7f by 0x565720
        self.uc = uc
        self.allocated = []
        stubs = {
            0x5896d0: self.ret(0), 0x5896f0: self.ret(0),
            0x58a970: self.ret(1), 0x58a4b0: self.stub_candidate_range,
            0x5898f0: self.stub_allocate, 0x598f20: self.ret(0), 0x589d20: self.stub_lookup,
        }
        self.stubs = stubs
        uc.hook_add(UC_HOOK_CODE, self.hook, begin=0x589000, end=0x59a000)

    def hook(self, uc, address, size, user):
        stub = self.stubs.get(address)
        if stub is None:
            return
        esp = uc.reg_read(UC_X86_REG_ESP)
        ret_addr, = struct.unpack('<I', uc.mem_read(esp, 4))
        args = struct.unpack('<6i', uc.mem_read(esp + 4, 24))
        eax = stub(args)
        uc.reg_write(UC_X86_REG_EAX, eax & 0xffffffff)
        uc.reg_write(UC_X86_REG_ESP, esp + 4)  # cdecl: caller pops the arguments
        uc.reg_write(UC_X86_REG_EIP, ret_addr)

    @staticmethod
    def ret(value):
        return lambda args: value

    def stub_candidate_range(self, args):
        self.uc.mem_write(args[1] & 0xffffffff, struct.pack('<I', 0))
        self.uc.mem_write(args[2] & 0xffffffff, struct.pack('<I', 0))
        return 0

    def stub_allocate(self, args):
        slot = len(self.allocated) % N_CHANNELS
        self.allocated.append(slot)
        self.uc.mem_write(args[2] & 0xffffffff, struct.pack('<I', HANDLE_BASE + slot))
        return slot

    def stub_lookup(self, args):
        return args[0] - HANDLE_BASE

    def prng_state(self):
        return struct.unpack('<6I', self.uc.mem_read(PRNG_STATE, 24))

    def play(self, header_va, params):
        uc = self.uc
        uc.mem_write(CH, bytes(0x70 * N_CHANNELS))
        uc.mem_write(PARAMS, params)
        self.allocated = []
        sp = STACK_TOP - 0x100
        uc.mem_write(sp, struct.pack('<IIII', EXIT, 0, header_va, PARAMS))
        uc.reg_write(UC_X86_REG_ESP, sp)
        try:
            uc.emu_start(PLAY_LAYERS, EXIT, count=5_000_000)
        except UcError as error:
            raise RuntimeError(f'emulation failed at {uc.reg_read(UC_X86_REG_EIP):08x}: {error}')
        if uc.reg_read(UC_X86_REG_EIP) != EXIT:
            raise RuntimeError('instruction budget exhausted')
        voices = []
        for slot in self.allocated:
            rec = bytes(uc.mem_read(CH + slot * 0x70, 0x70))
            voices.append([struct.unpack_from(fmt, rec, off)[0] for _, off, fmt in FIELDS])
        result = struct.unpack('<i', struct.pack('<I', uc.reg_read(UC_X86_REG_EAX)))[0]
        return result, voices


def params_bytes(note=0x3c, velocity=0x7f, pan7=0x40, volume=0x7f, control=0x40, send=0x7f,
                 flag_b=0, pitch=0x1000, w0e=0x1000, pan18=0, aux1a=0):
    """Play params of Audio_InitPlayParams 0x561960 (defaults) with overrides."""
    p = bytearray(0x1c)
    struct.pack_into('<IB', p, 0, 0xffffffff, 0xff)
    p[5], p[6], p[7], p[8], p[9], p[10], p[11] = (note & 0xff, velocity & 0xff, pan7 & 0xff,
                                                    volume & 0xff, control & 0xff, send & 0xff, flag_b)
    struct.pack_into('<HHHHhhhh', p, 0xc, pitch, w0e, 0x1000, 0xffff, 0, 0, pan18, aux1a)
    return bytes(p)


PARAM_NAMES = ['note', 'velocity', 'pan7', 'volume', 'control', 'send', 'flag_b', 'pitch', 'pan18']


def params_row(kw):
    d = dict(note=0x3c, velocity=0x7f, pan7=0x40, volume=0x7f, control=0x40, send=0x7f, flag_b=0,
             pitch=0x1000, pan18=0)
    d.update(kw)
    return [d[k] for k in PARAM_NAMES], params_bytes(**d)


def emit(rows, m, source, slot, header_va, kw):
    prow, pbytes = params_row(kw)
    result, voices = m.play(header_va, pbytes)
    rows.append('\t'.join(['play', source, str(slot)] + [str(v) for v in prow] + [str(result)]))
    for v in voices:
        rows.append('\t'.join(['voice'] + [str(x) for x in v]))
    rows.append('\t'.join(['prng'] + [str(x) for x in m.prng_state()]))


class Lcg:
    def __init__(self, seed):
        self.s = seed

    def next(self, n):
        self.s = (self.s * 1103515245 + 12345) & 0x7fffffff
        return (self.s >> 8) % n


def tag(t, value, length):
    if length == 0:
        return bytes([t, 0])
    return bytes([t, length]) + (value & ((1 << (8 * length)) - 1)).to_bytes(length, 'big')


def synthetic_patch(r):
    """PT header + 1..3 layers of random set-up tags; envelope tables after the stream."""
    head = b'PT\0\0'
    env_tables = []
    layers = []
    n_layers = 1 + r.next(3)
    for li in range(n_layers):
        t = bytearray()
        if li == 0 and r.next(2):
            t += tag(0x24, r.next(600), 2)
        if n_layers > 1:
            lo = r.next(128)
            t += tag(0x01, lo, 1) + tag(0x02, lo + r.next(128 - lo), 1)
            if r.next(3) == 0:
                lo = r.next(128)
                t += tag(0x03, lo, 1) + tag(0x04, lo + r.next(128 - lo), 1)
        for tg, maker in (
            (0x07, lambda: (r.next(128), 1)), (0x10, lambda: (r.next(400) - 200, 2)),
            (0x0a, lambda: (r.next(25) - 12, 1)), (0x0c, lambda: (r.next(128), 1)),
            (0x0d, lambda: (r.next(40), 1)), (0x0e, lambda: (r.next(128), 1)),
            (0x0f, lambda: (r.next(80), 1)), (0x11, lambda: (r.next(400), 2)),
            (0x13, lambda: (r.next(128), 1)), (0x1c, lambda: (r.next(128), r.next(2))),
            (0x25, lambda: (r.next(9) - 2, 1)), (0x1f, lambda: (r.next(20), 1)),
            (0x08, lambda: (r.next(8), 1)), (0x09, lambda: (r.next(8), 1)),
            (0x1e, lambda: (r.next(256), 1)),
        ):
            if r.next(3) == 0:
                v, ln = maker()
                t += tag(tg, v, ln)
        if r.next(4) == 0:  # random index pair: modulus 0x21 != 0 (0 would divide by zero)
            t += tag(0x21, 1 + r.next(30), 1) + tag(0x23, 1, 1)
        if r.next(2):
            env_tables.append((len(layers), len(t)))
            t += bytes([0x19, 4]) + b'\0\0\0\0'  # offset patched below
        layers.append(t)
    stream = bytearray()
    env_at = []
    for i, t in enumerate(layers):
        base = len(head) + len(stream)
        for li, off in env_tables:
            if li == i:
                env_at.append(base + off + 2)
        stream += t
        stream += b'\xfe' if i + 1 < len(layers) else b'\xff'
    blob = bytearray(head + stream)
    while len(blob) % 4:
        blob.append(0)
    for at in env_at:
        table = len(blob)
        ticks = r.next(60) - 5 if r.next(6) else -1  # negative = held (0x7fffffff)
        blob += struct.pack('<ii', ticks if ticks != 0 else 1, r.next(128))
        blob[at:at + 4] = (table - at).to_bytes(4, 'big')
    return bytes(blob)


PRNG_NEXT, JITTER = 0x598ff0, 0x5990c0


def call(m, entry, args=()):
    uc = m.uc
    sp = STACK_TOP - 0x100
    uc.mem_write(sp, struct.pack('<I' + 'i' * len(args), EXIT, *args))
    uc.reg_write(UC_X86_REG_ESP, sp)
    uc.emu_start(entry, EXIT, count=100_000)
    if uc.reg_read(UC_X86_REG_EIP) != EXIT:
        raise RuntimeError('instruction budget exhausted')
    return uc.reg_read(UC_X86_REG_EAX)


def prng_cases(m, rows):
    """0x598ff0 from chosen states (carry chains, increment cascade) and 0x5990c0 ranges."""
    r = Lcg(99)
    M = 0xffffffff
    states = [
        (0, 0, 0, 0, 0, M), (0, 0, 0, 0, M, M), (0, 0, 0, M, M, M), (0, 0, M, M, M, M),
        (0, M, M, M, M, M), (M, M, M, M, M, M), (1, 2, 3, 4, 5, 6), (0, 0, 0, 0, 0, 0),
        (5, M, 0, M, 1, M - 1), (0x80000000,) * 6,
    ] + [tuple(r.next(1 << 31) * 2 + r.next(2) for _ in range(6)) for _ in range(40)]
    for st in states:
        m.uc.mem_write(PRNG_STATE, struct.pack('<6I', *st))
        out = call(m, PRNG_NEXT)
        rows.append('\t'.join(['next'] + [str(x) for x in st] + [str(out)] + [str(x) for x in m.prng_state()]))
    m.uc.mem_write(PRNG_STATE, struct.pack('<6I', 0xf22d0e56, 0x883126e9, 0xc624dd2f, 0x0702c49c,
                                            0x9e353f7d, 0x6fdf3b64))
    for rng in [0, 1, -1, 40, 250, 0x4000, 0x10000, 0x10001, 0x7fffffff, -0x80000000] + \
            [r.next(0x20000) - 0x8000 for _ in range(200)]:
        out = struct.unpack('<i', struct.pack('<I', call(m, JITTER, (rng,))))[0]
        rows.append(f'jitter\t{rng}\t{out}')
    rows.append('\t'.join(['prng'] + [str(x) for x in m.prng_state()]))


def synthetic(m, rows):
    prng_cases(m, rows)
    r = Lcg(4242)
    for case in range(400):
        blob = synthetic_patch(r)
        m.uc.mem_write(BLOB, blob)
        kw = {}
        if case % 2:
            kw = dict(note=r.next(128), velocity=r.next(128), pan7=r.next(128), volume=r.next(128),
                      control=r.next(128), send=r.next(128), flag_b=r.next(2),
                      pitch=r.next(0x3000), pan18=r.next(65536) - 32768)
        emit(rows, m, 'blob:' + blob.hex(), 0, BLOB, kw)


def read_viv_member(viv, name):
    d = viv.read_bytes()
    n = struct.unpack('>I', d[8:12])[0]
    p = 16
    for _ in range(n):
        off, size = struct.unpack('>II', d[p:p + 8])
        p += 8
        e = d.index(b'\0', p)
        member = d[p:e].decode('latin1')
        p = e + 1
        if member.lower() == name.lower():
            return d[off:off + size]
    raise RuntimeError(f'{name} not in {viv}')


def banks(m, rows, game_dir):
    sounds = game_dir / 'GameData/Sounds'
    sources = [
        ('SND_coll.bnk', (sounds / 'SND_coll.bnk').read_bytes()),
        ('fesfx.bnk', (sounds / 'fesfx.bnk').read_bytes()),
        ('sd1b.bnk', read_viv_member(sounds / 'sd1b.viv', 'sd1b.bnk')),
    ]
    variants = [{}, dict(velocity=0x20), dict(velocity=0x50, volume=90),
                dict(note=0x30, pan7=0x10, control=0x10), dict(flag_b=1, pan18=-0x4000, pitch=0x1200)]
    for name, data in sources:
        m.uc.mem_write(BLOB, data)
        count = struct.unpack('<H', data[6:8])[0]
        for slot in range(count):
            at = 0x14 + 4 * slot
            rel = struct.unpack('<I', data[at:at + 4])[0]
            if not rel:
                continue
            for kw in variants:
                emit(rows, m, name, slot, BLOB + at + rel, kw)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--module', default='nfs5.exe', choices=['Porsche.exe', 'nfs5.exe'])
    parser.add_argument('--game-dir', type=Path, default=ROOT / 'local/game')
    parser.add_argument('--synthetic', type=Path)
    parser.add_argument('--banks', type=Path)
    args = parser.parse_args()
    module, data = load_module(args.module, args.game_dir)
    header = '\t'.join(['play', 'source', 'slot'] + PARAM_NAMES + ['result']) + '\n' + \
        '\t'.join(['voice'] + [f[0] for f in FIELDS]) + '\n' + 'prng\ts0\ts1\ts2\ts3\ts4\ts5'
    for out, fn, name in ((args.synthetic, synthetic, 'voice-setup-synth.tsv'),
                          (args.banks, None, 'voice-setup-banks.tsv')):
        if out is None:
            continue
        m = Machine(module, data)  # PRNG from the original initial state
        rows = ['#' + line for line in header.split('\n')]
        if fn:
            fn(m, rows)
        else:
            banks(m, rows, args.game_dir)
        out.mkdir(parents=True, exist_ok=True)
        (out / name).write_text('\n'.join(rows) + '\n')
        plays = sum(1 for r in rows if r.startswith('play'))
        voices = sum(1 for r in rows if r.startswith('voice'))
        print(f"{name}: {plays} plays, {voices} voices ({module['file']}) -> {out}")


if __name__ == '__main__':
    main()
