"""Record the original voice ramp law by executing nfs5.exe x86 code.

Runs unchanged in Unicorn:
- Audio_FadeVoice 0x565dd0 (handle, ticks, target) with its leaves 0x589d20 (handle -> slot) and
  0x590340 (voices of the handle's group): every voice of the group gets
  +0x28 = target << 16 and +0x24 = (target << 16 - +0x2c) / max(ticks, 1);
- Audio_FadeStream 0x566ae0 (stream, ms, target): stores the target at stream +0xe4 and calls
  0x565dd0 on the stream's voice with ms / 10 ticks.
Stubbed: the library lock 0x5896d0 / 0x5896f0 (a critical section) and the stream lookup 0x566d60
(returns a synthetic stream record whose +8 is the voice handle).

Synthetic inputs only (no game data besides the executable); fixed LCG.

    python3 scripts/research/replay-voice-ramp.py --game-dir local/game \
        --out-dir iterations/012-campaign-fidelity/crates/nfs-assets/tests/fixtures

Writes voice-ramp.tsv: `voice <ticks> <target> <group voices> <cur...> | <ret> <(+0x28,+0x24)...>` and
`stream <ms> <target> <cur> | <ret> <e4> <+0x28> <+0x24>` rows.
"""
import argparse
import hashlib
import json
from pathlib import Path
import struct

from unicorn import Uc, UcError, UC_ARCH_X86, UC_MODE_32, UC_HOOK_CODE
from unicorn.x86_const import UC_X86_REG_EAX, UC_X86_REG_ESP, UC_X86_REG_EIP

ROOT = Path(__file__).resolve().parents[2]
FADE_VOICE, FADE_STREAM = 0x565dd0, 0x566ae0
G_CHANNELS, G_CHANNEL_COUNT, G_INIT = 0x6b4a00, 0x6b49a4, 0x6b499c
CH, STREAM = 0x2000000, 0x2008000
STACK_TOP, EXIT = 0x2110000, 0x2200000
N_CHANNELS = 16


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
        for addr, size in ((CH, 0x8000), (STREAM, 0x1000), (STACK_TOP - 0x10000, 0x10000), (EXIT, 0x1000)):
            uc.mem_map(addr, size)
        uc.mem_write(G_CHANNELS, struct.pack('<I', CH))
        uc.mem_write(G_CHANNEL_COUNT, struct.pack('<I', N_CHANNELS))
        uc.mem_write(G_INIT, bytes([1]))
        self.uc = uc
        self.stubs = {0x5896d0: lambda a: 0, 0x5896f0: lambda a: 0, 0x566d60: lambda a: STREAM}
        uc.hook_add(UC_HOOK_CODE, self.hook, begin=0x565000, end=0x58a000)

    def hook(self, uc, address, size, user):
        stub = self.stubs.get(address)
        if stub is None:
            return
        esp = uc.reg_read(UC_X86_REG_ESP)
        ret_addr, = struct.unpack('<I', uc.mem_read(esp, 4))
        uc.reg_write(UC_X86_REG_EAX, stub(None) & 0xffffffff)
        uc.reg_write(UC_X86_REG_ESP, esp + 4)
        uc.reg_write(UC_X86_REG_EIP, ret_addr)

    def call(self, entry, *args):
        uc = self.uc
        sp = STACK_TOP - 0x100
        uc.mem_write(sp, struct.pack('<I' + 'i' * len(args), EXIT, *args))
        uc.reg_write(UC_X86_REG_ESP, sp)
        try:
            uc.emu_start(entry, EXIT, count=100_000)
        except UcError as error:
            raise RuntimeError(f'emulation failed at {uc.reg_read(UC_X86_REG_EIP):08x}: {error}')
        if uc.reg_read(UC_X86_REG_EIP) != EXIT:
            raise RuntimeError('instruction budget exhausted')
        return struct.unpack('<i', struct.pack('<I', uc.reg_read(UC_X86_REG_EAX)))[0]

    def voices(self, slots, curs, group):
        """Active voices at `slots` with volume words `curs`; group id `group` (0 = single)."""
        self.uc.mem_write(CH, bytes(0x70 * N_CHANNELS))
        for slot, cur in zip(slots, curs):
            rec = CH + slot * 0x70
            self.uc.mem_write(rec, struct.pack('<I', 0x300 + slot))  # handle, low byte = slot
            self.uc.mem_write(rec + 0xf, bytes([1]))
            self.uc.mem_write(rec + 0x1e, bytes([group]))
            self.uc.mem_write(rec + 0x2c, struct.pack('<i', cur))

    def read(self, slot):
        return struct.unpack('<ii', self.uc.mem_read(CH + slot * 0x70 + 0x24, 8))


class Lcg:
    def __init__(self, seed):
        self.s = seed

    def next(self, n):
        self.s = (self.s * 1103515245 + 12345) & 0x7fffffff
        return (self.s >> 8) % n


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--module', default='nfs5.exe', choices=['Porsche.exe', 'nfs5.exe'])
    parser.add_argument('--game-dir', type=Path, default=ROOT / 'local/game')
    parser.add_argument('--out-dir', type=Path, required=True)
    args = parser.parse_args()
    module, data = load_module(args.module, args.game_dir)
    m = Machine(module, data)
    r = Lcg(607)
    rows = []
    ticks_list = [-100, -1, 0, 1, 2, 3, 5, 7, 25, 50, 100, 1000, 0x7fffffff]
    targets = [-1, 0, 1, 64, 79, 127, 128, -128, 32767, -32768]
    curs = [0, 1 << 16, 127 << 16, 64 << 16, -(1 << 16), 0x7fffffff, -0x80000000, 12345]
    cases = [(t, g, [c]) for t in ticks_list for g in targets for c in curs]
    for _ in range(600):
        n = 1 + r.next(3)
        cases.append((r.next(3000) - 100, r.next(400) - 200,
                      [r.next(1 << 31) * 2 + r.next(2) - (1 << 31) if r.next(4) == 0 else r.next(128) << 16
                       for _ in range(n)]))
    for ticks, target, cs in cases:
        slots = [3, 7, 11][:len(cs)]
        group = 5 if len(cs) > 1 else 0
        m.voices(slots, cs, group)
        ret = m.call(FADE_VOICE, 0x300 + slots[0], ticks, target)
        out = [f'{a},{b}' for b, a in (m.read(s) for s in slots)]
        rows.append('\t'.join(['voice', str(ticks), str(target), str(len(cs))] + [str(c) for c in cs] +
                              [str(ret)] + out))
    # Unknown handle and the not-initialised library.
    m.voices([3], [0], 0)
    rows.append('\t'.join(['voice', '5', '-1', '0', str(m.call(FADE_VOICE, 0x305, 5, -1))]))
    for ms in [-25, -10, -9, 0, 1, 5, 9, 10, 11, 15, 19, 20, 99, 100, 200, 300, 500, 1000, 1234, 100000] + \
            [r.next(5000) for _ in range(100)]:
        for target, cur in ((0, 127 << 16), (127, 0), (79, 64 << 16), (-1, 100 << 16)):
            m.voices([4], [cur], 0)
            m.uc.mem_write(STREAM, bytes(0x100))
            m.uc.mem_write(STREAM + 8, struct.pack('<I', 0x304))
            ret = m.call(FADE_STREAM, 1, ms, target)
            e4 = struct.unpack('<b', m.uc.mem_read(STREAM + 0xe4, 1))[0]
            step, tgt = m.read(4)
            rows.append('\t'.join(['stream', str(ms), str(target), str(cur), str(ret), str(e4), str(tgt), str(step)]))
    args.out_dir.mkdir(parents=True, exist_ok=True)
    (args.out_dir / 'voice-ramp.tsv').write_text('\n'.join(rows) + '\n')
    print(f"{len(rows)} calls ({module['file']}) -> {args.out_dir}")


if __name__ == '__main__':
    main()
