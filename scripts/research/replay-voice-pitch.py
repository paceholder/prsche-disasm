"""Record the original integer pitch law by executing nfs5.exe x86 code.

Runs unchanged in Unicorn:
- Audio_CentsToRate 0x589e80 (cdecl, cents -> 4.12 rate, table 0x5e1d3c) on a cents list:
  the crossref R8 cases, every value in -3000..3000, random values in +-10^6 and the i32 extremes;
- Voice_UpdatePitch 0x589f40 (cdecl, voice slot) on synthetic voice records (0x70 bytes at
  [0x6b4a00] + slot * 0x70): base cents +0x68, controller +0x3f, range +0x66, pitch +0x6c,
  cached multiplier +0x6a (0 = recompute), no modulator tables (+0x58 = +0x60 = 0, as in every
  shipped bank). Records +0x6a and +0x6e.

Synthetic inputs only (no game data besides the executable); the inputs are a fixed LCG.

    python3 scripts/research/replay-voice-pitch.py --game-dir local/game \
        --out-dir iterations/012-campaign-fidelity/crates/nfs-formats/tests/fixtures

Writes voice-pitch.tsv: `rate <cents> <result>` and
`voice <base> <control> <range> <pitch> <cached> <mul> <out>` rows.
"""
import argparse
import hashlib
import json
from pathlib import Path
import struct

from unicorn import Uc, UcError, UC_ARCH_X86, UC_MODE_32
from unicorn.x86_const import UC_X86_REG_EAX, UC_X86_REG_ESP, UC_X86_REG_EIP

ROOT = Path(__file__).resolve().parents[2]
CENTS_TO_RATE, UPDATE_PITCH = 0x589e80, 0x589f40
G_CHANNELS = 0x6b4a00
CH = 0x2000000
STACK_TOP, EXIT = 0x2110000, 0x2200000
SLOT = 5


def load_module(module_name, game_dir):
    modules = [json.loads(line) for line in
               (ROOT / 'research/binary-index/static/binaries.jsonl').read_text().splitlines()]
    module, = [m for m in modules if m['file'] == module_name]
    data = (game_dir / module['path']).read_bytes()
    if hashlib.sha256(data).hexdigest() != module['sha256']:
        raise RuntimeError('original SHA256 mismatch')
    return module, data


def machine(module, data):
    uc = Uc(UC_ARCH_X86, UC_MODE_32)
    base = int(module['image_base'], 16)
    end = max(s['rva'] + max(s['vsize'], s['raw_size']) for s in module['sections'])
    uc.mem_map(base, (end + 0xfff) & ~0xfff)
    for s in module['sections']:
        uc.mem_write(base + s['rva'], data[s['raw_offset']:s['raw_offset'] + s['raw_size']])
    for addr, size in ((CH, 0x4000), (STACK_TOP - 0x10000, 0x10000), (EXIT, 0x1000)):
        uc.mem_map(addr, size)
    uc.mem_write(G_CHANNELS, struct.pack('<I', CH))
    return uc


def call(uc, entry, arg):
    sp = STACK_TOP - 0x100
    uc.mem_write(sp, struct.pack('<Ii', EXIT, arg))
    uc.reg_write(UC_X86_REG_ESP, sp)
    try:
        # The octave shift is a loop of single shifts: i32 extremes take ~1.8M iterations.
        uc.emu_start(entry, EXIT, count=20_000_000)
    except UcError as error:
        raise RuntimeError(f'emulation failed at {uc.reg_read(UC_X86_REG_EIP):08x}: {error}')
    if uc.reg_read(UC_X86_REG_EIP) != EXIT:
        raise RuntimeError('instruction budget exhausted')
    return struct.unpack('<i', struct.pack('<I', uc.reg_read(UC_X86_REG_EAX)))[0]


class Lcg:
    def __init__(self):
        self.s = 777

    def next(self, n):
        self.s = (self.s * 1103515245 + 12345) & 0x7fffffff
        return (self.s >> 8) % n


R8 = [0, 1, -1, 100, -100, 600, -600, 1125, 1199, -1199, 1200, -1200, 1201, -1201, 2400, -2400,
      3600, -3600, -1198, 25000, -25000, -100000, -422]


def cents_cases():
    r = Lcg()
    out = list(R8) + list(range(-3000, 3001))
    out += [r.next(2_000_001) - 1_000_000 for _ in range(400)]
    out += [37199, 37200, 38400, -37200, -38400, 2**31 - 1, -2**31, -2**31 + 1]
    return out


def voice_cases():
    r = Lcg()
    out = []
    # Tyre / engine-like: base detune, controller 0..127, ranges of tags 0x0a (4, 5, 12 -> x100).
    for base in (0, -422, 300, 3040, -1200, 1250):
        for control in (0, 10, 0x3f, 0x40, 0x41, 100, 127):
            for rng in (0, 400, 500, 1200):
                for pitch in (0x1000, 0x0800, 0x1800, 0x0712):
                    out.append((base, control, rng, pitch, 0))
    # Random full-range records, some with a cached multiplier.
    for i in range(600):
        base = r.next(65536) - 32768 if i % 7 == 0 else r.next(9601) - 4800
        control = r.next(256) - 128
        rng = r.next(65536) - 32768 if i % 9 == 0 else r.next(4001) - 2000
        pitch = r.next(65536)
        cached = r.next(65536) if i % 5 == 0 else 0
        out.append((base, control, rng, pitch, cached))
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--module', default='nfs5.exe', choices=['Porsche.exe', 'nfs5.exe'])
    parser.add_argument('--game-dir', type=Path, default=ROOT / 'local/game')
    parser.add_argument('--out-dir', type=Path, required=True)
    args = parser.parse_args()
    module, data = load_module(args.module, args.game_dir)
    uc = machine(module, data)
    rows = []
    for cents in cents_cases():
        rows.append(f'rate\t{cents}\t{call(uc, CENTS_TO_RATE, cents)}')
    n_rate = len(rows)
    rec = CH + SLOT * 0x70
    for base, control, rng, pitch, cached in voice_cases():
        uc.mem_write(CH, bytes(0x1000))
        uc.mem_write(rec + 0x68, struct.pack('<h', base))
        uc.mem_write(rec + 0x66, struct.pack('<h', rng))
        uc.mem_write(rec + 0x3f, struct.pack('<b', control))
        uc.mem_write(rec + 0x6c, struct.pack('<H', pitch))
        uc.mem_write(rec + 0x6a, struct.pack('<H', cached))
        call(uc, UPDATE_PITCH, SLOT)
        mul, out = struct.unpack('<HH', uc.mem_read(rec + 0x6a, 2) + uc.mem_read(rec + 0x6e, 2))
        rows.append(f'voice\t{base}\t{control}\t{rng}\t{pitch}\t{cached}\t{mul}\t{out}')
    args.out_dir.mkdir(parents=True, exist_ok=True)
    (args.out_dir / 'voice-pitch.tsv').write_text('\n'.join(rows) + '\n')
    print(f"{n_rate} rate calls, {len(rows) - n_rate} voice calls ({module['file']}) -> {args.out_dir}")


if __name__ == '__main__':
    main()
