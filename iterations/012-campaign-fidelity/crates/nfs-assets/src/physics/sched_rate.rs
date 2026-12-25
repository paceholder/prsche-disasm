//! `Sched_RateQuery` 0x414b10: how often a distance-rated tick runs.
//!
//! `0x414b10(1, row, dist, phase, &steps_per_second, &steps_per_call, &dt, flag)`. Below
//! `g_SchedStep` 16 every query gives 32 steps/s, 1 step, dt 1/32 and fires. Otherwise the
//! rate index is `row_table[row][min(trunc(dist) / 16, 19)]` (column 0 when `flag` != 0) and
//! the tick fires when `(phase + step / 2) & mask == mask`. Callers: the ground tick 0x49bd40
//! (row 3, `+0x78`, `car+0`, `+0x10b8`) and the controller tick 0x406720 (row 0). Recorded
//! (`scripts/research/replay-sched-rate.py`, fixture `tests/fixtures/sched-rate.tsv`).
//!
//! Racers have `+0x10b8 = +0x52c & 1` set (0x406d50), so they always tick at 32 steps/s. Object
//! cars (`+0x52c = 0x80`) read `+0x78`, the distance to the nearest racer (0x417190): in row 3
//! below 96 every call, 96..127 every 2nd call with 2 steps, from 128 every 4th call with 4.

/// Rows at 0x5cc770 (20 columns of 16 units each).
const ROWS: [[u8; 20]; 4] = [
    [4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 3, 3, 3, 3, 3],
    [6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5],
    [6, 5, 5, 5, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4],
    [6, 6, 6, 6, 6, 6, 5, 5, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4],
];
/// 0x5cc700, 0x5cc71c, 0x5cc738, 0x5cc754 by rate index.
const STEPS_PER_SECOND: [i32; 7] = [0, 1, 2, 4, 8, 16, 32];
const STEPS_PER_CALL: [i32; 7] = [32, 32, 16, 8, 4, 2, 1];
const DT: [f32; 7] = [0.0, 1.0, 0.5, 0.25, 0.125, 0.0625, 0.03125];
const MASK: [i32; 7] = [63, 31, 15, 7, 3, 1, 0];

/// Row of the ground tick 0x49bd40.
pub const ROW_GROUND: usize = 3;
/// Row of the controller tick 0x406720.
pub const ROW_CONTROLLER: usize = 0;

/// Result of [`rate_query`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rate {
    pub steps_per_second: i32,
    pub steps_per_call: i32,
    pub dt: f32,
    /// The tick runs on this call.
    pub fires: bool,
}

/// `0x414b10(1, row, dist, phase, …, flag)` at `g_SchedStep` = `sched_step`. `dist` ≥ 0.
pub fn rate_query(row: usize, dist: f32, phase: i32, sched_step: i32, flag: bool) -> Rate {
    if sched_step < 0x10 {
        return Rate { steps_per_second: 32, steps_per_call: 1, dt: 0.03125, fires: true };
    }
    let column = if flag { 0 } else { ((dist as i32) / 16).min(19) as usize };
    let i = ROWS[row][column] as usize;
    let mask = MASK[i];
    Rate {
        steps_per_second: STEPS_PER_SECOND[i],
        steps_per_call: STEPS_PER_CALL[i],
        dt: DT[i],
        fires: (phase.wrapping_add(sched_step / 2)) & mask == mask,
    }
}
