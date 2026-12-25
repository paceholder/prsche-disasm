//! Player camera driver: the 64 Hz clock, the per-step dispatch of `Camera_UpdateAll 0x463c30`
//! (one player; no crash camera, re-init, pause orbit or replay cameras), the AnimCam race
//! intro (`Camera_UpdateAnim 0x462f30`, [`super::anim`]), `Camera_Set
//! 0x465790`, `Camera_Cycle 0x465a60` (C key) with the snap `0x4618b0`, and the per-frame view
//! build (`Camera_BuildView 0x464f80`, view part).
//!
//! Notes: `docs/re/camera.md` of the research workspace.

use std::sync::Arc;

use super::anim::{update_anim, CameraAnimation};
use super::original::{
    add, build_view, clamped_height, transform, update_bumper, update_bumper2, update_heli,
    update_tail, CameraGlobals, CameraParam, CameraRecord, CameraView, CameraWorld, CarView,
    DriverCamera, LookKeys, CAMERA_PARAMS, UPDATE_HZ,
};

/// Player list at `0x658294` (`res+0x208`) as the front end writes it from Options → Kameras
/// `Camera.1..4` (`FE_WriteCarConfig` 0x4eeda0) with the defaults 0, 1, 2, 3
/// (`FEdaCameras_Init` 0x4e4d40): BumperCam, BumperCam2, TailCam0, TailCam1. The `fe.txt`
/// list (BumperCam2, BumperCam, TailCam0, HeliCam2) is overwritten by it. `Camera_Cycle`
/// picks `list[index & 3]`.
pub const CYCLE_LIST: [i16; 4] = [0, 1, 2, 3];
/// `+0xbe` after `Camera_RaceInit 0x4640b0`: every race init (replays too) starts the cycle at
/// `list[0]` (with the Options defaults BumperCam).
pub const RACE_INIT_CYCLE_INDEX: i16 = 0;
/// Camera id of the AnimCam race intro (`Camera_RaceInit 0x4640b0` starts in it).
pub const ANIM_CAM: i16 = 14;
/// Steps after a camera change with the fixed 0.1 lag (`+0xc1 = 0x32`).
pub const SETTLE_STEPS: i8 = 0x32;
/// Longest frame the clock catches up on (a stalled tab must not replay seconds of steps).
const MAX_FRAME_S: f64 = 0.25;

/// Name of a camera id (`g_CameraNameTable 0x5d6470`).
pub fn camera_name(id: i16) -> &'static str {
    match id {
        0 => "BumperCam",
        1 => "BumperCam2",
        2 => "TailCam0",
        3 => "TailCam1",
        4 => "TailCam2",
        5 => "HeliCam0",
        6 => "HeliCam1",
        7 => "HeliCam2",
        8 => "ShotgunCam2",
        9 => "ShotgunCam3",
        10 => "CircleCam",
        11 => "SplineCam",
        12 => "TVCam",
        13 => "BlimpCam",
        14 => "AnimCam",
        15 => "ReverseCam1",
        _ => "Camera",
    }
}

/// A track without node heights or ceilings: the TailCam/HeliCam slope term is 0.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FlatWorld;

impl CameraWorld for FlatWorld {
    fn node_step(&self, node: i32, delta: i32) -> i32 {
        node + delta
    }
    fn node_y(&self, _node: i32) -> f32 {
        0.0
    }
}

/// Camera record, parameter table and clock of the player.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerCamera {
    pub record: CameraRecord,
    /// `g_CameraParams` with row 1 = the car's `drivercampos` (race init).
    pub params: [CameraParam; 20],
    /// `+0xbe` cycle index.
    pub cycle_index: i16,
    pub globals: CameraGlobals,
    pub keys: LookKeys,
    /// Seconds not yet stepped.
    clock: f64,
    started: bool,
    /// The track's intro animation (`CamAnimList_NewPlayer 0x471a50`); `None` skips the intro.
    intro: Option<Arc<CameraAnimation>>,
    /// Steps since the intro player was created (`g_SchedStep - start`).
    intro_steps: i32,
}

impl PlayerCamera {
    /// `Camera_RaceInit 0x4640b0`: row 1 and `+0x4c` from the car's cockpit camera, id AnimCam.
    /// The first [`advance`](Self::advance) sets `CYCLE_LIST[cycle_index & 3]`. The original
    /// race init stores index 0 (so the race starts in `list[0]`, `Camera_UpdateAnim 0x462f30`);
    /// a race passes [`RACE_INIT_CYCLE_INDEX`], other indices are a test convenience.
    pub fn new(driver: DriverCamera, cycle_index: i16) -> Self {
        let mut params = CAMERA_PARAMS;
        params[1].offset = driver.position;
        let record = CameraRecord {
            cockpit_rot_4c: driver.rotation_deg,
            id_bc: ANIM_CAM,
            // `Camera_RaceInit`: flags byte = split-screen bit 7 | 0x20 (no look-at).
            flags_c0: 0x20,
            ..CameraRecord::default()
        };
        Self {
            record,
            params,
            cycle_index,
            globals: CameraGlobals::default(),
            keys: LookKeys::default(),
            clock: 0.0,
            started: false,
            intro: None,
            intro_steps: 0,
        }
    }

    /// The race-intro animation to play from the next start (`None`: start straight in the
    /// cycle camera, as without track data).
    pub fn set_intro(&mut self, anim: Option<Arc<CameraAnimation>>) {
        self.intro = anim;
    }

    pub fn intro(&self) -> Option<&CameraAnimation> {
        self.intro.as_deref()
    }

    /// The shared intro animation (kept when the camera is rebuilt for another car).
    pub fn intro_handle(&self) -> Option<Arc<CameraAnimation>> {
        self.intro.clone()
    }

    /// The AnimCam intro is running (or about to start).
    pub fn in_intro(&self) -> bool {
        self.record.id_bc == ANIM_CAM
    }

    /// Steps the intro has played (`g_SchedStep` - start of the AnimCam player).
    pub fn intro_steps(&self) -> i32 {
        self.intro_steps
    }

    pub fn id(&self) -> i16 {
        self.record.id_bc
    }

    pub fn name(&self) -> &'static str {
        camera_name(self.record.id_bc)
    }

    /// The in-car views (`+0xc3` bit 3: id < 2).
    pub fn is_in_car(&self) -> bool {
        self.record.id_bc < 2
    }

    /// Restart from the race-init state (`Camera_RaceInit 0x4640b0`: id AnimCam, cycle index 0;
    /// the next advance sets the camera again).
    pub fn restart(&mut self) {
        self.cycle_index = RACE_INIT_CYCLE_INDEX;
        self.record.id_bc = ANIM_CAM;
        self.record.flags_c0 = (self.record.flags_c0 & 0x80) | 0x20;
        self.record.half_fov_58 = 37.5;
        self.record.near_5c = 0.5;
        self.clock = 0.0;
        self.started = false;
        self.intro_steps = 0;
    }

    /// The cycle camera the intro hands over to (`Camera_Set(player, list[0])` in 0x462f30).
    fn end_intro(&mut self, car: &CarView, world: &mut impl CameraWorld) {
        self.set(CYCLE_LIST[(self.cycle_index as u16 & 3) as usize], car, world);
    }

    /// `Camera_UpdateAnim 0x462f30` at `elapsed`; at the end the cycle camera is set and
    /// updated in the same step (the extra `Camera_UpdateAll`). Returns whether it played.
    fn anim_step(&mut self, elapsed: i32, car: &CarView, world: &mut impl CameraWorld) -> bool {
        let playing = match &self.intro {
            Some(anim) => update_anim(&mut self.record, car, anim, elapsed),
            None => false,
        };
        if !playing {
            self.end_intro(car, world);
            self.step(car, world);
        }
        playing
    }

    /// Copies table flag bits 0..5 to record flag bits 1..6 (bits 0 and 7 are kept).
    fn load_flags(&mut self) {
        let table = (self.params[self.record.id_bc as usize].flags << 1) as u8;
        self.record.flags_c0 = (self.record.flags_c0 & 0x81) | (table & 0x7e);
    }

    fn leaves_chase(&self) -> bool {
        !(2..=7).contains(&self.record.id_bc)
    }

    /// `Camera_ResetChaseOffset 0x465cf0`: offset = -4 * F.
    fn reset_chase_offset(&mut self, car: &CarView) {
        let f = car.axes_364[2];
        self.record.offset_08 = [f[0] * -4.0, f[1] * -4.0, f[2] * -4.0];
    }

    /// `0x4618b0`: rigid offset `R * row` (height clamped under ceilings), eye, and the matrix
    /// car axes with R and F negated. Runs on a change to an id outside 2..7.
    fn snap(&mut self, car: &CarView, world: &mut impl CameraWorld) {
        let row = self.params[self.record.id_bc as usize].offset;
        let mut t = transform(row, &car.axes_364);
        t[1] = clamped_height(world, car.pos_330, self.record.eye_24, t[1]);
        self.record.eye_24 = add(t, car.pos_330);
        self.record.offset_08 = t;
        let [r, u, f] = car.axes_364;
        self.record.matrix_7c = [[-r[0], -r[1], -r[2]], u, [-f[0], -f[1], -f[2]]];
    }

    /// `0x4618b0(player)` called by `Car_ResetToTrack 0x40f540` after it moves the player car:
    /// the camera snaps to the car at the current id. Nothing to do before the intro ends.
    pub fn snap_to_car(&mut self, car: &CarView, world: &mut impl CameraWorld) {
        if self.started && self.record.id_bc != ANIM_CAM {
            self.snap(car, world);
        }
    }

    /// Common tail of `Camera_Set`/`Camera_Cycle` after the id is chosen.
    fn changed(&mut self, car: &CarView, world: &mut impl CameraWorld) {
        if self.record.id_bc > 20 {
            self.record.id_bc = CYCLE_LIST[0];
        }
        self.record.settle_c1 = SETTLE_STEPS;
        self.record.look_angle_c6 = 0;
        self.load_flags();
        if self.leaves_chase() {
            self.snap(car, world);
        }
    }

    /// `Camera_Set 0x465790(player, id)` outside replays.
    pub fn set(&mut self, id: i16, car: &CarView, world: &mut impl CameraWorld) {
        if self.leaves_chase() {
            self.reset_chase_offset(car);
        }
        self.record.id_bc = id;
        self.record.half_fov_58 = 37.5;
        self.record.near_5c = 0.5;
        self.changed(car, world);
    }

    /// `Camera_Cycle 0x465a60(player)` (C key), single screen: next id of [`CYCLE_LIST`].
    /// Ignored during the AnimCam intro or while a re-init is pending.
    pub fn cycle(&mut self, car: &CarView, world: &mut impl CameraWorld) {
        if self.record.id_bc == ANIM_CAM || self.record.flags_c0 & 1 != 0 {
            return;
        }
        if self.leaves_chase() {
            self.reset_chase_offset(car);
        }
        self.cycle_index = self.cycle_index.wrapping_add(1);
        self.record.id_bc = CYCLE_LIST[(self.cycle_index as u16 & 3) as usize];
        self.changed(car, world);
    }

    /// One 64 Hz step of `Camera_UpdateAll 0x463c30` for the player.
    pub fn step(&mut self, car: &CarView, world: &mut impl CameraWorld) {
        if self.record.id_bc == ANIM_CAM {
            let elapsed = self.intro_steps;
            if self.anim_step(elapsed, car, world) {
                self.intro_steps += 1;
            }
            return;
        }
        let (rec, g, keys, params) = (&mut self.record, &self.globals, &self.keys, &self.params);
        match rec.id_bc {
            0 => update_bumper(rec, car, g, keys, params),
            1 => update_bumper2(rec, car, g, keys, params),
            id @ 2..=4 => update_tail(rec, car, world, g, keys, params, (id - 2) as i32),
            id @ 5..=7 => update_heli(rec, car, world, g, keys, params, (id - 5) as i32),
            _ => {}
        }
    }

    /// Runs the steps due after `dt` seconds (the car state is that of the end of the frame,
    /// after the car update, as the camera runs after the car callbacks). The first call starts
    /// the intro animation, or without one sets the camera of the cycle index. Returns the
    /// number of steps.
    pub fn advance(&mut self, dt: f32, car: &CarView, world: &mut impl CameraWorld) -> u32 {
        self.advance_sampled(dt, |_| *car, world, |_, _| {})
    }

    /// [`advance`](Self::advance) for a car that moves per frame: `car_at(f)` is the car at
    /// fraction `f` (0..1) of the frame in which the step falls, and `after_step` sees the
    /// camera and that car after every step (render interpolation samples each 64 Hz state).
    pub fn advance_sampled(
        &mut self,
        dt: f32,
        mut car_at: impl FnMut(f32) -> CarView,
        world: &mut impl CameraWorld,
        mut after_step: impl FnMut(&Self, &CarView),
    ) -> u32 {
        if !self.started {
            self.started = true;
            self.intro_steps = 0;
            if self.intro.is_some() && self.record.id_bc == ANIM_CAM {
                // `Camera_RaceInit 0x4640b0` runs `Camera_UpdateAll` once: the AnimCam player
                // is created at the current step and shows its first key.
                self.anim_step(0, &car_at(1.0), world);
            } else {
                self.end_intro(&car_at(1.0), world);
            }
        }
        let step = 1.0 / UPDATE_HZ as f64;
        let frame = (dt as f64).clamp(0.0, MAX_FRAME_S);
        let start = self.clock;
        self.clock += frame;
        let mut steps = 0;
        while self.clock >= step {
            self.clock -= step;
            steps += 1;
            let f = if frame > 0.0 {
                ((steps as f64 * step - start) / frame).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let car = car_at(f as f32);
            self.step(&car, world);
            after_step(self, &car);
        }
        steps
    }

    /// Fraction of the next step already elapsed (0..1).
    pub fn fraction(&self) -> f32 {
        (self.clock * UPDATE_HZ as f64).clamp(0.0, 1.0) as f32
    }

    /// Per-frame view from the latest step (no interpolation), looking at `target` (the
    /// looked-at car's `+0x330`).
    pub fn view(&mut self, target: [f32; 3]) -> CameraView {
        build_view(&mut self.record, target)
    }

    /// The view of the current state without touching the record (render interpolation
    /// samples every step; `view()` writes the look-at matrix once per frame).
    pub fn peek_view(&self, target: [f32; 3]) -> CameraView {
        build_view(&mut self.record.clone(), target)
    }

    /// Rear-view mirror view (`Camera_BuildView 0x464f80` in mode 1, called by `0x468ca0` for the
    /// mirror view `0x628144` on camera slot 0): eye = car `+0x330` with `y` raised by
    /// `g_CameraParams[current id].y` (`0x5cf614`); rows right = -R (`-+0x364`), up = U
    /// (`+0x370`), forward = -F (`-+0x37c`); FOV from the record (`+0x58`), near `+0x5c` - 0.35.
    pub fn mirror_view(&self, car: &CarView) -> CameraView {
        let neg = |v: [f32; 3]| [-v[0], -v[1], -v[2]];
        let id = (self.record.id_bc.max(0) as usize).min(self.params.len() - 1);
        let p = car.pos_330;
        let eye = [p[0], p[1] + self.params[id].offset[1], p[2]];
        let [r, u, f] = car.axes_364;
        let forward = neg(f);
        CameraView {
            eye,
            matrix: [neg(r), u, forward],
            target: add(eye, forward),
            fov_deg: 2.0 * self.record.half_fov_58,
            near: self.record.near_5c - 0.35,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn car(pos: [f32; 3]) -> CarView {
        CarView {
            node_08: 0,
            pos_330: pos,
            axes_364: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            half_extents_3a8: [0.9, 0.6, 2.1],
            direction_d30: 1,
            lateral_speed_d58: 0.0,
            forward_speed_d60: 20.0,
        }
    }

    #[test]
    fn mirror_view_looks_back_from_the_camera_height() {
        let c = car([10.0, 0.5, 20.0]);
        let mut cam = PlayerCamera::new(DriverCamera::DEFAULT, 2);
        cam.advance(0.01, &c, &mut FlatWorld); // TailCam0: g_CameraParams[2].y = 1.15
        let v = cam.mirror_view(&c);
        assert_eq!(v.eye, [10.0, 0.5 + 1.15, 20.0]);
        assert_eq!(v.matrix, [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]]);
        assert_eq!(v.target, [10.0, 1.65, 19.0]);
        assert_eq!(v.fov_deg, 75.0);
        assert!((v.near - 0.15).abs() < 1e-6);
    }

    #[test]
    fn steps_at_64_hz_independent_of_frame_rate() {
        let c = car([0.0; 3]);
        for (fps, frames) in [(60u32, 60u32), (30, 30), (144, 144), (64, 64)] {
            let mut cam = PlayerCamera::new(DriverCamera::DEFAULT, 2);
            let total: u32 = (0..frames)
                .map(|_| cam.advance(1.0 / fps as f32, &c, &mut FlatWorld))
                .sum();
            assert!((63..=64).contains(&total), "{fps} fps: {total} steps");
        }
        // A stalled frame catches up on at most 0.25 s.
        let mut cam = PlayerCamera::new(DriverCamera::DEFAULT, 2);
        assert_eq!(cam.advance(5.0, &c, &mut FlatWorld), 16);
    }

    #[test]
    fn first_advance_sets_the_camera_then_steps() {
        let c = car([0.0, 0.5, 0.0]);
        let mut cam = PlayerCamera::new(DriverCamera::DEFAULT, 2);
        assert_eq!(cam.id(), ANIM_CAM);
        // Less than one step: Camera_Set ran (offset -4 F from AnimCam), no update yet.
        assert_eq!(cam.advance(0.01, &c, &mut FlatWorld), 0);
        assert_eq!(cam.name(), "TailCam0");
        assert_eq!(cam.record.offset_08, [0.0, 0.0, -4.0]);
        assert_eq!(cam.record.settle_c1, SETTLE_STEPS);
        // The next step is exactly one Camera_UpdateTail on the same record.
        let mut direct = cam.record;
        update_tail(
            &mut direct,
            &c,
            &mut FlatWorld,
            &CameraGlobals::default(),
            &LookKeys::default(),
            &cam.params,
            0,
        );
        assert_eq!(cam.advance(0.01, &c, &mut FlatWorld), 1);
        assert_eq!(cam.record, direct);
        // The view reads the latest state without interpolation.
        let eye = cam.record.eye_24;
        assert_eq!(cam.advance(0.001, &c, &mut FlatWorld), 0);
        let view = cam.view(c.pos_330);
        assert_eq!(view.eye, eye);
        assert_eq!((view.fov_deg, view.near), (75.0, 0.5));
    }

    #[test]
    fn cycle_wraps_after_four_and_settles() {
        let c = car([0.0; 3]);
        let mut cam = PlayerCamera::new(DriverCamera::DEFAULT, 2);
        // No cycling during the intro.
        cam.cycle(&c, &mut FlatWorld);
        assert_eq!(cam.id(), ANIM_CAM);
        let settle = |cam: &mut PlayerCamera| {
            for _ in 0..4 {
                cam.advance(0.25, &c, &mut FlatWorld);
            }
        };
        settle(&mut cam);
        assert_eq!(cam.record.settle_c1, 0);
        let mut names = Vec::new();
        for _ in 0..4 {
            cam.cycle(&c, &mut FlatWorld);
            assert_eq!(cam.record.settle_c1, SETTLE_STEPS);
            assert_eq!(cam.record.look_angle_c6, 0);
            assert_eq!(
                cam.record.flags_c0 & 0x7e,
                (cam.params[cam.id() as usize].flags << 1) as u8 & 0x7e
            );
            names.push(cam.name());
            settle(&mut cam);
        }
        assert_eq!(names, ["TailCam1", "BumperCam", "BumperCam2", "TailCam0"]);
    }

    fn intro_camera() -> PlayerCamera {
        let anim = super::super::anim::synthetic_chunk(121);
        let mut cam = PlayerCamera::new(DriverCamera::DEFAULT, 2);
        cam.set_intro(Some(Arc::new(CameraAnimation::parse(&anim).unwrap())));
        cam
    }

    #[test]
    fn intro_plays_273_steps_then_hands_over() {
        let c = car([0.0, 0.5, 0.0]);
        let mut cam = intro_camera();
        // First advance: Camera_RaceInit's direct update shows key 0, no step yet.
        assert_eq!(cam.advance(0.001, &c, &mut FlatWorld), 0);
        assert!(cam.in_intro());
        let first = cam.record.eye_24;
        assert!((first[0] - 0.0).abs() < 1e-6 && (first[2] - 3.0).abs() < 1e-5, "{first:?}");
        // No look-at during the intro (flags 0x20), FOV 75.
        assert_eq!(cam.record.flags_c0 & 0x08, 0);
        // The C key is ignored during the intro.
        cam.cycle(&c, &mut FlatWorld);
        assert!(cam.in_intro());
        let mut steps = 0;
        while cam.in_intro() {
            steps += cam.advance(1.0 / 64.0, &c, &mut FlatWorld);
            assert!(steps <= 300);
        }
        // Steps 0..=272 play (elapsed 0..272), step 273 hands over to list[2] = TailCam0
        // and updates it in the same step.
        assert_eq!(steps, 274);
        assert_eq!(cam.name(), "TailCam0");
        assert_eq!(cam.record.settle_c1, SETTLE_STEPS - 1);
        // A restart replays the intro and resets the cycle to list[0] (BumperCam).
        cam.restart();
        assert!(cam.in_intro());
        assert_eq!(cam.cycle_index, 0);
        cam.advance(0.001, &c, &mut FlatWorld);
        assert_eq!(cam.record.eye_24, first);
    }

    #[test]
    fn leaving_the_bumper_resets_the_chase_offset() {
        let c = car([0.0; 3]);
        let mut cam = PlayerCamera::new(DriverCamera::DEFAULT, 0);
        cam.advance(0.5, &c, &mut FlatWorld);
        assert_eq!(cam.name(), "BumperCam");
        // index 1 BumperCam2, 2 TailCam0: leaving BumperCam2 resets the offset to -4 F.
        cam.cycle(&c, &mut FlatWorld);
        cam.cycle(&c, &mut FlatWorld);
        assert_eq!(cam.name(), "TailCam0");
        assert_eq!(cam.record.offset_08, [0.0, 0.0, -4.0]);
    }
}
