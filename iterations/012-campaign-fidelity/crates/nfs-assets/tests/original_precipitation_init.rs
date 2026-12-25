//! Precipitation init against the original: `Precipitation::new` (`Precip_Ctor` 0x456ed0) for
//! snow and rain, then `fill` (`Weather_Fill` 0x459260), replayed on
//! `fixtures/precipitation-init.tsv`, recorded by `scripts/research/replay-precipitation-init.py`
//! (Unicorn, x87 CW 0x27f; 4 counts x 13 snow/rain levels including a NaN snow sample, given
//! game-generator and particle-LCG states).
//!
//! Also the windscreen drop object (`ScreenDrops`): its quad (0x4577a0 → 0x457920, the
//! render-init quad of 0x458c90, shuffled copies and synthetic quads) and the reset 0x4581a0 /
//! 0x4583f0 that ends 0x459260.
//!
//! Exact: flutter phases, the game generator after each constructor and at the end, the
//! particle LCG state, slot counts and targets, active flags, the sorted quad points, the drop
//! snow-only flag.
//! Tolerance: quad fields within 2e-6 (f32 chain; the original keeps x87 intermediates),
//! positions within 1e-5 (the port computes `r·range·2^-16 + min` in f32, the
//! original at double precision, rounded once); the flutter sine table within 2e-6 (task 3.1
//! not pursued: f32 sine of `i/128·τ` instead of `fsin` of `f32(i/128)·0x401921fb20000000`).
//!
//! Spec: weather "Snow and rain boxes".

use std::collections::HashMap;

use nfs_assets::particles::ParticleRandom;
use nfs_assets::precipitation::{GameRandom, Precipitation, RAIN, SNOW};
use nfs_assets::screen_drops::ScreenDrops;

const RECORDING: &str = include_str!("fixtures/precipitation-init.tsv");

fn fields(s: &str) -> HashMap<&str, &str> {
    s.split(';').filter_map(|kv| kv.split_once('=')).collect()
}

fn words(s: &str) -> Vec<u32> {
    if s.is_empty() {
        return Vec::new();
    }
    s.split(',').map(|v| u32::from_str_radix(v, 16).unwrap()).collect()
}

fn f(s: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(s, 16).unwrap())
}

struct Case {
    rng: GameRandom,
    lcg: ParticleRandom,
    snow: f32,
    rain: f32,
    systems: Vec<Precipitation>,
    quad: [[f32; 4]; 4],
    drops: Option<ScreenDrops>,
}

fn check_system(case: usize, name: &str, s: &Precipitation, out: &HashMap<&str, &str>) {
    let count: usize = out["count"].parse().unwrap();
    let target: usize = out["target"].parse().unwrap();
    assert_eq!(s.counts(), (count, target), "case {case} {name}: count, target");
    let phases: Vec<i32> = words(out["phases"]).iter().map(|&w| w as i32).collect();
    assert_eq!(s.phases().to_vec(), phases, "case {case} {name}: phases");
    let flags = out["flags"];
    let pos = words(out["pos"]);
    for i in 0..count {
        let (active, p) = s.slot(i);
        assert_eq!(active, &flags[2 * i..2 * i + 2] == "01", "case {case} {name}: flag {i}");
        for k in 0..3 {
            let orig = f32::from_bits(pos[3 * i + k]);
            assert!((p[k] - orig).abs() <= 1e-5, "case {case} {name}: slot {i}.{k} ours {} orig {}", p[k], orig);
        }
    }
}

#[test]
fn precipitation_init_matches_the_original() {
    let mut cases: HashMap<usize, Case> = HashMap::new();
    let (mut ctors, mut fills, mut ends, mut drops_checked) = (0, 0, 0, 0);
    for line in RECORDING.lines().filter(|l| !l.starts_with('#') && !l.starts_with("kind\t")) {
        let c: Vec<&str> = line.splitn(4, '\t').collect();
        let (kind, id, key, out) = (c[0], c[1].parse::<usize>().unwrap(), c[2], fields(c[3]));
        match kind {
            "case" => {
                let w = words(out["rng"]);
                cases.insert(
                    id,
                    Case {
                        rng: GameRandom::from_state([w[0], w[1], w[2], w[3], w[4], w[5]]),
                        lcg: ParticleRandom::from_state(u32::from_str_radix(out["lcg"], 16).unwrap(), 123_456_789),
                        snow: f(out["snow"]),
                        rain: f(out["rain"]),
                        systems: Vec::new(),
                        quad: {
                            let q: Vec<f32> = words(out["quad"]).iter().map(|&w| f32::from_bits(w)).collect();
                            std::array::from_fn(|i| std::array::from_fn(|k| q[4 * i + k]))
                        },
                        drops: None,
                    },
                );
                let count: f32 = out["count"].parse().unwrap();
                let cs = cases.get_mut(&id).unwrap();
                for cfg in [SNOW, RAIN] {
                    let cfg = nfs_assets::precipitation::PrecipitationConfig { count, ..cfg };
                    let s = Precipitation::new(cfg, &mut cs.rng);
                    cs.systems.push(s);
                }
            }
            "ctor" => {
                // Replay the constructors one by one to compare the generator after each.
                let cs = cases.get_mut(&id).unwrap();
                let i = if key == "snow" { 0 } else { 1 };
                let phases: Vec<i32> = words(out["phases"]).iter().map(|&w| w as i32).collect();
                assert_eq!(cs.systems[i].phases().to_vec(), phases, "case {id} {key}: ctor phases");
                if let Some(sine) = out.get("sine") {
                    for (k, w) in words(sine).iter().enumerate() {
                        let d = (cs.systems[0].sine_table()[k] - f32::from_bits(*w)).abs();
                        assert!(d <= 2e-6, "sine {k}: {d}");
                    }
                }
                if i == 1 {
                    assert_eq!(cs.rng.state().to_vec(), words(out["rng"]), "case {id}: generator after the ctors");
                }
                ctors += 1;
            }
            "fill" => {
                let cs = cases.get_mut(&id).unwrap();
                if key == "snow" {
                    let (snow, rain) = (cs.snow, cs.rain);
                    let Case { systems, lcg, rng, .. } = cs;
                    systems[0].fill(snow, lcg, rng);
                    systems[1].fill(rain, lcg, rng);
                }
                let i = if key == "snow" { 0 } else { 1 };
                check_system(id, key, &cs.systems[i], &out);
                fills += 1;
            }
            "quad" => {
                let cs = cases.get_mut(&id).unwrap();
                let d = ScreenDrops::new(cs.quad);
                let w: Vec<f32> = words(out["fields"]).iter().map(|&w| f32::from_bits(w)).collect();
                let q = &d.quad;
                let pts: Vec<f32> = q.points.iter().flatten().copied().collect();
                assert_eq!(pts, w[..16].to_vec(), "case {id}: sorted quad points");
                let ours: Vec<f32> = [&q.normal[..], &q.centre[..], &[q.width, q.height], &q.down[..], &q.across[..]]
                    .concat()
                    .into_iter()
                    .chain(q.origin.iter().copied())
                    .chain(q.origin_quarter.iter().copied())
                    .chain(q.bounds.iter().copied())
                    .chain([q.scale])
                    .collect();
                for (k, (a, b)) in ours.iter().zip(&w[16..]).enumerate() {
                    assert!((a - b).abs() <= 2e-6, "case {id}: quad field {k}: ours {a} orig {b}");
                }
                assert_eq!(d.counts(), (0, 0));
                cs.drops = Some(d);
            }
            "drops" => {
                // 0x4581a0(rain, snow) after both boxes: 2 unit draws per drop (0x4583f0).
                let cs = cases.get_mut(&id).unwrap();
                let (snow, rain) = (cs.snow, cs.rain);
                let Case { drops, rng, .. } = cs;
                let d = drops.as_mut().unwrap();
                d.reset(rain, snow, rng);
                let count: usize = out["count"].parse().unwrap();
                let target: usize = out["target"].parse().unwrap();
                assert_eq!(d.counts(), (count, target), "case {id}: drop count");
                assert_eq!(d.snow_only(), out["snow_only"] == "1", "case {id}: snow only");
                let pos = words(out["pos"]);
                for s in 0..count {
                    let (active, p) = d.slot(s);
                    assert!(active && &out["flags"][2 * s..2 * s + 2] == "01");
                    for k in 0..3 {
                        let orig = f32::from_bits(pos[3 * s + k]);
                        assert!((p[k] - orig).abs() <= 1e-5, "case {id}: drop {s}.{k} ours {} orig {orig}", p[k]);
                    }
                }
                drops_checked += 1;
            }
            "end" => {
                let cs = &cases[&id];
                assert_eq!(cs.rng.state().to_vec(), words(out["rng"]), "case {id}: generator at the end");
                assert_eq!(cs.lcg.state(), u32::from_str_radix(out["lcg"], 16).unwrap(), "case {id}: LCG");
                ends += 1;
            }
            _ => {}
        }
    }
    assert_eq!((ctors, fills, ends, drops_checked), (104, 104, 52, 52));
}
