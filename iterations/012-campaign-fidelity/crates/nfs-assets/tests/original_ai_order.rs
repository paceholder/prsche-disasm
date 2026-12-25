//! The per-step call order of the player and the AI cars against the original
//! (`scripts/research/replay-ai-order.py`: the real race set-up 0x411130, the
//! controller rebuild 0x406710 and `Sched_Step` 0x414ff0 with the car callbacks
//! stubbed and logged as `(step, VA, car)`; synthetic fixture
//! `tests/fixtures/sched-order.tsv`). Needs `local/game` for the track (skipped
//! otherwise).
//!
//! Compared: the calls `OriginalAiField::trace` logs (car callbacks and the AI
//! functions). Not compared: the calls the field does not model (contact effects
//! 0x410280, the reaction script step 0x40ab80, the queue's no-op callbacks and
//! the globals of `Sched_Step`), and `Car_TrackProgressTick` on odd steps (it
//! returns at once there, `race-finish.md` section 2).
//!
//! Spec: ai-drivers "The race progress tick runs in the every-step queue" (scenario
//! "Forced stop timing").

use std::path::{Path, PathBuf};

use nfs_assets::physics::original_contact::PreparedContactState;
use nfs_assets::physics::original_lcg::OriginalLcg;
use nfs_assets::physics::original_pair::PairGlobals;
use nfs_assets::physics::original_support_owner::OriginalSupportOwner;
use nfs_assets::physics::original_vehicle::ground::{GroundAdapter, GroundHit, GroundQuery};
use nfs_assets::physics::original_vehicle::{OriginalCar, OriginalVehicle};
use nfs_assets::race::finish::{fraction, RaceCar, RaceGlobals, RaceTable};
use nfs_assets::race::original_ai::field::{trace_va, FieldQueue, OriginalAiField, OriginalAiTrack};
use nfs_assets::race::original_ai::track::TrackNodes;

const FIXTURE: &str = include_str!("fixtures/sched-order.tsv");

fn game() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../local/game/GameData")
}

/// Flat ground at the height of the nearest node.
struct NodeGround<'a> {
    t: &'a TrackNodes,
}

impl GroundQuery for NodeGround<'_> {
    fn wheel_ground(&mut self, _wheel: usize, p: [f32; 3]) -> Option<GroundHit> {
        let k = self.t.locate(p, 0);
        Some(GroundHit::at(p, self.t.nodes[k as usize].pos_04[1], [0.0, 1.0, 0.0], 1))
    }
}

struct Queue<'a> {
    t: &'a TrackNodes,
    race: RaceTable,
}

impl FieldQueue for Queue<'_> {
    fn ground(
        &mut self,
        _index: usize,
        car: &mut OriginalCar,
        adapter: &mut GroundAdapter,
        _owners: &mut [OriginalSupportOwner; 4],
        lcg: &mut OriginalLcg,
    ) {
        adapter.ground_step(car, &mut NodeGround { t: self.t }, lcg);
    }
    fn barrier(
        &mut self,
        _index: usize,
        _state: &mut PreparedContactState,
        _half: [f32; 3],
        _owner: Option<&mut OriginalSupportOwner>,
    ) -> Option<nfs_assets::physics::original_vehicle::driver::BarrierHit> {
        None
    }
    fn race_table(&mut self) -> Option<&mut RaceTable> {
        Some(&mut self.race)
    }
}

fn axes_at(t: &TrackNodes, node: i32) -> [[f32; 3]; 3] {
    let f = t.nodes[node as usize].forward_1c;
    let l = (f[0] * f[0] + f[2] * f[2]).sqrt();
    let f = [f[0] / l, 0.0, f[2] / l];
    [[f[2], 0.0, -f[0]], [0.0, 1.0, 0.0], f]
}

const MODELLED: [u32; 10] = [
    trace_va::TRACK_LOCATE,
    trace_va::READ_INPUTS,
    trace_va::TARGET_SPEED,
    trace_va::DRIVE,
    trace_va::DYNAMICS,
    trace_va::GROUND,
    trace_va::COLLIDE,
    trace_va::PROGRESS,
    trace_va::INTEGRATE_POSITION,
    trace_va::INTEGRATE_ORIENTATION,
];

/// The calls both sides are compared on: the player's calls and the progress
/// ticks of every car (the AI cars' own calls are not in the original order yet,
/// approximation A333).
fn compared(step: i32, va: u32, car: usize) -> bool {
    if !MODELLED.contains(&va) || (va == trace_va::PROGRESS && step & 1 == 1) {
        return false;
    }
    car == 0 || va == trace_va::PROGRESS
}

/// The original's log of run `run`: per step, the compared `(VA, car)` calls.
fn recorded(run: &str) -> Vec<(i32, Vec<(u32, usize)>)> {
    let mut steps: Vec<(i32, Vec<(u32, usize)>)> = Vec::new();
    for line in FIXTURE.lines().filter(|l| !l.starts_with('#')).skip(1) {
        let f: Vec<&str> = line.split('\t').collect();
        if f[0] != run {
            continue;
        }
        let step: i32 = f[1].parse().unwrap();
        let va = u32::from_str_radix(f[3], 16).unwrap();
        let car: i32 = f[5].parse().unwrap();
        if steps.last().is_none_or(|s| s.0 != step) {
            steps.push((step, Vec::new()));
        }
        if car >= 0 && compared(step, va, car as usize) {
            steps.last_mut().unwrap().1.push((va, car as usize));
        }
    }
    steps
}

#[test]
fn field_calls_the_cars_in_the_original_order() {
    if !game().exists() {
        eprintln!("skipped: no local/game");
        return;
    }
    let g = game();
    let crp = std::fs::read(g.join("Track/alps.crp")).unwrap();
    let jnc = std::fs::read(g.join("Track/alps.jnc")).ok();
    let lsp = std::fs::read(g.join("Track/racer/work/alps0.lsp")).unwrap();
    let sim = std::fs::read(g.join("Simulation/CarData/356Acoupe16.sim")).unwrap();
    let ais = std::fs::read(g.join("Simulation/AICarData/356A.ais")).unwrap();
    let half = [0.84, 0.6, 1.88];
    let wheels = [[-0.7, -0.6, 1.1], [0.7, -0.6, 1.1], [-0.7, -0.6, -1.0], [0.7, -0.6, -1.0]];
    for (run, n_ai) in [("p1_ai1", 1usize), ("p1_ai3", 3)] {
        let t = OriginalAiTrack::from_files("alps", false, &crp, jnc.as_deref(), &lsp).unwrap();
        let mut player = OriginalVehicle::from_sim(&sim, "356A", half, wheels).unwrap();
        let mut s140 = player.car.specs.field_140;
        let mut field = OriginalAiField::new(t, &ais, "356A", &mut s140);
        player.car.specs.field_140 = s140;
        let nodes = field.track.nodes.clone();
        let mut ground = NodeGround { t: &nodes };
        player.set_pose(nodes.nodes[30].pos_04, axes_at(&nodes, 30), [0.0; 3], [0.0; 3], &mut ground);
        for slot in 0..n_ai {
            let (p, axes) = field.grid_slot(30, slot);
            field.spawn(player.clone(), p, axes, &mut ground);
        }
        let globals = RaceGlobals {
            laps_6573f0: 2,
            nodes_per_lap: nodes.lap_nodes_04,
            ..Default::default()
        };
        let mut positions = vec![player.car.position_330];
        positions.extend(field.cars.iter().map(|c| c.vehicle.car.position_330));
        let cars = positions
            .iter()
            .enumerate()
            .map(|(i, &p)| {
                let start = fraction(&globals, &nodes, nodes.locate(p, 0));
                RaceCar::new(i as i32, i == 0, false, start, 1.0)
            })
            .collect();
        let mut queue = Queue { t: &nodes, race: RaceTable::new(globals, cars) };
        let mut pair = PairGlobals::default();
        field.start_by_step = true;
        player.car.globals.sched_step_606ac4 = 0;
        let want = recorded(run);
        assert!(!want.is_empty(), "{run}: no rows");
        let mut next = 0;
        for step in 0..=want.last().unwrap().0 {
            field.trace = Some(Vec::new());
            field.step(&mut player, 0, &mut pair, &mut queue);
            let got: Vec<(u32, usize)> = field
                .trace
                .take()
                .unwrap()
                .into_iter()
                .filter(|&(va, car)| compared(step, va, car))
                .collect();
            if want.get(next).is_some_and(|w| w.0 == step) {
                assert_eq!(got, want[next].1, "{run} step {step:#x}: call order");
                next += 1;
            }
        }
        assert_eq!(next, want.len(), "{run}: steps compared");
    }
}
