"""Record the original flare texture resolve: `FlareDb_ResolveTextures` 0x452120 (thiscall on a
flare entry: `[ecx]` = the `flare.dat` record, `+0x04/+0x08` its two texture FourCCs; results in
the entry's own `+0x04/+0x08`).

Executes nfs5.exe in Unicorn (render_harness.RenderMachine, FPU control word 0x027f). Runs the
original code unmodified:
- 0x452120 itself, the getters 0x45dd80 / 0x45cfb0 (globals 0x627e48 / 0x627e4c);
- the track sky FSH cache 0x460b10 -> 0x460b50 (40 slots: texture pointers `+0x08`, names `+0xa8`,
  6 bytes each), the archive lookup 0x53c680 and its FourCC read 0x56e2a8, on the real SHPI
  header and directory of the sky pack (`cache+4`);
- the slot texture getter 0x460c80 (`+0x198` handles);
- the global lookup 0x44d320 -> 0x44b830 on the registry `[0x613e04]` (the `common.fsh` registry
  built by 0x448b10; keys `(0, name)` as 0x44d270 passes them to 0x44d380, the name read by the
  original 0x537f60 from the real `common.fsh` directory). The red-black tree is built here as a
  balanced binary search tree with the original node layout (`+4` root in the head, `+8` left,
  `+0xc` right, `+0x10/+0x14` key, `+0x18` value, null children); the search result does not
  depend on the shape.

Stubbed: the texture constructor 0x44da10 (cdecl `(entry, 'SKY ', 1, [[0x628130]+0x74], 0)`),
which returns `0x70000000 | (entry - archive)`, i.e. the FSH directory offset of the entry. A
registry node's value is `0x60000000 + index` (directory index in the registry pack). Missing
is 0.

Output per case (one line): the sky directory (names as little-endian u32, offsets), the
registry names, the number of cache slots prefilled with sky entries 0..n-1, the tag pairs (raw
little-endian u32 as in `flare.dat`, resolved in order on one cache), the result pairs and the
number of occupied cache slots after.

- `--synthetic`: made-up packs (sky hit before the registry, case-sensitive names, duplicate sky
  names, a full cache returning slot 0, FourCCs with NUL bytes, an empty sky pack, `null`); no
  game data, the fixture can be committed.
- `--tracks`: every GameData/Track/Sky/*.fsh with the real `common.fsh` registry and every record
  of `Render/flare.dat`, fresh cache per track (game data: local/fixtures).

    python scripts/research/replay-flare-resolve.py --synthetic \
        --out iterations/012-campaign-fidelity/crates/nfs-assets/tests/fixtures/flare-resolve.tsv
    python scripts/research/replay-flare-resolve.py --game-dir local/game --tracks \
        --out local/fixtures/flare-resolve-tracks.tsv
"""
import argparse
from pathlib import Path
import random
import struct
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import render_harness as rh  # noqa: E402
from unicorn.x86_const import UC_X86_REG_ESP  # noqa: E402

RESOLVE = 0x452120
GET_NAME = 0x537f60
TEX_CTOR = 0x44da10
G_SKY_OWNER, G_SKY_CACHE, G_REGISTRY, G_RENDER = 0x627e48, 0x627e4c, 0x613e04, 0x628130
NULL_TAG = 0x6e756c6c

ENTRY, RECORD = rh.DATA + 0x100, rh.DATA + 0x200
CACHE = rh.DATA + 0x1000          # 0x198 + 40*4 bytes
OWNER, RENDER = rh.DATA + 0x2000, rh.DATA + 0x2100
REG, MAP, HEAD = rh.DATA + 0x2200, rh.DATA + 0x2240, rh.DATA + 0x2280
NODES = rh.DATA + 0x3000          # 0x20 bytes per node
SKY_ARCH = rh.DATA + 0x10000      # SHPI header + directory
REG_ARCH = rh.DATA + 0x20000


def refpack(d):
    if d[:2] != b'\x10\xfb' and not (len(d) > 1 and d[1] == 0xfb):
        return d
    import ai_harness
    return ai_harness.refpack(d)


def fsh_dir(data):
    d = refpack(data)
    n = struct.unpack_from('<I', d, 8)[0]
    return d[:16 + 8 * n]


def shpi(entries):
    """A synthetic SHPI header + directory: entries = [(name u32, offset)]."""
    out = b'SHPI' + struct.pack('<II', 16 + 8 * len(entries), len(entries)) + b'GIMX'
    return out + b''.join(struct.pack('<II', n, o) for n, o in entries)


def dir_entries(header):
    n = struct.unpack_from('<I', header, 8)[0]
    return [struct.unpack_from('<II', header, 16 + 8 * i) for i in range(n)]


class Machine:
    def __init__(self, game_dir):
        self.m = m = rh.RenderMachine(game_dir)
        m.stubs[TEX_CTOR] = ('Texture_Create 0x44da10', 0, self._tex_ctor)
        m.put_u32(G_SKY_OWNER, OWNER)
        m.put_u32(G_SKY_CACHE, CACHE)
        m.put_u32(G_RENDER, RENDER)
        m.put_u32(G_REGISTRY, REG)
        m.put_u32(REG + 8, MAP)
        m.put_u32(MAP, HEAD)
        self.ctor_calls = 0

    def _tex_ctor(self, m, _args):
        sp = m.uc.reg_read(UC_X86_REG_ESP)
        entry, kind, one, _fmt, zero = struct.unpack('<5I', m.get_bytes(sp + 4, 20))
        assert kind == 0x534b5920 and one == 1 and zero == 0, (hex(kind), one, zero)
        self.ctor_calls += 1
        return 0x70000000 | (entry - SKY_ARCH)

    def set_registry(self, header):
        """Registry keys (0, name) with the names read by the original 0x537f60."""
        m = self.m
        m.put_bytes(REG_ARCH, header)
        keys = []
        for i in range(struct.unpack_from('<I', header, 8)[0]):
            m.call(GET_NAME, REG_ARCH, i, rh.DATA + 0x80)
            keys.append((m.get_u32(rh.DATA + 0x80), 0x60000000 + i))
        keys.sort()
        nodes = iter(range(len(keys)))

        def build(lo, hi, parent):
            if lo >= hi:
                return 0
            mid = (lo + hi) // 2
            node = NODES + 0x20 * next(nodes)
            m.put_bytes(node, bytes(0x20))
            m.put_u32(node + 4, parent)
            m.put_u32(node + 0x10, 0)
            m.put_u32(node + 0x14, keys[mid][0])
            m.put_u32(node + 0x18, keys[mid][1])
            m.put_u32(node + 8, build(lo, mid, node))
            m.put_u32(node + 0xc, build(mid + 1, hi, node))
            return node
        m.put_bytes(HEAD, bytes(0x20))
        m.put_u32(HEAD + 4, build(0, len(keys), HEAD))
        return [k for k, _ in sorted(keys, key=lambda kv: kv[1])]

    def set_sky(self, header, prefill):
        m = self.m
        m.put_bytes(SKY_ARCH, header)
        m.put_bytes(CACHE, bytes(0x198 + 40 * 4))
        m.put_u32(CACHE + 4, SKY_ARCH)
        for i, (name, off) in enumerate(dir_entries(header)[:prefill]):
            m.put_u32(CACHE + 8 + 4 * i, SKY_ARCH + off)
            raw = struct.pack('<I', name).split(b'\0')[0] + b'\0'
            m.put_bytes(CACHE + 0xa8 + 6 * i, raw)

    def resolve(self, tags):
        m = self.m
        m.put_u32(ENTRY, RECORD)
        m.put_u32(RECORD + 4, tags[0])
        m.put_u32(RECORD + 8, tags[1])
        m.put_u32(ENTRY + 4, 0xcccccccc)
        m.put_u32(ENTRY + 8, 0xcccccccc)
        m.call(RESOLVE, ecx=ENTRY)
        return m.get_u32(ENTRY + 4), m.get_u32(ENTRY + 8)

    def used_slots(self):
        return sum(1 for i in range(40) if self.m.get_u32(CACHE + 8 + 4 * i))


def tag(s):
    """FourCC text as flare.dat stores it (reversed bytes, read little-endian)."""
    return struct.unpack('<I', s.encode('latin-1')[::-1])[0]


def name(s):
    """FSH directory name bytes read little-endian."""
    return struct.unpack('<I', s.encode('latin-1'))[0]


def run_case(mc, case, sky, registry, prefill, pairs):
    reg_names = mc.set_registry(registry)
    mc.set_sky(sky, prefill)
    outs = [mc.resolve(p) for p in pairs]
    ents = dir_entries(sky)
    hx = lambda vs: ','.join(f'{v:08x}' for v in vs) or '-'  # noqa: E731
    return '\t'.join([case, hx(n for n, _ in ents), hx(o for _, o in ents), hx(reg_names), str(prefill),
                      ','.join(f'{a:08x}:{b:08x}' for a, b in pairs),
                      ','.join(f'{a:08x}:{b:08x}' for a, b in outs), str(mc.used_slots())])


def synthetic(mc):
    reg = shpi([(name(n), 0x100 * (i + 1)) for i, n in
                enumerate(['spik', 'SHAD', 'FLR0', 'SUNA', 'BLUR', 'SPIK', '\xffZZZ', 'ZZZ\xff', 'AB\0\0'])])
    sky = lambda names: shpi([(name(n), 0x40 + 0x10 * i) for i, n in enumerate(names)])  # noqa: E731
    T = tag
    rows = []
    rows.append(run_case(mc, 'sky-before-registry', sky(['st1a', 'SUNA', 'hzcl']), reg, 0,
                         [(T('SUNA'), T('BLUR')), (T('SUNA'), T('null')), (T('hzcl'), T('lens'))]))
    rows.append(run_case(mc, 'case-sensitive', sky(['st1a', 'suna', 'hzcl']), reg, 0,
                         [(T('SUNA'), T('suna')), (T('spik'), T('SPIK')), (T('Spik'), T('null'))]))
    rows.append(run_case(mc, 'missing-and-null', sky(['st1a']), reg, 0,
                         [(T('lens'), T('null')), (T('null'), T('null')), (T('null'), T('FLR0'))]))
    rows.append(run_case(mc, 'duplicates', sky(['dupA', 'dupB', 'xxxx', 'dupB', 'dupA', 'only']), reg, 0,
                         [(T('dupB'), T('dupA')), (T('only'), T('xxxx'))]))
    rows.append(run_case(mc, 'duplicate-first', sky(['dupC', 'yyyy', 'dupC']), reg, 0,
                         [(T('dupC'), T('yyyy'))]))
    rows.append(run_case(mc, 'entry-zero', sky(['zero', 'one1']), reg, 0,
                         [(T('zero'), T('one1')), (T('zero'), T('nope'))]))
    many = [f'm{i:03d}' for i in range(45)]
    rows.append(run_case(mc, 'cache-full', sky(many), reg, 40,
                         [(T('m042'), T('m005')), (T('m039'), T('m044')), (T('SUNA'), T('m040'))]))
    rows.append(run_case(mc, 'cache-39', sky(many), reg, 39,
                         [(T('m042'), T('m043')), (T('m044'), T('m001'))]))
    rows.append(run_case(mc, 'nul-bytes', sky(['AB\0\0', 'A\0BC', 'Q\0\0\0']), reg, 0,
                         [(T('AB\0\0'), T('A\0BC')), (T('A\0XY'), T('Q\0\0\0')), (T('Q\0\0\0'), T('AB\0\0')),
                          (T('\0\0\0\0'), T('\0BCD'))]))
    rows.append(run_case(mc, 'nul-registry', sky(['st1a']), reg, 0,
                         [(T('AB\0\0'), T('ZZZ\xff')), (T('\xffZZZ'), T('\0\0\0\0'))]))
    rows.append(run_case(mc, 'empty-sky', shpi([]), reg, 0,
                         [(T('SUNA'), T('lens')), (T('BLUR'), T('FLR0'))]))
    rnd = random.Random(0x452120)
    pool = ['st1a', 'sc1a', 'SUNA', 'suna', 'BLUR', 'FLR0', 'FLR1', 'lens', 'null', 'hzcl', 'SHAD', 'spik', 'SPIK']
    for k in range(6):
        names = rnd.sample(pool[:-1], rnd.randint(0, 8))
        pairs = [(T(rnd.choice(pool)), T(rnd.choice(pool))) for _ in range(12)]
        rows.append(run_case(mc, f'random-{k}', sky(names), reg, rnd.randint(0, 3) if names else 0, pairs))
    return rows


def tracks(mc, game_dir):
    gd = game_dir / 'GameData'
    reg = fsh_dir((gd / 'Render/common.fsh').read_bytes())
    fl = (gd / 'Render/flare.dat').read_bytes()
    pairs = [struct.unpack_from('<II', fl, i + 4) for i in range(0, len(fl), 0x8c)]
    rows = []
    for p in sorted((gd / 'Track/Sky').iterdir(), key=lambda p: p.name.lower()):
        if p.suffix.lower() == '.fsh':
            rows.append(run_case(mc, p.stem.lower(), fsh_dir(p.read_bytes()), reg, 0, pairs))
    return rows


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--game-dir', type=Path, default=None)
    ap.add_argument('--out', type=Path, required=True)
    g = ap.add_mutually_exclusive_group(required=True)
    g.add_argument('--synthetic', action='store_true')
    g.add_argument('--tracks', action='store_true')
    args = ap.parse_args()
    mc = Machine(args.game_dir)
    rows = synthetic(mc) if args.synthetic else tracks(mc, args.game_dir or rh.ROOT / 'local/game')
    lines = ['# replay-flare-resolve.py: nfs5.exe 0x452120 FlareDb_ResolveTextures (sky FSH cache 0x460b50, '
             'registry 0x44d320); sky hit = 0x70000000|dir offset, registry = 0x60000000+index, missing = 0',
             'case\tsky_names\tsky_offsets\tregistry\tprefill\ttags\tout\tslots']
    lines += rows
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text('\n'.join(lines) + '\n', encoding='utf-8')
    print(f'{args.out}: {len(rows)} rows')


if __name__ == '__main__':
    main()
