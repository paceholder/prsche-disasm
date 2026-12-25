//! Original NFS5 player camera without a renderer.
//!
//! Research notes: `docs/re/camera.md` in the research workspace.
pub mod anim;
pub mod ceiling;
pub mod input;
pub mod original;
pub mod player;

pub use original::{
    build_view, look_at, update_bumper, update_bumper2, update_heli, update_tail, CameraGlobals,
    CameraParam, CameraRecord, CameraView, CameraWorld, CarView, DriverCamera, LookKeys, NodeStrip,
    CAMERA_PARAMS, CAMERA_PARAMS_VA, UPDATE_HZ,
};
pub use ceiling::{clamp_under_ceiling, SupportCeilingWorld, TrackCameraWorld};
pub use input::{look_keys, CameraKeys};
pub use player::{camera_name, FlatWorld, PlayerCamera, CYCLE_LIST, RACE_INIT_CYCLE_INDEX};
