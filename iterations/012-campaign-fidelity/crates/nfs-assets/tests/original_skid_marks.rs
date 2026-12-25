//! `nfs_assets::skid_marks` against the original skid-mark code executed in Unicorn by
//! `scripts/research/replay-skid-marks.py` (fixture `tests/fixtures/skid-marks.tsv`):
//! `Car_WheelEffects` 0x4a2880 -> `SkidTracker_Mark` 0x478f30 -> `SkidTracker_Append` 0x479190,
//! `SkidBucket_AllocStrip` 0x478c10, `SkidBucket_AllocStrips` 0x479780 / 0x479140, the bucket
//! search 0x47a300, `SkidMarks_Fade` 0x479e90 on odd steps, `SkidMarks_Clear` 0x479dd0 and
//! `SkidTracker_Init`/`Reset` 0x478ea0/0x478f00 at every scenario start. The quadtree leaf lookup
//! 0x47bad0 is a 4x4 grid of 100 m cells (here [`locate`]); the texture lookup 0x44d320 returns
//! its FourCC. After every step all four trackers (12 dwords), every bucket and every strip
//! (header, owner, texture, all `cap` vertex slots and colours) must match bit for bit.
use std::collections::HashMap;

use nfs_assets::skid_marks::{wheel_mark_input, SkidBucket, SkidStore, SkidTracker};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/skid-marks.tsv");
const GRID: usize = 4;
const CELL: f64 = 100.0;
const ORIGIN: f64 = -200.0;
const NODE: u32 = 0x500_0000;

fn cell_of(x: f32, z: f32) -> usize {
    let f = |v: f32| (((v as f64 - ORIGIN) / CELL).floor() as i64).clamp(0, GRID as i64 - 1) as usize;
    f(x) * GRID + f(z)
}

fn locate(p: [f32; 3]) -> u32 {
    NODE + 0x40 * cell_of(p[0], p[2]) as u32
}

fn hex(s: &str) -> u32 {
    u32::from_str_radix(s, 16).unwrap()
}

fn fl(s: &str) -> f32 {
    f32::from_bits(hex(s))
}

#[derive(Clone)]
struct MirrorStrip {
    header: u32,
    owner: i64,
    tex: u32,
    slots: Vec<([u32; 3], u32)>,
}

struct Scenario {
    name: String,
    cap: usize,
    store: SkidStore,
    trackers: Vec<SkidTracker>,
    m_trackers: [[u32; 12]; 4],
    m_buckets: HashMap<usize, [u32; 6]>,
    m_strips: HashMap<(usize, usize), MirrorStrip>,
    steps: usize,
}

impl Scenario {
    fn new(name: &str, cap: usize, marks_on: bool, width: f32) -> Self {
        let buckets = (0..GRID * GRID)
            .map(|c| {
                let (x0, z0) = (ORIGIN + CELL * (c / GRID) as f64, ORIGIN + CELL * (c % GRID) as f64);
                SkidBucket::new(
                    [x0 as f32, -50.0, z0 as f32],
                    [(x0 + CELL) as f32, 50.0, (z0 + CELL) as f32],
                    NODE + 0x40 * c as u32,
                )
            })
            .collect();
        let mut store = SkidStore::new(buckets, cap, marks_on);
        store.clear();
        Self {
            name: name.to_string(),
            cap,
            store,
            trackers: (0..4).map(|_| SkidTracker::new(width, marks_on)).collect(),
            m_trackers: [[0; 12]; 4],
            m_buckets: HashMap::new(),
            m_strips: HashMap::new(),
            steps: 0,
        }
    }

    fn compare(&self, step: &str) {
        let ctx = format!("{} step {step}", self.name);
        for (i, t) in self.trackers.iter().enumerate() {
            assert_eq!(t.words(), self.m_trackers[i], "{ctx}: tracker {i}");
        }
        for (c, b) in self.store.buckets.iter().enumerate() {
            let m = self.m_buckets.get(&c).unwrap_or_else(|| panic!("{ctx}: bucket {c} not recorded"));
            let ours = [
                b.first_y.to_bits(),
                b.strips.is_some() as u32,
                b.free as u32,
                b.fading as u32,
                b.ring_base as u32,
                b.cursor as u32,
            ];
            assert_eq!(&ours, m, "{ctx}: bucket {c} (y28, strips, free, fading, base, cursor)");
            let Some(strips) = &b.strips else { continue };
            for (s, strip) in strips.iter().enumerate() {
                let zero = MirrorStrip { header: 1, owner: -1, tex: 0, slots: vec![([0; 3], 0); self.cap] };
                let m = self.m_strips.get(&(c, s)).unwrap_or(&zero);
                let owner = strip.owner.map_or(-1, |o| o as i64);
                assert_eq!(
                    (strip.header, owner, strip.texture_fourcc),
                    (m.header, m.owner, m.tex),
                    "{ctx}: bucket {c} strip {s} header/owner/texture"
                );
                for k in 0..self.cap {
                    let ours = (strip.vertices[k].map(f32::to_bits), strip.colours[k]);
                    assert_eq!(ours, m.slots[k], "{ctx}: bucket {c} strip {s} slot {k}");
                }
            }
        }
    }

    fn apply(&mut self, c: &[&str]) {
        match c[0] {
            "T" => {
                let i: usize = c[3].parse().unwrap();
                for kv in c[4].split(' ') {
                    let (k, v) = kv.split_once(':').unwrap();
                    self.m_trackers[i][k.parse::<usize>().unwrap()] = hex(v);
                }
            }
            "B" => {
                let b: usize = c[3].parse().unwrap();
                let v: Vec<u32> = c[4].split(',').map(hex).collect();
                self.m_buckets.insert(b, v.try_into().unwrap());
            }
            "S" => {
                let (b, s): (usize, usize) = (c[3].parse().unwrap(), c[4].parse().unwrap());
                let cap = self.cap;
                let e = self.m_strips.entry((b, s)).or_insert_with(|| MirrorStrip {
                    header: 1,
                    owner: -1,
                    tex: 0,
                    slots: vec![([0; 3], 0); cap],
                });
                let h: Vec<&str> = c[5].split(',').collect();
                e.header = hex(h[0]);
                e.owner = h[1].parse().unwrap();
                e.tex = hex(h[2]);
                for slot in c.get(6).map_or("", |s| *s).split(' ').filter(|s| !s.is_empty()) {
                    let (k, v) = slot.split_once(':').unwrap();
                    let k: usize = k.parse().unwrap();
                    let v: Vec<u32> = v.split(',').map(hex).collect();
                    if v.len() == 1 {
                        e.slots[k].1 = v[0];
                    } else {
                        e.slots[k] = ([v[0], v[1], v[2]], v[3]);
                    }
                }
            }
            other => panic!("unexpected row {other}"),
        }
    }

    fn step(&mut self, c: &[&str]) {
        let k: usize = c[2].parse().unwrap();
        let d: Vec<f32> = c[3].split(',').map(fl).collect();
        let dir = [d[0], d[1], d[2]];
        for (i, w) in c[4..8].iter().enumerate() {
            let w: Vec<&str> = w.split(',').collect();
            let contact = [fl(w[0]), fl(w[1]), fl(w[2])];
            let (skid, surface, t, s) = wheel_mark_input(i, w[4].parse().unwrap(), w[5] != "0", fl(w[3]));
            let mut tracker = self.trackers[i];
            self.store.mark(&mut tracker, i, contact, skid, surface, dir, t, s, &locate);
            self.trackers[i] = tracker;
        }
        if k % 2 == 1 {
            self.store.fade();
        }
        self.steps += 1;
    }
}

#[test]
fn skid_marks_match_the_original() {
    let text = std::fs::read_to_string(FIXTURE).unwrap();
    let mut current: Option<Scenario> = None;
    let mut last_step = String::from("-1");
    let mut scenarios = Vec::new();
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        let c: Vec<&str> = line.split('\t').collect();
        match c[0] {
            "C" | "I" => {
                if let Some(s) = &current {
                    s.compare(&last_step);
                }
                if c[0] == "C" {
                    if let Some(s) = current.take() {
                        scenarios.push((s.name.clone(), s.steps));
                    }
                    current = Some(Scenario::new(c[1], c[2].parse().unwrap(), c[3] == "1", fl(c[4])));
                    last_step = "-1".into();
                } else {
                    current.as_mut().unwrap().step(&c);
                    last_step = c[2].to_string();
                }
            }
            _ => current.as_mut().unwrap().apply(&c),
        }
    }
    let s = current.take().unwrap();
    s.compare(&last_step);
    scenarios.push((s.name.clone(), s.steps));
    let names: Vec<&str> = scenarios.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "asphalt-straight",
            "asphalt-curve",
            "surface-change",
            "bucket-cross",
            "ring-overflow",
            "water-fade",
            "small-track-192",
            "intensity-wrap",
            "random",
            "marks-off"
        ]
    );
    assert!(scenarios.iter().map(|(_, n)| n).sum::<usize>() > 2000);
}
