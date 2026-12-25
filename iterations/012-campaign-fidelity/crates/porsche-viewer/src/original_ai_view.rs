//! The original AI in the renderer (change `original-ai`): with the original
//! vehicle model (O) the AI opponents are `OriginalCar`s driven by the
//! original AI (`nfs_assets::race::original_ai`), stepped with the player in
//! the original scheduler order. The `AiOpponent`s mirror them for drawing,
//! lights and race progress. The prototype keeps the kinematic AI.
//!
//! Child module of `renderer` (private renderer fields).

use super::*;
use nfs_assets::physics::original_contact::PreparedContactState;
use nfs_assets::physics::original_lcg::OriginalLcg;
use nfs_assets::physics::original_support_owner::OriginalSupportOwner;
use nfs_assets::physics::original_vehicle::ground::{FlatGround, GroundAdapter, LEGACY_SURFACE};
use nfs_assets::physics::original_vehicle::{OriginalCar, RoadGround};
use nfs_assets::race::original_ai::field::{FieldQueue, OriginalAiField};

struct Queue<'a> {
    surface: Option<&'a nfs_assets::RoadSurface>,
    /// The node graph (camera slope).
    nodes: Option<&'a nfs_assets::race::original_ai::track::TrackNodes>,
    body_owner: &'a mut OriginalSupportOwner,
    camera: &'a mut nfs_assets::camera::PlayerCamera,
    half: [f32; 3],
    /// Track objects and smackable object cars of the scene.
    world: Option<&'a mut nfs_assets::physics::original_track_pass::TrackObjectWorld>,
    smack: &'a mut nfs_assets::physics::original_smackable::SmackWorld,
    events: &'a mut Vec<nfs_assets::physics::original_track_pass::SmashEvent>,
    awake: Vec<usize>,
    race: Option<&'a mut nfs_assets::race::finish::RaceTable>,
}

impl FieldQueue for Queue<'_> {
    fn ground(
        &mut self,
        _index: usize,
        car: &mut OriginalCar,
        adapter: &mut GroundAdapter,
        owners: &mut [OriginalSupportOwner; 4],
        lcg: &mut OriginalLcg,
    ) {
        match self.surface {
            Some(surface) => adapter.ground_step(car, &mut RoadGround { surface, owners }, lcg),
            None => adapter.ground_step(
                car,
                &mut FlatGround {
                    height: 0.0,
                    surface: LEGACY_SURFACE,
                },
                lcg,
            ),
        }
    }

    /// The retained support arena `Car_TrackLocate` queries (0x499a70 body
    /// polygon search, 0x499520 alternate plane). Without it no car gets a
    /// body polygon and the alternate plane stays at the placement value.
    /// Read and derived (call-graph reading), not recorded: only with `experimental-original-port`;
    /// the default build keeps the trait default (no arena).
    #[cfg(feature = "experimental-original-port")]
    fn support(&self) -> Option<nfs_assets::physics::original_vehicle::locate::SupportArena<'_>> {
        self.surface.and_then(|s| s.original_arena())
    }

    fn barrier(
        &mut self,
        _index: usize,
        state: &mut PreparedContactState,
        half: [f32; 3],
        owner: Option<&mut OriginalSupportOwner>,
    ) -> Option<nfs_assets::physics::original_vehicle::driver::BarrierHit> {
        let surface = self.surface.filter(|s| s.uses_original_support())?;
        let owner = match owner {
            Some(o) => o,
            None => &mut *self.body_owner,
        };
        surface
            .original_barrier_contact(state, half, owner)
            .ok()
            .flatten()
            .map(Into::into)
    }

    fn objects(
        &mut self,
        index: usize,
        car: &mut OriginalCar,
        pair: &mut nfs_assets::physics::original_pair::PairCar,
        globals: &mut nfs_assets::physics::original_pair::PairGlobals,
    ) {
        use nfs_assets::physics::original_vehicle::driver::{object_car, store_object_car};
        if index != 0 {
            return;
        }
        if let Some(world) = self.world.as_deref_mut() {
            let mut o = object_car(car, pair);
            world.pass(&mut o, globals, self.events);
            store_object_car(car, pair, &o);
        }
    }

    fn smack_cars(&mut self) -> Vec<nfs_assets::physics::original_pair::PairCar> {
        self.awake = self.smack.awake();
        self.awake
            .iter()
            .map(|&i| self.smack.bodies[i].car.pair.clone())
            .collect()
    }

    fn store_smack_cars(&mut self, cars: &[nfs_assets::physics::original_pair::PairCar]) {
        for (&i, pair) in self.awake.iter().zip(cars) {
            let body = &mut self.smack.bodies[i];
            body.car.pair = pair.clone();
            body.update_world_points();
        }
    }

    fn race_table(&mut self) -> Option<&mut nfs_assets::race::finish::RaceTable> {
        self.race.as_deref_mut()
    }

    fn camera(&mut self, player: &OriginalCar, node: i16) {
        let mut view = nfs_assets::physics::original_vehicle::driver::camera_car(player, self.half);
        view.node_08 = node;
        self.camera.step(&view, &mut crate::renderer::camera_world(self.surface, self.nodes));
    }
}

impl Renderer {
    /// `.ais` data of the player's car (`GameData/Simulation/AICarData/<model>.ais`,
    /// model from [`Self::car_ais_model`]); the AI opponents use the player's car
    /// (approximation A40).
    pub fn set_car_ais(&mut self, bytes: &[u8]) {
        self.original_ais = Some(bytes.to_vec());
        self.rebuild_original_ai();
    }

    /// Model name (`res+0x2a8`) whose `.ais` the original AI needs.
    pub fn car_ais_model(&self) -> String {
        self.original_sim
            .as_ref()
            .map(|(_, m)| m.clone())
            .unwrap_or_else(|| "default".into())
    }

    /// Builds the original AI cars at the opponents' current poses, if the original
    /// model drives and the track graph, the `.ais` and the player's original car exist;
    /// otherwise drops them (the kinematic AI takes over).
    pub(super) fn rebuild_original_ai(&mut self) {
        self.rebuild_original_ai_cars();
        self.build_race_table();
    }

    /// The original race bookkeeping at the race start (`0x410730`, `race::finish`): car 0
    /// the player (human, `+0x52c` bit 2), then the AI cars; the start fraction `+0xb00` of
    /// each car's node, the finish fraction `+0xb04` of the finish trigger's node.
    pub(super) fn build_race_table(&mut self) {
        use nfs_assets::race::finish::{fraction, RaceCar, RaceGlobals, RaceTable};
        self.race_table = None;
        if !self.original_active() || self.is_mission_mode {
            return;
        }
        let (Some(track), Some(session), Some(player)) = (
            self.original_ai_track.as_ref(),
            self.race_session.as_ref(),
            self.original_vehicle.as_ref(),
        ) else {
            return;
        };
        let nodes = &track.nodes;
        let linear = self
            .linear_track
            .unwrap_or_else(|| !self.track_course.as_ref().is_some_and(|c| c.is_circuit));
        let globals = RaceGlobals {
            laps_6573f0: session.lap_tracker.total_laps as i32,
            linear_657494: linear,
            reverse_657430: track.reverse,
            nodes_per_lap: nodes.lap_nodes_04,
            ..Default::default()
        };
        let mut positions = vec![player.car.position_330];
        if let Some(field) = &self.original_ai {
            positions.extend(field.cars.iter().map(|c| c.vehicle.car.position_330));
        }
        let cars = positions
            .iter()
            .enumerate()
            .map(|(i, &p)| {
                let node = nodes.locate(p, 0);
                let start = fraction(&globals, nodes, node);
                let finish = self
                    .finish_trigger
                    .map_or(1.0, |t| fraction(&globals, nodes, nodes.locate(t, node)));
                RaceCar::new(i as i32, i == 0, linear, start, finish)
            })
            .collect();
        self.race_table = Some(RaceTable::new(globals, cars));
    }

    fn rebuild_original_ai_cars(&mut self) {
        let had = self.original_ai.take().is_some();
        if had {
            for ai in &mut self.ai_opponents {
                ai.rotation_override = None;
                ai.apply_collision_velocity([0.0; 3]);
            }
        }
        if !self.original_active() || self.ai_opponents.is_empty() {
            return;
        }
        let (Some(track), Some(ais), Some(player), Some((_, model))) = (
            self.original_ai_track.as_ref(),
            self.original_ais.as_ref(),
            self.original_vehicle.as_ref(),
            self.original_sim.as_ref(),
        ) else {
            return;
        };
        let mut template = player.clone();
        // Each opponent is its own new car object (wear and zones 0); a career car's carried-in
        // damage stays with the player (`field.spawn` restarts the template).
        template.start_zones_c8 = [0.0; 10];
        template.start_wear_78 = [0.0; 20];
        let mut s140 = template.car.specs.field_140;
        let mut field = OriginalAiField::new(track.clone(), ais, model, &mut s140);
        // `Game.Difficutly` -> SKILL `[0x6573f4]` (FE_WriteCarConfig 0x4eb470, key 0x12).
        field.options.skill_6573f4 = self.race_options.difficulty;
        template.car.specs.field_140 = s140;
        // Grid on the node graph ahead of the player (A44): upstream's grid behind the
        // player has no road on point-to-point tracks (alps starts at node 0).
        let start = field.track.nodes.locate(player.car.position_330, 0);
        let racers = 1 + self.ai_opponents.len() as i32;
        for slot in 0..self.ai_opponents.len() {
            // A211: the new frame uses node up instead of the body support normal.
            let placement = if cfg!(feature = "experimental-original-port") {
                self.start_slot(racers - 1 - slot as i32, racers)
            } else {
                None
            };
            let (centre, axes) = match placement {
                Some(s) => {
                    (s.position, nfs_assets::race::original_ai::start::frame_axes(s.up, s.forward))
                }
                None => field.grid_slot(start, slot),
            };
            let mut owners: [OriginalSupportOwner; 4] = Default::default();
            match self.road_surface.as_ref() {
                Some(surface) => field.spawn(
                    template.clone(),
                    centre,
                    axes,
                    &mut RoadGround {
                        surface,
                        owners: &mut owners,
                    },
                ),
                None => field.spawn(
                    template.clone(),
                    centre,
                    axes,
                    &mut FlatGround {
                        height: 0.0,
                        surface: LEGACY_SURFACE,
                    },
                ),
            }
            if let Some(c) = field.cars.last_mut() {
                if let Some(skill) = self.race_options.opponent_skills.get(slot) {
                    c.skill_154 = *skill;
                }
                c.vehicle.owners = owners;
            }
        }
        self.original_ai = Some(field);
        self.drawn_ai.clear();
        self.mirror_original_ai(0.0, None);
    }

    /// One frame of the player and the original AI cars (instead of the player-only
    /// scheduler step): the 64 Hz steps due after `dt`.
    pub(super) fn run_original_field(&mut self, dt: f32, word: u32) {
        // The AI cars race on after the player finished (they brake once they finish).
        let running = self.race_session.as_ref().is_none_or(|s| {
            s.phase.is_racing() || matches!(s.phase, nfs_assets::RacePhase::Finished { .. })
        });
        let (Some(player), Some(field)) = (self.original_vehicle.as_mut(), self.original_ai.as_mut())
        else {
            return;
        };
        field.running = running;
        // With the original race bookkeeping the AI start at the green-light step (0x1c0).
        // (`Sched_Step` 0x414ff0 is read, not recorded: only with the experimental feature.)
        field.start_by_step =
            self.race_table.is_some() && cfg!(feature = "experimental-original-port");
        let mut queue = Queue {
            surface: self.road_surface.as_ref(),
            nodes: self.original_ai_track.as_ref().map(|t| &t.nodes),
            body_owner: &mut self.body_support_owner,
            camera: &mut self.player_camera,
            half: player.half_extents,
            world: self.track_world.as_mut(),
            smack: &mut self.smack_world,
            events: &mut self.smash_events,
            awake: Vec::new(),
            race: self.race_table.as_mut(),
        };
        let mut view =
            nfs_assets::physics::original_vehicle::driver::camera_car(&player.car, player.half_extents);
        view.node_08 = player.locator.track.node_00;
        queue.camera.advance(0.0, &view, &mut crate::renderer::camera_world(queue.surface, queue.nodes));
        // Previous and current 64 Hz states for drawing (A106).
        let sample = |player: &nfs_assets::physics::original_vehicle::OriginalVehicle,
                      camera: &nfs_assets::camera::PlayerCamera| {
            (car_pose(&player.car), camera.peek_view(player.car.position_330))
        };
        let mut states = self.drawn_states.take().unwrap_or_else(|| {
            let (pose, view) = sample(player, queue.camera);
            nfs_assets::render_interp::DrawnStates::new(pose, view)
        });
        let ai_poses = |field: &OriginalAiField| -> Vec<_> {
            field.cars.iter().map(|c| car_pose(&c.vehicle.car)).collect()
        };
        if self.drawn_ai.len() != field.cars.len() {
            self.drawn_ai = ai_poses(field).into_iter().map(|p| [p, p]).collect();
        }
        for _ in 0..player.clock.advance(dt) {
            let word = replay_word(
                &mut self.input_record,
                self.replay_words.as_deref(),
                player.car.globals.sched_step_606ac4,
                word,
            );
            field.step(player, word, &mut self.pair_globals, &mut queue);
            if cfg!(feature = "experimental-original-port") {
                let cars: Vec<&OriginalCar> =
                    std::iter::once(&player.car).chain(field.cars.iter().map(|c| &c.vehicle.car)).collect();
                super::skid_step(&mut self.skid_feed, Some(&field.track.nodes), &cars);
            }
            let (pose, view) = sample(player, queue.camera);
            states.push(pose, view);
            for (d, p) in self.drawn_ai.iter_mut().zip(ai_poses(field)) {
                *d = [d[1], p];
            }
        }
        states.alpha = player.clock.fraction();
        let alpha = states.alpha;
        self.drawn_states = Some(states);
        let blended: Vec<_> = self
            .drawn_ai
            .iter()
            .map(|d| nfs_assets::render_interp::blend_pose(&d[0], &d[1], alpha))
            .collect();
        self.mirror_original_ai(dt, Some(&blended));
    }

    /// JSON of the original AI cars (debugging / headless checks): node, laps,
    /// position, up · ground normal, speed, gear, gas, brake, steer.
    pub fn original_ai_json(&self) -> String {
        let Some(field) = &self.original_ai else {
            return "null".into();
        };
        let cars: Vec<String> = field
            .cars
            .iter()
            .map(|c| {
                let k = &c.vehicle.car;
                format!(
                    r#"{{"node":{},"laps":{},"pos":[{:.2},{:.2},{:.2}],"up":{:.2},"h":{:.2},"v":{:.2},"gear":{},"gas":{},"brake":{},"steer":{},"target":{:.1},"db0":{},"skill":{:?},"bup":[{:.3},{:.3},{:.3}]}}"#,
                    c.ai.locator_08.node_00, c.laps, k.position_330[0], k.position_330[1],
                    k.position_330[2], k.ground_up_3a0, k.height_424, k.vel_ground_d58[2],
                    k.gear_d82, k.gas_eff_d7f, k.brake_eff_d80, k.steer_d94, c.ai.target_eb8,
                    k.start_db0, c.skill_154, k.axes_364[1][0], k.axes_364[1][1], k.axes_364[1][2]
                )
            })
            .collect();
        format!(
            r#"{{"running":{},"reverse":{},"skill":{},"mirror":{},"cars":[{}]}}"#,
            field.running,
            field.track.reverse,
            field.options.skill_6573f4,
            self.race_options.mirror,
            cars.join(",")
        )
    }

    /// Copies each AI car's pose, speed and controls into its `AiOpponent`.
    fn mirror_original_ai(&mut self, dt: f32, drawn: Option<&[nfs_assets::render_interp::CarPose]>) {
        use nfs_assets::physics::original_adapter::from_original;
        let (center, _) = self.collision_box_or_fallback();
        let Some(field) = &self.original_ai else {
            return;
        };
        for (i, (ai, c)) in self.ai_opponents.iter_mut().zip(&field.cars).enumerate() {
            let car = &c.vehicle.car;
            // Drawn pose: the blend of the last two 64 Hz states (A106).
            let pose = drawn.and_then(|d| d.get(i)).copied().unwrap_or_else(|| car_pose(car));
            let [r, u, f] = pose.axes.map(from_original);
            let q = Quat::from_mat3(&glam::Mat3::from_cols(r, u, -f)).normalize();
            ai.position = (from_original(pose.position) - q * center).to_array();
            ai.rotation_override = Some(glam::Mat3::from_quat(q));
            ai.velocity = from_original(car.velocity_33c).to_array();
            let fwd = -(q * Vec3::Z);
            ai.forward = fwd.to_array();
            ai.yaw = (-fwd.x).atan2(-fwd.z);
            ai.current_speed = car.vel_ground_d58[2];
            ai.wheel_distance += car.vel_ground_d58[2] * dt;
            ai.current_controls.throttle = car.gas_eff_d7f as f32 / 255.0;
            ai.current_controls.brake = car.brake_eff_d80 as f32 / 255.0;
            ai.current_controls.steer = (car.steer_d94 as f32 / 127.0).clamp(-1.0, 1.0);
            if let Some(course) = &self.track_course {
                ai.distance_along_course = course.distance_along_course(ai.position);
            }
            ai.laps_completed = c.laps.max(0) as u32;
            // Zones the pair collision wrote to the AI car, for its damage morph (A311); behind
            // the feature like the morph itself.
            if cfg!(feature = "experimental-original-port") {
                ai.damage_4e4.copy_from_slice(&car.damage_4e4[..9]);
            }
        }
    }
}
