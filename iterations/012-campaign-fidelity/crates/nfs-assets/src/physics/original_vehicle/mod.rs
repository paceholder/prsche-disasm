//! Original NFS5 vehicle model from `nfs5.exe`, ported piece by piece.
//!
//! Source: `docs/re/vehicle.md` in the workspace root (call graph, SIM field
//! consumers, recommended split V1..V6). Each piece is verified against
//! outputs recorded by executing the original bytes in Unicorn
//! (`scripts/research/vehicle_harness.py` and one recorder per piece).
//!
//! Arithmetic follows the original x87 operation order: f64 stands in for
//! the x87 register stack and every original f32 store is rounded with
//! `as f32`. The recorders run with the control word the CRT start-up sets
//! (`_fpinit` `0x5a3dba`: 53-bit precision), where f64 reproduces the x87
//! results bit for bit.
//!
//! - [`sim`]: V1, SIM load scaling and derived fields (`0x49c6c0` tail,
//!   `0x49cb50`).
//! - [`tyre`]: V2, grip and tyre force incl. the handbrake slide
//!   (`0x4a1900`, `0x4a20d0`, `0x4a1c70`, `0x4a1dc0`).
//! - [`engine`]: V3, engine rpm, drive force, drag and the automatic
//!   gearbox (`0x49e440`, `0x49daf0`, `0x49d9b0` with no other cars).
//! - [`controls`]: V4, input word, steering rate, gear requests,
//!   auto-reverse and race-start gating (`0x4991e0`, `0x413890`,
//!   `0x49dd20`).
//! - [`car`]: [`OriginalCar`], the original car state (offset-named
//!   fields, wheel records, globals) the V5 step runs on.
//! - [`step`]: V5, the planar 32 Hz step and the 64 Hz integration
//!   (`0x49fd30`, `0x49f160`, `0x49f0c0`, `0x49ba30`, `0x49b7a0`,
//!   `0x49b8e0`) in the scheduler order ([`scheduler_step`], [`step_64hz`]).
//! - [`driver`]: the engine integration (model switch, 64 Hz clock, input
//!   word, collision view, [`OriginalVehicle`]).
//! - [`attitude`]: V6, wheel ground contact, suspension and the kinematic
//!   pitch/roll model (`0x499a70`, `0x49a900`, `0x49bc80`, `0x499730`).
//! - [`locate`]: `Car_TrackLocate` `0x49af70` (track node, body support
//!   owner, alternate plane `0x499520`, surface, heading).
//! - [`ground`]: V6, `Car_GroundContactTick` `0x49bd40` (vertical contact,
//!   landing) and the engine's per-wheel ground queries.
//! - [`tilt`]: the tilted-car contact `0x496610` / `0x495f30` of the
//!   ground tick.

pub mod attitude;
pub mod car;
pub mod controls;
pub mod driver;
pub mod engine;
pub mod ground;
pub mod locate;
pub mod sim;
pub mod step;
pub mod tilt;
pub mod tyre;

pub use attitude::{wheel_ground_and_attitude, WheelGround};
pub use car::{
    car_alignment_noise, car_damage_aero, car_damage_brakes, car_damage_engine, car_damage_gearbox,
    car_damage_tyres, car_part_wear_apply, car_race_init_parts, race_final_damage, DamageHelpers, DamagePart, OriginalCar, OriginalGlobals,
    OriginalWheel, RaceDamage, TrackFields,
};
pub use controls::{apply_controls, gear_request, read_inputs, ControlsCar, ControlsEnv};
pub use driver::{input_word, CarSetup, OriginalVehicle, StepClock, VehicleModel};
pub use engine::{auto_gearbox, engine_drive_force, EngineCar, EngineEnv};
pub use ground::{
    ground_contact_tick, FlatGround, GroundAdapter, GroundHit, GroundQuery, RoadGround,
};
pub use locate::{track_locate, BodyLocator};
pub use sim::{derive, derive_with_parts, load_part_records, CarSpecs, LoadedParts, RacePart, Tuning, FE_TUNING_KEYS};
pub use step::{scheduler_step, step_64hz, GroundContact, Inputs, Phase, StepQueue};
pub use tyre::{grip_limits, tyre_force, TyreCar, TyreEnv, WheelRecord};
