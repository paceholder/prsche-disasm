#!/usr/bin/env python3
"""Record the original track-object query 0x473870 by executing nfs5.exe x86 code.

`0x473870(pos, r)` (cdecl, one call site: Car_CollideTrackObjects 0x498de0 at
0x498e06 with pos = car+0x330, r = 5.0) walks the retained scene tree
`*([0x628960]+0x24)`: the leaves of `0x484630(pos, 3.0, out)` in collector
order, and in each leaf with a record vector `+0x14` the 8-byte records of
type byte 0 (cylinder/box special objects); `0x486510` (thiscall on the
object, (pos, r)) is the 5 m XZ bounds test. Passing object pointers are
appended (0x47fb80) to a vector allocated on the first hit; NULL without one.
No dedup: an object held by k leaves appears k times.

Scenes are synthetic (no game data): type-1 polygons (original constructors
triangle 0x485c50 / quad 0x4853c0), type-2 EDG records (original constructor
0x485100) and type-0 special objects (vtable 0x5b490c cylinder / 0x5b4938
box, type byte +4 = 0 and bounds +8..+0x1f written directly, as 0x486340
leaves them; the callbacks 0x486490 / 0x486560 used by 0x484320 run as is).
They are inserted with the original tree 0x483800 (half extent 8192, 15
levels) / 0x484ae0 in an interleaved article-like order (polygons and
specials mixed, EDG after, as 0x48839f/0x4883bc/0x4883f5), then queried.

Harness (replay-road-support.py SupportRecorder, x87 control word 0x27f):
heap allocators and the node pool refill are harness services, critical
sections 0x5322b0/0x5322c0 are no-ops; everything else runs unmodified.

Output (committed with the engine tests, synthetic only):
- track-query-trees.tsv: per scene the records (f32 bit patterns), the
  insertion order and the tree snapshot `code:childmask:records` per node
  in depth-first slot order (`-` = no record vector, `_` = empty vector).
- track-query-calls.tsv: per call the position, r and the returned object
  list (object indices with duplicates, `-` = NULL vector).

    python3 scripts/research/replay-track-query.py --game-dir local/game \\
        --out-dir iterations/012-campaign-fidelity/crates/nfs-assets/tests/fixtures
"""
import argparse
import importlib.util
import math
from pathlib import Path
import random
import struct

HERE = Path(__file__).resolve().parent
_spec = importlib.util.spec_from_file_location('rsupport', HERE / 'replay-road-support.py')
rs = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(rs)
vh = rs.vh
f32 = vh.f32

QUERY = 0x473870
EDGE_NEW = 0x485100
VT_CYL, VT_BOX = 0x5b490c, 0x5b4938
STRIDE = 0x80
POS = vh.SCRATCH + 0x3000


def bits(x):
    return struct.unpack('<I', struct.pack('<f', x))[0]


def hexes(values):
    return ','.join(f'{bits(v):08x}' for v in values)


class QueryRecorder(rs.SupportRecorder):
    def build(self, polygons, objects, order):
        """polygons: [(points, flags)]; objects: [('e', word, a, b) | ('c'|'b', lo, hi)];
        order: labels 'p<i>' / 'o<i>'."""
        m = self.m
        self.poly_base = self.alloc(len(polygons) * STRIDE)
        self.obj_base = self.alloc(max(1, len(objects)) * STRIDE)
        verts = self.alloc(len(polygons) * 0x40 + 0x40)
        ptrs, colours, source = self.alloc(0x10), self.alloc(0x10), self.alloc(0x20)
        for i, (pts, flags) in enumerate(polygons):
            vb = verts + i * 0x40
            for k, p in enumerate(pts):
                m.put(vb + 16 * k, *p, 0.0)
                m.put_u32(ptrs + 4 * k, vb + 16 * k)
            m.put_bytes(colours, bytes(8))
            m.call_thiscall(rs.TRI_NEW if len(pts) == 3 else rs.QUAD_NEW,
                            self.poly_base + i * STRIDE, ptrs, colours, flags)
        constructed = []
        for i, o in enumerate(objects):
            addr = self.obj_base + i * STRIDE
            if o[0] == 'e':
                _, word, a, b = o
                m.put(source, *a, 0.0, *b, 0.0)
                m.call_thiscall(EDGE_NEW, addr, source, word)
                constructed.append(list(m.get(addr + 0xc, 3)) + list(m.get(addr + 0x1c, 3)))
            else:
                kind, lo, hi = o
                m.uc.mem_write(addr, bytes(STRIDE))
                m.put_u32(addr, VT_CYL if kind == 'c' else VT_BOX)
                m.put_bytes(addr + 4, b'\0')
                m.put(addr + 8, *lo, *hi)
                constructed.append(list(lo) + list(hi))
        tree = self.alloc(8)
        m.call_thiscall(rs.TREE_NEW, tree, bits(8192.0), 15, budget=10_000_000)
        self.root = m.get_u32(tree)
        for label in order:
            m.call_thiscall(rs.TREE_INSERT, self.root, self.address(label), budget=50_000_000)
        scene = self.alloc(0x40)
        m.put_u32(scene + 0x24, tree)
        m.put_u32(rs.SCENE_PTR, scene)
        self.kinds = {self.poly_base + i * STRIDE: (f'p{i}', 1) for i in range(len(polygons))}
        self.kinds.update({self.obj_base + i * STRIDE: (f'o{i}', 2 if o[0] == 'e' else 0)
                           for i, o in enumerate(objects)})
        return constructed

    def address(self, label):
        i = int(label[1:])
        return (self.poly_base if label[0] == 'p' else self.obj_base) + i * STRIDE

    def snapshot(self):
        m = self.m
        rows = []

        def visit(node):
            code = m.get_u32(node)
            children = [m.get_u32(node + 4 + 4 * k) for k in range(4)]
            vector = m.get_u32(node + 0x14)
            records = '-'
            if vector:
                begin, end = m.get_u32(vector), m.get_u32(vector + 4)
                labels = []
                for a in range(begin, end, 8):
                    kind, obj = m.get_bytes(a, 1)[0], m.get_u32(a + 4)
                    label, expected = self.kinds[obj]
                    if kind != expected:
                        raise RuntimeError(f'record {label}: type {kind}, expected {expected}')
                    labels.append(label)
                records = ','.join(labels) or '_'
            mask = sum(1 << k for k, c in enumerate(children) if c)
            rows.append(f'{code}:{mask}:{records}')
            for c in children:
                if c:
                    visit(c)
        visit(self.root)
        return ';'.join(rows)

    def query(self, pos, r):
        m = self.m
        m.put(POS, *pos)
        vector = m.call(QUERY, POS, bits(r), budget=20_000_000)
        if not vector:
            return '-'
        begin, end = m.get_u32(vector), m.get_u32(vector + 4)
        out = []
        for a in range(begin, end, 4):
            label, kind = self.kinds[m.get_u32(a)]
            if kind != 0:
                raise RuntimeError('query returned a non-special record')
            out.append(label[1:])
        if not out:
            raise RuntimeError('allocated empty result vector')
        return ','.join(out)


# -- synthetic scenes ----------------------------------------------------------
def tri(x, z, s, y=0.0):
    return ([(f32(x), f32(y), f32(z)), (f32(x + s), f32(y + 0.5), f32(z)), (f32(x), f32(y + 1.0), f32(z + s))], 1)


def quad(x, z, sx, sz, y=0.0):
    return ([(f32(x), f32(y), f32(z)), (f32(x), f32(y), f32(z + sz)), (f32(x + sx), f32(y + 0.5), f32(z + sz)),
             (f32(x + sx), f32(y + 0.5), f32(z))], 1)


def cylinder(cx, cz, half=0.5, y=0.0):
    return ('c', (f32(cx - half), f32(y - 1.0), f32(cz - half)), (f32(cx + half), f32(y + 1.0), f32(cz + half)))


def box(cx, cz, hx, hz, yaw=0.0, y=0.0):
    c, s = math.cos(yaw), math.sin(yaw)
    xs = [cx + c * sx * hx + s * sz * hz for sx in (-1, 1) for sz in (-1, 1)]
    zs = [cz - s * sx * hx + c * sz * hz for sx in (-1, 1) for sz in (-1, 1)]
    return ('b', (f32(min(xs)), f32(y - 1.0), f32(min(zs))), (f32(max(xs)), f32(y + 3.0), f32(max(zs))))


def edge(rng, x, z, word):
    a = rng.uniform(0, 2 * math.pi)
    length = rng.uniform(4, 10)
    return ('e', word, (f32(x), 0.0, f32(z)),
            (f32(x + length * math.cos(a)), f32(rng.uniform(0, 2)), f32(z + length * math.sin(a))))


def interleave(rng, polygons, specials, edges, objects_offset):
    """Article order: runs of polygons with a special after some of them, EDG last."""
    order = []
    p = list(range(len(polygons)))
    s = list(range(len(specials)))
    while p or s:
        run = rng.randrange(1, 12)
        order += [f'p{i}' for i in p[:run]]
        p = p[run:]
        if s and (not p or rng.random() < 0.5):
            order.append(f'o{objects_offset + s.pop(0)}')
    order += [f'o{i}' for i in range(len(edges))]
    return order


def probes(rng, specials, offset, extra):
    """Points 3..6 m off each special's bounds (shared leaf vs not), inside, and extras."""
    out = []
    for k, (_, lo, hi) in enumerate(specials):
        cx, cz = (lo[0] + hi[0]) / 2, (lo[2] + hi[2]) / 2
        out.append((f32(cx), f32(0.5), f32(cz)))
        for d in (3.0, 4.0, 4.9, 5.0, 5.1, 6.0):
            side = rng.randrange(4)
            if side == 0:
                p = (hi[0] + d, cz)
            elif side == 1:
                p = (lo[0] - d, cz)
            elif side == 2:
                p = (cx, hi[2] + d)
            else:
                p = (cx, lo[2] - d)
            out.append((f32(p[0]), f32(0.5), f32(p[1])))
    return out + extra


def scene_dense(rng):
    polygons = []
    for gx in range(16):
        for gz in range(16):
            x, z = gx * 4 + rng.uniform(0, 1.5), gz * 4 + rng.uniform(0, 1.5)
            polygons.append(tri(x, z, rng.uniform(1, 2.5)) if rng.random() < 0.8 else
                            quad(x, z, rng.uniform(1, 2.5), rng.uniform(1, 2.5)))
    # A vertex exactly on the root split line x = 0 (the -X quadrant child is allocated
    # by the inclusive child filter, then refused by 0x484320: a leaf without records).
    polygons.append(tri(0.0, 70.0, 2.0))
    specials = []
    for k in range(28):
        x, z = rng.uniform(2, 62), rng.uniform(2, 62)
        specials.append(cylinder(x, z, rng.choice([0.25, 0.5, 1.0])) if k % 2 else
                        box(x, z, rng.uniform(0.5, 3), rng.uniform(0.5, 3), rng.uniform(0, math.pi)))
    # On cell lines (16 m cells after the splits), a long wall over many cells,
    # two objects sharing a cell and one alone.
    specials += [box(16.0, 20.0, 1.0, 1.0), box(32.0, 32.0, 2.0, 2.0), cylinder(48.0, 8.0, 0.5),
                 ('b', (f32(32.0), f32(-1), f32(40.0)), (f32(34.0), f32(3), f32(42.0))),
                 box(30.0, 30.0, 0.3, 26.0), box(4.0, 58.0, 25.0, 0.4, 0.3),
                 cylinder(80.0, 80.0, 0.5), cylinder(83.5, 80.0, 0.5)]
    edges = [edge(rng, rng.uniform(0, 64), rng.uniform(0, 64), 10 + k) for k in range(30)]
    objects = edges + specials
    order = interleave(rng, polygons, specials, edges, len(edges))
    extra = [(f32(x), f32(0.5), f32(z)) for x, z in
             [(16.0, 16.0), (32.0, 32.0), (16.0, 40.0), (48.0, 48.0), (0.0, 0.0), (-1.0, 70.0),
              (-0.5, 10.0), (64.0, 64.0), (500.0, 500.0), (-500.0, -500.0), (81.75, 80.0), (78.0, 80.0)]]
    extra += [(f32(rng.uniform(-8, 72)), f32(rng.uniform(-1, 3)), f32(rng.uniform(-8, 72))) for _ in range(120)]
    queries = probes(rng, specials, len(edges), extra)
    return polygons, objects, order, queries


def scene_leaf(rng):
    polygons = [tri(rng.uniform(-20, 20), rng.uniform(-20, 20), 3.0) for _ in range(12)]
    specials = [cylinder(0.0, 0.0), box(8.0, 0.0, 1.0, 2.0, 0.4), cylinder(-6.0, 9.0, 0.25)]
    edges = [edge(rng, rng.uniform(-10, 10), rng.uniform(-10, 10), 7) for _ in range(4)]
    objects = edges + specials
    order = interleave(rng, polygons, specials, edges, len(edges))
    extra = [(f32(rng.uniform(-30, 30)), 0.0, f32(rng.uniform(-30, 30))) for _ in range(30)]
    extra += [(f32(4.0), 0.0, f32(0.0)), (f32(1000.0), 0.0, f32(1000.0))]
    return polygons, objects, order, probes(rng, specials, len(edges), extra)


def scene_boundary(rng):
    """Root split at x = 0 / z = 0 with every record on the + side; specials with a lower
    bound exactly 0 make the inclusive child filter allocate the - children, which
    0x484320 then refuses: leaves without a record vector."""
    polygons = [tri(rng.uniform(1, 40), rng.uniform(1, 40), 2.0) for _ in range(50)]
    specials = [('b', (f32(0.0), f32(-1), f32(10.0)), (f32(2.0), f32(3), f32(12.0))),
                ('c', (f32(20.0), f32(-1), f32(0.0)), (f32(21.0), f32(1), f32(1.0))),
                cylinder(10.0, 10.0)]
    objects = specials
    order = interleave(rng, polygons, specials, [], 0)
    extra = [(f32(x), 0.5, f32(z)) for x, z in
             [(-1.0, 11.0), (-4.0, 11.0), (-6.0, 11.0), (20.5, -1.0), (20.5, -4.5), (-1.0, -1.0), (-2.0, -2.0)]]
    return polygons, objects, order, probes(rng, specials, 0, extra)


def scene_empty(rng):
    """Polygons only: every call returns NULL."""
    polygons = [tri(rng.uniform(-50, 50), rng.uniform(-50, 50), 4.0) for _ in range(60)]
    order = [f'p{i}' for i in range(len(polygons))]
    queries = [(f32(rng.uniform(-50, 50)), 0.0, f32(rng.uniform(-50, 50))) for _ in range(10)]
    return polygons, [], order, queries


SCENES = [('dense', scene_dense), ('leaf', scene_leaf), ('boundary', scene_boundary), ('empty', scene_empty)]
RADII = (5.0, 5.0, 2.0)


def record(game_dir):
    rec = QueryRecorder(game_dir)
    trees, calls = [], []
    for seed, (name, build) in enumerate(SCENES):
        rng = random.Random(0x473870 + seed)
        polygons, objects, order, queries = build(rng)
        constructed = rec.build(polygons, objects, order)
        for o, c in zip(objects, constructed):
            want = list(o[2]) + list(o[3]) if o[0] == 'e' else list(o[1]) + list(o[2])
            if [f32(v) for v in want] != c:
                raise RuntimeError(f'{name}: constructor changed an object {o} -> {c}')
        snapshot = rec.snapshot()
        poly_text = '/'.join(hexes([v for p in pts for v in p]) for pts, _ in polygons)
        obj_text = '/'.join(f'{o[0]}:{o[1]}:' + hexes(list(o[2]) + list(o[3])) if o[0] == 'e' else
                            f'{o[0]}:' + hexes(list(o[1]) + list(o[2])) for o in objects) or '-'
        trees.append([('scene', name), ('polygons', poly_text), ('objects', obj_text),
                      ('order', ','.join(order)), ('tree', snapshot)])
        for k, pos in enumerate(queries):
            for r in (RADII if name == 'dense' and k % 5 == 0 else (5.0,)):
                calls.append([('scene', name), ('pos', hexes(pos)), ('r', hexes([r])),
                              ('objects', rec.query(pos, r))])
    return trees, calls


def main():
    parser = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    parser.add_argument('--game-dir', type=Path, default=vh.ROOT / 'local/game')
    parser.add_argument('--out-dir', type=Path, required=True)
    args = parser.parse_args()
    runs = [record(args.game_dir) for _ in range(2)]
    if runs[0] != runs[1]:
        raise RuntimeError('non-deterministic recording')
    trees, calls = runs[0]
    note = 'generated by scripts/research/replay-track-query.py (deterministic across two runs; synthetic scenes)'
    vh.write_tsv(args.out_dir / 'track-query-trees.tsv', trees, [
        note, 'retained scene tree 0x483800/0x484ae0 with polygons (p), EDG (o, e:word:A,B) and '
        'specials (o, c|b: lower,upper); f32 bit patterns; tree = code:childmask:records per node'])
    vh.write_tsv(args.out_dir / 'track-query-calls.tsv', calls, [
        note, '0x473870(pos, r): object indices in returned order with duplicates; - = NULL'])
    dups = sum(1 for row in calls if row[3][1] != '-' and len(row[3][1].split(',')) != len(set(row[3][1].split(','))))
    hits = sum(1 for row in calls if row[3][1] != '-')
    print(f'{len(trees)} trees, {len(calls)} calls, {hits} non-null, {dups} with duplicates')


if __name__ == '__main__':
    main()
