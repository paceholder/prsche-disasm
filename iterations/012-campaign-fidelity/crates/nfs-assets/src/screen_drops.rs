//! Windscreen drops of the weather manager (`[0x627e08]+0xc`, `docs/re/weather.md` §5, §5b):
//! the drop object built by `ScreenDrops_Ctor` 0x4577a0, its windscreen quad 0x457920 and the
//! reset 0x4581a0 / placement 0x4583f0 that end `Weather_Fill` 0x459260.
//!
//! Data only: the drop update (0x4588d0) and draw (0x459200 → 0x457e60, BumperCam2 only) are
//! not ported (A283). The reset matters for the game generator 0x538040: every drop draws two
//! unit numbers at render init, after the snow and rain boxes.

use crate::precipitation::GameRandom;

/// Drop slots (0xc9).
pub const DROP_SLOTS: usize = 201;

/// The render-init windscreen quad of `Weather_Ctor` 0x458c90 (`local_110[10..0x19]`), w = 1.
pub const RENDER_INIT_QUAD: [[f32; 4]; 4] = {
    let a = f32::from_bits(0x3fb3_3334); // 1.4
    let b = f32::from_bits(0xbf0c_cccd); // -0.55
    let c = f32::from_bits(0x3f4c_cccd); // 0.8
    let d = f32::from_bits(0xbf73_3333); // -0.95
    [[1.0, a, b, 1.0], [-1.0, a, b, 1.0], [-1.0, c, d, 1.0], [1.0, c, d, 1.0]]
};

/// The windscreen quad of 0x457920 (fields `+0x6710..+0x67b0` of the drop object).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropQuad {
    /// `+0x6710`: the four points after the sort (top right, top left, bottom left, bottom right).
    pub points: [[f32; 4]; 4],
    /// `+0x6750`: unit normal `(p1 − p0) × (p1 − p2)`.
    pub normal: [f32; 3],
    /// `+0x675c`: centre (mean of the points).
    pub centre: [f32; 3],
    /// `+0x6768` width `p0.x − p1.x`, `+0x676c` height (`|p1 − p2|` in y, z).
    pub width: f32,
    pub height: f32,
    /// `+0x6770`: unit `normal × across` (drops run along it).
    pub down: [f32; 3],
    /// `+0x677c`: `(−1, 0, 0)`.
    pub across: [f32; 3],
    /// `+0x6788`: `centre − down·height/2`; `+0x6794`: `centre − down·height/4`.
    pub origin: [f32; 3],
    pub origin_quarter: [f32; 3],
    /// `+0x67a0..+0x67ac`: y max, y min, x max, x min of the drop area.
    pub bounds: [f32; 4],
    /// `+0x67b0`: drop count scale `min(1, height·width·0.7692308)`.
    pub scale: f32,
}

fn sub(a: [f32; 4], b: [f32; 4]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// `0x5328a0`: `a × b` (0x56e8f5) scaled by `1/|a × b|` (0x5328d0).
fn unit_cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    let c = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let inv = 1.0 / (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt();
    c.map(|v| v * inv)
}

impl DropQuad {
    /// `0x457920` on four points (x, y, z, w; the centre sum assumes equal w, as every caller
    /// passes w = 1: 0x53c490 adds plainly only for equal w).
    pub fn new(points: [[f32; 4]; 4]) -> Self {
        let mut p = points;
        // Sort with the 0.08 slack on y: top pair first, then right before left.
        let f = p[0][1] + 0.08;
        if p[2][1] <= f {
            if f < p[3][1] {
                p.swap(0, 3);
            }
        } else {
            p.swap(0, 2);
        }
        if p[1][1] + 0.08 < p[3][1] {
            p.swap(1, 3);
        }
        if p[0][0] < p[1][0] {
            p.swap(0, 1);
        }
        if p[3][0] < p[2][0] {
            p.swap(3, 2);
        }
        let mut c = [0.0f32; 3];
        for q in &p {
            for k in 0..3 {
                c[k] += q[k];
            }
        }
        let centre = c.map(|v| v * 0.25);
        let normal = unit_cross(sub(p[1], p[0]), sub(p[1], p[2]));
        let width = p[0][0] - p[1][0];
        let (dy, dz) = (p[1][1] - p[2][1], p[1][2] - p[2][2]);
        let height = (dy * dy + dz * dz).sqrt();
        let scale = (height * width * 0.769_230_8).min(1.0);
        let across = [-1.0, 0.0, 0.0];
        let down = unit_cross(normal, across);
        let dh = down.map(|v| v * height);
        let half_w = across[0] * width * 0.5;
        let origin = [centre[0] - dh[0] * 0.5, centre[1] - dh[1] * 0.5, centre[2] - dh[2] * 0.5];
        let origin_quarter = [centre[0] - dh[0] * 0.25, centre[1] - dh[1] * 0.25, centre[2] - dh[2] * 0.25];
        let bounds = [dh[1] * 0.5 + centre[1], centre[1] - dh[1] * 0.5, centre[0] - half_w, half_w + centre[0]];
        DropQuad { points: p, normal, centre, width, height, down, across, origin, origin_quarter, bounds, scale }
    }
}

/// The drop object (`[0x627e08]+0xc`): the quad, the cached intensity, slot count and target,
/// the snow-only flag and the slot positions.
#[derive(Debug, Clone)]
pub struct ScreenDrops {
    pub quad: DropQuad,
    /// `+0`: intensity the target was computed from.
    intensity: f32,
    /// `+4` slots in use, `+8` target.
    count: usize,
    target: usize,
    /// `+0x66fa`: only snow (`rain ≤ 0.5`, `snow ≥ 0.5`): drops do not run down.
    snow_only: bool,
    active: Vec<bool>,
    positions: Vec<[f32; 3]>,
}

impl ScreenDrops {
    /// `0x4577a0`: empty slots on the given windscreen quad.
    pub fn new(points: [[f32; 4]; 4]) -> Self {
        ScreenDrops {
            quad: DropQuad::new(points),
            intensity: 0.0,
            count: 0,
            target: 0,
            snow_only: false,
            active: vec![false; DROP_SLOTS],
            positions: vec![[0.0; 3]; DROP_SLOTS],
        }
    }

    /// `0x4581a0(rain, snow)`: clear the slots, `I = min(1, rain + snow)`, the snow-only flag,
    /// a new target `ftol(round(I·150)·scale)` when `I` differs from the cached value (equal or
    /// unordered keeps it), then place every slot below it (0x4583f0).
    pub fn reset(&mut self, rain: f32, snow: f32, game_random: &mut GameRandom) {
        self.active.iter_mut().for_each(|a| *a = false);
        let mut i = rain + snow;
        if i > 1.0 {
            i = 1.0;
        }
        self.snow_only = !(rain > 0.5) && snow >= 0.5;
        if self.intensity < i || self.intensity > i {
            self.intensity = i;
            let n = (i * 150.0).round_ties_even() as i32;
            // fild · scale at x87 precision, then ftol (truncation).
            self.target = ((n as f64 * self.quad.scale as f64) as i32).clamp(0, DROP_SLOTS as i32) as usize;
        }
        self.count = self.target;
        for s in 0..self.count {
            self.active[s] = true;
            self.place(s, game_random);
        }
    }

    /// `0x4583f0`: `a = u1·w − w/2` (stored before the second draw), `b = u2·h`,
    /// position = `origin + down·b + across·a`.
    fn place(&mut self, s: usize, game_random: &mut GameRandom) {
        let q = &self.quad;
        let a = game_random.unit() * q.width - q.width * 0.5;
        let b = game_random.unit() * q.height;
        let mut p = [0.0f32; 3];
        for k in 0..3 {
            p[k] = b * q.down[k] + q.origin[k];
        }
        for k in 0..3 {
            p[k] = a * q.across[k] + p[k];
        }
        self.positions[s] = p;
    }

    /// Slots in use (`+4`) and target (`+8`).
    pub fn counts(&self) -> (usize, usize) {
        (self.count, self.target)
    }

    pub fn snow_only(&self) -> bool {
        self.snow_only
    }

    /// Active flag and windscreen-space position of slot `s`.
    pub fn slot(&self, s: usize) -> (bool, [f32; 3]) {
        (self.active[s], self.positions[s])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_init_quad_is_two_wide_and_full_scale() {
        let q = DropQuad::new(RENDER_INIT_QUAD);
        assert_eq!(q.width, 2.0);
        assert!((q.height - 0.721_11).abs() < 1e-4);
        assert_eq!(q.scale, 1.0);
        let mut d = ScreenDrops::new(RENDER_INIT_QUAD);
        let mut g = GameRandom::default();
        d.reset(1.0, 0.0, &mut g);
        assert_eq!(d.counts(), (150, 150));
        assert!(!d.snow_only());
    }
}
