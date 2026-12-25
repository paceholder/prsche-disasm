"""Record the generator seeding of render init: `0x44f240` (called by render init 0x468fb0 at
0x46906a, before the sky manager and the weather systems are built).

0x44f240 clears `[0x5ce938]`, saves `s = 0x538040()`, seeds the game generator with 0x3039
(0x538110), fills 267 gradients at 0x619804 (`f32((u·2^-32 − 0.5)·2)`, u = the raw draw), an
identity permutation of 4096 words at 0x619c30 shuffled from slot 4095 down to 0 with
`j = draw & 0xfff`, and re-seeds the generator with `s`.

Executes nfs5.exe in Unicorn (render_harness.RenderMachine) at x87 control word 0x27f. Per case
the six generator words `[0x5de910..0x5de924]` start at a given state (the data-section state
`GameRand_Seed(0)`, states after a seed and some draws, random states, carry edge cases); the
row holds the state after the call and, for the first cases, the gradient and permutation
tables. Synthetic input only: the fixture is committed.

    python scripts/research/replay-render-init-seed.py \
        --out iterations/012-campaign-fidelity/crates/nfs-assets/tests/fixtures/render-init-seed.tsv
"""
import argparse
from pathlib import Path
import random
import struct
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import render_harness as rh  # noqa: E402

RENDER_SEED, SEED, NEXT = 0x44f240, 0x538110, 0x538040
G_RNG, G_FLAG, GRADIENTS, PERMUTATION = 0x5de910, 0x5ce938, 0x619804, 0x619c30
FULL_TABLES = 4


def states():
    out = [('data-section', None, 0)]
    for seed, draws in ((0, 1), (0x3039, 0), (1577836800, 0), (1577836800, 37), (0xffffffff, 5),
                        (0x6a2f1c00, 1000)):
        out.append((f'seed {seed:#x} + {draws} draws', seed, draws))
    rnd = random.Random(0x44f240)
    for i in range(40):
        out.append((f'random {i}', [rnd.getrandbits(32) for _ in range(6)], 0))
    # Carry chains: low words at the wrap.
    out.append(('carry 1', [1, 2, 3, 4, 0xffffffff, 0xffffffff], 0))
    out.append(('carry 2', [0, 0xffffffff, 0xffffffff, 0xffffffff, 0xffffffff, 0xffffffff], 0))
    out.append(('zero', [0, 0, 0, 0, 0, 0], 0))
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--game-dir', type=Path, default=None)
    ap.add_argument('--out', type=Path, required=True)
    args = ap.parse_args()
    m = rh.RenderMachine(args.game_dir, fpcw=0x027f)
    shipped = m.get_bytes(G_RNG, 24)
    rows = []
    for cid, (name, init, draws) in enumerate(states()):
        m.put_bytes(G_RNG, shipped)
        if isinstance(init, list):
            m.put_bytes(G_RNG, struct.pack('<6I', *init))
        elif init is not None:
            m.call(SEED, init)
        for _ in range(draws):
            m.call(NEXT)
        start = struct.unpack('<6I', m.get_bytes(G_RNG, 24))
        m.put_u32(G_FLAG, 0x12345678)
        m.call(RENDER_SEED, budget=5_000_000)
        after = struct.unpack('<6I', m.get_bytes(G_RNG, 24))
        out = (f'start={",".join(f"{v:08x}" for v in start)};after={",".join(f"{v:08x}" for v in after)};'
               f'flag={m.get_u32(G_FLAG):08x}')
        if cid < FULL_TABLES:
            out += f';gradients={m.get_bytes(GRADIENTS, 267 * 4).hex()};permutation={m.get_bytes(PERMUTATION, 8192).hex()}'
        rows.append(('case', cid, name, out))
    lines = ['# replay-render-init-seed.py: nfs5.exe 0x44f240 render-init seeding at CW 0x27f '
             '(synthetic generator states; tables as little-endian memory bytes)', 'kind\tcase\tname\tout']
    lines += ['\t'.join(str(c) for c in r) for r in rows]
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text('\n'.join(lines) + '\n', encoding='utf-8')
    print(f'{args.out}: {len(rows)} rows')


if __name__ == '__main__':
    main()
