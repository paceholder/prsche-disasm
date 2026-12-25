"""Record the original voice gain law by executing nfs5.exe x86 code.

Runs Audio_VoiceRecomputeGain 0x589df0 unchanged in Unicorn on synthetic voice records
(0x70 bytes at [0x6b4a00] + slot * 0x70) with the master volume byte 0x6b499d:

    gain = trunc((rec+0x34 >> 16) * (rec+0x2c >> 16) * (i8)rec+0x3c * (i8)master / 127^3)
    optional envelope table (rec+0x5c, index rec+0x4a):  gain = trunc(tbl[idx] * gain / 127)
    optional lookup table   (rec+0x54):                  gain = lut[(i8)gain]  (index -128..127, tsv holds 256 bytes from -128)

Synthetic inputs only (no game data besides the executable); the inputs are a fixed LCG.

    python3 scripts/research/replay-voice-gain.py --game-dir local/game \
        --out-dir iterations/012-campaign-fidelity/crates/nfs-assets/tests/fixtures

Writes voice-gain.tsv: one row per call (fields, tables, resulting rec+0x3d byte).
"""
import argparse
import hashlib
import json
from pathlib import Path
import struct

from unicorn import Uc, UcError, UC_ARCH_X86, UC_MODE_32
from unicorn.x86_const import UC_X86_REG_EAX, UC_X86_REG_ESP, UC_X86_REG_EIP

ROOT = Path(__file__).resolve().parents[2]
RECOMPUTE = 0x589df0
G_CHANNELS, G_MASTER = 0x6b4a00, 0x6b499d
CH, TBL_ENV, TBL_LUT = 0x2000000, 0x2002000, 0x2002200
STACK_TOP, EXIT = 0x2110000, 0x2200000
SLOT = 3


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


def call(uc):
    sp = STACK_TOP - 0x100
    uc.mem_write(sp, struct.pack('<II', EXIT, SLOT))
    uc.reg_write(UC_X86_REG_ESP, sp)
    try:
        uc.emu_start(RECOMPUTE, EXIT, count=10000)
    except UcError as error:
        raise RuntimeError(f'emulation failed at {uc.reg_read(UC_X86_REG_EIP):08x}: {error}')
    if uc.reg_read(UC_X86_REG_EIP) != EXIT:
        raise RuntimeError('instruction budget exhausted')


class Lcg:
    def __init__(self):
        self.s = 12345

    def next(self, n):
        self.s = (self.s * 1103515245 + 12345) & 0x7fffffff
        return (self.s >> 8) % n


def cases():
    r = Lcg()
    out = []
    # Engine-like: envelope start 127, volume 0..127, level 40..127, master 127, no tables.
    for vol in (0, 1, 31, 64, 90, 126, 127):
        for level in (0, 40, 50, 80, 95, 126, 127):
            out.append((127, vol, level, 127, None, None, 0))
    # Random full-range cases, with and without the tables.
    for i in range(320):
        env = r.next(128) if i % 3 else 127
        vol, level, master = r.next(128), r.next(128), r.next(128) if i % 5 else 127
        if i % 17 == 0:
            env, vol, level, master = r.next(256), r.next(256), r.next(256) - 128, r.next(256) - 128
        et = bytes(r.next(256) for _ in range(256)) if i % 4 == 1 or i % 4 == 3 else None
        lut = bytes(r.next(256) for _ in range(256)) if i % 4 == 2 or i % 4 == 3 else None
        out.append((env, vol, level, master, et, lut, r.next(256)))
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--module', default='nfs5.exe', choices=['Porsche.exe', 'nfs5.exe'])
    parser.add_argument('--game-dir', type=Path, default=ROOT / 'local/game')
    parser.add_argument('--out-dir', type=Path, required=True)
    args = parser.parse_args()
    module, data = load_module(args.module, args.game_dir)
    uc = machine(module, data)
    rows = ['env\tvol\tlevel\tmaster\tidx\tenv_table\tlut\tgain']
    for env, vol, level, master, et, lut, idx in cases():
        rec = CH + SLOT * 0x70
        uc.mem_write(CH, bytes(0x400))
        uc.mem_write(rec + 0x34, struct.pack('<i', env << 16))
        uc.mem_write(rec + 0x2c, struct.pack('<i', vol << 16))
        uc.mem_write(rec + 0x3c, bytes([level & 0xff]))
        uc.mem_write(rec + 0x4a, bytes([idx]))
        uc.mem_write(G_MASTER, bytes([master & 0xff]))
        uc.mem_write(rec + 0x5c, struct.pack('<I', TBL_ENV if et else 0))
        uc.mem_write(rec + 0x54, struct.pack('<I', TBL_LUT if lut else 0))
        if et:
            uc.mem_write(TBL_ENV, et)
        if lut:
            uc.mem_write(TBL_LUT - 128, lut)  # index (i8)gain: -128..127
        call(uc)
        gain = uc.mem_read(rec + 0x3d, 1)[0]
        rows.append('\t'.join([str(env), str(vol), str(level), str(master), str(idx),
                               et.hex() if et else '-', lut.hex() if lut else '-', str(gain)]))
    args.out_dir.mkdir(parents=True, exist_ok=True)
    (args.out_dir / 'voice-gain.tsv').write_text('\n'.join(rows) + '\n')
    print(f"{len(rows) - 1} calls ({module['file']}) -> {args.out_dir}")


if __name__ == '__main__':
    main()
