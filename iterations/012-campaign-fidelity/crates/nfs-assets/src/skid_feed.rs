//! Feed of the skid-mark store from the cars (task 3.4.3/3.4.4 of `original-contact-effects`).
//!
//! Read from the decompile, not recorded: which cars are fed and when. `Car_WheelEffects`
//! 0x4a2880 runs every 64 Hz step in `Car_IntegratePosition` 0x49b7a0 for each car with `+0x7f`
//! set, `+0x7d` clear and not `+0x52c & 0x80` (track objects); [`SkidMarks_Fade`] 0x479e90 runs
//! on odd scheduler steps. The mark arithmetic itself is the recorded [`crate::skid_marks`].
//!
//! Approximation A324: the original's buckets are the leaves of the track quadtree at the first
//! level whose cell is at least 100 m (`0x479900`); the quadtree is not loaded here, so the
//! cells are a uniform x/z grid over the track's node bounds (cell 100 m, doubled while the grid
//! would exceed [`MAX_CELLS`]).

use crate::skid_marks::{
    wheel_mark_input, SkidBucket, SkidStore, SkidTracker, SKID_CAP_NORMAL, SKID_CAP_SMALL_TRACK,
};

/// Cell size of the store's level (`>= 100 m`, 0x479900).
pub const CELL_SIZE: f32 = 100.0;
/// Upper bound on grid cells (cell size doubles beyond it).
pub const MAX_CELLS: usize = 40_000;
/// Margin around the node bounds, metres.
pub const MARGIN: f32 = 300.0;
/// Root cell below which the store uses 192-vertex strips (0x479945..0x47995c).
pub const SMALL_TRACK_EXTENT: f32 = 1200.0;

/// Wheel inputs of `Car_WheelEffects` for one 64 Hz step.
#[derive(Clone, Copy, Debug, Default)]
pub struct WheelInput {
    /// `w+0x40`.
    pub contact: [f32; 3],
    /// `w+0x8c`.
    pub surface: u32,
    /// `w+0x80 != 0`.
    pub alt_grip: bool,
    /// `w+0xb8`.
    pub skid: f32,
}

/// Uniform grid standing in for the quadtree leaves.
#[derive(Clone, Debug, PartialEq)]
pub struct SkidGrid {
    pub origin: [f32; 2],
    pub cell: f32,
    pub nx: u32,
    pub nz: u32,
}

impl SkidGrid {
    /// Grid over `min..max` (x, z) plus [`MARGIN`].
    pub fn new(min: [f32; 2], max: [f32; 2]) -> Self {
        let origin = [min[0] - MARGIN, min[1] - MARGIN];
        let size = [max[0] - min[0] + 2.0 * MARGIN, max[1] - min[1] + 2.0 * MARGIN];
        let mut cell = CELL_SIZE;
        let count = |c: f32| ((size[0] / c).ceil().max(1.0) as usize, (size[1] / c).ceil().max(1.0) as usize);
        while {
            let (a, b) = count(cell);
            a * b > MAX_CELLS
        } {
            cell *= 2.0;
        }
        let (nx, nz) = count(cell);
        Self { origin, cell, nx: nx as u32, nz: nz as u32 }
    }

    fn index(&self, p: [f32; 3]) -> (u32, u32) {
        let ix = ((p[0] - self.origin[0]) / self.cell).floor().clamp(0.0, (self.nx - 1) as f32) as u32;
        let iz = ((p[2] - self.origin[1]) / self.cell).floor().clamp(0.0, (self.nz - 1) as f32) as u32;
        (ix, iz)
    }

    /// Sort key of the cell holding `p` (the stand-in of 0x47bad0); points outside clamp to the
    /// border cell.
    pub fn key(&self, p: [f32; 3]) -> u32 {
        let (ix, iz) = self.index(p);
        iz * self.nx + ix
    }

    /// One bucket per cell, in key order; border cells extend to infinity.
    pub fn buckets(&self) -> Vec<SkidBucket> {
        let mut out = Vec::with_capacity((self.nx * self.nz) as usize);
        for iz in 0..self.nz {
            for ix in 0..self.nx {
                let lo = |i: u32, o: f32| if i == 0 { f32::NEG_INFINITY } else { o + i as f32 * self.cell };
                let hi = |i: u32, n: u32, o: f32| if i + 1 == n { f32::INFINITY } else { o + (i + 1) as f32 * self.cell };
                out.push(SkidBucket::new(
                    [lo(ix, self.origin[0]), f32::NEG_INFINITY, lo(iz, self.origin[1])],
                    [hi(ix, self.nx, self.origin[0]), f32::INFINITY, hi(iz, self.nz, self.origin[1])],
                    iz * self.nx + ix,
                ));
            }
        }
        out
    }
}

/// The store, its grid, one tracker per wheel and the step counter.
#[derive(Clone, Debug)]
pub struct SkidFeed {
    pub grid: SkidGrid,
    pub store: SkidStore,
    /// Per car (0 the player, then the AI cars): tyre width and the 4 wheel trackers.
    trackers: Vec<(f32, [SkidTracker; 4])>,
    steps: u32,
}

impl SkidFeed {
    /// `bounds`: x/z min and max of the track (node positions). `marks_on`: SPECIALFX >= 2
    /// (the viewer has no such option: always on, `docs/approximations.md`).
    pub fn new(min: [f32; 2], max: [f32; 2], marks_on: bool) -> Self {
        let extent = (max[0] - min[0]).max(max[1] - min[1]);
        let cap = if extent < SMALL_TRACK_EXTENT { SKID_CAP_SMALL_TRACK } else { SKID_CAP_NORMAL };
        let grid = SkidGrid::new(min, max);
        let store = SkidStore::new(grid.buckets(), cap, marks_on);
        Self { grid, store, trackers: Vec::new(), steps: 0 }
    }

    /// Race start and restart: `SkidMarks_Clear` 0x479dd0 and the tracker resets of
    /// `Car_RaceInit`.
    pub fn reset(&mut self) {
        self.store.clear();
        self.trackers.clear();
        self.steps = 0;
    }

    /// `Car_WheelEffects` for car `index` (0 the player): `dir` is `car+0x348`, `tyre_width_mm`
    /// `sim+0x84`. Call once per 64 Hz step for every car that is not a track object.
    pub fn step_car(&mut self, index: usize, tyre_width_mm: f32, dir: [f32; 3], wheels: &[WheelInput; 4]) {
        while self.trackers.len() <= index {
            self.trackers.push((f32::NAN, std::array::from_fn(|_| SkidTracker::new(0.0, true))));
        }
        let entry = &mut self.trackers[index];
        if entry.0.to_bits() != tyre_width_mm.to_bits() {
            *entry = (tyre_width_mm, std::array::from_fn(|_| SkidTracker::new(tyre_width_mm, self.store.marks_on)));
        }
        let grid = &self.grid;
        let locate = |p: [f32; 3]| grid.key(p);
        for (i, w) in wheels.iter().enumerate() {
            let (skid, surface, threshold, scale) = wheel_mark_input(i, w.surface, w.alt_grip, w.skid);
            self.store.mark(&mut entry.1[i], index * 4 + i, w.contact, skid, surface, dir, threshold, scale, &locate);
        }
    }

    /// End of a 64 Hz step: `SkidMarks_Fade` on odd steps (32 Hz).
    pub fn end_step(&mut self) {
        self.steps = self.steps.wrapping_add(1);
        if self.steps & 1 == 1 {
            self.store.fade();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slide(feed: &mut SkidFeed, x: f32, skid: f32) {
        let w = WheelInput { contact: [x, 0.0, 10.0], surface: 0, alt_grip: false, skid };
        feed.step_car(0, 205.0, [1.0, 0.0, 0.0], &[w; 4]);
        feed.end_step();
    }

    #[test]
    fn sliding_wheels_leave_strips_and_idle_ones_do_not() {
        let mut feed = SkidFeed::new([0.0, 0.0], [5000.0, 5000.0], true);
        assert_eq!(feed.store.cap, SKID_CAP_NORMAL);
        for i in 0..40 {
            slide(&mut feed, 50.0 + i as f32 * 0.1, 0.0);
        }
        assert!(feed.store.buckets.iter().all(|b| b.strips.is_none()));
        for i in 0..40 {
            slide(&mut feed, 50.0 + i as f32 * 0.1, 0.9);
        }
        let live: usize = feed
            .store
            .buckets
            .iter()
            .filter_map(|b| b.strips.as_ref())
            .flatten()
            .filter(|s| s.state() != 1 && s.count() > 2)
            .count();
        assert!(live >= 4, "four wheels mark, got {live}");
        feed.reset();
        assert!(feed.store.buckets.iter().all(|b| b.strips.is_none()));
    }

    #[test]
    fn small_track_uses_192_vertex_strips() {
        let feed = SkidFeed::new([0.0, 0.0], [800.0, 600.0], true);
        assert_eq!(feed.store.cap, SKID_CAP_SMALL_TRACK);
    }

    #[test]
    fn grid_keys_are_sorted_with_buckets_and_clamp_outside() {
        let g = SkidGrid::new([0.0, 0.0], [1000.0, 1000.0]);
        let b = g.buckets();
        assert!(b.windows(2).all(|w| w[0].key < w[1].key));
        assert_eq!(g.key([-1e6, 0.0, -1e6]), 0);
        assert_eq!(g.key([1e9, 0.0, 1e9]), g.nx * g.nz - 1);
        assert!(g.nx as usize * g.nz as usize <= MAX_CELLS);
    }

    #[test]
    fn grid_doubles_the_cell_on_huge_tracks() {
        let g = SkidGrid::new([0.0, 0.0], [100_000.0, 100_000.0]);
        assert!(g.cell > CELL_SIZE && (g.nx * g.nz) as usize <= MAX_CELLS);
    }
}
