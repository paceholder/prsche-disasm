//! Skid marks: per-wheel trackers appending vertex pairs to world-space strips held in a global
//! store bucketed by the track's spatial cells (`docs/re/skid-marks.md` in the workspace).
//!
//! Ported from `nfs5.exe` and recorded bit-exact in Unicorn by
//! `scripts/research/replay-skid-marks.py` (fixture `tests/fixtures/skid-marks.tsv`, test
//! `tests/original_skid_marks.rs`):
//! - `SkidTracker_Init` 0x478ea0, `SkidTracker_Reset` 0x478f00 ([`SkidTracker::new`]);
//! - `SkidTracker_Mark` 0x478f30, `SkidTracker_Append` 0x479190 ([`SkidStore::mark`]);
//! - `SkidBucket_AllocStrip` 0x478c10, `SkidBucket_AllocStrips` 0x479780 / 0x479140;
//! - `SkidMarks_Fade` 0x479e90 ([`SkidStore::fade`], odd scheduler steps, 32 Hz);
//! - `SkidMarks_Clear` 0x479dd0 with 0x478d90 ([`SkidStore::clear`]);
//! - the per-wheel inputs of `Car_WheelEffects` 0x4a2880 ([`wheel_mark_input`]).
//!
//! Not ported here: the quadtree leaf lookup 0x47bad0 (the caller passes `locate`, which returns
//! the sort key of the cell holding a point; the store does the lower-bound search 0x47a300 over
//! the bucket keys), the texture lookup 0x44d320 (strips keep the FourCC passed to it) and the
//! drawing (0x47a060, 0x478aa0).

/// Strips per bucket (0x479780, 0x478c10 ring of 20).
pub const SKID_STRIPS_PER_BUCKET: usize = 20;
/// Vertex cap `[0x628b60]` (0x478930): 12 on normal tracks, 192 when the quadtree root cell is
/// smaller than 1200 m (0x479945..0x47995c).
pub const SKID_CAP_NORMAL: usize = 12;
pub const SKID_CAP_SMALL_TRACK: usize = 192;
/// `[0x6197ec]` sample mask with marks on (`Render_ApplyOptions` 0x44ed10, SPECIALFX >= 2).
pub const SKID_SAMPLE_MASK: u32 = 7;
/// ARGB per surface `0x5d00a8` (marks on).
pub const SKID_COLOURS: [u32; 16] = [
    0xff000000, 0xff000000, 0xff000000, 0xff785c27, 0xff000000, 0xff4e330d, 0xb6595959, 0xff000000,
    0x96b3b3b3, 0x96b3b3b3, 0xff000000, 0xff000000, 0, 0, 0, 0,
];
/// ARGB per surface `0x5d0128` (used by 0x479190 only with marks off, which 0x478f30 never reaches).
pub const SKID_COLOURS_OFF: [u32; 16] = [
    0xff000000, 0xff303030, 0xff303030, 0xff785c27, 0xff303030, 0xff4e330d, 0xff595959, 0xff303030,
    0xffb3b3b3, 0xffb3b3b3, 0xff303030, 0xff303030, 0xff000000, 0xff000000, 0xff000000, 0xff000000,
];
/// Texture FourCC per surface `0x5d00e8` ("PDKS" x 16, i.e. `SKDP` once byte-swapped by 0x478c10).
pub const SKID_FOURCC: u32 = 0x534b_4450;

/// Strip header states (bits 0..3).
pub const STRIP_FREE: u32 = 1;
pub const STRIP_FADING: u32 = 4;
pub const STRIP_LIVE: u32 = 8;

/// Tracker states (`+0x20`).
pub const TRACKER_CONTINUING: u32 = 0;
pub const TRACKER_NEW_STRIP: u32 = 1;
pub const TRACKER_IDLE: u32 = 2;
pub const TRACKER_SURFACE_CHANGED: u32 = 3;

/// Per-wheel tracker (0x30 bytes, `[w+0x00]`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkidTracker {
    /// `+0x00`: half width, `tyre width (mm) * 0.0005 * 1.5` (0.9 with marks off).
    pub half_width: f32,
    /// `+0x04`: bucket index, −1 before the first mark.
    pub bucket: i32,
    /// `+0x08`: strip index in the bucket, −1 none.
    pub strip: i32,
    /// `+0x0c`: surface of the current strip.
    pub surface: u32,
    /// `+0x10`: strip kind for new strips (4 fading on surface 6, else 8 live).
    pub kind: u32,
    /// `+0x14`: mark tick counter.
    pub tick: u32,
    /// `+0x18`: texture FourCC.
    pub fourcc: u32,
    /// `+0x1c`: colour index (surface & 0xf).
    pub colour_index: u32,
    /// `+0x20`: state (`TRACKER_*`).
    pub state: u32,
    /// `+0x24..+0x2c`: 0, 0, 1.0, not read by the mark code.
    pub unused: [u32; 3],
}

impl SkidTracker {
    /// `SkidTracker_Init` 0x478ea0 then `SkidTracker_Reset` 0x478f00 (as `Car_InitCallbacks`
    /// and `Car_RaceInit` do). `tyre_width_mm` is `sim+0x84`.
    pub fn new(tyre_width_mm: f32, marks_on: bool) -> Self {
        // fld w; fmul [0x5b4744] (0.0005f); fst (st0 keeps the product); fmul 1.5f / 0.9f; fstp.
        let scale = if marks_on { 1.5f32 } else { 0.9f32 };
        let half_width = (tyre_width_mm as f64 * 0.0005f32 as f64 * scale as f64) as f32;
        let mut t = Self {
            half_width,
            bucket: -1,
            strip: -1,
            surface: 0,
            kind: u32::MAX,
            tick: 0,
            fourcc: 0,
            colour_index: 0,
            state: TRACKER_IDLE,
            unused: [0, 0, 0x3f80_0000],
        };
        t.reset();
        t
    }

    /// `SkidTracker_Reset` 0x478f00 (race start and restart).
    pub fn reset(&mut self) {
        self.bucket = -1;
        self.strip = -1;
        self.surface = 0;
        self.kind = u32::MAX;
        self.state = TRACKER_IDLE;
        self.unused = [0, 0, 0x3f80_0000];
        self.fourcc = 0;
        self.colour_index = 0;
        self.tick = 0;
    }

    /// The 12 dwords `+0x00..+0x2c` as the original stores them.
    pub fn words(&self) -> [u32; 12] {
        [
            self.half_width.to_bits(),
            self.bucket as u32,
            self.strip as u32,
            self.surface,
            self.kind,
            self.tick,
            self.fourcc,
            self.colour_index,
            self.state,
            self.unused[0],
            self.unused[1],
            self.unused[2],
        ]
    }

    fn set_surface(&mut self, surface: u32) {
        self.surface = surface;
        self.kind = if surface == 6 { STRIP_FADING } else { STRIP_LIVE };
        self.colour_index = surface & 0xf;
        self.fourcc = SKID_FOURCC;
    }
}

/// Strip record (0x14 bytes): header (state bits 0..3, vertex count bits 4..13), vertex and
/// colour arrays of `cap` entries, texture, owner tracker.
#[derive(Debug, Clone, PartialEq)]
pub struct SkidStrip {
    pub header: u32,
    /// x, y, z (the original's 4th float is left uninitialised by 0x479190).
    pub vertices: Vec<[f32; 3]>,
    pub colours: Vec<u32>,
    /// `+0x0c`: here the FourCC passed to the texture lookup 0x44d320 (`SKDP`), not a handle.
    pub texture_fourcc: u32,
    /// `+0x10`: owner tracker id (as given to [`SkidStore::mark`]); kept after the strip is freed.
    pub owner: Option<usize>,
}

impl SkidStrip {
    fn new(cap: usize) -> Self {
        Self {
            header: STRIP_FREE,
            vertices: vec![[0.0; 3]; cap],
            colours: vec![0; cap],
            texture_fourcc: 0,
            owner: None,
        }
    }

    pub fn state(&self) -> u32 {
        self.header & 0xf
    }

    pub fn count(&self) -> usize {
        ((self.header >> 4) & 0x3ff) as usize
    }

    fn add_count(&mut self, delta: u32) {
        let h = self.header;
        self.header = (((h & 0xffff_fff0).wrapping_add(delta) ^ h) & 0x3ff0) ^ h;
    }

    fn put_pair(&mut self, l: [f32; 3], r: [f32; 3], colour: u32) {
        let n = self.count();
        self.vertices[n] = l;
        self.vertices[n + 1] = r;
        self.colours[n] = colour;
        self.colours[n + 1] = colour;
        self.add_count(0x20);
    }
}

/// Bucket (0x50 bytes, one per quadtree leaf at the store's depth).
#[derive(Debug, Clone, PartialEq)]
pub struct SkidBucket {
    /// `+0x0c`, `+0x18`: cell box (x and z are tested).
    pub min: [f32; 3],
    pub max: [f32; 3],
    /// `+0x34`: quadtree node, the sort key.
    pub key: u32,
    /// `+0x28`: y of the first mark (set while it is within ±0.001).
    pub first_y: f32,
    /// `+0x38`: the 20 strips, allocated on the first mark in the bucket.
    pub strips: Option<Vec<SkidStrip>>,
    /// `+0x3c` free, `+0x44` fading, `+0x48` ring base, `+0x4c` ring cursor.
    pub free: i32,
    pub fading: i32,
    pub ring_base: i32,
    pub cursor: i32,
}

impl SkidBucket {
    pub fn new(min: [f32; 3], max: [f32; 3], key: u32) -> Self {
        let mut b = Self { min, max, key, first_y: 0.0, strips: None, free: 0, fading: 0, ring_base: 0, cursor: 0 };
        b.clear();
        b
    }

    /// The part of 0x479dd0 / 0x478d90 that the mark code reads.
    fn clear(&mut self) {
        self.strips = None;
        self.first_y = 0.0;
        self.free = SKID_STRIPS_PER_BUCKET as i32;
        self.fading = 0;
        self.ring_base = 0;
        self.cursor = 0;
    }

    fn contains_xz(&self, p: [f32; 3]) -> bool {
        !(self.max[0] < p[0] || p[0] < self.min[0] || self.max[2] < p[2] || p[2] < self.min[2])
    }

    /// `SkidBucket_AllocStrip` 0x478c10: index of the strip given to `owner`, or −1.
    fn alloc_strip(&mut self, kind: u32, fourcc: u32, owner: usize, marks_on: bool) -> i32 {
        let strips = self.strips.as_mut().expect("bucket strips allocated");
        if self.free == 0 {
            // Free the next used strip after the cursor (the oldest) at once.
            let mut i = if self.cursor + 1 > 19 { self.ring_base } else { self.cursor + 1 };
            let mut found = true;
            while strips[i as usize].header & 0xc == 0 {
                i = if i + 1 > 19 { self.ring_base } else { i + 1 };
                if i == self.cursor {
                    found = false;
                    break;
                }
            }
            if found {
                let s = &mut strips[i as usize];
                s.header = (s.header & 0xffff_fff0) ^ STRIP_FREE;
                self.free += 1;
            }
        }
        if self.free < 2 {
            // Switch up to two live strips after the cursor to fading.
            let mut n = 0;
            let mut i = if self.cursor + 1 > 19 { self.ring_base } else { self.cursor + 1 };
            loop {
                let s = &mut strips[i as usize];
                if s.header & STRIP_LIVE != 0 {
                    s.header = (s.header & 0xffff_fff0) ^ STRIP_FADING;
                    n += 1;
                    self.fading += 1;
                    if n == 2 {
                        break;
                    }
                }
                i = if i + 1 > 19 { self.ring_base } else { i + 1 };
                if i == self.cursor {
                    break;
                }
            }
        }
        let start = self.cursor;
        loop {
            let s = &mut strips[self.cursor as usize];
            if s.header & 0xf == STRIP_FREE {
                if kind == STRIP_FADING {
                    self.fading += 1;
                }
                s.header = (s.header & 0xffff_c000) ^ (kind & 0xf);
                s.owner = Some(owner);
                s.texture_fourcc = if marks_on { fourcc.swap_bytes() } else { 0 };
                self.free -= 1;
                return self.cursor;
            }
            let next = if self.cursor + 1 > 19 { self.ring_base } else { self.cursor + 1 };
            self.cursor = next;
            if next == start {
                return -1;
            }
        }
    }

    /// `SkidBucket_AllocStrips` 0x479780.
    fn alloc_strips(&mut self, cap: usize) {
        if self.strips.is_none() {
            self.strips = Some((0..SKID_STRIPS_PER_BUCKET).map(|_| SkidStrip::new(cap)).collect());
        }
    }
}

/// Global store `SkidMarks` (`[0x628b70]`).
#[derive(Debug, Clone, PartialEq)]
pub struct SkidStore {
    /// Sorted by `key` (0x479810 sorts by quadtree node).
    pub buckets: Vec<SkidBucket>,
    /// `[0x628b60]` vertices per strip.
    pub cap: usize,
    /// `[0x6197e7]`.
    pub marks_on: bool,
    /// `[0x6197ec]`.
    pub sample_mask: u32,
}

/// Inputs `Car_WheelEffects` 0x4a2880 passes to 0x478f30 for one wheel: (skid, surface,
/// threshold, scale). `wheel` 0, 1 are the front wheels; `surface` is `w+0x8c`, `alt_grip` is
/// `w+0x80 != 0`, `skid` is `w+0xb8`.
pub fn wheel_mark_input(wheel: usize, surface: u32, alt_grip: bool, skid: f32) -> (f32, u32, f32, f32) {
    let (t, k) = if wheel < 2 {
        (f32::from_bits(0x3dcc_cccd), f32::from_bits(0x3f8e_353f))
    } else {
        (0.5, 2.0)
    };
    let always = f32::from_bits(0x3f33_3333);
    if surface == 9 {
        (always, 9, 0.0, 1.0)
    } else if surface == 6 || (alt_grip && surface == 1) {
        (always, 6, 0.0, 1.0)
    } else {
        (skid, surface, t, k)
    }
}

impl SkidStore {
    pub fn new(buckets: Vec<SkidBucket>, cap: usize, marks_on: bool) -> Self {
        Self { buckets, cap, marks_on, sample_mask: if marks_on { SKID_SAMPLE_MASK } else { 0xf } }
    }

    /// `SkidMarks_Clear` 0x479dd0 (race start and restart).
    pub fn clear(&mut self) {
        for b in &mut self.buckets {
            b.clear();
        }
    }

    /// Lower-bound search 0x47a300 over the bucket keys.
    fn bucket_of(&self, key: u32) -> usize {
        self.buckets.partition_point(|b| b.key < key)
    }

    fn strip(&mut self, bucket: i32, strip: i32) -> &mut SkidStrip {
        &mut self.buckets[bucket as usize].strips.as_mut().expect("bucket strips")[strip as usize]
    }

    /// `SkidTracker_Mark` 0x478f30 for tracker `id`: `contact` `w+0x40`, `dir` the normalised
    /// velocity `car+0x348`, `locate` the quadtree leaf key of a point (0x47bad0).
    #[allow(clippy::too_many_arguments)]
    pub fn mark(
        &mut self,
        t: &mut SkidTracker,
        id: usize,
        contact: [f32; 3],
        skid: f32,
        surface: u32,
        dir: [f32; 3],
        threshold: f32,
        scale: f32,
        locate: &dyn Fn([f32; 3]) -> u32,
    ) {
        if !self.marks_on {
            return;
        }
        // fcomp; test ah, 0x41: skid <= t (or unordered) ends the strip.
        if !(skid > threshold) {
            t.state = TRACKER_IDLE;
            return;
        }
        let intensity = ((skid as f64 - threshold as f64) * scale as f64) as f32;
        t.tick = t.tick.wrapping_add(1);
        if t.bucket == -1 {
            t.set_surface(surface);
            let b = self.bucket_of(locate(contact));
            self.buckets[b].alloc_strips(self.cap);
            t.bucket = b as i32;
            t.strip = self.buckets[b].alloc_strip(t.kind, t.fourcc, id, self.marks_on);
            t.state = TRACKER_NEW_STRIP;
        } else if t.strip == -1 || t.state == TRACKER_IDLE {
            t.set_surface(surface);
            let marks_on = self.marks_on;
            t.strip = self.buckets[t.bucket as usize].alloc_strip(t.kind, t.fourcc, id, marks_on);
            t.state = TRACKER_NEW_STRIP;
        } else if surface != t.surface {
            t.set_surface(surface);
            t.state = TRACKER_SURFACE_CHANGED;
        }
        self.append(t, id, contact, dir, intensity, locate);
        t.state = TRACKER_CONTINUING;
    }

    /// `SkidTracker_Append` 0x479190.
    fn append(
        &mut self,
        t: &mut SkidTracker,
        id: usize,
        p: [f32; 3],
        d: [f32; 3],
        intensity: f32,
        locate: &dyn Fn([f32; 3]) -> u32,
    ) {
        let sample = t.tick & self.sample_mask != 0;
        let h = t.half_width as f64;
        // x87 at 53 bits: a = d.z*h stays on the stack, b = -d.x*h is stored as f32.
        let a = d[2] as f64 * h;
        let b = (-(d[0] as f64) * h) as f32;
        let left = [(p[0] as f64 - a) as f32, p[1], p[2] - b];
        let right = [(a + p[0] as f64) as f32, p[1], b + p[2]];
        let ci = t.colour_index as usize & 0xf;
        let colour = if self.marks_on {
            let c = SKID_COLOURS[ci];
            let j = ((intensity as f64 * 255.0) as f32).round_ties_even() as i32;
            let x = ((c >> 8) & 0xffff_0000).wrapping_mul(j as u32);
            ((x ^ c) & 0x00ff_ffff) ^ x
        } else {
            SKID_COLOURS_OFF[ci]
        };
        let state = t.state;
        let cap = self.cap;
        let mut copied = None;
        if state == TRACKER_CONTINUING || state == TRACKER_SURFACE_CHANGED {
            let s = self.strip(t.bucket, t.strip);
            if s.owner == Some(id) {
                let n = s.count();
                copied = Some((s.vertices[n - 2], s.vertices[n - 1]));
                if state == TRACKER_SURFACE_CHANGED && cap as i32 - n as i32 > 1 {
                    // The old strip ends at the current point with its previous colour.
                    let c = s.colours[n - 2] & 0x7fff_ffff;
                    s.put_pair(left, right, c);
                }
            }
        }
        let mut new_strip = false;
        if !self.buckets[t.bucket as usize].contains_xz(p) {
            let b = self.bucket_of(locate(p));
            self.buckets[b].alloc_strips(cap);
            t.bucket = b as i32;
            new_strip = true;
        }
        if state == TRACKER_SURFACE_CHANGED {
            new_strip = true;
        }
        // The strip index is read in the (possibly new) bucket.
        let (hdr, owner) = {
            let s = self.strip(t.bucket, t.strip);
            (s.header, s.owner)
        };
        if hdr & 0xf == STRIP_FREE || owner != Some(id) {
            new_strip = true;
        }
        if (cap as i32 - ((hdr >> 4) & 0x3ff) as i32) < 2 || new_strip {
            let marks_on = self.marks_on;
            let ns = self.buckets[t.bucket as usize].alloc_strip(t.kind, t.fourcc, id, marks_on);
            assert!(ns >= 0, "0x478c10 found no free strip");
            t.strip = ns;
            if let Some((v0, v1)) = copied {
                let c = if state == TRACKER_SURFACE_CHANGED { colour & 0x7fff_ffff } else { colour };
                self.strip(t.bucket, ns).put_pair(v0, v1, c);
            }
        }
        let bucket = &mut self.buckets[t.bucket as usize];
        if bucket.first_y < 0.001f32 && -0.001f32 < bucket.first_y {
            bucket.first_y = p[1];
        }
        let s = self.strip(t.bucket, t.strip);
        if sample && s.header & 0x3ff0 > 0x3f {
            s.add_count(0u32.wrapping_sub(0x11));
        }
        let c = if s.header & 0x3ff0 == 0 && state != TRACKER_SURFACE_CHANGED { colour & 0x00ff_ffff } else { colour };
        s.put_pair(left, right, c);
    }

    /// `SkidMarks_Fade` 0x479e90 (odd scheduler steps, 32 Hz): fading strips lose 4 alpha per
    /// vertex per call; a strip whose alphas are all 0 at the start of a call is freed.
    pub fn fade(&mut self) {
        for b in &mut self.buckets {
            let Some(strips) = b.strips.as_mut() else { continue };
            let total = b.fading;
            if total == 0 {
                continue;
            }
            let mut seen = 0;
            if total > 0 {
                let mut i = b.ring_base;
                loop {
                    if i * 0x14 > 399 {
                        break;
                    }
                    let s = &mut strips[i as usize];
                    if s.header & 0xf == STRIP_FADING {
                        let n = s.count();
                        let mut done = true;
                        for c in s.colours.iter_mut().take(n) {
                            if *c > 0x00ff_ffff {
                                *c = if *c < 0x0500_0000 { 0 } else { c.wrapping_add(0xfc00_0000) };
                                done = false;
                            }
                        }
                        if done {
                            s.header = (s.header & 0xffff_fff0) ^ STRIP_FREE;
                            b.fading -= 1;
                            b.free += 1;
                        }
                        seen += 1;
                    }
                    i += 1;
                    if seen >= total {
                        break;
                    }
                }
            }
        }
    }
}
