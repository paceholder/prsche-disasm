//! The sky-layer cell cull on edge inputs, recorded from nfs5.exe in Unicorn
//! (`scripts/research/replay-sky-draw.py --edges`, synthetic, `fixtures/sky-cull-edges.tsv`;
//! input sets of upstream runs 910 and 915):
//! - `plane`: the wedge planes 0x45aaf0 for half-FOVs {0, 37.5 +- 1 ulp, 100, -100, 1, NaN,
//!   -inf, denormal} x eight forward x / z pairs (signed zero, denormals, NaN, MAX):
//!   `sky_cull_planes`, bit for bit (a NaN angle takes the minimum); +inf and MAX are recorded
//!   but out of the x87 trig range (see the test);
//! - `visible`: the quad test 0x45abb0: cases 200-213 (one corner or one edge midpoint
//!   inside), the 10 x 10 grid of special values (+-0, denormals, +-inf, qNaN, sNaN, +-1) and
//!   case 500: `sky_cell_visible`, a NaN dot counting as inside;
//! - `tested`: which cells the layer draw 0x45bd40 tests, for camera heights (forward y) around
//!   the thresholds +-0.35 / +-0.4 / 0.5 and NaN / +-inf: `sky_cell_tested`; and the BASIC
//!   render 0x45b380 on a synthetic BasicSky layer (0x45adf0): `sky_basic_cell_tested`.
//!
//! Case 500 is the one known difference: its corners are near 2^25 and the f32 midpoint of our
//! port cancels the first dot to 0 where the original's x87 midpoint gives -0.125 (upstream C4,
//! precision only, not pursued: OpenSpec `upstream-cpp-precision` D1).
//!
//! Spec: upstream-cpp-sky 3.4.

use nfs_formats::{sky_basic_cell_tested, sky_cell_tested, sky_cell_visible, sky_cull_planes};

const EDGES: &str = include_str!("fixtures/sky-cull-edges.tsv");

fn hex(s: &str) -> u32 {
    u32::from_str_radix(s, 16).unwrap()
}

fn words(s: &str) -> Vec<u32> {
    s.split(',').map(hex).collect()
}

fn rows() -> impl Iterator<Item = (&'static str, &'static str, &'static str, &'static str)> {
    EDGES.lines().filter(|l| !l.starts_with('#') && !l.starts_with("kind\t")).map(|l| {
        let c: Vec<&str> = l.splitn(4, '\t').collect();
        (c[0], c[1], c[2], c[3])
    })
}

/// f32 bits compared with NaNs as a class (the x87 may quiet or keep a NaN payload).
fn same_bits(a: u32, b: u32) -> bool {
    let nan = |v: u32| f32::from_bits(v).is_nan();
    a == b || (nan(a) && nan(b))
}

#[test]
fn cull_planes_match_on_edge_inputs() {
    let (mut n, mut out_of_range) = (0, 0);
    for (_, _, key, out) in rows().filter(|r| r.0 == "plane") {
        let k = words(key);
        if k[0] == 0x7f80_0000 || k[0] == 0x7f7f_ffff {
            // +inf and MAX turn into a trig argument beyond 2^63, where x87 fsin / fcos return
            // the operand unchanged (C2 set; Unicorn also for inf, where hardware gives the
            // indefinite NaN). Not ported: no camera has such a field of view.
            out_of_range += 1;
            continue;
        }
        let (half_fov, fx, fz) = (f32::from_bits(k[0]), f32::from_bits(k[1]), f32::from_bits(k[2]));
        let ours = sky_cull_planes([fx, 0.0, fz], half_fov).map(f32::to_bits);
        let theirs = words(out);
        for i in 0..4 {
            assert!(same_bits(ours[i], theirs[i]), "{key}: plane word {i}: ours {:08x} original {:08x}", ours[i], theirs[i]);
        }
        n += 1;
    }
    assert_eq!((n, out_of_range), (10 * 8, 2 * 8));
}

#[test]
fn cell_visible_matches_on_edge_inputs() {
    let mut n = 0;
    for (_, case, key, out) in rows().filter(|r| r.0 == "visible") {
        let (p, c) = key.split_once(';').unwrap();
        let p = words(p);
        let c = words(c);
        let planes = [0, 1, 2, 3].map(|i| f32::from_bits(p[i]));
        let corners = [0, 1, 2, 3].map(|i| [f32::from_bits(c[2 * i]), f32::from_bits(c[2 * i + 1])]);
        let theirs = out == "1";
        let ours = sky_cell_visible(planes, corners);
        if case == "500" {
            // Known precision difference (module doc).
            assert!(theirs && !ours, "case 500 changed: ours {ours}, original {theirs}");
        } else {
            assert_eq!(ours, theirs, "case {case}: {key}");
        }
        n += 1;
    }
    assert_eq!(n, 1 + 4 + 4 + 100 + 1);
}

#[test]
fn cell_tested_matches_on_edge_heights() {
    let mut n = 0;
    for (_, _, key, out) in rows().filter(|r| r.0 == "tested") {
        let y = key.split(';').find_map(|f| f.strip_prefix("y=")).map(hex).map(f32::from_bits).unwrap();
        let basic = key.starts_with("45b380;");
        for (cell, c) in out.bytes().enumerate() {
            let ours = if basic { sky_basic_cell_tested(cell, y) } else { sky_cell_tested(cell, y) };
            assert_eq!(ours, c != b'n', "{key}: cell {cell} ({out})");
            n += 1;
        }
    }
    assert_eq!(n, 2 * 3 * 15 * 9);
}
