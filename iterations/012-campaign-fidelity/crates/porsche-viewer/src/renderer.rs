use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec3};
use nfs_assets::{AlphaMode, Scene};
use std::collections::{BTreeMap, BTreeSet};
use wgpu::util::DeviceExt;

#[path = "original_ai_view.rs"]
mod original_ai_view;

pub fn summarize(scene: &Scene) -> String {
    let vertices: usize = scene.meshes.iter().map(|m| m.vertices.len()).sum();
    let triangles: usize = scene.meshes.iter().map(|m| m.indices.len() / 3).sum();
    format!(
        "{} parts · {vertices} vertices · {triangles} triangles · {} textures · {} materials\nBounds: {:?}\n{}",
        scene.meshes.len(),
        scene.textures.len(),
        scene.materials.len(),
        scene.bounds,
        scene.diagnostics.join("\n")
    )
}

pub fn instance() -> wgpu::Instance {
    let backends = if cfg!(target_arch = "wasm32") {
        wgpu::Backends::BROWSER_WEBGPU
    } else if cfg!(target_os = "macos") {
        wgpu::Backends::METAL
    } else {
        wgpu::Backends::VULKAN
    };
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = backends;
    wgpu::Instance::new(descriptor)
}

pub async fn request_gpu(
    instance: &wgpu::Instance,
    surface: Option<&wgpu::Surface<'_>>,
) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue), String> {
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: surface,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        })
        .await
        .map_err(|e| format!("Graphics adapter unavailable: {e}"))?;
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("Porsche viewer"),
            ..Default::default()
        })
        .await
        .map_err(|e| format!("Graphics device unavailable: {e}"))?;
    Ok((adapter, device, queue))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraMode {
    Orbit,
    Drive,
}

#[derive(Clone)]
pub struct Camera {
    pub mode: CameraMode,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub center: Vec3,
    pub initial_center: Vec3,
    pub initial_distance: f32,
    pub radius: f32,
    pub drive_pos: Vec3,
    pub drive_target: Vec3,
    pub drive_height: f32,
    /// Vertical FOV in degrees (perspective_rh convention), unless `drive_hfov` is set.
    pub drive_fov: f32,
    /// Horizontal FOV in degrees; the vertical FOV then follows the viewport aspect.
    pub drive_hfov: Option<f32>,
    pub drive_near: f32,
    /// View up reference (world up, or the camera matrix up row of the original cameras).
    pub drive_up: Vec3,
}

/// Drive camera from an original view (original world = scene with z mirrored): eye, eye +
/// forward, the matrix up row as up reference (world up for the chase cams; the car's for
/// the bumper cams), horizontal FOV and near plane.
/// Debug side chase view angle (Shift+V), degrees.
const SIDE_VIEW_DEG: f32 = 25.0;

/// A camera view (original world space) rotated about the world up axis through `pivot`
/// by `deg` degrees (debug side chase view).
fn swing_view(
    view: &nfs_assets::camera::CameraView,
    pivot: [f32; 3],
    deg: f32,
) -> nfs_assets::camera::CameraView {
    let rot = glam::Mat3::from_rotation_y(deg.to_radians());
    let p = Vec3::from(pivot);
    let r = |v: [f32; 3]| (rot * Vec3::from(v)).to_array();
    let eye = (p + rot * (Vec3::from(view.eye) - p)).to_array();
    let matrix = [r(view.matrix[0]), r(view.matrix[1]), r(view.matrix[2])];
    nfs_assets::camera::CameraView {
        eye,
        matrix,
        target: (Vec3::from(eye) + Vec3::from(matrix[2])).to_array(),
        ..*view
    }
}

pub fn apply_original_view(camera: &mut Camera, view: &nfs_assets::camera::CameraView) {
    use nfs_assets::physics::original_adapter::from_original;
    camera.drive_pos = from_original(view.eye);
    camera.drive_target = from_original(view.target);
    camera.drive_up = from_original(view.matrix[1]);
    camera.drive_hfov = Some(view.fov_deg);
    camera.drive_near = view.near;
}

/// Vertical FOV (radians) of a horizontal FOV (degrees) at `aspect` (width / height):
/// the original projection scales x by `tan(fov / 2)` and y by `tan(fov / 2) / aspect`.
pub fn vertical_fov(horizontal_deg: f32, aspect: f32) -> f32 {
    2.0 * ((horizontal_deg.to_radians() * 0.5).tan() / aspect.max(1e-3)).atan()
}

/// The original ran at 4:3 only. Wider screens keep the 4:3 vertical FOV and see more at
/// the sides ("Hor+", as widescreen patches do); narrower ones keep the horizontal FOV.
pub const ORIGINAL_ASPECT: f32 = 4.0 / 3.0;

/// Vertical FOV (radians) for the original horizontal FOV on a screen of `aspect`.
pub fn hor_plus_vertical_fov(horizontal_deg: f32, aspect: f32) -> f32 {
    vertical_fov(horizontal_deg, aspect.min(ORIGINAL_ASPECT))
}

impl Camera {
    pub fn new(bounds: [[f32; 3]; 2]) -> Self {
        let min = Vec3::from(bounds[0]);
        let max = Vec3::from(bounds[1]);
        let radius = ((max - min).length() * 0.5).max(0.1);
        let center = (max + min) * 0.5;
        let distance = radius * 2.8;
        let mut camera = Self {
            mode: CameraMode::Orbit,
            center,
            initial_center: center,
            initial_distance: distance,
            radius,
            yaw: 0.0,
            pitch: 0.0,
            distance: 0.0,
            drive_pos: center,
            drive_target: center + Vec3::new(0.0, 0.0, -10.0),
            drive_height: 1.6,
            drive_fov: 58.0,
            drive_hfov: None,
            drive_near: 0.1,
            drive_up: Vec3::Y,
        };
        camera.reset();
        camera
    }
    pub fn reset(&mut self) {
        self.mode = CameraMode::Orbit;
        self.center = self.initial_center;
        self.yaw = 0.75;
        self.pitch = 0.27;
        self.distance = self.initial_distance;
        self.drive_pos = self.initial_center;
        self.drive_target = self.initial_center + Vec3::new(0.0, 0.0, -10.0);
        self.drive_height = 1.6;
        self.drive_fov = 58.0;
        self.use_world_view();
    }
    /// Arcade/free framing: vertical `drive_fov`, near 0.1, world up.
    pub fn use_world_view(&mut self) {
        self.drive_hfov = None;
        self.drive_near = 0.1;
        self.drive_up = Vec3::Y;
    }
    fn drive_fov_near(&self, aspect: f32) -> (f32, f32) {
        let fov = match self.drive_hfov {
            Some(h) => hor_plus_vertical_fov(h, aspect),
            None => self.drive_fov.to_radians(),
        };
        (fov, self.drive_near)
    }
    fn up(&self) -> Vec3 {
        match self.mode {
            CameraMode::Orbit => Vec3::Y,
            CameraMode::Drive => self.drive_up,
        }
    }
    pub fn orbit(&mut self, x: f32, y: f32) {
        match self.mode {
            CameraMode::Orbit => {
                self.yaw -= x * 0.006;
                self.pitch = (self.pitch + y * 0.006).clamp(-1.45, 1.45);
            }
            CameraMode::Drive => {
                self.yaw -= x * 0.004;
                self.pitch = (self.pitch - y * 0.004).clamp(-1.35, 1.35);
            }
        }
    }
    pub fn pan(&mut self, x: f32, y: f32) {
        match self.mode {
            CameraMode::Orbit => {
                let eye = self.eye();
                let forward = (self.center - eye).normalize_or_zero();
                let right = forward.cross(Vec3::Y).normalize_or_zero();
                let up = right.cross(forward).normalize_or_zero();
                let speed = (self.distance * 0.0015).max(0.01);
                self.center += (-right * x + up * y) * speed;
            }
            CameraMode::Drive => {
                let forward_h =
                    Vec3::new(-self.yaw.sin(), 0.0, -self.yaw.cos()).normalize_or_zero();
                let right_h = forward_h.cross(Vec3::Y).normalize_or_zero();
                self.drive_pos += -right_h * x * 0.05 + forward_h * y * 0.05;
            }
        }
    }
    pub fn move_ground(&mut self, forward_amount: f32, right_amount: f32) {
        match self.mode {
            CameraMode::Orbit => {
                let eye = self.eye();
                let forward = (self.center - eye).normalize_or_zero();
                let mut forward_h = Vec3::new(forward.x, 0.0, forward.z).normalize_or_zero();
                if forward_h.length_squared() < 0.001 {
                    forward_h = Vec3::new(-self.yaw.sin(), 0.0, -self.yaw.cos());
                }
                let right_h = forward_h.cross(Vec3::Y).normalize_or_zero();
                let speed = (self.distance * 0.05).clamp(0.5, 50.0);
                self.center += (forward_h * forward_amount + right_h * right_amount) * speed;
            }
            CameraMode::Drive => {
                let forward_h =
                    Vec3::new(-self.yaw.sin(), 0.0, -self.yaw.cos()).normalize_or_zero();
                let right_h = forward_h.cross(Vec3::Y).normalize_or_zero();
                let speed = 25.0;
                self.drive_pos += (forward_h * forward_amount + right_h * right_amount) * speed;
            }
        }
    }
    pub fn zoom(&mut self, delta: f32) {
        match self.mode {
            CameraMode::Orbit => {
                let min_distance = (self.radius * 0.001).clamp(0.2, 1.0);
                let max_distance = (self.radius * 20.0).max(5000.0);
                self.distance =
                    (self.distance * (delta * 0.001).exp()).clamp(min_distance, max_distance);
            }
            CameraMode::Drive => {
                self.drive_height = (self.drive_height + delta * 0.005).clamp(0.5, 30.0);
            }
        }
    }
    pub fn eye(&self) -> Vec3 {
        match self.mode {
            CameraMode::Orbit => {
                self.center
                    + self.distance
                        * Vec3::new(
                            self.yaw.sin() * self.pitch.cos(),
                            self.pitch.sin(),
                            self.yaw.cos() * self.pitch.cos(),
                        )
            }
            CameraMode::Drive => self.drive_pos,
        }
    }
    pub fn target(&self) -> Vec3 {
        match self.mode {
            CameraMode::Orbit => self.center,
            CameraMode::Drive => self.drive_target,
        }
    }
    fn fov_near(&self, aspect: f32) -> (f32, f32) {
        match self.mode {
            CameraMode::Orbit => (
                45.0_f32.to_radians(),
                (self.distance * 0.05).clamp(0.05, 1.0),
            ),
            CameraMode::Drive => self.drive_fov_near(aspect),
        }
    }
    fn view_projection(&self, width: u32, height: u32) -> Mat4 {
        let aspect = width as f32 / height.max(1) as f32;
        let (fov, near) = self.fov_near(aspect);
        let far = (self.radius * 20.0).max(10_000.0);
        let projection = Mat4::perspective_rh(fov, aspect, near, far);
        projection * Mat4::look_at_rh(self.eye(), self.target(), self.up())
    }
    /// View matrix with the translation removed, so the sky dome follows the
    /// camera's orientation only. Uses `eye()`/`target()` so it is correct in
    /// both Orbit and Drive modes (`center` is stale in Drive mode).
    fn sky_view(&self) -> Mat4 {
        let view = Mat4::look_at_rh(self.eye(), self.target(), self.up());
        Mat4::from_cols(
            view.col(0),
            view.col(1),
            view.col(2),
            glam::Vec4::new(0.0, 0.0, 0.0, 1.0),
        )
    }
    fn sky_view_projection(&self, width: u32, height: u32) -> Mat4 {
        let aspect = width as f32 / height.max(1) as f32;
        let (fov, near) = self.fov_near(aspect);
        let far = (self.radius * 20.0).max(10_000.0);
        let projection = Mat4::perspective_rh(fov, aspect, near, far);
        projection * self.sky_view()
    }
    fn uniform(&self, width: u32, height: u32) -> CameraUniform {
        let eye = self.eye();
        CameraUniform {
            matrix: self.view_projection(width, height).to_cols_array_2d(),
            eye: [eye.x, eye.y, eye.z, 1.0],
            model: Mat4::IDENTITY.to_cols_array_2d(),
            sun: [0.0; 4],
            ambient: [[0.0; 4]; 3],
            diffuse: [[0.0; 4]; 3],
            view_right: {
                let r = (self.target() - eye).cross(Vec3::Y).normalize_or(Vec3::X);
                [r.x, r.y, r.z, 0.0]
            },
            view_up: {
                let f = (self.target() - eye).normalize_or(Vec3::NEG_Z);
                let u = f.cross(Vec3::Y).normalize_or(Vec3::X).cross(f);
                [u.x, u.y, u.z, 0.0]
            },
            specular: [0.0; 4],
            fog: [0.0; 4],
            forward: {
                let f = (self.target() - eye).normalize_or(Vec3::NEG_Z);
                [f.x, f.y, f.z, 0.0]
            },
            env_layers: [-1.0, -1.0, -1.0, 0.0],
            env_proj: [0.0; 4],
            env_origin: [0.0; 4],
            env_axis_u: [0.0; 4],
            env_axis_v: [0.0; 4],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CameraUniform {
    matrix: [[f32; 4]; 4],
    eye: [f32; 4],
    model: [[f32; 4]; 4],
    /// Towards the light (`−L` of `R3DCar_UpdateLighting` 0x43a560: the sun, or straight up
    /// on covered road), scene axes; `w = 1` enables the original car lighting.
    sun: [f32; 4],
    /// Light slots 0..2 (`+0x18`/`+0x58` of the light state): ambient `r, g, b, a` and
    /// diffuse × light colour `r, g, b` (car.wgsl applies kA, kD per material, 0x446530).
    ambient: [[f32; 4]; 3],
    diffuse: [[f32; 4]; 3],
    /// Camera right/up in world space (sphere map of the specular texture layer).
    view_right: [f32; 4],
    view_up: [f32; 4],
    /// `w = 1` enables the sphere-map reflection layer (`R3DSpecularTextureLayer`
    /// 0x445520) in a race; rgb unused. The per-vertex sun highlight
    /// (`R3DSpecularLayer` 0x446e80, type 0x8105) is in no shipped render method.
    specular: [f32; 4],
    /// World fog of the weather keys (`0x45d3b0`, `docs/re/weather.md`): sRGB colour and the
    /// EXP density (0 = off).
    fog: [f32; 4],
    /// Camera forward in world space (fog depth).
    forward: [f32; 4],
    /// Planar sky-map layer (`R3DSkyMapTextureLayer` 0x445b10): array layer of texture
    /// slots 0..2 (−1: none) and `w = 1` to enable.
    env_layers: [f32; 4],
    /// `1/texturesize`, `aspect/texturesize`, `0.1·o1 + 0.5`, `o2 + 0.5`.
    env_proj: [f32; 4],
    /// Car position (scene) the projection is centred on.
    env_origin: [f32; 4],
    /// Node lateral (`u`) and forward (`v`) axes in scene coordinates: the layer's
    /// matrix ends with the inverse of the car's node frame `car+0x3b8` (0x43a862).
    env_axis_u: [f32; 4],
    env_axis_v: [f32; 4],
}

/// Alpha scale of the car sphere-map reflection (`car.wgsl`, `camera.specular.x`). The original
/// pass blends with the plain texture alpha `SPC.a` (0x445520, combine 0x540ce0) and `CARCHROME`
/// only selects which passes exist (0x44ed10), so the original value is 1. Approximation A71:
/// 0.8 is a user preference (playtest 2026-11-01: ~30 % less gloss on sunny tracks, together
/// with the original `· lit` factor), not from the original.
pub(crate) const REFLECTION_ALPHA_SCALE: f32 = 0.8;

/// The track part of the car light state (`R3DCar_UpdateLighting` 0x43a560): the
/// `<track>.map [header]` colours and the sun of `Sky/<track>.bin` (original axes). Per car,
/// [`Self::apply`] adds the road colour `S` under the car and the covered flag and fills the
/// uniform with `nfs_assets::car_light::light_state` (recorded bit for bit).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CarLighting {
    pub header: nfs_assets::car_light::TrackLightHeader,
    pub sun: [f32; 4],
}

impl CarLighting {
    pub(crate) fn from_track(scene: &Scene) -> Option<Self> {
        let header = &scene.topology.as_ref()?.map.as_ref()?.header;
        let s = scene.sun_position?;
        if s == [0.0; 3] {
            return None;
        }
        let [x, y, z] = nfs_assets::physics::original_adapter::to_original(Vec3::from(s));
        Some(Self { header: nfs_assets::car_light::TrackLightHeader::from_map(header), sun: [x, y, z, 1.0] })
    }

    /// The car light state for road colour `road` (`1, r, g, b`) and covered road.
    pub(crate) fn state(&self, road: [f32; 4], covered: bool) -> nfs_assets::car_light::CarLightState {
        nfs_assets::car_light::light_state(
            &self.header,
            &nfs_assets::car_light::LightInputs {
                road,
                covered,
                sun: self.sun,
                specular_option: false,
                mirror_camera: false,
            },
        )
    }

    /// Fill the uniform from the state of [`Self::state`].
    fn apply(&self, uniform: &mut CameraUniform, road: [f32; 4], covered: bool) {
        let st = self.state(road, covered);
        let l = nfs_assets::physics::original_adapter::from_original([st.light_dir[0], st.light_dir[1], st.light_dir[2]]);
        uniform.sun = [-l.x, -l.y, -l.z, 1.0];
        uniform.specular = [REFLECTION_ALPHA_SCALE, 0.0, 0.0, 1.0];
        let c = st.light_colour;
        for slot in 0..3 {
            let [a, r, g, b] = st.ambient[slot];
            uniform.ambient[slot] = [r, g, b, a];
            let d = st.diffuse[slot];
            // f32(dif.r * light.r) etc.; car.wgsl multiplies by kD (0x446530 keeps the red
            // product unrounded before kD: equal here, the light colour is 1).
            uniform.diffuse[slot] = [d[1] * c[1], d[2] * c[2], d[3] * c[3], 1.0];
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct GpuVertex {
    pub(crate) position: [f32; 3],
    pub(crate) normal: [f32; 3],
    pub(crate) uv: [f32; 2],
    /// sRGB-encoded vertex colour (track prelit colours, white for cars).
    pub(crate) color: [f32; 4],
    /// Car meshes: the swapped sky-map point (`car_gpu_vertex`); elsewhere the position.
    pub(crate) sky: [f32; 3],
}
pub(crate) struct GpuMesh {
    pub(crate) vertex: wgpu::Buffer,
    pub(crate) index: wgpu::Buffer,
    pub(crate) count: u32,
    pub(crate) material: usize,
    pub(crate) center: Vec3,
    /// Car `pr` groups: what the sky-map path test reads (`SkyGroup`).
    pub(crate) sky: Option<std::sync::Arc<SkyGroup>>,
}
struct GpuMaterial {
    group: wgpu::BindGroup,
    color_buffer: wgpu::Buffer,
    /// `LayerUVAnimate` mode 0 speed (`nfs_assets::uv_scroll_offset`).
    uv_scroll: Option<i32>,
    paintable: bool,
    /// Last value of the material uniform (prelit flag / light slot), kept when repainting.
    tail: f32,
    alpha_mode: AlphaMode,
    alpha_cutoff: f32,
    double_sided: bool,
    depth_bias: i32,
    /// Car materials: light-layer parameters and the method's plane / index channels.
    light: Option<nfs_assets::car_light::CarMaterialLight>,
    /// Car wheel pass (`R3DCarLOD_DrawParts` 0x43c830 with mask 0x20, recorded:
    /// replay-car-wheel-draw.py): 1 = a `CarWheel` page of the tyre / rim parts, 2 = another
    /// `CarWheel` page (the `WheelShadow*` quads), 0 = everything else. See [`WheelPass`].
    wheel_pass: WheelPass,
}

/// Where a car material is drawn in the original's exterior passes (0x444e00): body parts
/// (mask 0x50) first, then the wheels pass (0x20): the wheel parts in part order, each part's
/// `pr` groups in index order, then the four `WheelShadow*` quads, with no distance sort
/// (recorded: `tests/original_car_wheel_state.rs`). The shadow quads lie just outside the
/// tyre's outer face and write depth (BlendTest): drawn before the tyre they hid it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum WheelPass {
    #[default]
    Body,
    Wheel,
    Shadow,
}

/// A prop instance draw call: model matrix + range of mesh indices to draw.
struct PropDraw {
    model: Mat4,
    mesh_range: std::ops::Range<usize>,
}

/// Sky dome rendering state.
struct SkyState {
    pipeline: wgpu::RenderPipeline,
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
    camera_buffer: wgpu::Buffer,
    camera_group: wgpu::BindGroup,
    texture_group: wgpu::BindGroup,
    /// Uniform with the horizon placement; only `view_projection` changes per frame.
    uniform: SkyUniform,
    /// Per-frame animation of the `MULTI*` layers' UVs (wind drift, camera offset, warp).
    anim: SkyAnim,
    /// The layer is a BASIC layer drawn on the dome (`sky_dome_layers`): BasicSky's cell cull.
    basic: bool,
}

/// The `MULTI*` layer animation of `SkyManager_Update` 0x45d030 (recorded,
/// `replay-sky-update.py`): per drawn frame `sky_frame_ticks` of the 64 Hz scheduler step,
/// the camera vector in the dome frame (`sky_camera_vector`), and the UV grid update
/// (`SkyGridAnim`: drift, camera offset, warp), whose blended `1 / scale`, offsets and warp
/// offsets the shader adds to `grid * 1/scale`.
struct SkyAnim {
    map: Option<nfs_formats::SkyMapBlock>,
    angle: f32,
    grid: Option<nfs_formats::SkyGridAnim>,
    start: Option<f64>,
    last_step: Option<i32>,
}

impl SkyAnim {
    fn new(map: Option<&nfs_formats::SkyMapBlock>, dome: Option<&nfs_formats::SkyDome>) -> Self {
        let multi = map.filter(|m| sky_dome_layers(Some(m))).cloned();
        SkyAnim { map: multi, angle: dome.map_or(0.0, |d| d.angle), grid: None, start: None, last_step: None }
    }

    /// Build the grid (once) from the shared generator: the map objects' sprite records draw
    /// 2 numbers each, 200 per map (0x45dd90), then the grid set-up.
    fn build(&mut self, random: &mut nfs_assets::precipitation::GameRandom) {
        let Some(map) = &self.map else { return };
        self.grid.get_or_insert_with(|| {
            for _ in 0..map.maps.iter().filter(|m| !m.eq_ignore_ascii_case("none")).count() * 400 {
                random.unit();
            }
            nfs_formats::SkyGridAnim::new(map, map.drawn_layers(), &mut || random.unit())
        });
    }

    /// One drawn frame at wall time `now` (seconds): the camera eye in original axes, the
    /// weather blend; the grid is built on the first frame (or earlier, before the weather
    /// systems) from the shared generator, right after the render-init seeding as in the
    /// original; its per-frame stream position still differs (A194).
    fn frame(&mut self, now: f64, eye: [f32; 3], blend: f32, random: &mut nfs_assets::precipitation::GameRandom) {
        self.build(random);
        let (Some(_), Some(grid)) = (&self.map, &mut self.grid) else { return };
        let start = *self.start.get_or_insert(now);
        // g_SchedStep [0x606ac4]: 64 steps per second of the engine clock.
        let step = ((now - start) * 64.0).floor() as i32;
        let ticks = nfs_formats::sky_frame_ticks(self.last_step, step);
        self.last_step = Some(step);
        if grid.animated() {
            let camera = nfs_formats::sky_camera_vector(self.angle, eye[0], eye[2]);
            grid.update(camera, blend, ticks, &mut || random.unit());
        }
    }

    /// Uniform fields: `uv_inv` (layer 0 and 1 `1 / scale`), `drift` (layer 0 and 1 offset =
    /// `f32(drift + camera)`), `warp` (the 256 vertex warp offsets, two per vec4).
    fn fill(&self, u: &mut SkyUniform) {
        let Some(g) = &self.grid else { return };
        for i in 0..2 {
            u.uv_inv[2 * i] = g.inv[i][0];
            u.uv_inv[2 * i + 1] = g.inv[i][1];
            for k in 0..2 {
                u.drift[2 * i + k] = g.drift[i][k] + g.camera[i][k];
            }
        }
        for (k, w) in g.warp.iter().enumerate() {
            u.warp[k / 2][2 * (k % 2)] = w[0];
            u.warp[k / 2][2 * (k % 2) + 1] = w[1];
        }
        u.blend[1] = 1.0;
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LineVertex {
    position: [f32; 3],
    color: [f32; 4],
}

pub struct TopologyRenderer {
    pipeline: wgpu::RenderPipeline,
    vertex_buffer: wgpu::Buffer,
    pub vertex_count: u32,
}

/// Dynamic wireframe overlay for the collision boxes (debug).
struct BoxOverlay {
    pipeline: wgpu::RenderPipeline,
    vertex_buffer: wgpu::Buffer,
}

const BOX_OVERLAY_MAX_CARS: usize = 16;
/// Start camera: `Camera_RaceInit 0x4640b0` resets the cycle index to 0 on every race init, and
/// the intro hands over to `list[0]` (`0x462f30`): with the Options → Kameras defaults that is
/// BumperCam.
const START_CYCLE_INDEX: i16 = nfs_assets::camera::RACE_INIT_CYCLE_INDEX;
/// `Camera_ClampUnderCeiling` 0x461370 on the track's support tree (recorded bit-exact on
/// Coastal, Forest and Alps, `tests/original_camera_ceiling.rs`): on by default.
const CAMERA_CEILING_CLAMP: bool = true;
/// The TailCam/HeliCam slope term from the track's node graph (`TrackNodes_Step` 0x4817d0 from
/// the car's locator node; travel direction taken as forward, `car+0xd30` is not modelled). Not
/// recorded on a real graph: experimental (A12).
const CAMERA_NODE_SLOPE: bool = cfg!(feature = "experimental-original-port");
/// The player camera's world on the current track (ceiling clamp, node slope).
pub(crate) fn camera_world<'a>(
    surface: Option<&'a nfs_assets::RoadSurface>,
    nodes: Option<&'a nfs_assets::race::original_ai::track::TrackNodes>,
) -> nfs_assets::camera::TrackCameraWorld<'a> {
    nfs_assets::camera::TrackCameraWorld::new(surface, nodes, CAMERA_CEILING_CLAMP, CAMERA_NODE_SLOPE)
}
/// `[0x62893c]`: index of the last race-intro animation, static for the program's life.
static INTRO_CAMERA_INDEX: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// `CamAnimList_NewPlayer 0x471a50(0)`: advances the program-wide index (it outlives the
/// renderer, which the page rebuilds on every track load) and returns the animation to play.
fn advance_intro_index(counter: &std::sync::atomic::AtomicU32, count: usize) -> Option<usize> {
    use std::sync::atomic::Ordering;
    if count == 0 {
        return None;
    }
    let index = nfs_assets::camera::anim::next_index(counter.load(Ordering::Relaxed), count);
    counter.store(index as u32, Ordering::Relaxed);
    Some(index)
}

/// Camera half extents of a car without a CRP collision box.
const FALLBACK_HALF_EXTENTS: [f32; 3] = [0.9, 0.65, 2.1];
const BOX_OVERLAY_MAX_VERTICES: usize = BOX_OVERLAY_MAX_CARS * 12 * 2;

/// Build the pair cars (player first, then AI) exactly as the original
/// collision pass sees them. Shared by the collision pass and the debug overlay.
fn build_collision_pair_cars(
    sim: &nfs_assets::physics::VehicleSimulation,
    ai_opponents: &[nfs_assets::AiOpponent],
    center: Vec3,
    adapter: Vec3,
    half: [f32; 3],
) -> Vec<nfs_assets::physics::original_pair::PairCar> {
    use nfs_assets::physics::original_adapter::pair_car_from_sim;
    use nfs_assets::race::original_collision::pair_car_from_ai;
    let mut cars = vec![pair_car_from_sim(sim, center + adapter, half)];
    // AI cars are drawn with the player's model, so they use its box.
    cars.extend(
        ai_opponents
            .iter()
            .map(|ai| pair_car_from_ai(ai, center, half)),
    );
    cars
}

/// Box centre (scene) and the 8 corners (scene) of a pair car.
fn pair_car_box_corners(car: &nfs_assets::physics::original_pair::PairCar) -> (Vec3, [Vec3; 8]) {
    use nfs_assets::physics::original_adapter::from_original;
    let c = Vec3::from(car.position_330);
    let r = Vec3::from(car.axis_r_364) * car.extents_3a8[0];
    let u = Vec3::from(car.axis_u_370) * car.extents_3a8[1];
    let f = Vec3::from(car.axis_f_37c) * car.extents_3a8[2];
    let mut out = [Vec3::ZERO; 8];
    for (i, o) in out.iter_mut().enumerate() {
        let sr = if i & 1 == 0 { -1.0 } else { 1.0 };
        let su = if i & 2 == 0 { -1.0 } else { 1.0 };
        let sf = if i & 4 == 0 { -1.0 } else { 1.0 };
        *o = from_original((c + r * sr + u * su + f * sf).to_array());
    }
    (from_original(car.position_330), out)
}

/// Lift of the car in the front-end room: `FE3DObject_SetPos` 0x4d1700 sets the car's y to
/// the room y plus `+0x3ac`, the half height of the collision box (CRP level 5,
/// `CarModel_SetCollisionExtents` 0x445090), so the box bottom stands at the room origin.
/// Taking `+0x330` as the box centre is approximation A16.
fn fe_room_car_lift(box_center: Vec3, half: [f32; 3]) -> f32 {
    half[1] - box_center.y
}

/// Second car of the compare screen: its meshes and collision box (for the lift).
struct CompareCar {
    render: CarRenderState,
    collision_box: Option<(Vec3, [f32; 3])>,
}

impl CarRenderState {
    /// Meshes a plain draw shows.
    fn visible(&self) -> Vec<usize> {
        (0..self.meshes.len())
            .filter(|i| !cfg!(feature = "experimental-original-port") || !self.hidden.contains(i))
            .collect()
    }
}

/// Moving part of the room car (`nfs_assets::CarAnimPart` on the GPU).
struct CarAnimRender {
    channel: u8,
    axis: u8,
    pivot: Vec3,
    open_sign: f32,
    extent: f32,
    /// Indices into `CarRenderState::meshes` of the closed part (frame 0).
    base: Vec<usize>,
    /// Cabrio top: vertex frames 0.. per base mesh and the meshes the blend is written to.
    morph: Option<CarMorph>,
}

/// Morph frames of the cabrio top (`[frame][mesh]` body-space vertices) and one dynamic mesh per
/// base mesh; the drawn shape blends two neighbouring frames by the fractional channel value
/// (`R3DCar_SetFrame` 0x4380d0 keeps floor and fraction).
struct CarMorph {
    frames: Vec<Vec<Vec<GpuVertex>>>,
    dynamic: Vec<GpuMesh>,
}

/// Body-space vertices of a scene mesh (like the `set_car_model` loop).
fn body_vertices(mesh: &nfs_assets::Mesh) -> Vec<GpuVertex> {
    let origin = car_body_point(mesh.part.map_or([0.0; 3], |p| p.origin));
    mesh.vertices.iter().map(|v| car_gpu_vertex(v, origin)).collect()
}

/// Scene mesh coordinates of a car to body space (the scale and handedness of the car draw).
fn car_body_point(p: [f32; 3]) -> Vec3 {
    const CAR_SCALE: f32 = 5.0;
    Vec3::new(-p[0] * CAR_SCALE, p[1] * CAR_SCALE, -p[2] * CAR_SCALE)
}

/// A car vertex in body space. `sky` is the point the planar sky map's swapped loop projects
/// (0x445dca..0x445e4e: `k·position + normal` in the part's model space): with the part's
/// model origin `origin` (body space), `k·(p − origin) + n + origin`, so that the model matrix
/// maps it as the original's model matrix maps `k·p + n` (`car_light::sky_uv_path`).
fn car_gpu_vertex(v: &nfs_assets::Vertex, origin: Vec3) -> GpuVertex {
    let p = car_body_point(v.position);
    let n = Vec3::new(-v.normal[0], v.normal[1], -v.normal[2]);
    let k = nfs_assets::car_env::NORMAL_PUSH;
    GpuVertex {
        position: p.to_array(),
        normal: n.to_array(),
        uv: v.uv,
        color: v.color,
        sky: ((p - origin) * k + n + origin).to_array(),
    }
}

/// GPU mesh whose vertex buffer can be rewritten each frame.
fn dynamic_car_mesh(device: &wgpu::Device, mesh: &nfs_assets::Mesh) -> GpuMesh {
    let vertices = body_vertices(mesh);
    let center = vertices.iter().map(|v| Vec3::from(v.position)).sum::<Vec3>()
        / vertices.len().max(1) as f32;
    GpuMesh {
        vertex: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&mesh.name),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        }),
        index: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&mesh.name),
            contents: bytemuck::cast_slice(&mesh.indices),
            usage: wgpu::BufferUsages::INDEX,
        }),
        count: mesh.indices.len() as u32,
        material: mesh.material,
        center,
        sky: sky_group(mesh),
    }
}

/// The geometry of a car `pr` group the sky-map path test needs (`car_light::unclipped`):
/// its CRP article, its triangles in the part's model axes (body space with x negated: the
/// original's `vt` plus the part's `tr`), its body-space points.
pub(crate) struct SkyGroup {
    article: usize,
    triangles: Vec<[[f32; 3]; 3]>,
    points: Vec<Vec3>,
}

fn sky_group(mesh: &nfs_assets::Mesh) -> Option<std::sync::Arc<SkyGroup>> {
    let part = mesh.part?;
    let body: Vec<Vec3> = mesh.vertices.iter().map(|v| car_body_point(v.position)).collect();
    let model = |p: Vec3| [-p.x, p.y, p.z];
    let triangles = mesh
        .indices
        .chunks_exact(3)
        .filter_map(|t| Some([model(*body.get(t[0] as usize)?), model(*body.get(t[1] as usize)?), model(*body.get(t[2] as usize)?)]))
        .collect();
    Some(std::sync::Arc::new(SkyGroup { article: part.article, triangles, points: body }))
}

struct CarRenderState {
    anim_parts: Vec<CarAnimRender>,
    /// Closed top at rest (`CabrioUp*`, in `meshes`) and the open one (`CabrioDown*`).
    roof_up: Vec<usize>,
    roof_down: Vec<GpuMesh>,
    /// Meshes no plain draw shows: the top's morph frame 0 when a rest mesh replaces it.
    hidden: BTreeSet<usize>,
    meshes: Vec<GpuMesh>,
    materials: Vec<GpuMaterial>,
    chassis_mesh_indices: Vec<usize>,
    wheels: Vec<CarWheelRender>,
    /// The `WheelShadow*` quads (wheels pass, after the wheels; not in `chassis_mesh_indices`).
    wheel_shadow_mesh_indices: Vec<usize>,
    /// Source body bounds in driving coordinates, before the physics adapter.
    body_bounds: Option<[Vec3; 2]>,
    /// In-car parts drawn instead of the car in BumperCam2 (`docs/re/cockpit.md`).
    in_car: Vec<crate::in_car::InCarPartRender>,
    /// The driver of the exterior pass (mask 0x80 without the in-car flag, 0x444e00).
    driver: Vec<crate::in_car::InCarPartRender>,
    /// Tinted copies of the pages the `CarInt` materials draw (experimental-original-port).
    interior_tint: Option<InteriorTint>,
    /// Damage morph of the player's car (`R3DCar_UpdateDamage` 0x438230); `None` without
    /// morphable parts.
    damage: Option<CarDamageRender>,
    /// Per AI slot, its own damage model once it has damage (A311, feature only).
    ai_damage: Vec<Option<CarDamageRender>>,
}

/// The car texture tint of 0x443f60/0x444130 (`nfs_assets::car_tint`) for the `CarInt`
/// materials: their pages are drawn as copies with the car's colour words baked in by alpha
/// code (interior tiles the interior word, dash tiles the body word). The other materials keep
/// the untinted pages and the body multiply of A127, so opponents keep their own paint;
/// the interior copies carry the player's colours for every car (A312).
struct InteriorTint {
    pages: Vec<InteriorTintPage>,
    sampler: wgpu::Sampler,
    layout: wgpu::BindGroupLayout,
    /// Colour words (`res+0x218` order) of the last bake.
    baked: Option<[[u8; 3]; 4]>,
}

struct InteriorTintPage {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    mask: Vec<bool>,
    /// `CarInt` materials drawing this page.
    materials: Vec<usize>,
}

impl InteriorTint {
    fn new(scene: &Scene, sampler: &wgpu::Sampler, layout: &wgpu::BindGroupLayout) -> Option<Self> {
        let pages: Vec<InteriorTintPage> = scene
            .textures
            .iter()
            .zip(&scene.car_texture_tint)
            .enumerate()
            .filter(|(_, (_, mask))| mask.iter().any(|&m| m))
            .filter_map(|(page, (texture, mask))| {
                let materials: Vec<usize> = (scene.materials.iter().enumerate())
                    .filter(|(_, m)| m.texture == Some(page) && m.name.ends_with(":CarInt"))
                    .map(|(i, _)| i)
                    .collect();
                (!materials.is_empty()).then(|| InteriorTintPage {
                    width: texture.width,
                    height: texture.height,
                    rgba: texture.rgba.clone(),
                    mask: mask.clone(),
                    materials,
                })
            })
            .collect();
        (!pages.is_empty()).then(|| Self {
            pages,
            sampler: sampler.clone(),
            layout: layout.clone(),
            baked: None,
        })
    }
}


/// The player car's damage model and its own copies of the meshes the zones move: the AI cars
/// share `CarRenderState::meshes` and stay undamaged (A311).
struct CarDamageRender {
    model: nfs_assets::car_damage::CarDamageModel,
    /// Loader data of `model.parts` (same order): scene mesh index and vt index per vertex.
    parts: Vec<nfs_assets::CarDamagePart>,
    /// Per part, per mesh of the part: the index into `CarRenderState::meshes`.
    mesh_slots: Vec<Vec<Option<usize>>>,
    /// Index into `CarRenderState::meshes` -> drawn vertices and their GPU copy.
    meshes: BTreeMap<usize, (Vec<GpuVertex>, GpuMesh)>,
    /// Undamaged vertices of `meshes`, for the copies of the AI cars.
    base: BTreeMap<usize, Vec<GpuVertex>>,
}

impl CarDamageRender {
    fn new(device: &wgpu::Device, scene: &Scene, mesh_index_map: &[Option<usize>]) -> Option<Self> {
        if scene.car_damage.is_empty() {
            return None;
        }
        let mut meshes = BTreeMap::new();
        let mut base = BTreeMap::new();
        let mesh_slots = scene
            .car_damage
            .iter()
            .map(|part| {
                part.meshes
                    .iter()
                    .map(|(scene_index, _)| {
                        let slot = mesh_index_map.get(*scene_index).copied().flatten()?;
                        let mesh = &scene.meshes[*scene_index];
                        meshes
                            .entry(slot)
                            .or_insert_with(|| (body_vertices(mesh), dynamic_car_mesh(device, mesh)));
                        base.entry(slot).or_insert_with(|| body_vertices(mesh));
                        Some(slot)
                    })
                    .collect()
            })
            .collect();
        Some(Self {
            model: nfs_assets::car_damage::CarDamageModel::new(
                scene.car_damage.iter().map(|p| p.part.clone()).collect(),
            ),
            parts: scene.car_damage.clone(),
            mesh_slots,
            meshes,
            base,
        })
    }

    /// An undamaged copy with its own vertex buffers (one `R3DCar` per car: an AI car).
    fn fresh_copy(&self, device: &wgpu::Device) -> Self {
        let mut model = self.model.clone();
        model.reset();
        let meshes = self
            .meshes
            .iter()
            .map(|(&slot, (_, gpu))| {
                let vertices = self.base[&slot].clone();
                let mesh = GpuMesh {
                    vertex: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("damaged ai car"),
                        contents: bytemuck::cast_slice(&vertices),
                        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    }),
                    index: gpu.index.clone(),
                    count: gpu.count,
                    material: gpu.material,
                    center: gpu.center,
                    sky: gpu.sky.clone(),
                };
                (slot, (vertices, mesh))
            })
            .collect();
        Self {
            model,
            parts: self.parts.clone(),
            mesh_slots: self.mesh_slots.clone(),
            meshes,
            base: self.base.clone(),
        }
    }

    /// 0x438230 on the zones; rewrites the GPU copies of the parts that moved.
    fn update(&mut self, queue: &wgpu::Queue, zones: &[f32; 10], view: nfs_assets::car_damage::DamageView) {
        // Car detail `[0x6197c4]`: the viewer draws the high-detail level (detail 2).
        let Some(written) = self.model.update(zones, view, 2, false) else {
            return;
        };
        for p in written {
            let vertices = &self.model.parts[p].vertices;
            for (k, slot) in self.mesh_slots[p].iter().enumerate() {
                let Some((drawn, gpu)) = slot.and_then(|s| self.meshes.get_mut(&s)) else {
                    continue;
                };
                for (v, pos) in drawn.iter_mut().zip(self.parts[p].mesh_positions(k, vertices)) {
                    v.position = [-pos[0] * 5.0, pos[1] * 5.0, -pos[2] * 5.0];
                }
                queue.write_buffer(&gpu.vertex, 0, bytemuck::cast_slice(drawn));
            }
        }
    }
}

#[derive(Clone)]
struct CarWheelRender {
    wheel_index: usize,
    source_center: Vec3,
    radius: f32,
    mesh_indices: Vec<usize>,
}

/// Car, track and object shader (`car.wgsl`).
pub(crate) const CAR_SHADER: &str = include_str!("car.wgsl");
/// Sky pass with the original dome (`sky.wgsl`). `MULTI*` and BASIC sky-map layers are
/// recorded (`replay-sky-layer.py`, `replay-sky-draw.py`, `tests/original_sky_layer.rs`,
/// `tests/original_sky_draw.rs`) and use it in every build; the sky fog and the clear colour
/// (A317) stay behind `experimental-original-port`.
pub(crate) const SKY_SHADER: &str = include_str!("sky.wgsl");
/// Pre-PR26 sky (A4 flat plane behind the horizon ring): the default without a layer table.
pub(crate) const SKY_BASELINE_SHADER: &str = include_str!("sky-baseline.wgsl");

/// Shader of the sky pass: the original dome for `MULTI*` blocks (recorded) and BASIC blocks
/// on the dome (`sky_dome_layers`), otherwise the baseline unless `experimental-original-port`
/// is on.
pub(crate) fn sky_shader_source(map: Option<&nfs_formats::SkyMapBlock>) -> &'static str {
    if cfg!(feature = "experimental-original-port") || sky_dome_layers(map) {
        SKY_SHADER
    } else {
        SKY_BASELINE_SHADER
    }
}

/// The sky shader as compiled: the horizon-ring seam clamp (`SEAM_CLAMP` of `sky.wgsl`) is
/// only on with `experimental-original-port` (verified by headless screenshots, not recorded).
pub(crate) fn sky_shader_wgsl(map: Option<&nfs_formats::SkyMapBlock>) -> std::borrow::Cow<'static, str> {
    let source = sky_shader_source(map);
    if cfg!(feature = "experimental-original-port") || !source.contains("const SEAM_CLAMP: f32 = 1.0;") {
        source.into()
    } else {
        source.replace("const SEAM_CLAMP: f32 = 1.0;", "const SEAM_CLAMP: f32 = 0.0;").into()
    }
}

fn sky_is_multi(map: Option<&nfs_formats::SkyMapBlock>) -> bool {
    map.is_some_and(|m| m.kind.starts_with("MULTI"))
}

/// BASIC layers (BasicSky 0x45adf0) drawn as the original does: one dome layer, map slot 0 as
/// vertex colours times cloud slot 0, the one-layer UV grid 0x45e8e0 and the render cull of
/// 0x45b380. Recorded (`replay-sky-draw.py --tracks` on Canyon and Monaco and `--edges`,
/// `replay-sky-update.py` BASIC cases), so in every build; the A195 texture path is gone for
/// BASIC.
const BASIC_SKY_PORT: bool = true;

/// Whether the block's layers are drawn on the dome as vertex-colour layers (the `MULTI*` path
/// of `sky.wgsl`): `MULTI*` always, BASIC with `BASIC_SKY_PORT`.
fn sky_dome_layers(map: Option<&nfs_formats::SkyMapBlock>) -> bool {
    sky_is_multi(map) || (BASIC_SKY_PORT && map.is_some_and(|m| m.is_basic()))
}
/// Topology debug lines (colour per vertex, pulled slightly toward the camera).
pub(crate) const TOPOLOGY_LINE_SHADER: &str = r#"
struct Camera {
    matrix: mat4x4<f32>,
    eye: vec4<f32>,
    model: mat4x4<f32>,
};
@group(0) @binding(0) var<uniform> camera: Camera;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    var world_pos = camera.model * vec4<f32>(in.position, 1.0);
    var clip_pos = camera.matrix * world_pos;
    clip_pos.z = clip_pos.z - 0.0004 * clip_pos.w;
    out.clip_position = clip_pos;
    out.color = in.color;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    return in.color;
}
"#;

pub struct Renderer {
    /// Colour format of the frame (the pipelines' target format).
    color_format: wgpu::TextureFormat,
    /// Rear-view mirror box in frame pixels [x, y, w, h] (`HRearview` S10), set by the HUD.
    mirror_rect: Option<[u32; 4]>,
    mirror_target: Option<crate::mirror::MirrorTarget>,
    mirror_blit: Option<crate::mirror::MirrorBlit>,
    /// True while the scene is drawn for the mirror (no player car, no sun).
    mirror_pass: bool,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub camera: Camera,
    pub width: u32,
    pub height: u32,
    camera_buffer: wgpu::Buffer,
    camera_group: wgpu::BindGroup,
    pipelines: BTreeMap<(u8, bool, i32), wgpu::RenderPipeline>,
    meshes: Vec<GpuMesh>,
    static_mesh_count: usize,
    materials: Vec<GpuMaterial>,
    paint_color: usize,
    depth: wgpu::TextureView,
    prop_draws: Vec<PropDraw>,
    sky: Option<SkyState>,
    pub topology: Option<TopologyRenderer>,
    pub show_topology: bool,
    pub show_collision_boxes: bool,
    /// Car sphere-map reflection pass (`R3DSpecularTextureLayer` 0x445520). Off by default:
    /// its blend mapping remains unproved (A71). Key Y or `?reflection=1` opts in.
    pub car_reflection: bool,
    box_overlay: Option<BoxOverlay>,
    pub road_edges: Vec<nfs_assets::TopologyEdge>,
    pub road_surface: Option<nfs_assets::RoadSurface>,
    pub car: Option<crate::arcade::ArcadeCar>,
    pub sim_car: Option<nfs_assets::physics::VehicleSimulation>,
    pub sim_telemetry: Option<nfs_assets::physics::VehicleTelemetry>,
    /// Original player camera (6 DOF driving), `nfs_assets::camera`.
    pub player_camera: nfs_assets::camera::PlayerCamera,
    /// Debug free camera (V): the eye stays, the view follows the car.
    pub free_camera: bool,
    /// Zones of a front-end preview car (owned-car words `+0x6a8` shown by a layout with
    /// `data.damage`, 0x4c065c); `None` outside such screens.
    preview_damage_zones: Option<[f32; 10]>,
    /// Debug: fixed eye and target (scene axes) instead of the car camera.
    pub debug_look: Option<(Vec3, Vec3)>,
    /// Shift+V (debug, not original): the drive view swung about the car by this many degrees
    /// (0 off, +/-`SIDE_VIEW_DEG`) to see the wheels.
    pub side_view_deg: f32,
    pub vehicle_contact_count: u32,
    pub sim_mode: bool,
    /// Collision response: upstream prototype or the recovered original.
    pub collision_model: nfs_assets::race::original_collision::CollisionModel,
    /// Vehicle model of the player car (O): upstream's 6 DOF prototype or the
    /// original (`nfs_assets::physics::original_vehicle`).
    pub vehicle_model: nfs_assets::physics::original_vehicle::VehicleModel,
    /// The player car on the original model, built from the car's `.sim`.
    /// While it drives, the 6 DOF body mirrors its pose.
    pub original_vehicle: Option<nfs_assets::physics::original_vehicle::OriginalVehicle>,
    /// Previous and current 64 Hz states of the drawn original car and camera, blended by the
    /// step clock's leftover (approximation A106).
    drawn_states: Option<nfs_assets::render_interp::DrawnStates>,
    /// Same for the camera alone while the prototype car drives (A106).
    proto_view: Option<nfs_assets::render_interp::ViewStates>,
    proto_prev_car: Option<nfs_assets::camera::CarView>,
    /// Previous and current 64 Hz poses of the original AI cars (A106).
    drawn_ai: Vec<[nfs_assets::render_interp::CarPose; 2]>,
    /// The loaded `.sim` bytes and model name (`res+0x2a8`), to rebuild the
    /// original car when the car model changes.
    original_sim: Option<(Vec<u8>, String)>,
    /// The car's installed part slots (`car+0x768`): the stock parts of its catalogue record
    /// (`set_car_parts`); `None` derives the car without parts.
    original_parts: Option<Vec<nfs_assets::physics::original_vehicle::RacePart>>,
    /// The race start of an owned (career) car (`set_car_race_config`): slot ids `car+0xbf8`,
    /// `.DAMAGEZONES` and `.PARTDAMAGE`; `None` = a fresh car (Quick Race: wear and zones 0).
    original_race_start: Option<([i32; 20], [f32; 10], [f32; 20])>,
    /// An owned car's 17 tuning keys (`set_car_race_config`), feature-gated in the derivation.
    original_fe_tuning: Option<[i32; 17]>,
    /// The original AI's track graph and racing line (from the scene), the player
    /// car's `.ais`, and the AI cars on the original model (`original_ai_view`).
    original_ai_track: Option<nfs_assets::race::original_ai::field::OriginalAiTrack>,
    original_ais: Option<Vec<u8>>,
    pub original_ai: Option<nfs_assets::race::original_ai::field::OriginalAiField>,
    collision_clock: nfs_assets::race::original_collision::CollisionClock,
    /// Track collision objects (trees, pillars, crates) and their smash state.
    track_world: Option<nfs_assets::physics::original_track_pass::TrackObjectWorld>,
    smash_events: Vec<nfs_assets::physics::original_track_pass::SmashEvent>,
    crate_smash: crate::crate_smash::CrateSmash,
    smashables: Vec<nfs_assets::Smashable>,
    smash_props: Vec<nfs_assets::PropArticle>,
    smash_clock: f32,
    /// Smackable objects (signs, cones, posts) as flag-0x80 object cars.
    smack_world: nfs_assets::physics::original_smackable::SmackWorld,
    smack_props: Vec<nfs_assets::SmackProp>,
    /// Animated scenery (`WAnimBundle` 0x4777f0; lighthouse beam, helicopter, train).
    animated_scenery: Vec<nfs_assets::AnimatedArticle>,
    smack_owners: [nfs_assets::physics::original_support_owner::OriginalSupportOwner; 4],
    pair_globals: nfs_assets::physics::original_pair::PairGlobals,
    /// Car setup screen choices (transmission, damage) for the original vehicle.
    car_setup: nfs_assets::physics::original_vehicle::CarSetup,
    /// Pending gear event (SHIFTUP 2 / SHIFTDOWN 3) and the frames it is still held: the input
    /// word is read on even steps only; the request is idempotent until the gear changes.
    pending_shift: (u8, u8),
    /// Persistent body support owner (original car+8) for the barrier pass.
    body_support_owner: nfs_assets::physics::original_support_owner::OriginalSupportOwner,
    /// Original collision box of the loaded car: centre in race body space
    /// (before the chassis adapter offset) and half extents.
    car_collision_box: Option<(Vec3, [f32; 3])>,
    /// Body points of the loaded car (CRP `BndP`) in race body space (`(-x, y, z)`).
    car_body_points: Vec<Vec3>,
    pub race_session: Option<nfs_assets::RaceSession>,
    pub track_course: Option<nfs_assets::TrackCourse>,
    pub course_tracker: Option<nfs_assets::CourseProgressTracker>,
    pub ai_opponents: Vec<nfs_assets::AiOpponent>,
    /// Performance of the player's SIM car, shared with the AI cars.
    /// Approximation: opponents run the player's car kinematically.
    ai_performance: Option<nfs_assets::AiPerformance>,
    /// Debug cap for AI speed (m/s), cycled with J: none, 30 km/h, parked.
    ai_speed_limit: Option<f32>,
    /// Quick Race choices that reach the race (`docs/re/frontend.md` "Race start parameters").
    pub race_options: RaceOptions,
    /// Start line trigger of the loaded race direction (`Scene::start_trigger`).
    start_trigger: Option<[f32; 3]>,
    /// The track's race-intro camera animations (`Scene::intro_cameras`).
    intro_cameras: Vec<std::sync::Arc<nfs_assets::camera::anim::CameraAnimation>>,
    /// Finish line trigger of the loaded race direction (`Scene::finish_trigger`).
    finish_trigger: Option<[f32; 3]>,
    /// Original race bookkeeping with the original model (`race::finish`): progress,
    /// finish (`+0xb50`), race end and results.
    pub race_table: Option<nfs_assets::race::finish::RaceTable>,
    /// The player's input word of every even step since the race start (`Replay_RecordInput`
    /// 0x4143f0), and the words a replay feeds back (`0x4144b0`); `None` while racing.
    input_record: Vec<u32>,
    replay_words: Option<Vec<u32>>,
    /// LINEAR_TRACK `[0x657494]` from the track record (`None`: from the course).
    linear_track: Option<bool>,
    pub barrier_config: nfs_assets::BarrierCollisionConfig,
    pub is_wrong_way: bool,
    /// Track node of the player for the wrong-way test (`car+0x8`, located per frame).
    pub wrong_way_node: i32,
    /// In-race pause (`DAT_00606a90`): `update_car` runs no step. `re/pause.md`.
    pub paused: bool,
    /// Track reset (R, `Car_ResetWatch 0x40f740`): its timers, the pending key event, the
    /// 32 Hz tick clock, and the number of resets done (debug).
    reset_watch: nfs_assets::race::reset::ResetWatch,
    reset_request: bool,
    reset_clock: f32,
    pub car_resets: u32,
    car_render: Option<CarRenderState>,
    /// Front-end 3D room shown behind the menus (`crate::fe_room`); the scene is its model.
    pub fe_room: Option<crate::fe_room::RoomView>,
    /// Draw the loaded car in the front-end room (layouts with a 3D car control).
    pub fe_room_car: bool,
    /// Body paint of the room car (the colour button's list entry); `None` keeps the model's.
    pub fe_room_paint: Option<[f32; 4]>,
    /// Interior colour word of the loaded car (`res+0x224`, 0..1 RGBA of the packed bytes), baked
    /// into its `CarInt` pages by [`InteriorTint`]; `None` keeps the untinted pages.
    pub car_interior: Option<[f32; 4]>,
    /// Car compare screen (`carcompare.lay`): the room car stands at spot 1 and the stashed
    /// second car at spot 2 (`FECar3DControl` position types 1 and 2, A230).
    pub fe_compare: bool,
    /// Opening of the room car's top, hood and trunk lid (front-end clicks, A232).
    pub fe_car_anim: crate::fe_room::CarAnim,
    /// Wall clock of the tweens, set by the browser each frame.
    pub fe_anim_ms: f64,
    fe_compare2: Option<CompareCar>,
    pub fe_compare_paint2: Option<[f32; 4]>,
    /// Front-end screen with an empty room (`ID_NONE`): draw nothing but the clear colour.
    pub fe_room_hidden: bool,
    /// Rendered source-model bounds adapter; original selected bounds getter
    /// and body/model origin equivalence still require comparison.
    trigger_half_extents: Option<Vec3>,
    scenario_props: Vec<nfs_assets::scenario::ScenarioProp>,
    pub prop_hit: Vec<bool>,
    scenario_start: Option<nfs_assets::ScenarioStart>,
    scenario_name: Option<String>,
    scenario_gates: Vec<nfs_assets::ScenarioGate>,
    mission_progress: Option<nfs_assets::scenario::ScenarioProgress>,
    mission_timed_out: bool,
    pub is_mission_mode: bool,
    pub mission_time_limit: f32,
    pub mission_elapsed_time: f32,
    pub stunt_detector: Option<nfs_game::factory_driver::StuntDetector>,
    /// Car glares and shadows (`docs/re/lighting.md`).
    effects: crate::effects::Effects,
    /// `.env` texture array and sampler of the track (planar sky-map layer).
    env: (wgpu::TextureView, wgpu::Sampler),
    /// `.env` layer by lower-case texture name.
    env_layers: std::collections::BTreeMap<String, u32>,
    /// `.map` sections for the car's sky-map layer (0x4409d0).
    env_sections: Vec<nfs_assets::car_env::EnvSection>,
    /// Debug switch of the car's sky-map layer (browser `toggle_env_map`).
    pub env_map_on: bool,
    /// Debug alpha multiplier of the car's sky-map layer (1 = original; key N, `?envboost=`).
    pub env_boost: f32,
    /// Largest alpha (0..255) of each `.env` layer, for the debug readout.
    env_max_alpha: Vec<u8>,
    /// Last sky-map state of the player car: node, section start, layers, offsets.
    env_debug: std::cell::RefCell<String>,
    /// Sky-map light state and position (scene) of the car being drawn (`begin_car_env`).
    env_car: std::cell::Cell<Option<(nfs_assets::car_env::EnvLight, Vec3)>>,
    /// Road colour and covered flag of the car being drawn (`begin_car_env`).
    car_light_inputs: std::cell::Cell<Option<([f32; 4], bool)>>,
    /// Sun sprite and lens flare (`Sun_Draw` 0x460290, `Flare_Draw` 0x460460).
    sun_flare: crate::sun::SunFlareGpu,
    /// Sun point of the track's sky config (`Sky_SunPosition` 0x461090), scene axes.
    pub(crate) sun_position: Option<Vec3>,
    /// `SunFlare_Init` 0x460780 `+0x140` (`Scene::sun_shown`).
    sun_shown: bool,
    /// `Render/flare.dat` records of the loaded car scene.
    flare: Option<nfs_formats::FlareData>,
    /// The track's sky FSH (directory names, images) that 0x452120 searches for flare
    /// textures before the `common.fsh` registry.
    sky_fsh: (Vec<u32>, Vec<nfs_assets::Texture>),
    car_glares: Vec<nfs_assets::CarGlare>,
    /// Needle calibration of the car's `nfs5.car` record (`docs/re/cockpit.md`).
    cockpit_gauges: nfs_assets::cockpit::Gauges,
    player_lights: nfs_assets::lights::LightGroups,
    ai_lights: Vec<nfs_assets::lights::LightGroups>,
    /// Player's light switch (original `car+0xd87` bit 0, `Controller.Lights`).
    pub light_switch: bool,
    /// Tick clock for the light groups (headlight fade, indicator blink).
    light_clock_s: f64,
    /// `light_clock_s` in ms as of the last light update (the lamp lid channel is read at draw).
    light_now_ms: u32,
    /// TPG `headlightextent` of the loaded car (`R3DCar+0x70`), 0 for fixed lamps.
    headlight_extent: f32,
    /// Original car lighting of the loaded track, if it has `.map` and sky data.
    car_lighting: Option<CarLighting>,
    /// Player's spark emitter (`R3DCarParticle` slot 4, `CSPK`), if carpart.dat loaded.
    spark_emitter: Option<nfs_assets::sparks::SparkEmitter>,
    /// Track particle emitters, their manager on the 64 Hz clock, the record
    /// map and the player's wheel emitters (`docs/re/particles.md`).
    particle_emitters: Vec<nfs_assets::particles::TrackEmitter>,
    particle_manager: nfs_assets::particles::ParticleManager,
    /// Weather keys of `Sky/<track>.bin`, the weather at the camera's track node and that
    /// node (`SkyManager_Draw` 0x45d4f0, `docs/re/weather.md`).
    sky_weather: Option<nfs_formats::SkyWeather>,
    pub weather: nfs_formats::Weather,
    pub weather_node: i32,
    /// Snow and rain boxes of the weather manager (0x458c90; `docs/re/weather.md`), their
    /// 64 Hz clock and the generator 0x538040 they draw phases and gusts from.
    precipitation: Vec<nfs_assets::precipitation::Precipitation>,
    precipitation_filled: bool,
    /// Windscreen drop object of the weather manager (`[0x627e08]+0xc`); only its render-init
    /// reset runs (generator draws), no update or draw (A283).
    screen_drops: Option<nfs_assets::screen_drops::ScreenDrops>,
    weather_clock: nfs_assets::particles::ParticleClock,
    game_random: nfs_assets::precipitation::GameRandom,
    particle_clock: nfs_assets::particles::ParticleClock,
    particle_defs: Vec<nfs_assets::particles::ParticleDef>,
    car_particles: Option<nfs_assets::particles::CarParticles>,
    /// Skid mark store and wheel trackers (`skid_feed`; built on the first step).
    skid_feed: Option<nfs_assets::skid_feed::SkidFeed>,
    car_particle_clock: f32,
    /// Barrier contacts of the collide ticks since the last effects update.
    spark_contacts: Vec<SparkContact>,
    spark_clock: f32,
    /// Debug: bursts so far and the strongest barrier contact seen.
    spark_bursts: u32,
    max_barrier_impact: f32,
    /// Builds mesh pipelines for car materials added after `new` (per-material z bias).
    pipeline_factory: MeshPipelineFactory,
    /// Camera group layout and sampler, to rebind the specular map of a car.
    camera_layout: wgpu::BindGroupLayout,
    specular_sampler: wgpu::Sampler,
    /// Road colour lookup for the car lighting (`S`).
    shade_grid: Option<crate::shade_sample::ShadeGrid>,
}

fn scenario_start_pose(start: nfs_assets::ScenarioStart) -> (Vec3, f32) {
    let forward = Vec3::from(start.forward).normalize_or_zero();
    let yaw = (-forward.x).atan2(-forward.z);
    (Vec3::from(start.position), yaw)
}

/// Race options of the Quick Race front end, written like the original's `FE_WriteCarConfig`
/// 0x4eb470/0x4ecf00 writes them as config keys.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RaceOptions {
    /// `SKILL` `[0x6573f4]` = `Game.Difficutly` (0 beginner, 1 advanced, 2 expert).
    pub difficulty: i32,
    /// `MIRROR` `[0x65742c]`: the picture is mirrored and the steering swapped.
    pub mirror: bool,
    /// Skill values of each opponent (`res+0x154`, from the driver records), by grid slot.
    pub opponent_skills: Vec<[f32; 8]>,
    /// Body paint of the player's car and of each opponent (linear RGBA), by grid slot; the
    /// front end picks them (`docs/re/frontend.md` "Opponent cars and colours").
    pub player_paint: Option<[f32; 4]>,
    pub opponent_paints: Vec<[f32; 4]>,
}

fn quick_race_grid(
    course: &nfs_assets::TrackCourse,
    laps: u32,
    opponents: u32,
) -> (nfs_assets::RaceSession, Vec<nfs_assets::AiOpponent>) {
    let effective_laps = if course.is_circuit { laps } else { 1 };
    let mut session =
        nfs_assets::RaceSession::new("quick_race", effective_laps, !course.is_circuit);
    original_start_countdown(&mut session);
    session.add_participant(0, "Player", true, "Porsche 911 Carrera");
    let mut ai = Vec::with_capacity(opponents as usize);
    let profiles = [
        nfs_assets::AiProfile::pro(),
        nfs_assets::AiProfile::veteran(),
        nfs_assets::AiProfile::novice(),
    ];
    for i in 0..opponents as usize {
        let profile = profiles[i % profiles.len()].clone();
        let slot = i + 1;
        let opponent = nfs_assets::AiOpponent::new(
            slot,
            profile.name.clone(),
            "Porsche 911 Carrera",
            profile,
            slot,
            course,
        );
        session.add_participant(slot, opponent.name.clone(), false, "Porsche 911 Carrera");
        ai.push(opponent);
    }
    (session, ai)
}

fn car_chassis_adapter_body(
    sim: &nfs_assets::physics::VehicleSimulation,
    car_render: &CarRenderState,
) -> Vec3 {
    chassis_adapter_from_wheels(
        sim,
        car_render
            .wheels
            .iter()
            .map(|w| (w.wheel_index, w.source_center)),
    )
}

/// `car_chassis_adapter_body` from the model wheel pivots `(wheel index, source centre)`.
fn chassis_adapter_from_wheels(
    sim: &nfs_assets::physics::VehicleSimulation,
    wheels: impl Iterator<Item = (usize, Vec3)>,
) -> Vec3 {
    let mut sum = Vec3::ZERO;
    let mut count = 0.0;
    for (wheel_index, source_center) in wheels {
        let Some(wheel) = sim.suspension.wheels.get(wheel_index) else {
            continue;
        };
        let physics_rest_center = wheel.hardpoint_body - Vec3::Y * wheel.rest_length;
        sum += physics_rest_center - source_center;
        count += 1.0;
    }
    if count == 0.0 {
        return Vec3::ZERO;
    }

    let adapter = sum / count;
    Vec3::new(
        adapter.x.clamp(-0.25, 0.25),
        adapter.y.clamp(-1.0, 1.0),
        adapter.z.clamp(-0.25, 0.25),
    )
}

/// World matrix of a drawn wheel of the prototype 6 DOF car, origin at the wheel centre. As in the
/// original (`0x43e670`, `0x43c830`) the wheel stays at its own CRP part pivot `source_center`
/// (x and z never change); only y moves, by the suspension compression, and the wheel turns by
/// steer and spin. The pivot is in the chassis mesh frame, so it carries the chassis adapter
/// (`car_chassis_adapter_body`). Built from the current `sim.body`, not from the step's
/// telemetry: a body moved after the step (barrier push-out, contact response) takes its wheels
/// with it. Approximation A2/A37: the compression is the prototype's `wheel.compression`, not
/// the original `w+0x68`.
fn prototype_wheel_world_matrix(
    sim: &nfs_assets::physics::VehicleSimulation,
    wheel_index: usize,
    source_center: Vec3,
    adapter: Vec3,
) -> Option<Mat4> {
    let wheel = sim.suspension.wheels.get(wheel_index)?;
    let steer_quat = if wheel.is_steered {
        Quat::from_rotation_y(-wheel.steer_angle)
    } else {
        Quat::IDENTITY
    };
    let roll_quat = Quat::from_rotation_x(-sim.wheel_visual_angles[wheel_index]);
    Some(
        sim.body.transform_matrix()
            * Mat4::from_translation(adapter + source_center + Vec3::Y * wheel.compression)
            * Mat4::from_quat(steer_quat * roll_quat),
    )
}

/// Original pose of a 6 DOF body whose collision box centre is `box_body` (body space): box
/// centre `+0x330`, axes R/U/F, centre velocity, angular velocity (turns/s), all in original
/// axes (`original_adapter`).
fn original_pose_from_body(
    body: &nfs_assets::physics::RigidBody,
    box_body: Vec3,
) -> ([f32; 3], [[f32; 3]; 3], [f32; 3], [f32; 3]) {
    use nfs_assets::physics::original_adapter::{angular_to_original, to_original};
    let centre = body.to_world_pos(box_body);
    (
        to_original(centre),
        [
            to_original(body.right()),
            to_original(body.up()),
            to_original(body.forward()),
        ],
        to_original(body.point_velocity(centre)),
        angular_to_original(body.orientation * body.angular_velocity),
    )
}

/// The inverse of `original_pose_from_body`: puts the body at the original car's pose.
fn set_body_from_original(
    body: &mut nfs_assets::physics::RigidBody,
    car: &nfs_assets::physics::original_vehicle::OriginalCar,
    box_body: Vec3,
) {
    use nfs_assets::physics::original_adapter::{angular_from_original, from_original};
    let [r, u, f] = car.axes_364.map(from_original);
    let q = Quat::from_mat3(&glam::Mat3::from_cols(r, u, -f)).normalize();
    body.orientation = q;
    body.position = from_original(car.position_330) - q * box_body;
    let omega = angular_from_original(car.angular_388);
    body.angular_velocity = q.inverse() * omega;
    // The original velocity is the box centre's.
    let r = from_original(car.position_330) - body.world_com();
    body.linear_velocity = from_original(car.velocity_33c) - omega.cross(r);
}

/// Model matrix of the original car: scene axes from the original R, U, F (`+0x364`), at
/// the box centre `+0x330` (Z mirrored, `original_adapter`). Body −z is forward.
fn original_body_matrix(car: &nfs_assets::physics::original_vehicle::OriginalCar) -> Mat4 {
    pose_matrix(&car_pose(car))
}

/// Box-centre pose of the original car (the interpolated state).
fn car_pose(
    car: &nfs_assets::physics::original_vehicle::OriginalCar,
) -> nfs_assets::render_interp::CarPose {
    nfs_assets::render_interp::CarPose {
        position: car.position_330,
        axes: car.axes_364,
    }
}

/// `original_body_matrix` of a (possibly interpolated) pose.
fn pose_matrix(pose: &nfs_assets::render_interp::CarPose) -> Mat4 {
    use nfs_assets::physics::original_adapter::from_original;
    let [r, u, f] = pose.axes.map(from_original);
    Mat4::from_cols(
        r.extend(0.0),
        u.extend(0.0),
        (-f).extend(0.0),
        from_original(pose.position).extend(1.0),
    )
}

/// Original wheel record of a drawn wheel at mesh-space offset `p` from the box centre
/// (forward is mesh −z, right is +x): the quadrant order of `0x49abc0`, FL, FR, RL, RR.
fn original_wheel_index(p: Vec3) -> usize {
    let front = if p.z < 0.0 { 0 } else { 2 };
    front + usize::from(p.x >= 0.0)
}

/// Wheel mesh transform in mesh space for the original car, as `0x43c830` draws a wheel part:
/// translated by the pivot `(0, w+0x68, 0)` (the compression along the body up, both ways,
/// `draw_wheel_pose`), then steer of the front wheels from the smoothed steer
/// `+0xac8/+0xacc`, the camber `w+0x70` turns about the forward axis, and the spin `w+0x88`
/// turns about the axle. The rotation order and the camber sense in the mirrored mesh space
/// are not read from the original (approximation A37).
fn original_wheel_matrix(
    v: &nfs_assets::physics::original_vehicle::OriginalVehicle,
    wheel: &CarWheelRender,
    center: Vec3,
) -> Mat4 {
    use std::f32::consts::TAU;
    let index = original_wheel_index(wheel.source_center - center);
    let steer = if index < 2 {
        v.draw_steer_turns(index) * TAU
    } else {
        0.0
    };
    let spin = v.car.wheels[index].spin_88 * TAU;
    let (offset, camber) = v.draw_wheel_pose(index);
    // Mesh space is the original model rotated 180° about up (x and z negated), so a turn
    // about the model's forward axis is the opposite turn about mesh z: a compressed wheel's
    // top leans toward the car's centre line.
    Mat4::from_translation(wheel.source_center + Vec3::Y * offset)
        * Mat4::from_rotation_y(-steer)
        * Mat4::from_rotation_z(-camber * TAU)
        * Mat4::from_rotation_x(-spin)
        * Mat4::from_translation(-wheel.source_center)
}

impl Renderer {
    pub fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
        scene: &Scene,
    ) -> Result<Self, String> {
        if scene.meshes.is_empty() || scene.materials.is_empty() {
            return Err("Scene has no geometry or materials".into());
        }
        let mut camera = Camera::new(scene.bounds);
        let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("camera"),
            contents: bytemuck::bytes_of(&camera.uniform(width, height)),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("camera"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // Car specular sphere map (`R3DSpecularTextureLayer`, carcmn.fsh SPCn).
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                // Track `.env` textures of the planar sky-map layer (0x445b10), one per layer.
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let env = env_texture_array(&device, &queue, &scene.env_textures);
        let specular_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("specular map sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let no_specular = upload_texture(&device, &queue, 1, 1, &[0, 0, 0, 0]);
        let camera_group =
            camera_bind_group(&device, &camera_layout, &camera_buffer, &no_specular, &specular_sampler, &env);
        let material_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("material"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&mipmapped_sampler("texture sampler"));
        let clamp_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..mipmapped_sampler("texture clamp sampler")
        });
        let mut texture_views = Vec::new();
        for texture in &scene.textures {
            if texture.width == 0
                || texture.height == 0
                || texture.width > device.limits().max_texture_dimension_2d
                || texture.height > device.limits().max_texture_dimension_2d
                || u64::from(texture.width) * u64::from(texture.height) * 4
                    != texture.rgba.len() as u64
            {
                return Err(format!("Invalid texture dimensions/data: {}", texture.name));
            }
            texture_views.push(upload_texture_mipmapped(
                &device,
                &queue,
                texture.width,
                texture.height,
                &texture.rgba,
            ));
        }
        let white = upload_texture(&device, &queue, 1, 1, &[255; 4]);
        let mut materials = Vec::new();
        for material in &scene.materials {
            let view = match material.texture {
                Some(i) => texture_views
                    .get(i)
                    .ok_or("Invalid material texture index")?,
                None => &white,
            };
            let material_uniform = [
                material.base_color[0],
                material.base_color[1],
                material.base_color[2],
                material.base_color[3],
                alpha_mode_code(material.alpha_mode),
                material.alpha_cutoff,
                if material.paintable { 1.0 } else { 0.0 },
                if material.prelit { 1.0 } else { 0.0 },
                0.0, 0.0, 0.0, 0.0, // anim: uv offset
                0.0, 0.0, 0.0, 0.0, // light: not a car material
            ];
            let color = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(&material.name),
                contents: bytemuck::cast_slice(&material_uniform),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(&material.name),
                layout: &material_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(if material.clamp_uv {
                            &clamp_sampler
                        } else {
                            &sampler
                        }),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: color.as_entire_binding(),
                    },
                ],
            });
            materials.push(GpuMaterial {
                group,
                color_buffer: color,
                uv_scroll: material.uv_scroll,
                paintable: material.paintable,
                tail: if material.prelit { 1.0 } else { 0.0 },
                alpha_mode: material.alpha_mode,
                alpha_cutoff: material.alpha_cutoff,
                double_sided: material.double_sided,
                depth_bias: material.depth_bias,
                light: material.light,
                wheel_pass: WheelPass::Body,
            });
        }
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("car shader"),
            source: wgpu::ShaderSource::Wgsl(CAR_SHADER.into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("car"),
            bind_group_layouts: &[Some(&camera_layout), Some(&material_layout)],
            immediate_size: 0,
        });
        let mut pipelines = BTreeMap::new();
        let pipeline_factory = MeshPipelineFactory { shader, layout, format };
        let make_pipeline = |blend: u8, double_sided: bool, depth_bias: i32| {
            pipeline_factory.create(&device, blend, double_sided, depth_bias)
        };
        for material in &scene.materials {
            let blend = pipe_mode(material.alpha_mode);
            let double_sided = material.double_sided;
            let key = (blend, double_sided, material.depth_bias);
            pipelines
                .entry(key)
                .or_insert_with(|| make_pipeline(blend, double_sided, material.depth_bias));
        }
        pipelines
            .entry((0, false, 0))
            .or_insert_with(|| make_pipeline(0, false, 0));
        pipelines
            .entry((1, false, 0))
            .or_insert_with(|| make_pipeline(1, false, 0));
        let mut meshes = Vec::new();
        for mesh in &scene.meshes {
            if mesh.vertices.is_empty() || mesh.indices.is_empty() {
                continue;
            }
            if mesh.material >= materials.len()
                || mesh
                    .indices
                    .iter()
                    .any(|&i| i as usize >= mesh.vertices.len())
            {
                return Err(format!("Invalid mesh indices: {}", mesh.name));
            }
            let vertices: Vec<GpuVertex> = mesh
                .vertices
                .iter()
                .map(|v| GpuVertex {
                    position: v.position,
                    normal: v.normal,
                    uv: v.uv,
                    color: v.color,
                    sky: v.position,
                })
                .collect();
            let center = mesh
                .vertices
                .iter()
                .map(|v| Vec3::from(v.position))
                .sum::<Vec3>()
                / mesh.vertices.len() as f32;
            meshes.push(GpuMesh {
                vertex: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(&mesh.name),
                    contents: bytemuck::cast_slice(&vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                }),
                index: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(&mesh.name),
                    contents: bytemuck::cast_slice(&mesh.indices),
                    usage: wgpu::BufferUsages::INDEX,
                }),
                count: mesh.indices.len() as u32,
                material: mesh.material,
                center,
                sky: None,
            });
        }
        let static_mesh_count = scene
            .prop_articles
            .first()
            .map(|p| p.mesh_range.start)
            .unwrap_or(scene.meshes.len());

        // Build prop instance draw calls
        let mut prop_draws: Vec<PropDraw> = scene
            .prop_instances
            .iter()
            .map(|inst| {
                let r = &inst.rotation;
                // Build 4x4 model matrix from 3x3 rotation + translation.
                // The .scn rotation is row-vector (D3D, like the CRP `tr`): its rows are
                // the object's axes in world space. Scene coordinates negate Z, so the
                // model matrix is S·Rᵀ·S with S = diag(1, 1, −1).
                let model = Mat4::from_cols_array(&[
                    r[0][0],
                    r[0][1],
                    -r[0][2],
                    0.0,
                    r[1][0],
                    r[1][1],
                    -r[1][2],
                    0.0,
                    -r[2][0],
                    -r[2][1],
                    r[2][2],
                    0.0,
                    inst.position[0],
                    inst.position[1],
                    inst.position[2],
                    1.0,
                ]);
                PropDraw {
                    model,
                    mesh_range: scene.prop_articles[inst.article_index].mesh_range.clone(),
                }
            })
            .collect();

        let mut scenario_props: Vec<_> = scene
            .prop_instances
            .iter()
            .map(|inst| nfs_assets::scenario::ScenarioProp {
                target: nfs_assets::scenario::PropTarget {
                    position: inst.position,
                    fourcc: scene.prop_articles[inst.article_index].fourcc,
                },
                triggerable: inst.triggerable,
            })
            .collect();
        nfs_assets::scenario::hide_triggerable_props(&mut scenario_props);
        for (draw, prop) in prop_draws.iter_mut().zip(&scenario_props) {
            draw.model.w_axis.y = prop.target.position[1];
        }

        // Build sky dome
        let sky = scene.sky_texture.as_ref().map(|sky_tex| {
            create_sky_state(
                &device,
                &queue,
                format,
                &camera,
                width,
                height,
                sky_tex.width,
                sky_tex.height,
                &sky_tex.rgba,
                &scene.sky_layers,
                &scene.sky_horizon.unwrap_or_else(default_sky_horizon),
                scene.sky_dome.as_ref(),
                scene.sky_map.as_ref(),
                &scene.sky_layers_b,
                scene.sky_map_b.as_ref(),
                &scene.sky_clouds,
                scene.sky_layer_blends,
            )
        });

        // Build topology line overlay
        let mut topology_renderer = None;
        let mut box_overlay_init = None;
        if let Some(top) = &scene.topology {
            let mut line_vertices = Vec::new();
            for line in &top.boundary_lines {
                if line.points.len() >= 2 {
                    for i in 0..line.points.len() - 1 {
                        line_vertices.push(LineVertex {
                            position: line.points[i],
                            color: line.color,
                        });
                        line_vertices.push(LineVertex {
                            position: line.points[i + 1],
                            color: line.color,
                        });
                    }
                }
            }
            if !line_vertices.is_empty() {
                let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("topology line vertices"),
                    contents: bytemuck::cast_slice(&line_vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                });
                let line_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("topology line shader"),
                    source: wgpu::ShaderSource::Wgsl(TOPOLOGY_LINE_SHADER.into()),
                });
                let line_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("topology line layout"),
                    bind_group_layouts: &[Some(&camera_layout)],
                    immediate_size: 0,
                });
                let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("topology line pipeline"),
                    layout: Some(&line_layout),
                    vertex: wgpu::VertexState {
                        module: &line_shader,
                        entry_point: Some("vs_main"),
                        compilation_options: Default::default(),
                        buffers: &[Some(wgpu::VertexBufferLayout {
                            array_stride: std::mem::size_of::<LineVertex>() as u64,
                            step_mode: wgpu::VertexStepMode::Vertex,
                            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4],
                        })],
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &line_shader,
                        entry_point: Some("fs_main"),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format,
                            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    primitive: wgpu::PrimitiveState {
                        topology: wgpu::PrimitiveTopology::LineList,
                        ..Default::default()
                    },
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: wgpu::TextureFormat::Depth32Float,
                        depth_write_enabled: Some(false),
                        depth_compare: Some(wgpu::CompareFunction::LessEqual),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    multisample: Default::default(),
                    multiview_mask: None,
                    cache: None,
                });
                box_overlay_init = Some(BoxOverlay {
                    pipeline: pipeline.clone(),
                    vertex_buffer: device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("collision box vertices"),
                        size: (BOX_OVERLAY_MAX_VERTICES * std::mem::size_of::<LineVertex>()) as u64,
                        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    }),
                });
                topology_renderer = Some(TopologyRenderer {
                    pipeline,
                    vertex_buffer,
                    vertex_count: line_vertices.len() as u32,
                });
            }
        }

        // Arcade & 6 DOF Simulation car spawn and procedural GPU geometry (for track scenes)
        let mut car = None;
        let mut sim_car = None;
        let mut car_render = None;
        let road_edges: Vec<nfs_assets::TopologyEdge> = scene
            .topology
            .as_ref()
            .map(|t| t.edges.clone())
            .unwrap_or_default();

        if !road_edges.is_empty() {
            let mut spawn_pos = camera.center;
            let mut spawn_yaw = 0.0_f32;

            if let Some(first_edge) = road_edges.first() {
                let p1 = Vec3::from(first_edge.p1);
                let p2 = Vec3::from(first_edge.p2);
                let mid = (p1 + p2) * 0.5;
                let dir = (p2 - p1).normalize_or_zero();
                let perp = Vec3::new(-dir.z, 0.0, dir.x).normalize_or_zero();
                let to_center = camera.center - mid;
                let inward = if perp.dot(to_center) >= 0.0 {
                    perp
                } else {
                    -perp
                };
                spawn_pos = mid + inward * 6.5;
                spawn_pos.y = p1.y;
                if dir.length_squared() > 0.01 {
                    spawn_yaw = (-dir.x).atan2(-dir.z);
                }
            }

            if let Some(course) = &scene.course {
                let (grid_pos, _, grid_yaw) = nfs_assets::calculate_grid_slot(0, course);
                spawn_pos = Vec3::from(grid_pos);
                spawn_yaw = grid_yaw;
                if let Some(surface) = scene.road_surface.as_ref().filter(|s| {
                    s.query(spawn_pos.x, spawn_pos.z, spawn_pos.y, 25.0, 50.0)
                        .is_none()
                }) {
                    let gate0 = &course.checkpoints[0];
                    let fwd_pos = Vec3::new(
                        gate0.center[0] + gate0.forward[0] * 5.0,
                        gate0.center[1],
                        gate0.center[2] + gate0.forward[2] * 5.0,
                    );
                    if let Some(hit) = surface.query(fwd_pos.x, fwd_pos.z, fwd_pos.y, 50.0, 100.0) {
                        spawn_pos = Vec3::new(fwd_pos.x, hit.height, fwd_pos.z);
                    }
                }
            }

            let mut arcade_car = crate::arcade::ArcadeCar::new(spawn_pos, spawn_yaw);
            arcade_car.reset_to_road(&road_edges);
            if let Some(hit) = scene.road_surface.as_ref().and_then(|surface| {
                surface.query(
                    arcade_car.pos.x,
                    arcade_car.pos.z,
                    arcade_car.pos.y,
                    25.0,
                    50.0,
                )
            }) {
                arcade_car.pos.y = hit.height;
            }
            spawn_pos = arcade_car.pos;
            arcade_car.set_pose(arcade_car.pos, spawn_yaw);
            camera.drive_pos = arcade_car.camera_eye;
            camera.drive_target = arcade_car.camera_target;
            car = Some(arcade_car);

            // Realistic 6 DOF Vehicle Simulation specification
            let sim_spec = nfs_formats::sim::SimCar {
                name: "1997 Boxster 2.5L".to_string(),
                mass_kg: 1252.0,
                wheelbase_m: 2.415,
                gear_count: 5,
                drive_flags: 2,
                reverse_gear: -3.44,
                forward_gears: vec![3.50, 2.12, 1.43, 1.03, 0.79],
                final_drive: 3.89,
                redline_rpm: 6700.0,
                idle_or_step_rpm: 800.0,
                torque_curve: [
                    98.0, 102.0, 130.0, 138.0, 157.0, 157.0, 169.0, 169.0, 173.0, 181.0, 181.0,
                    173.0, 146.0, 110.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                ],
                brake_bias: 0.62,
                drag_coeff: 0.31,
                swaybar_stiffness: 12000.0,
                suspension_stiffness: 28.0,
                front_track_m: 1.465,
                rear_track_m: 1.500,
                damping_compression: 2.5,
                damping_rebound: 3.2,
                tire_grip: 0.90,
                cg_offset_m: [0.0, 0.35, -0.1],
                raw: [0u8; 328],
            };
            let mut vehicle_sim = nfs_assets::physics::VehicleSimulation::from_sim(&sim_spec);
            vehicle_sim.reset(
                spawn_pos + Vec3::Y * vehicle_sim.resting_height(),
                spawn_yaw,
            );
            sim_car = Some(vehicle_sim);

            let geom = crate::car_mesh::generate_procedural_car();
            let mut car_materials = Vec::new();
            for part in &geom.parts {
                let color_idx = part.material;
                let base_color = match color_idx {
                    crate::car_mesh::MAT_BODY => crate::car_mesh::CAR_COLORS[0],
                    crate::car_mesh::MAT_GLASS => [0.10, 0.14, 0.20, 0.90],
                    crate::car_mesh::MAT_BLACK => [0.08, 0.08, 0.09, 1.0],
                    crate::car_mesh::MAT_RIMS => [0.82, 0.84, 0.86, 1.0],
                    crate::car_mesh::MAT_LIGHTS_FRONT => [1.0, 0.98, 0.85, 1.0],
                    crate::car_mesh::MAT_LIGHTS_REAR => [0.95, 0.06, 0.06, 1.0],
                    _ => [0.8, 0.8, 0.8, 1.0],
                };
                let alpha_mode = if color_idx == crate::car_mesh::MAT_GLASS {
                    AlphaMode::Blend
                } else {
                    AlphaMode::Opaque
                };
                let material_uniform = [
                    base_color[0],
                    base_color[1],
                    base_color[2],
                    base_color[3],
                    alpha_mode_code(alpha_mode),
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                ];
                let color_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("procedural car color"),
                    contents: bytemuck::cast_slice(&material_uniform),
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                });
                let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("procedural car material"),
                    layout: &material_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&white),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&sampler),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: color_buf.as_entire_binding(),
                        },
                    ],
                });
                car_materials.push(GpuMaterial {
                    group,
                    color_buffer: color_buf,
                    uv_scroll: None,
                    paintable: color_idx == crate::car_mesh::MAT_BODY,
                    tail: 0.0,
                    alpha_mode,
                    alpha_cutoff: 0.0,
                    double_sided: false,
                    depth_bias: 0,
                    light: None,
                    wheel_pass: WheelPass::Body,
                });
            }

            let mut car_meshes = Vec::new();
            for (idx, part) in geom.parts.iter().enumerate() {
                let vertices: Vec<GpuVertex> = part
                    .vertices
                    .iter()
                    .map(|v| GpuVertex {
                        position: v.pos,
                        normal: v.normal,
                        uv: v.uv,
                        color: [1.0; 4],
                        sky: v.pos,
                    })
                    .collect();
                let center = vertices
                    .iter()
                    .map(|v| Vec3::from(v.position))
                    .sum::<Vec3>()
                    / vertices.len() as f32;
                car_meshes.push(GpuMesh {
                    vertex: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("procedural car vertex"),
                        contents: bytemuck::cast_slice(&vertices),
                        usage: wgpu::BufferUsages::VERTEX,
                    }),
                    index: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("procedural car index"),
                        contents: bytemuck::cast_slice(&part.indices),
                        usage: wgpu::BufferUsages::INDEX,
                    }),
                    count: part.indices.len() as u32,
                    material: idx,
                    center,
                    sky: None,
                });
            }
            car_render = Some(CarRenderState {
                meshes: car_meshes,
                materials: car_materials,
                chassis_mesh_indices: (0..geom.parts.len()).collect(),
                wheels: Vec::new(),
                wheel_shadow_mesh_indices: Vec::new(),
                body_bounds: None,
                in_car: Vec::new(),
                driver: Vec::new(),
                anim_parts: Vec::new(),
                roof_up: Vec::new(),
                roof_down: Vec::new(),
                hidden: BTreeSet::new(),
                interior_tint: None,
                damage: None,
                ai_damage: Vec::new(),
            });
        }

        let depth = depth_view(&device, width, height);

        let track_course = scene.course.clone();
        let mut race_session = None;
        let mut course_tracker = None;
        let mut ai_opponents = Vec::new();

        if let Some(course) = &track_course {
            let total_laps = if course.is_circuit { 3 } else { 1 };
            let mut session =
                nfs_assets::RaceSession::new("track0", total_laps, !course.is_circuit);
            original_start_countdown(&mut session);
            session.add_participant(0, "Player", true, "Porsche 911 Carrera");

            let (p0_pos, _, p0_yaw) = nfs_assets::calculate_grid_slot(0, course);
            let mut car_pos = glam::Vec3::from(p0_pos);
            let hit = scene
                .road_surface
                .as_ref()
                .and_then(|s| s.query(car_pos.x, car_pos.z, car_pos.y, 25.0, 50.0))
                .or_else(|| {
                    let gate0 = &course.checkpoints[0];
                    let fwd_pos = [
                        gate0.center[0] + gate0.forward[0] * 5.0,
                        gate0.center[1],
                        gate0.center[2] + gate0.forward[2] * 5.0,
                    ];
                    if let Some(h) = scene
                        .road_surface
                        .as_ref()
                        .and_then(|s| s.query(fwd_pos[0], fwd_pos[2], fwd_pos[1], 50.0, 100.0))
                    {
                        car_pos.x = fwd_pos[0];
                        car_pos.z = fwd_pos[2];
                        return Some(h);
                    }
                    let h = scene.road_surface.as_ref().and_then(|s| {
                        s.query(
                            gate0.center[0],
                            gate0.center[2],
                            gate0.center[1],
                            50.0,
                            100.0,
                        )
                    });
                    if h.is_some() {
                        car_pos.x = gate0.center[0];
                        car_pos.z = gate0.center[2];
                    }
                    h
                });
            if let Some(hit) = hit {
                car_pos.y = hit.height;
            }

            if let Some(car) = &mut car {
                car.set_pose(car_pos, p0_yaw);
                camera.drive_pos = car.camera_eye;
                camera.drive_target = car.camera_target;
            }
            if let Some(sim) = &mut sim_car {
                sim.reset(car_pos + Vec3::Y * sim.resting_height(), p0_yaw);
            }
            course_tracker = Some(nfs_assets::CourseProgressTracker::new(car_pos.to_array()));

            let ai_profiles = [
                nfs_assets::AiProfile::pro(),
                nfs_assets::AiProfile::veteran(),
                nfs_assets::AiProfile::novice(),
            ];
            for (i, profile) in ai_profiles.into_iter().enumerate() {
                let slot = i + 1;
                let ai = nfs_assets::AiOpponent::new(
                    slot,
                    profile.name.clone(),
                    "Porsche 911 Carrera",
                    profile,
                    slot,
                    course,
                );
                session.add_participant(slot, ai.name.clone(), false, "Porsche 911 Carrera");
                ai_opponents.push(ai);
            }
            race_session = Some(session);
        }

        let effects = crate::effects::Effects::new(&device, format);
        let sun_flare = crate::sun::SunFlareGpu::new(&device, format, effects.texture_layout());
        let mut smash_definitions = vec![None; scene.track_objects.len()];
        for s in &scene.smashables {
            smash_definitions[s.object_index] = Some(s.definition.clone());
        }
        let track_world = (!scene.track_objects.is_empty()).then(|| {
            let world = nfs_assets::physics::original_track_pass::TrackObjectWorld::with_definitions(
                scene.track_objects.clone(),
                smash_definitions,
            );
            // The loader inserts the specials into the scene tree only with
            // `experimental-original-port`; otherwise the world keeps its grid (A171).
            match scene.road_surface.as_ref().and_then(|s| s.track_object_query()) {
                Some(tree) => world.with_scene_tree(tree),
                None => world,
            }
        });
        Ok(Self {
            track_world,
            smash_events: Vec::new(),
            crate_smash: crate::crate_smash::CrateSmash::new(scene.smashables.len()),
            smashables: scene.smashables.clone(),
            smash_props: scene.prop_articles.clone(),
            smash_clock: 0.0,
            smack_world: nfs_assets::physics::original_smackable::SmackWorld::new(
                &scene
                    .smack_props
                    .iter()
                    .map(|p| p.record.clone())
                    .collect::<Vec<_>>(),
            ),
            smack_props: scene.smack_props.clone(),
            animated_scenery: scene.animated_articles.clone(),
            smack_owners: Default::default(),
            device,
            queue,
            camera,
            width,
            height,
            camera_buffer,
            camera_group,
            pipelines,
            meshes,
            static_mesh_count,
            materials,
            paint_color: 0,
            depth,
            prop_draws,
            sky,
            topology: topology_renderer,
            show_topology: false,
            show_collision_boxes: false,
            car_reflection: true,
            box_overlay: box_overlay_init,
            road_surface: scene.road_surface.clone(),
            road_edges,
            car,
            sim_car,
            sim_telemetry: None,
            player_camera: nfs_assets::camera::PlayerCamera::new(
                nfs_assets::camera::DriverCamera::DEFAULT,
                START_CYCLE_INDEX,
            ),
            free_camera: false,
            preview_damage_zones: None,
            debug_look: None,
            side_view_deg: 0.0,
            vehicle_contact_count: 0,
            sim_mode: true,
            collision_model: Default::default(),
            vehicle_model: Default::default(),
            original_vehicle: None,
            drawn_states: None,
            proto_view: None,
            proto_prev_car: None,
            drawn_ai: Vec::new(),
            original_sim: None,
            original_parts: None,
            original_race_start: None,
            original_fe_tuning: None,
            original_ai_track: scene.ai_track.clone(),
            original_ais: None,
            original_ai: None,
            collision_clock: Default::default(),
            pair_globals: Default::default(),
            car_setup: Default::default(),
            pending_shift: (0, 0),
            body_support_owner: Default::default(),
            car_collision_box: None,
            car_body_points: Vec::new(),
            race_session,
            track_course,
            course_tracker,
            ai_opponents,
            ai_performance: None,
            ai_speed_limit: None,
            race_options: RaceOptions::default(),
            start_trigger: scene.start_trigger,
            intro_cameras: scene
                .intro_cameras
                .iter()
                .cloned()
                .map(std::sync::Arc::new)
                .collect(),
            finish_trigger: scene.finish_trigger,
            race_table: None,
            input_record: Vec::new(),
            replay_words: None,
            linear_track: None,
            barrier_config: nfs_assets::BarrierCollisionConfig::default(),
            is_wrong_way: false,
            wrong_way_node: 0,
            color_format: format,
            mirror_rect: None,
            mirror_target: None,
            mirror_blit: None,
            mirror_pass: false,
            paused: false,
            reset_watch: Default::default(),
            reset_request: false,
            reset_clock: 0.0,
            car_resets: 0,
            car_render,
            fe_room: None,
            fe_room_car: false,
            fe_room_paint: None,
            car_interior: None,
            fe_compare: false,
            fe_car_anim: crate::fe_room::CarAnim::CLOSED,
            fe_anim_ms: 0.0,
            fe_compare2: None,
            fe_compare_paint2: None,
            fe_room_hidden: false,
            trigger_half_extents: None,
            scenario_props,
            prop_hit: vec![false; scene.prop_instances.len()],
            scenario_start: scene.scenario_start,
            scenario_name: scene.scenario_name.clone(),
            scenario_gates: scene.scenario_gates.clone(),
            mission_progress: None,
            mission_timed_out: false,
            is_mission_mode: false,
            mission_time_limit: 0.0,
            mission_elapsed_time: 0.0,
            stunt_detector: None,
            effects,
            env,
            env_layers: env_layer_names(&scene.env_textures),
            env_sections: scene.env_sections.clone(),
            env_map_on: true,
            env_boost: 1.0,
            env_max_alpha: scene
                .env_textures
                .iter()
                .filter(|t| t.width == ENV_SIZE && t.height == ENV_SIZE && t.rgba.len() == (ENV_SIZE * ENV_SIZE * 4) as usize)
                .map(|t| t.rgba.iter().skip(3).step_by(4).copied().max().unwrap_or(0))
                .collect(),
            env_debug: std::cell::RefCell::new(String::new()),
            env_car: std::cell::Cell::new(None),
            car_light_inputs: std::cell::Cell::new(None),
            sun_flare,
            sun_position: scene.sun_position.map(Vec3::from),
            sun_shown: scene.sun_shown,
            flare: None,
            sky_fsh: (scene.sky_fsh_names.clone(), scene.sky_fsh_textures.clone()),
            car_glares: Vec::new(),
            cockpit_gauges: Default::default(),
            player_lights: Default::default(),
            ai_lights: Vec::new(),
            light_switch: false,
            light_clock_s: 0.0,
            light_now_ms: 0,
            headlight_extent: 0.0,
            car_lighting: CarLighting::from_track(scene),
            spark_emitter: None,
            particle_emitters: scene.particle_emitters.clone(),
            particle_manager: Default::default(),
            sky_weather: scene.sky_weather.clone(),
            weather: Default::default(),
            weather_node: 0,
            precipitation: Vec::new(),
            precipitation_filled: false,
            screen_drops: None,
            weather_clock: Default::default(),
            game_random: {
                // Render init 0x468fb0 → 0x44f240 (recorded): the generator is re-seeded with its
                // own next draw before the sky and weather systems draw from it. The state it
                // enters with is the data-section one (A280: the original's is clock-seeded).
                let mut g = nfs_assets::precipitation::GameRandom::default();
                g.render_init();
                g
            },
            particle_clock: Default::default(),
            particle_defs: Vec::new(),
            car_particles: None,
            skid_feed: None,
            car_particle_clock: 0.0,
            camera_layout,
            specular_sampler,
            pipeline_factory,
            spark_contacts: Vec::new(),
            spark_clock: 0.0,
            spark_bursts: 0,
            max_barrier_impact: 0.0,
            shade_grid: CarLighting::from_track(scene)
                .and_then(|_| crate::shade_sample::ShadeGrid::from_scene(scene)),
        })
    }
    pub fn resize(&mut self, width: u32, height: u32) {
        self.width = width;
        self.height = height;
        if width > 0 && height > 0 {
            self.depth = depth_view(&self.device, width, height);
        }
    }
    /// Bakes the car's colour words into the `CarInt` pages when they changed (0x444130 with
    /// decal package 1, `nfs_assets::car_tint`): body = the room or race paint (white without
    /// one), interior = `car_interior`. Words 1 and 2 are not used by package 1.
    fn update_interior_tint(&mut self) {
        let Some(interior) = self.car_interior else {
            return;
        };
        let body = if self.fe_room.is_some() { self.fe_room_paint } else { self.race_options.player_paint };
        let Some(car_render) = self.car_render.as_mut() else {
            return;
        };
        let Some(tint) = car_render.interior_tint.as_mut() else {
            return;
        };
        let byte = |c: [f32; 4]| [0, 1, 2].map(|i| (c[i].clamp(0.0, 1.0) * 255.0).round() as u8);
        let body = body.map_or([255; 3], byte);
        let colours = [body, body, body, byte(interior)];
        if tint.baked == Some(colours) {
            return;
        }
        for page in &tint.pages {
            let rgba = nfs_assets::car_tint::tint_page(
                &page.rgba,
                &page.mask,
                &colours,
                &nfs_assets::car_tint::PACKAGE1_BANDS,
            );
            let view = upload_texture_mipmapped(&self.device, &self.queue, page.width, page.height, &rgba);
            for &m in &page.materials {
                let material = &mut car_render.materials[m];
                material.group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("car interior tint"),
                    layout: &tint.layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&tint.sampler) },
                        wgpu::BindGroupEntry { binding: 2, resource: material.color_buffer.as_entire_binding() },
                    ],
                });
            }
        }
        tint.baked = Some(colours);
    }

    /// Writes the body paint of the car meshes (the `CarExt` materials).
    fn paint_car(&self, car_render: &CarRenderState, color: [f32; 4]) {
        for material in car_render.materials.iter().filter(|m| m.paintable) {
            self.queue.write_buffer(
                &material.color_buffer,
                0,
                bytemuck::cast_slice(&[
                    color[0],
                    color[1],
                    color[2],
                    color[3],
                    alpha_mode_code(material.alpha_mode),
                    material.alpha_cutoff,
                    1.0,
                    material.tail,
                ]),
            );
        }
    }

    fn draw_car_meshes(
        &self,
        target: &wgpu::TextureView,
        label: &'static str,
        car_render: &CarRenderState,
        model_matrix: Mat4,
        mesh_indices: &[usize],
    ) {
        self.draw_gpu_meshes(
            target,
            label,
            &car_render.meshes,
            &car_render.materials,
            model_matrix,
            mesh_indices,
        );
    }

    /// Lamp lid rotation of a car in turns (transform channel 0x11 x, `R3DCar_SetAnimChannels`
    /// 0x438440, recorded); drawing it (0x43c830, 0x43d800) is read from the binary, so the
    /// lids stay closed without the feature.
    fn lid_turns(&self, lights: &nfs_assets::lights::LightGroups) -> f32 {
        if cfg!(feature = "experimental-original-port") {
            lights.headlight_channel(self.light_now_ms)
        } else {
            0.0
        }
    }

    /// Body meshes of a car with the retractable headlight lid (channel 0x11) turned by
    /// `turns` about its hinge: `R3DCarLOD_DrawParts` 0x43c830 pushes the part `tr` and then
    /// `Rx(ch[0]·360°)`, so the lid turns about the `tr` origin and its local x (body x: the
    /// lamp `tr` frames of 914/928/944 are unrotated).
    fn draw_car_body(
        &self,
        target: &wgpu::TextureView,
        label: &'static str,
        car_render: &CarRenderState,
        model_matrix: Mat4,
        mesh_indices: &[usize],
        turns: f32,
        overrides: Option<&BTreeMap<usize, (Vec<GpuVertex>, GpuMesh)>>,
    ) {
        let draw = |label: &'static str, matrix: Mat4, indices: &[usize]| {
            self.draw_gpu_meshes_with(
                target,
                label,
                &car_render.meshes,
                &car_render.materials,
                matrix,
                indices,
                overrides,
            );
        };
        let lid = car_render
            .anim_parts
            .iter()
            .find(|p| p.channel == nfs_assets::HEADLIGHT_CHANNEL && turns != 0.0);
        let Some(lid) = lid else {
            draw(label, model_matrix, mesh_indices);
            return;
        };
        let (moving, fixed): (Vec<usize>, Vec<usize>) =
            mesh_indices.iter().partition(|i| lid.base.contains(i));
        draw(label, model_matrix, &fixed);
        let angle = lid.open_sign * turns * std::f32::consts::TAU;
        let hinge = Mat4::from_translation(lid.pivot)
            * Mat4::from_rotation_x(angle)
            * Mat4::from_translation(-lid.pivot);
        draw("headlight lid", model_matrix * hinge, &moving);
    }

    fn draw_gpu_meshes(
        &self,
        target: &wgpu::TextureView,
        label: &'static str,
        meshes: &[GpuMesh],
        materials: &[GpuMaterial],
        model_matrix: Mat4,
        mesh_indices: &[usize],
    ) {
        self.draw_gpu_meshes_with(target, label, meshes, materials, model_matrix, mesh_indices, None);
    }

    /// The player's car: its damaged copies (`CarDamageRender::meshes`) replace the shared meshes.
    fn draw_car_meshes_damaged(
        &self,
        target: &wgpu::TextureView,
        label: &'static str,
        car_render: &CarRenderState,
        model_matrix: Mat4,
        mesh_indices: &[usize],
    ) {
        self.draw_gpu_meshes_with(
            target,
            label,
            &car_render.meshes,
            &car_render.materials,
            model_matrix,
            mesh_indices,
            car_render.damage.as_ref().map(|d| &d.meshes),
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_gpu_meshes_with(
        &self,
        target: &wgpu::TextureView,
        label: &'static str,
        meshes: &[GpuMesh],
        materials: &[GpuMaterial],
        model_matrix: Mat4,
        mesh_indices: &[usize],
        overrides: Option<&BTreeMap<usize, (Vec<GpuVertex>, GpuMesh)>>,
    ) {
        let mesh_at = |i: usize| overrides.and_then(|o| o.get(&i)).map(|(_, m)| m).or_else(|| meshes.get(i));
        if mesh_indices.is_empty() {
            return;
        }

        let mut uniform = self.car_uniform(model_matrix);
        self.apply_env_map(&mut uniform);
        let _ = label;
        // Opaque and masked parts first, then the blended ones (glass) far to near,
        // so the interior behind a window is not drawn over the window.
        let eye = self.camera.eye();
        let blended = |i: &usize| {
            mesh_at(*i).is_some_and(|m| {
                materials.get(m.material).is_some_and(|mat| is_blended(mat.alpha_mode))
            })
        };
        let swapped = self.sky_swapped(&mesh_at, materials, model_matrix, mesh_indices, uniform.env_layers[3] > 0.5);
        let mut order: Vec<usize> = mesh_indices.iter().copied().filter(|i| !blended(i)).collect();
        // Opaque order does not matter (depth test): the swapped groups go last, so the
        // planar sky map needs at most one uniform change for them.
        order.sort_by_key(|i| swapped.contains(i));
        let mut glass: Vec<usize> = mesh_indices.iter().copied().filter(blended).collect();
        let distance = |i: &usize| {
            mesh_at(*i).map_or(0.0, |m| model_matrix.transform_point3(m.center).distance_squared(eye))
        };
        let pass = |i: &usize| {
            mesh_at(*i)
                .and_then(|m| materials.get(m.material))
                .map_or(WheelPass::Body, |m| m.wheel_pass)
        };
        // Blended body parts far to near; the wheel pages as the original's wheels pass draws
        // them (wheel parts, then the shadow quads, each in `pr` order: no sort).
        glass.sort_by(|a, b| {
            pass(a).cmp(&pass(b)).then_with(|| {
                if pass(a) == WheelPass::Body {
                    distance(b).total_cmp(&distance(a))
                } else {
                    a.cmp(b)
                }
            })
        });
        order.extend(glass);
        // Runs of meshes with the same sky-map loop (`env_axis_v.w`: 1 = the swapped operands
        // of 0x445dca, `car_light::sky_uv_path`), one uniform write and pass each.
        let mut start = 0;
        while start < order.len() {
            let flag = swapped.contains(&order[start]);
            let end = order[start..].iter().position(|i| swapped.contains(i) != flag).map_or(order.len(), |k| start + k);
            uniform.env_axis_v[3] = if flag { 1.0 } else { 0.0 };
            self.queue.write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&uniform));
            let mut encoder = self.device.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some(label),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self.depth,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    ..Default::default()
                });
                pass.set_bind_group(0, &self.camera_group, &[]);
                for &mesh_index in &order[start..end] {
                    let Some(mesh) = mesh_at(mesh_index) else {
                        continue;
                    };
                    if mesh.material >= materials.len() {
                        continue;
                    }
                    let material = &materials[mesh.material];
                    let pipeline_key = (
                        pipe_mode(material.alpha_mode),
                        material.double_sided,
                        material.depth_bias,
                    );
                    let pipeline = self
                        .pipelines
                        .get(&pipeline_key)
                        .or_else(|| self.pipelines.get(&(pipeline_key.0, false, 0)))
                        .or_else(|| self.pipelines.get(&(0, false, 0)));
                    if let Some(pipeline) = pipeline {
                        pass.set_pipeline(pipeline);
                        pass.set_bind_group(1, &material.group, &[]);
                        pass.set_vertex_buffer(0, mesh.vertex.slice(..));
                        pass.set_index_buffer(mesh.index.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..mesh.count, 0, 0..1);
                    }
                }
            }
            self.queue.submit([encoder.finish()]);
            start = end;
        }
        if order.is_empty() {
            self.queue.write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&uniform));
        }
    }

    /// The car groups whose planar sky map takes the swapped operands this frame: the method
    /// has the index channel (`mt` flags 0x10000) and the group's draw-context flag 0x100 is
    /// clear (`car_light::unclipped`): some polygon of the group faces away from the eye
    /// (methods with the plane channel, 0x449390, recorded) or, with experimental-original-port,
    /// some vertex of the part is outside the view (0x540bc0, read; the default build takes
    /// every part as inside: A274).
    fn sky_swapped<'m>(
        &self,
        mesh_at: &dyn Fn(usize) -> Option<&'m GpuMesh>,
        materials: &[GpuMaterial],
        model_matrix: Mat4,
        mesh_indices: &[usize],
        env_on: bool,
    ) -> BTreeSet<usize> {
        let mut out = BTreeSet::new();
        if !env_on {
            return out;
        }
        let eye_body = model_matrix.inverse().transform_point3(self.camera.eye());
        let eye_model = [-eye_body.x, eye_body.y, eye_body.z];
        let view_projection = Mat4::from_cols_array_2d(&self.camera.uniform(self.width, self.height).matrix) * model_matrix;
        let mut outside: BTreeMap<usize, bool> = BTreeMap::new();
        if cfg!(feature = "experimental-original-port") {
            for &i in mesh_indices {
                if let Some(g) = mesh_at(i).and_then(|m| m.sky.as_ref()) {
                    let o = outside.entry(g.article).or_insert(false);
                    if !*o {
                        *o = g.points.iter().any(|p| {
                            let c = view_projection * p.extend(1.0);
                            !(c.x.abs() <= c.w && c.y.abs() <= c.w && c.z >= 0.0 && c.z <= c.w)
                        });
                    }
                }
            }
        }
        for &i in mesh_indices {
            let Some(mesh) = mesh_at(i) else { continue };
            let (Some(g), Some(light)) = (mesh.sky.as_ref(), materials.get(mesh.material).and_then(|m| m.light)) else {
                continue;
            };
            if !light.indexed {
                continue;
            }
            let inside = !outside.get(&g.article).copied().unwrap_or(false);
            let back = light.plane_test && nfs_assets::car_light::any_back_face(&g.triangles, eye_model);
            if !nfs_assets::car_light::unclipped(inside, light.plane_test, back) {
                out.insert(i);
            }
        }
        out
    }

    /// Drawn box centre and forward (scene axes) of the original car, for telemetry.
    pub fn drawn_original_pose(&self) -> Option<(Vec3, Vec3)> {
        let d = self.drawn_states.as_ref().filter(|_| self.original_active())?;
        let m = pose_matrix(&d.car_pose());
        Some((m.w_axis.truncate(), -m.z_axis.truncate()))
    }

    /// Body matrix of the original car for drawing: the blend of its last two 64 Hz states.
    fn drawn_body_matrix(&self, car: &nfs_assets::physics::original_vehicle::OriginalCar) -> Mat4 {
        match &self.drawn_states {
            Some(d) => pose_matrix(&d.car_pose()),
            None => original_body_matrix(car),
        }
    }

    /// Car-mesh-to-world matrix of the player car body (original model or 6 DOF prototype).
    fn player_body_matrix(&self, car_render: &CarRenderState) -> Option<Mat4> {
        if let Some(v) = self.original_vehicle.as_ref().filter(|_| self.original_active()) {
            let (center, _) = self.collision_box_or_fallback();
            return Some(self.drawn_body_matrix(&v.car) * Mat4::from_translation(-center));
        }
        let sim = self.sim_car.as_ref().filter(|_| self.sim_mode)?;
        Some(sim.body.transform_matrix() * Mat4::from_translation(car_chassis_adapter_body(sim, car_render)))
    }

    /// Inputs of `R3DCar_SetAnimChannels` 0x438440 from `OriginalCar` when the original vehicle
    /// model drives, otherwise from the prototype (approximation A62).
    fn cockpit_inputs(&self) -> nfs_assets::cockpit::CockpitInputs {
        use nfs_assets::cockpit::{speed_ec4, CockpitInputs};
        if let Some(v) = self.original_vehicle.as_ref().filter(|_| self.original_active()) {
            // `[0x657424] >= 2`: the smoothed copies `+0xac8/+0xacc`.
            return CockpitInputs {
                steer: v.car.steer_smooth_ac8,
                rpm: v.car.rpm_db4,
                speed: speed_ec4(v.car.velocity_33c),
                mirror: false,
            };
        }
        let Some(sim) = self.sim_car.as_ref() else {
            return CockpitInputs::default();
        };
        // Prototype wheel angle (rad) as steer units: the original draws w+0xb4/216 turns.
        let units = |i: usize| {
            sim.suspension.wheels.get(i).map_or(0.0, |w| w.steer_angle) / std::f32::consts::TAU * 216.0
        };
        let v = sim.body.linear_velocity;
        CockpitInputs {
            steer: [units(0), units(1)],
            rpm: self.sim_telemetry.as_ref().map_or(0.0, |t| t.engine_rpm),
            speed: speed_ec4([v.x, v.y, v.z]),
            mirror: false,
        }
    }

    /// BumperCam2: the in-car parts of the player car (`R3DObject_DrawPasses` 0x444e00) in pass
    /// order, the steering wheel and needles rotated about their pivots, the hands at their frame;
    /// the driver pass is skipped while a look key is held.
    fn draw_in_car(&self, target: &wgpu::TextureView, car_render: &CarRenderState) {
        let Some(body) = self.player_body_matrix(car_render) else {
            return;
        };
        let channels =
            nfs_assets::cockpit::cockpit_channels(&self.cockpit_inputs(), &self.cockpit_gauges);
        let keys = &self.player_camera.keys;
        let looking = keys.left_5e99b4 || keys.right_5e99ac || keys.behind_5e99b0;
        for pass in nfs_assets::InCarPass::ALL {
            if pass == nfs_assets::InCarPass::Driver && looking {
                continue;
            }
            for part in car_render.in_car.iter().filter(|p| p.pass == pass) {
                part.update_frames(&self.queue, &channels);
                let indices: Vec<usize> = (0..part.meshes.len()).collect();
                self.draw_gpu_meshes(
                    target,
                    "in-car part",
                    &part.meshes,
                    &car_render.materials,
                    body * part.matrix(&channels),
                    &indices,
                );
            }
        }
    }

    /// Exterior pass of the driver (`R3DObject_DrawPasses` 0x444e00: mask 0x80 first, then the
    /// body): body, legs and arms at their animation frames, drawn before the body so the
    /// windows blend over it. `channels` = `None` for cars without cockpit inputs (AI).
    fn draw_exterior_driver(
        &self,
        target: &wgpu::TextureView,
        car_render: &CarRenderState,
        body: Mat4,
        channels: Option<&nfs_assets::cockpit::CockpitChannels>,
    ) {
        // The frame buffers are shared by every car drawing this model: only the player's
        // channels are uploaded; AI cars reuse them (approximation A285).
        let rest = nfs_assets::cockpit::CockpitChannels::default();
        let player = channels.is_some();
        let channels = channels.unwrap_or(&rest);
        for part in &car_render.driver {
            if player {
                part.update_frames(&self.queue, channels);
            }
            let indices: Vec<usize> = (0..part.meshes.len()).collect();
            self.draw_gpu_meshes(
                target,
                "driver",
                &part.meshes,
                &car_render.materials,
                body * part.matrix(channels),
                &indices,
            );
        }
    }

    /// Needle calibration (`nfs5.car` record `+0x2f0..+0x2fc`) of the player car.
    pub fn set_car_gauges(&mut self, values: [f32; 4]) {
        self.cockpit_gauges = nfs_assets::cockpit::Gauges::from_record(values);
    }

    pub fn cycle_paint_color(&mut self) {
        const COLORS: [[f32; 4]; 6] = [
            [1.0, 1.0, 1.0, 1.0],
            [0.72, 0.05, 0.04, 1.0],
            [0.03, 0.16, 0.72, 1.0],
            [0.04, 0.48, 0.16, 1.0],
            [0.82, 0.72, 0.05, 1.0],
            [0.08, 0.08, 0.09, 1.0],
        ];
        self.paint_color = (self.paint_color + 1) % COLORS.len();
        for material in &self.materials {
            if material.paintable {
                self.queue.write_buffer(
                    &material.color_buffer,
                    0,
                    bytemuck::cast_slice(&[
                        COLORS[self.paint_color][0],
                        COLORS[self.paint_color][1],
                        COLORS[self.paint_color][2],
                        COLORS[self.paint_color][3],
                        alpha_mode_code(material.alpha_mode),
                        material.alpha_cutoff,
                        1.0,
                        0.0,
                    ]),
                );
            }
        }
    }
    /// The frame: the main view, then the rear-view mirror when the HUD shows one.
    pub fn render(&mut self, target: &wgpu::TextureView) {
        self.update_car_damage();
        self.update_interior_tint();
        self.render_view(target);
        self.render_mirror(target);
    }

    /// The player car's model follows its damage zones (`car+0x4e4`, original vehicle model
    /// only). It is the viewed car, so 0x4382e0 caps it with the viewed-car table whenever the
    /// camera id is not 0 or below 2, i.e. always: zones 3, 7 and 8 never show on it.
    fn update_car_damage(&mut self) {
        let id = self.player_camera.id();
        let mut view = nfs_assets::car_damage::DamageView { viewed: true, camera_id: id, in_car: id < 2 };
        let zones = match self.original_vehicle.as_ref().filter(|_| self.original_active()) {
            Some(v) => v.car.damage_4e4,
            // Front-end preview car (garage, paint shop, used-car damage): the record's zone
            // words through 0x4d1a00; it is not a race car, so the full cap table (the used-car
            // screen shows roof and side dents). Read from code: behind the feature.
            None => match self.preview_damage_zones.filter(|_| cfg!(feature = "experimental-original-port")) {
                Some(z) => {
                    view = nfs_assets::car_damage::DamageView::default();
                    z
                }
                None => [0.0; 10],
            },
        };
        let Some(car_render) = self.car_render.as_mut() else {
            return;
        };
        if let Some(damage) = car_render.damage.as_mut() {
            damage.update(&self.queue, &zones, view);
        }
        for part in &mut car_render.in_car {
            part.update_damage(&self.queue, &zones, view);
        }
        // AI cars: not the viewed car, so the full cap table (their sides and roof show).
        if !cfg!(feature = "experimental-original-port") {
            return;
        }
        car_render.ai_damage.resize_with(self.ai_opponents.len(), || None);
        for (slot, ai) in car_render.ai_damage.iter_mut().zip(&self.ai_opponents) {
            if slot.is_none() && ai.damage_4e4.iter().any(|&z| z > 0.0) {
                *slot = car_render.damage.as_ref().map(|d| d.fresh_copy(&self.device));
            }
            if let Some(d) = slot {
                let mut zones = [0.0; 10];
                zones[..9].copy_from_slice(&ai.damage_4e4);
                d.update(&self.queue, &zones, nfs_assets::car_damage::DamageView::default());
            }
        }
    }

    /// Zones of the front-end preview car (`OwnedCar::preview_damage_zones`); `None` clears.
    pub fn set_preview_damage_zones(&mut self, zones: Option<[f32; 10]>) {
        self.preview_damage_zones = zones;
    }

    /// Debug: write the player car's damage zones (as `Car_ApplyImpact` would).
    pub fn debug_set_damage_zones(&mut self, zones: &[f32]) -> bool {
        match self.original_vehicle.as_mut() {
            Some(v) if zones.len() == 10 => {
                v.car.damage_4e4.copy_from_slice(zones);
                true
            }
            _ => false,
        }
    }

    /// Debug: write AI car `index`'s damage zones (its collision view, A6).
    pub fn debug_set_ai_damage_zones(&mut self, index: usize, zones: &[f32]) -> bool {
        match self.ai_opponents.get_mut(index) {
            Some(ai) if zones.len() == 9 => {
                ai.damage_4e4.copy_from_slice(zones);
                true
            }
            _ => false,
        }
    }

    /// Rear-view mirror box in frame pixels (`None`: no mirror).
    /// Read from the decompile, not recorded: only with `experimental-original-port`.
    pub fn set_rear_view(&mut self, rect: Option<[u32; 4]>) {
        self.mirror_rect = rect
            .filter(|r| r[2] > 0 && r[3] > 0)
            .filter(|_| cfg!(feature = "experimental-original-port"));
    }

    /// `HRearview` (S10): the scene from `PlayerCamera::mirror_view` (`0x468ca0` ->
    /// `Camera_BuildView` mode 1) into an offscreen target of the box size, then copied into the
    /// frame flipped left-right (the mirror view culls opposite to the main view, `0x468ba0` vs
    /// `0x468ca0`). Only in drive mode on a track, not in front-end rooms. The original's view
    /// distance (`+0x124` = max(50, view distance / 3)) is not applied (A92).
    fn render_mirror(&mut self, target: &wgpu::TextureView) {
        let Some(rect) = self.mirror_rect else {
            return;
        };
        if self.fe_room.is_some() || self.camera.mode != CameraMode::Drive || self.width == 0 || self.height == 0 {
            return;
        }
        let Some(car) = self.camera_car() else {
            return;
        };
        // The drawn (interpolated) car, as the main view and the blended AI cars see it, not
        // the last 64 Hz step.
        let mut car = car;
        if let Some(d) = self.drawn_states.as_ref().filter(|_| self.original_active()) {
            let pose = d.car_pose();
            car.pos_330 = pose.position;
            car.axes_364 = pose.axes;
        }
        let view = self.player_camera.mirror_view(&car);
        let (w, h) = (rect[2], rect[3]);
        if self.mirror_blit.is_none() {
            self.mirror_blit = Some(crate::mirror::MirrorBlit::new(&self.device, self.color_format));
        }
        if self.mirror_target.as_ref().is_none_or(|t| t.width != w || t.height != h) {
            let blit = self.mirror_blit.as_ref().expect("blit");
            self.mirror_target = Some(blit.target(&self.device, self.color_format, w, h));
        }
        let mut mirror = self.mirror_target.take().expect("mirror target");
        // Swap in the mirror camera, size and depth buffer, draw, restore.
        let saved_camera = self.camera.clone();
        let (saved_w, saved_h) = (self.width, self.height);
        apply_original_view(&mut self.camera, &view);
        // The original projection: x by tan(fov / 2), y by tan(fov / 2) / aspect of the box.
        self.camera.drive_hfov = None;
        self.camera.drive_fov = vertical_fov(view.fov_deg, w as f32 / h as f32).to_degrees();
        self.width = w;
        self.height = h;
        std::mem::swap(&mut self.depth, &mut mirror.depth);
        self.mirror_pass = true;
        self.render_view(&mirror.color);
        self.mirror_pass = false;
        std::mem::swap(&mut self.depth, &mut mirror.depth);
        self.width = saved_w;
        self.height = saved_h;
        self.camera = saved_camera;
        self.queue.write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&self.scene_uniform()));
        if let Some(blit) = &self.mirror_blit {
            blit.draw(&self.device, &self.queue, target, &mirror, rect, (self.width, self.height));
        }
        self.mirror_target = Some(mirror);
    }

    fn render_view(&mut self, target: &wgpu::TextureView) {
        if self.width == 0 || self.height == 0 {
            return;
        }
        // `LayerUVAnimate` mode 0 (waterfalls, rivers, sea): V offset from the clock [VA 0x448cc0].
        let seconds = animation_seconds();
        for material in &self.materials {
            if let Some(speed) = material.uv_scroll {
                let v = nfs_assets::uv_scroll_offset(speed, seconds);
                self.queue.write_buffer(&material.color_buffer, 32, bytemuck::cast_slice(&[0.0f32, v, 0.0, 0.0]));
            }
        }
        // Front-end room: fixed original camera, the room model turns [VA 0x4e9ff0].
        let mut static_model = Mat4::IDENTITY;
        if let Some(room) = &self.fe_room {
            self.camera.mode = CameraMode::Drive;
            self.camera.drive_pos = room.eye();
            self.camera.drive_target = room.target();
            self.camera.drive_up = Vec3::Y;
            self.camera.drive_hfov = Some(if cfg!(feature = "experimental-original-port") && self.fe_compare {
                crate::fe_room::COMPARE_HFOV_DEG
            } else {
                room.room.horizontal_fov_deg
            });
            self.camera.drive_near = 0.1;
            static_model = room.room_matrix();
        }
        // Update camera uniform with the static model matrix (identity outside rooms)
        let mut static_uniform = self.scene_uniform();
        static_uniform.model = static_model.to_cols_array_2d();
        self.queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&static_uniform));

        // Update sky camera if present
        if let (Some(sky), false) = (&mut self.sky, self.mirror_pass) {
            let eye = nfs_assets::physics::original_adapter::to_original(self.camera.eye());
            sky.anim.frame(animation_seconds(), eye, self.weather.region_b, &mut self.game_random);
        }
        if let Some(sky) = &self.sky {
            let sky_vp = self.camera.sky_view_projection(self.width, self.height);
            let mut sky_uniform = sky.uniform;
            sky_uniform.view_projection = sky_vp.to_cols_array_2d();
            sky.anim.fill(&mut sky_uniform);
            let f = (self.camera.target() - self.camera.eye()).normalize_or(Vec3::NEG_Z);
            sky_uniform.forward = [f.x, f.y, f.z, 0.0];
            let aspect = self.width as f32 / self.height.max(1) as f32;
            let vfov = self.camera.fov_near(aspect).0;
            let hfov = (2.0 * ((vfov * 0.5).tan() * aspect).atan()).to_degrees();
            (sky_uniform.cull, sky_uniform.cull2) = sky_cull(f, hfov, sky.basic);
            let w = &self.weather;
            sky_uniform.blend = [w.region_b, 0.0, 0.0, 0.0];
            // Sky fog and the clear colour are not recorded (A281, A317): feature only.
            let original_sky = cfg!(feature = "experimental-original-port");
            if original_sky && w.sky_fog_density > 0.0 {
                let [r, g, b] = argb_unit(w.sky_fog_color);
                sky_uniform.fog = [r, g, b, w.sky_fog_density];
            }
            if let (true, Some(sw), Some(t)) = (original_sky, &self.sky_weather, &self.original_ai_track) {
                // 0x459950: the record of the sky detail level (highest present); 0x459a70.
                let rec = sw.clear_record(3);
                let rgb = if rec.use_fog_color {
                    argb_unit(sw.sky_fog_color_forced(self.weather_node, t.nodes.nodes.len() as i32))
                } else {
                    let b = w.region_b;
                    [0, 1, 2].map(|k| ((1.0 - b) * rec.color_a[k] + b * rec.color_b[k]).round() / 255.0)
                };
                sky_uniform.clear = [rgb[0], rgb[1], rgb[2], 1.0];
            }
            self.queue
                .write_buffer(&sky.camera_buffer, 0, bytemuck::bytes_of(&sky_uniform));
        }

        let sun_shown = !self.mirror_pass && self.prepare_sun();
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(if cfg!(feature = "experimental-original-port") && self.fe_compare {
                            wgpu::Color::TRANSPARENT
                        } else {
                            wgpu::Color {
                                r: 0.022,
                                g: 0.030,
                                b: 0.044,
                                a: 1.0,
                            }
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });

            // 1. Draw sky dome first (depth at far plane, always behind geometry)
            if let Some(sky) = &self.sky {
                pass.set_pipeline(&sky.pipeline);
                pass.set_bind_group(0, &sky.camera_group, &[]);
                pass.set_bind_group(1, &sky.texture_group, &[]);
                pass.set_vertex_buffer(0, sky.vertex_buffer.slice(..));
                pass.set_index_buffer(sky.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
                pass.draw_indexed(0..sky.index_count, 0, 0..1);
            }
            // 1b. The sun sprite belongs to the sky pass (`SkyManager_Draw` 0x45d4f0
            // calls `Sun_Draw` 0x460290 between the sky layers).
            if sun_shown {
                self.sun_flare.draw_sun(&mut pass, &self.effects);
            }

            // 2. Draw static geometry (identity model matrix)
            pass.set_bind_group(0, &self.camera_group, &[]);
            let mut order: Vec<usize> = if self.fe_room_hidden {
                Vec::new()
            } else {
                (0..self.static_mesh_count).collect()
            };
            let eye = self.camera.eye();
            order.sort_by(|&a, &b| {
                let a = &self.meshes[a];
                let b = &self.meshes[b];
                let ta = is_blended(self.materials[a.material].alpha_mode);
                let tb = is_blended(self.materials[b.material].alpha_mode);
                ta.cmp(&tb).then_with(|| {
                    if ta {
                        b.center
                            .distance_squared(eye)
                            .total_cmp(&a.center.distance_squared(eye))
                    } else {
                        std::cmp::Ordering::Equal
                    }
                })
            });
            for index in order {
                let mesh = &self.meshes[index];
                let material = &self.materials[mesh.material];
                pass.set_pipeline(
                    &self.pipelines[&(
                        pipe_mode(material.alpha_mode),
                        material.double_sided,
                        material.depth_bias,
                    )],
                );
                pass.set_bind_group(1, &material.group, &[]);
                pass.set_vertex_buffer(0, mesh.vertex.slice(..));
                pass.set_index_buffer(mesh.index.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..mesh.count, 0, 0..1);
            }
        }
        self.queue.submit([encoder.finish()]);

        // 3. Draw prop instances (one encoder per instance to update model matrix)
        let crate_draws: Vec<PropDraw> = self
            .crate_smash
            .draws(self.smash_clock, &self.smashables, &self.smash_props)
            .into_iter()
            .map(|d| PropDraw {
                model: d.model,
                mesh_range: d.mesh_range,
            })
            .chain(self.smack_draws())
            .chain(self.scenery_draws())
            .collect();
        if !self.prop_draws.is_empty() || !crate_draws.is_empty() {
            for prop_draw in self.prop_draws.iter().chain(crate_draws.iter()) {
                let mut uniform = self.scene_uniform();
                uniform.model = prop_draw.model.to_cols_array_2d();
                self.queue
                    .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&uniform));
                let mut encoder = self.device.create_command_encoder(&Default::default());
                {
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("prop"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: target,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Load,
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                            view: &self.depth,
                            depth_ops: Some(wgpu::Operations {
                                load: wgpu::LoadOp::Load,
                                store: wgpu::StoreOp::Store,
                            }),
                            stencil_ops: None,
                        }),
                        ..Default::default()
                    });
                    pass.set_bind_group(0, &self.camera_group, &[]);
                    for mesh_idx in prop_draw.mesh_range.clone() {
                        if mesh_idx >= self.meshes.len() {
                            continue;
                        }
                        let mesh = &self.meshes[mesh_idx];
                        let material = &self.materials[mesh.material];
                        pass.set_pipeline(
                            &self.pipelines[&(
                                pipe_mode(material.alpha_mode),
                                material.double_sided,
                                material.depth_bias,
                            )],
                        );
                        pass.set_bind_group(1, &material.group, &[]);
                        pass.set_vertex_buffer(0, mesh.vertex.slice(..));
                        pass.set_index_buffer(mesh.index.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..mesh.count, 0, 0..1);
                    }
                }
                self.queue.submit([encoder.finish()]);
            }
            // Restore identity model for next frame
            self.queue.write_buffer(
                &self.camera_buffer,
                0,
                bytemuck::bytes_of(&self.scene_uniform()),
            );
        }

        // 3.4. Car in the front-end room: same position and yaw as the room.
        if let (Some(room), Some(car_render), true) = (
            &self.fe_room,
            &self.car_render,
            self.fe_room_car && !self.fe_room_hidden,
        ) {
            if let Some(paint) = self.fe_room_paint {
                self.paint_car(car_render, paint);
            }
            // The new FE part composition includes inferred hinges (A232).
            // Keep the previous complete static car until that composition is opted into.
            if !cfg!(feature = "experimental-original-port") {
                let all_meshes = car_render.visible();
                self.draw_car_meshes(
                    target,
                    "front-end room car",
                    car_render,
                    room.car_matrix({
                        let (center, half) = self.collision_box_or_fallback();
                        fe_room_car_lift(center, half)
                    }),
                    &all_meshes,
                );
            } else {
                let moving: BTreeSet<usize> = car_render
                    .anim_parts
                    .iter()
                    .flat_map(|p| p.base.iter().copied())
                    .collect();
                let roof_open = self.fe_car_anim.roof.value(self.fe_anim_ms);
                let fixed: Vec<usize> = (0..car_render.meshes.len())
                    .filter(|i| {
                        !moving.contains(i)
                            && !car_render.hidden.contains(i)
                            && !(car_render.roof_up.contains(i) && roof_open > 0.0)
                    })
                    .collect();
                let car_matrix = room.car_matrix({
                    let (center, half) = self.collision_box_or_fallback();
                    fe_room_car_lift(center, half)
                });
                self.draw_car_meshes_damaged(target, "front-end room car", car_render, car_matrix, &fixed);
                for part in &car_render.anim_parts {
                    let open = self
                        .fe_car_anim
                        .tween(part.channel)
                        .map_or(0.0, |t| t.value(self.fe_anim_ms));
                    if let (1, Some(morph)) = (part.channel, &part.morph) {
                        // Cabrio top: the frame channel runs 0..max over the opening; the shape blends
                        // frames floor and floor + 1 by the fraction.
                        let max = (morph.frames.len() - 1) as f32;
                        let pos = open.clamp(0.0, 1.0) * max;
                        if pos <= 0.0 {
                            // Closed: the rest mesh is in `fixed`; without one frame 0 is drawn.
                            if car_render.roof_up.is_empty() {
                                self.draw_car_meshes_damaged(target, "room car top", car_render, car_matrix, &part.base);
                            }
                        } else if pos >= max && !car_render.roof_down.is_empty() {
                            let all: Vec<usize> = (0..car_render.roof_down.len()).collect();
                            self.draw_gpu_meshes(
                                target,
                                "room car top down",
                                &car_render.roof_down,
                                &car_render.materials,
                                car_matrix,
                                &all,
                            );
                        } else {
                            let f0 = (pos.floor() as usize).min(morph.frames.len() - 1);
                            let f1 = (f0 + 1).min(morph.frames.len() - 1);
                            let t = pos - f0 as f32;
                            for (mi, dynamic) in morph.dynamic.iter().enumerate() {
                                let (a, b) = (&morph.frames[f0][mi], &morph.frames[f1][mi]);
                                let blended: Vec<GpuVertex> = a
                                    .iter()
                                    .zip(b)
                                    .map(|(p, q)| GpuVertex {
                                        position: Vec3::from(p.position)
                                            .lerp(Vec3::from(q.position), t)
                                            .to_array(),
                                        normal: Vec3::from(p.normal)
                                            .lerp(Vec3::from(q.normal), t)
                                            .to_array(),
                                        uv: p.uv,
                                        color: p.color,
                                        sky: Vec3::from(p.sky).lerp(Vec3::from(q.sky), t).to_array(),
                                    })
                                    .collect();
                                self.queue.write_buffer(&dynamic.vertex, 0, bytemuck::cast_slice(&blended));
                            }
                            let all: Vec<usize> = (0..morph.dynamic.len()).collect();
                            self.draw_gpu_meshes(
                                target,
                                "room car top blend",
                                &morph.dynamic,
                                &car_render.materials,
                                car_matrix,
                                &all,
                            );
                        }
                    } else {
                        // Hood / trunk lid (about the body x axis) and doors (about y) through the hinge.
                        let angle = part.open_sign * part.extent * open * std::f32::consts::TAU;
                        let turn = if part.axis == 1 {
                            Mat4::from_rotation_y(angle)
                        } else {
                            Mat4::from_rotation_x(angle)
                        };
                        let hinge = Mat4::from_translation(part.pivot) * turn * Mat4::from_translation(-part.pivot);
                        self.draw_car_meshes_damaged(target, "room car lid", car_render, car_matrix * hinge, &part.base);
                    }
                }
            }
        }
        // 3.4b. Car compare screen: two cars at the fixed compare spots, no room.
        if let (Some(room), Some(car1), Some(car2), true) = (
            &self.fe_room,
            &self.car_render,
            &self.fe_compare2,
            cfg!(feature = "experimental-original-port") && self.fe_compare,
        ) {
            let lift = |b: Option<(Vec3, [f32; 3])>| {
                let (center, half) = b.unwrap_or((Vec3::ZERO, FALLBACK_HALF_EXTENTS));
                fe_room_car_lift(center, half)
            };
            let spots = [
                (crate::fe_room::COMPARE_SPOT_1, car1, self.car_collision_box, self.fe_room_paint),
                (
                    crate::fe_room::COMPARE_SPOT_2,
                    &car2.render,
                    car2.collision_box,
                    self.fe_compare_paint2,
                ),
            ];
            for (spot, render, collision_box, paint) in spots {
                if let Some(paint) = paint {
                    self.paint_car(render, paint);
                }
                let all_meshes: Vec<usize> = render.visible();
                self.draw_car_meshes(
                    target,
                    "compare car",
                    render,
                    room.compare_car_matrix(spot, lift(collision_box)),
                    &all_meshes,
                );
            }
        }

        // 3.5. Draw car on track (if present)
        // The mirror view looks out from the player car: its own body is not drawn there.
        if let (Some(car), Some(car_render), None) = (
            self.car.as_ref(),
            &self.car_render,
            &self.fe_room,
        ) {
            if let Some(paint) = self.race_options.player_paint {
                self.paint_car(car_render, paint);
            }
            // The bumper view looks out from inside the body: like the
            // original BumperCam, the player's own car isn't drawn.
            let bumper_view = self.camera.mode == CameraMode::Drive
                && if self.sim_mode {
                    !self.free_camera && self.player_camera.is_in_car()
                } else {
                    car.view_mode == crate::arcade::DriveViewMode::Bumper
                };
            // The player car's sky-map light state (0x43a560) for all its meshes.
            let player_origin = match self.original_vehicle.as_ref().filter(|_| self.original_active()) {
                Some(v) => self.drawn_body_matrix(&v.car).w_axis.truncate(),
                None => match (&self.sim_car, self.sim_mode) {
                    (Some(sim), true) => sim.body.transform_matrix().w_axis.truncate(),
                    _ => car.model_matrix().w_axis.truncate(),
                },
            };
            self.begin_car_env(None, player_origin);
            if self.mirror_pass {
                // Mirror view: the player's own car is skipped, the opponents below are drawn.
            } else if bumper_view && self.sim_mode {
                // BumperCam: the viewed car isn't drawn (`R3DCar_SelectLOD` 0x439f90 returns 0);
                // BumperCam2: its in-car passes (0x444e00).
                if self.player_camera.id() == 1 {
                    self.draw_in_car(target, car_render);
                }
            } else if let Some(v) = self
                .original_vehicle
                .as_ref()
                .filter(|_| self.original_active())
            {
                let (center, _) = self.collision_box_or_fallback();
                let body_matrix = self.drawn_body_matrix(&v.car) * Mat4::from_translation(-center);
                let channels = nfs_assets::cockpit::cockpit_channels(
                    &self.cockpit_inputs(),
                    &self.cockpit_gauges,
                );
                self.draw_exterior_driver(target, car_render, body_matrix, Some(&channels));
                self.draw_car_body(
                    target,
                    "original car chassis",
                    car_render,
                    body_matrix,
                    &car_render.chassis_mesh_indices,
                    self.lid_turns(&self.player_lights),
                    car_render.damage.as_ref().map(|d| &d.meshes),
                );
                for wheel in &car_render.wheels {
                    let matrix = body_matrix * original_wheel_matrix(v, wheel, center);
                    self.draw_car_meshes(
                        target,
                        "original car wheel",
                        car_render,
                        matrix,
                        &wheel.mesh_indices,
                    );
                }
                self.draw_car_meshes(target, "original car wheel shadows", car_render, body_matrix, &car_render.wheel_shadow_mesh_indices);
            } else if let (Some(sim), true) = (&self.sim_car, self.sim_mode) {
                let body_matrix = sim.body.transform_matrix()
                    * Mat4::from_translation(car_chassis_adapter_body(sim, car_render));
                let channels = nfs_assets::cockpit::cockpit_channels(
                    &self.cockpit_inputs(),
                    &self.cockpit_gauges,
                );
                self.draw_exterior_driver(target, car_render, body_matrix, Some(&channels));
                self.draw_car_body(
                    target,
                    "sim car chassis",
                    car_render,
                    body_matrix,
                    &car_render.chassis_mesh_indices,
                    self.lid_turns(&self.player_lights),
                    car_render.damage.as_ref().map(|d| &d.meshes),
                );
                for wheel in &car_render.wheels {
                    let Some(wheel_matrix) = prototype_wheel_world_matrix(
                        sim,
                        wheel.wheel_index,
                        wheel.source_center,
                        car_chassis_adapter_body(sim, car_render),
                    ) else {
                        continue;
                    };
                    self.draw_car_meshes(
                        target,
                        "sim car wheel",
                        car_render,
                        wheel_matrix * Mat4::from_translation(-wheel.source_center),
                        &wheel.mesh_indices,
                    );
                }
                self.draw_car_meshes(target, "sim car wheel shadows", car_render, body_matrix, &car_render.wheel_shadow_mesh_indices);
            } else {
                let all_meshes: Vec<usize> = car_render.visible();
                self.draw_car_body(
                    target,
                    "arcade car",
                    car_render,
                    car.model_matrix(),
                    &all_meshes,
                    self.lid_turns(&self.player_lights),
                    car_render.damage.as_ref().map(|d| &d.meshes),
                );
            }

            self.end_car_env();
            // Draw AI opponent vehicles on track with the same visible model.
            for (slot, ai) in self.ai_opponents.iter().enumerate() {
                self.begin_car_env(Some(slot), Vec3::from(ai.position));
                // Each opponent's own paint; the player's goes back after the loop.
                if let Some(paint) = self.race_options.opponent_paints.get(slot) {
                    self.paint_car(car_render, *paint);
                }
                // Approximation: AI cars are kinematic; tilt follows the road
                // surface, not the original vehicle model.
                let model_matrix = Mat4::from_translation(Vec3::from(ai.position))
                    * Mat4::from_mat3(ai.body_rotation());
                self.draw_exterior_driver(target, car_render, model_matrix, None);
                let turns = self.ai_lights.get(slot).map_or(0.0, |l| self.lid_turns(l));
                self.draw_car_body(
                    target,
                    "ai car",
                    car_render,
                    model_matrix,
                    &car_render.chassis_mesh_indices,
                    turns,
                    car_render.ai_damage.get(slot).and_then(|d| d.as_ref()).map(|d| &d.meshes),
                );
                for wheel in &car_render.wheels {
                    let steer = if wheel.wheel_index < 2 {
                        ai.current_controls.steer * 30.0_f32.to_radians()
                    } else {
                        0.0
                    };
                    let angle =
                        (ai.wheel_distance / wheel.radius).rem_euclid(std::f32::consts::TAU);
                    let matrix = model_matrix
                        * Mat4::from_translation(wheel.source_center)
                        * Mat4::from_rotation_y(steer)
                        * Mat4::from_rotation_x(-angle)
                        * Mat4::from_translation(-wheel.source_center);
                    self.draw_car_meshes(
                        target,
                        "ai wheel",
                        car_render,
                        matrix,
                        &wheel.mesh_indices,
                    );
                }
                self.draw_car_meshes(target, "ai wheel shadows", car_render, model_matrix, &car_render.wheel_shadow_mesh_indices);
                self.end_car_env();
            }

            if let Some(paint) = self.race_options.player_paint {
                self.paint_car(car_render, paint);
            }

            // Restore identity model for remaining passes
            self.queue.write_buffer(
                &self.camera_buffer,
                0,
                bytemuck::bytes_of(&self.scene_uniform()),
            );
        }

        // 3.6 Car shadows and light glares.
        self.draw_car_effects(target);

        // 3.7 Lens flare over the frame (`Flare_Draw` 0x460460 after the scene).
        if sun_shown {
            self.sun_flare
                .draw_flare(&self.device, &self.queue, target, &self.depth, &self.effects);
        }

        // 3b. Collision box wireframes (debug)
        self.draw_collision_boxes(target);

        // 4. Draw topology lines (if enabled and present)
        if let Some(top) = self
            .topology
            .as_ref()
            .filter(|t| self.show_topology && t.vertex_count > 0)
        {
            let mut encoder = self.device.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("topology lines"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self.depth,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    ..Default::default()
                });
                pass.set_pipeline(&top.pipeline);
                pass.set_bind_group(0, &self.camera_group, &[]);
                pass.set_vertex_buffer(0, top.vertex_buffer.slice(..));
                pass.draw(0..top.vertex_count, 0..1);
            }
            self.queue.submit([encoder.finish()]);
        }
    }

    /// Sun and flare sprites of this frame (`Sun_Draw` 0x460290, `Flare_Draw`
    /// 0x460460); false when there is no sun on screen. Needs the track's sky (sun
    /// point) and the car scene's `flare.dat` and `common.fsh`.
    fn prepare_sun(&mut self) -> bool {
        // A270: the recovered sprite geometry does not yet prove GPU blending.
        if !cfg!(feature = "experimental-original-port") {
            return false;
        }
        let (Some(sun), Some(flare)) = (self.sun_position, &self.flare) else {
            return false;
        };
        if self.sky.is_none() || self.fe_room.is_some() || !self.sun_shown {
            return false;
        }
        let (w, h) = (self.width as f32, self.height as f32);
        let vp = self.camera.sky_view_projection(self.width, self.height);
        let Some(px) = crate::sun::sun_screen(sun, vp, w, h) else {
            return false;
        };
        let sun_sprites = crate::sun::sun_sprites(flare, px, w, h);
        let flare_sprites = crate::sun::flare_sprites(flare, px, w, h);
        self.sun_flare
            .prepare(&self.device, &self.queue, w, h, px, &sun_sprites, &flare_sprites);
        true
    }

    /// Car shadows (`R3DCar_DrawShadow` 0x43b820) and light glares
    /// (`R3DCar_DrawGlares` 0x43d800) of the player and AI cars.
    fn draw_car_effects(&mut self, target: &wgpu::TextureView) {
        use crate::effects::*;
        let (Some(car), Some(car_render)) = (&self.car, &self.car_render) else {
            return;
        };
        let in_car_view = self.camera.mode == CameraMode::Drive
            && if self.sim_mode {
                !self.free_camera && self.player_camera.is_in_car()
            } else {
                car.view_mode == crate::arcade::DriveViewMode::Bumper
            };
        let mut cars: Vec<(Mat4, &nfs_assets::lights::LightGroups)> = Vec::new();
        if !in_car_view {
            let original = self.original_vehicle.as_ref().filter(|_| self.original_active());
            let model = match (&self.sim_car, self.sim_mode) {
                // Same matrix as the original car's chassis draw.
                _ if original.is_some() => {
                    let (center, _) = self.collision_box_or_fallback();
                    self.drawn_body_matrix(&original.unwrap().car) * Mat4::from_translation(-center)
                }
                (Some(sim), true) => {
                    sim.body.transform_matrix()
                        * Mat4::from_translation(car_chassis_adapter_body(sim, car_render))
                }
                _ => car.model_matrix(),
            };
            cars.push((model, &self.player_lights));
        }
        let unlit = nfs_assets::lights::LightGroups::default();
        for (index, ai) in self.ai_opponents.iter().enumerate() {
            let model = Mat4::from_translation(Vec3::from(ai.position))
                * Mat4::from_mat3(ai.body_rotation());
            cars.push((model, self.ai_lights.get(index).unwrap_or(&unlit)));
        }
        let camera = CameraFrame::look(self.camera.eye(), self.camera.target());
        let (box_center, half) = self
            .car_collision_box
            .unwrap_or((Vec3::ZERO, FALLBACK_HALF_EXTENTS));
        let mut shadows = EffectBatches::default();
        let mut glares = EffectBatches::default();
        for (model, lights) in cars {
            let car_y = model.w_axis.y;
            let corners = shadow_corners(model, box_center, half[0], half[2]);
            let n = shadow_subdivisions(camera.eye.distance(model.w_axis.truncate()));
            let height = |x: f32, z: f32| {
                self.road_surface
                    .as_ref()
                    .and_then(|s| s.query(x, z, car_y, SHADOW_PROBE_HEIGHT, 4.0))
                    .map(|hit| hit.height)
                    .or_else(|| sample_road_elevation_from_edges(&self.road_edges, x, z))
            };
            push_car_shadow(&mut shadows, corners, n, height, car_y - half[1]);
            let turns = self.lid_turns(lights);
            push_car_glares(&mut glares, &self.car_glares, lights, model, &camera, turns);
        }
        if let Some(emitter) = &self.spark_emitter {
            push_sparks(
                &mut glares,
                emitter,
                |p| nfs_assets::physics::original_adapter::from_original(p),
                &camera,
            );
        }
        // A250/A252: request visibility and driver blend mapping remain experimental.
        if cfg!(feature = "experimental-original-port") {
            for system in self
                .particle_manager
                .drawn()
                .chain(self.car_particles.iter().flat_map(|c| c.drawn()))
            {
                push_particles(
                    &mut shadows,
                    &mut glares,
                    system,
                    nfs_assets::physics::original_adapter::from_original,
                    &camera,
                );
            }
            // Snow and rain last (0x459020 after the particles), camera space to world.
            let pose = self.precipitation_pose();
            for system in &self.precipitation {
                push_precipitation(&mut glares, system, &pose, &camera);
            }
        }
        let mut skids = EffectBatches::default();
        if cfg!(feature = "experimental-original-port") {
            if let Some(feed) = &self.skid_feed {
                push_skids(
                    &mut skids,
                    &feed.store,
                    nfs_assets::physics::original_adapter::from_original,
                    camera.eye,
                );
            }
        }
        let view_projection = self.camera.view_projection(self.width, self.height);
        self.effects.draw(
            &self.device,
            &self.queue,
            target,
            &self.depth,
            view_projection,
            &shadows,
            &glares,
            &skids,
        );
    }

    pub fn toggle_collision_boxes(&mut self) -> bool {
        self.show_collision_boxes = !self.show_collision_boxes;
        self.show_collision_boxes
    }

    /// Turn the car sphere-map reflection on or off; returns the new state.
    pub fn set_car_reflection(&mut self, on: bool) -> bool {
        self.car_reflection = on;
        on
    }

    /// Current pair cars (player first) and the chassis box, if a sim car is loaded.
    fn current_pair_cars(&self) -> Option<Vec<nfs_assets::physics::original_pair::PairCar>> {
        let sim = self.sim_car.as_ref()?;
        let (center, half) = self.car_collision_box?;
        let adapter = self
            .car_render
            .as_ref()
            .map(|r| car_chassis_adapter_body(sim, r))
            .unwrap_or(Vec3::ZERO);
        Some(build_collision_pair_cars(
            sim,
            &self.ai_opponents,
            center,
            adapter,
            half,
        ))
    }

    /// Text report of the player's and nearest AI car's collision boxes.
    pub fn collision_box_report(&self) -> String {
        let Some(cars) = self.current_pair_cars() else {
            return "no sim car".to_string();
        };
        use nfs_assets::physics::original_adapter::from_original;
        let fmt = |v: Vec3| format!("({:.3}, {:.3}, {:.3})", v.x, v.y, v.z);
        let p = &cars[0];
        let mut out = format!(
            "player centre {} half {:?}",
            fmt(from_original(p.position_330)),
            p.extents_3a8
        );
        let pc = Vec3::from(p.position_330);
        let nearest = cars[1..].iter().min_by(|a, b| {
            let da = (Vec3::from(a.position_330) - pc).length_squared();
            let db = (Vec3::from(b.position_330) - pc).length_squared();
            da.total_cmp(&db)
        });
        let Some(a) = nearest else {
            out.push_str("\nno AI cars");
            return out;
        };
        let ac = Vec3::from(a.position_330);
        let d = ac - pc;
        let dist = d.length();
        out.push_str(&format!(
            "\nnearest AI centre {} half {:?}",
            fmt(from_original(a.position_330)),
            a.extents_3a8
        ));
        if dist > 1e-6 {
            let dir = d / dist;
            // Support extent of an oriented box along dir.
            let support = |c: &nfs_assets::physics::original_pair::PairCar| {
                (dir.dot(Vec3::from(c.axis_r_364)) * c.extents_3a8[0]).abs()
                    + (dir.dot(Vec3::from(c.axis_u_370)) * c.extents_3a8[1]).abs()
                    + (dir.dot(Vec3::from(c.axis_f_37c)) * c.extents_3a8[2]).abs()
            };
            let (sp, sa) = (support(p), support(a));
            out.push_str(&format!(
                "\ncentre distance {dist:.3} m, extents along line {sp:.3} + {sa:.3}, box gap {:.3} m",
                dist - sp - sa
            ));
        }
        out
    }

    fn draw_collision_boxes(&mut self, target: &wgpu::TextureView) {
        if !self.show_collision_boxes || self.box_overlay.is_none() {
            return;
        }
        let Some(cars) = self.current_pair_cars() else {
            return;
        };
        const EDGES: [(usize, usize); 12] = [
            (0, 1),
            (2, 3),
            (4, 5),
            (6, 7),
            (0, 2),
            (1, 3),
            (4, 6),
            (5, 7),
            (0, 4),
            (1, 5),
            (2, 6),
            (3, 7),
        ];
        let mut verts: Vec<LineVertex> = Vec::new();
        for (i, car) in cars.iter().take(BOX_OVERLAY_MAX_CARS).enumerate() {
            let color = if i == 0 {
                [1.0, 0.9, 0.1, 1.0]
            } else {
                [0.1, 0.9, 1.0, 1.0]
            };
            let (_, corners) = pair_car_box_corners(car);
            for (a, b) in EDGES {
                verts.push(LineVertex {
                    position: corners[a].to_array(),
                    color,
                });
                verts.push(LineVertex {
                    position: corners[b].to_array(),
                    color,
                });
            }
        }
        let Some(overlay) = self.box_overlay.as_ref() else {
            return;
        };
        self.queue
            .write_buffer(&overlay.vertex_buffer, 0, bytemuck::cast_slice(&verts));
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("collision boxes"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&overlay.pipeline);
            pass.set_bind_group(0, &self.camera_group, &[]);
            pass.set_vertex_buffer(0, overlay.vertex_buffer.slice(..));
            pass.draw(0..verts.len() as u32, 0..1);
        }
        self.queue.submit([encoder.finish()]);
    }

    pub fn set_show_topology(&mut self, show: bool) {
        self.show_topology = show;
    }

    pub fn toggle_topology(&mut self) -> bool {
        self.show_topology = !self.show_topology;
        self.show_topology
    }

    pub fn sample_road_elevation(&self, x: f32, z: f32) -> Option<f32> {
        sample_road_elevation_from_edges(&self.road_edges, x, z)
    }

    pub fn move_ground(&mut self, forward_amount: f32, right_amount: f32) {
        if self.camera.mode == CameraMode::Drive && self.car.is_some() {
            self.update_car(0.016, forward_amount * 0.05, right_amount * 0.05, false);
            return;
        }
        self.camera.move_ground(forward_amount, right_amount);
        if let Some(road_y) = (self.camera.mode == CameraMode::Drive)
            .then(|| self.sample_road_elevation(self.camera.drive_pos.x, self.camera.drive_pos.z))
            .flatten()
        {
            let target_y = road_y + self.camera.drive_height;
            self.camera.drive_pos.y += (target_y - self.camera.drive_pos.y) * 0.35;
        }
    }

    pub fn toggle_camera_mode(&mut self) -> bool {
        match self.camera.mode {
            CameraMode::Orbit => {
                self.camera.mode = CameraMode::Drive;
                if let Some(car) = &mut self.car {
                    if car.pos.length_squared() < 0.01 {
                        car.reset_to_road(&self.road_edges);
                    }
                    let fwd = car.forward();
                    car.camera_eye = car.pos + Vec3::new(0.0, 2.0, 0.0) - fwd * 5.8;
                    car.camera_target = car.pos + Vec3::new(0.0, 0.9, 0.0) + fwd * 1.5;
                    self.camera.drive_pos = car.camera_eye;
                    self.camera.drive_target = car.camera_target;
                    self.camera.drive_fov = 58.0;
                } else {
                    let mut start_pos = self.camera.center;
                    if let Some(road_y) = self.sample_road_elevation(start_pos.x, start_pos.z) {
                        start_pos.y = road_y + self.camera.drive_height;
                    } else if let Some(first_edge) = self.road_edges.first() {
                        start_pos = Vec3::new(
                            first_edge.p1[0],
                            first_edge.p1[1] + self.camera.drive_height,
                            first_edge.p1[2],
                        );
                        let dir = (Vec3::from(first_edge.p2) - Vec3::from(first_edge.p1))
                            .normalize_or_zero();
                        if dir.length_squared() > 0.01 {
                            self.camera.yaw = (-dir.x).atan2(-dir.z);
                        }
                    }
                    self.camera.drive_pos = start_pos;
                    self.camera.drive_target = start_pos + Vec3::new(0.0, 0.0, -10.0);
                }
                self.camera.pitch = 0.0;
                true
            }
            CameraMode::Drive => {
                self.camera.mode = CameraMode::Orbit;
                if let (true, Some(sim)) = (self.sim_mode, &self.sim_car) {
                    self.camera.center = sim.body.position;
                } else if let Some(car) = &self.car {
                    self.camera.center = car.pos;
                } else {
                    let forward = Vec3::new(-self.camera.yaw.sin(), 0.0, -self.camera.yaw.cos());
                    self.camera.center = self.camera.drive_pos + forward * 20.0;
                }
                self.camera.distance = 40.0;
                self.camera.pitch = 0.35;
                false
            }
        }
    }

    pub fn is_drive_mode(&self) -> bool {
        self.camera.mode == CameraMode::Drive
    }

    fn vehicle_contact_proxies(&self) -> Vec<nfs_assets::race::collision::VehicleContactProxy> {
        use nfs_assets::race::collision::VehicleContactProxy;
        let bounds = self
            .car_render
            .as_ref()
            .and_then(|r| r.body_bounds)
            .unwrap_or([Vec3::new(-0.85, 0.15, -2.1), Vec3::new(0.85, 1.3, 2.1)]);
        let center = (bounds[0] + bounds[1]) * 0.5;
        let half = (bounds[1] - bounds[0]) * 0.5;
        let mut proxies = Vec::with_capacity(1 + self.ai_opponents.len());
        let inverse_mass = self
            .sim_car
            .as_ref()
            .map(|s| s.body.inv_mass)
            .unwrap_or(1.0 / 1200.0);
        if let (true, Some(sim)) = (self.sim_mode, &self.sim_car) {
            let adapter = self
                .car_render
                .as_ref()
                .map(|r| car_chassis_adapter_body(sim, r))
                .unwrap_or(Vec3::ZERO);
            let c = sim.body.to_world_pos(center + adapter);
            let forward = sim.body.forward();
            let yaw = (-forward.x).atan2(-forward.z);
            // A yaw box enclosing the rolled/pitched body, including its height.
            let tilt = Quat::from_rotation_y(-yaw) * sim.body.orientation;
            let h = (tilt * Vec3::X).abs() * half.x
                + (tilt * Vec3::Y).abs() * half.y
                + (tilt * Vec3::Z).abs() * half.z;
            proxies.push(VehicleContactProxy {
                previous_center: c.to_array(),
                center: c.to_array(),
                velocity: sim.body.linear_velocity.to_array(),
                yaw,
                half_extents: h.to_array(),
                inverse_mass,
            });
        } else if let Some(car) = &self.car {
            let c = car.pos + Quat::from_rotation_y(car.yaw) * center;
            proxies.push(VehicleContactProxy {
                previous_center: c.to_array(),
                center: c.to_array(),
                velocity: (car.forward() * car.speed).to_array(),
                yaw: car.yaw,
                half_extents: half.to_array(),
                inverse_mass,
            });
        } else {
            return proxies;
        }
        for ai in &self.ai_opponents {
            let c = Vec3::from(ai.position) + Quat::from_rotation_y(ai.yaw) * center;
            proxies.push(VehicleContactProxy {
                previous_center: c.to_array(),
                center: c.to_array(),
                velocity: ai.velocity,
                yaw: ai.yaw,
                half_extents: half.to_array(),
                inverse_mass,
            });
        }
        proxies
    }

    fn resolve_vehicle_contacts(
        &mut self,
        previous: &[nfs_assets::race::collision::VehicleContactProxy],
    ) {
        let mut current = self.vehicle_contact_proxies();
        if current.len() < 2 || current.len() != previous.len() {
            return;
        }
        let before: Vec<[f32; 3]> = current.iter().map(|p| p.center).collect();
        for (p, old) in current.iter_mut().zip(previous) {
            p.previous_center = old.center;
        }
        let mut contacts = 0;
        for i in 0..current.len() {
            let (left, right) = current.split_at_mut(i + 1);
            for b in right {
                if nfs_assets::race::collision::resolve_vehicle_contact(&mut left[i], b) {
                    contacts += 1;
                }
            }
        }
        if contacts == 0 {
            return;
        }
        self.vehicle_contact_count += contacts;
        let delta = Vec3::from(current[0].center) - Vec3::from(before[0]);
        if let (true, Some(sim)) = (self.sim_mode, &mut self.sim_car) {
            sim.body.position += delta;
            sim.body.linear_velocity = Vec3::from(current[0].velocity);
            sim.sync_wheel_spin_to_body();
            self.sim_telemetry =
                Some(sim.telemetry(&nfs_assets::physics::VehicleControls::default()));
            self.camera.drive_pos += delta;
            self.camera.drive_target += delta;
        } else if let Some(car) = &mut self.car {
            car.pos += delta;
            car.speed = Vec3::from(current[0].velocity).dot(car.forward());
        }
        for (i, ai) in self.ai_opponents.iter_mut().enumerate() {
            ai.position = (Vec3::from(ai.position) + Vec3::from(current[i + 1].center)
                - Vec3::from(before[i + 1]))
            .to_array();
            ai.apply_collision_velocity(current[i + 1].velocity);
        }
    }

    /// The race session follows the original bookkeeping (`race::finish`): the player's laps
    /// `+0xb20`, the finish (`+0xb50 = 2`: phase Finished, the race time `+0xb24`) and the
    /// race end of `Race_EndCheck` 0x417010 (phase Results). Opponents' laps from the table.
    fn sync_session_from_race(&mut self) {
        use nfs_assets::race::finish::FINISHED;
        let (Some(t), Some(s)) = (&self.race_table, self.race_session.as_mut()) else {
            return;
        };
        let p = &t.cars[0];
        while s.phase.is_racing() && (s.lap_tracker.completed_laps.len() as i32) < p.laps_b20 {
            s.on_player_lap_completed();
        }
        let time = p.time_b24 as f32 / 64.0;
        if p.state_b50 >= FINISHED
            && matches!(
                s.phase,
                nfs_assets::RacePhase::Racing { .. } | nfs_assets::RacePhase::Finished { .. }
            )
            && !t.globals.leave_606a8c
        {
            // The race goes on (AI cars, camera) until `0x417010` ends it.
            s.phase = nfs_assets::RacePhase::Finished {
                total_time_secs: time,
                cooldown_secs: f32::INFINITY,
            };
            if let Some(player) = s.participants.iter_mut().find(|q| q.is_player) {
                player.total_time_secs = Some(time);
            }
        }
        if t.globals.leave_606a8c && !matches!(s.phase, nfs_assets::RacePhase::Results) {
            s.phase = nfs_assets::RacePhase::Results;
        }
    }

    /// Pauses or resumes the race: while paused no scheduler step runs (the original gates
    /// `Sched_Step` on `DAT_00606a90`, `re/pause.md` section 3). The session phase follows.
    pub fn set_paused(&mut self, paused: bool) {
        if self.paused == paused {
            return;
        }
        self.paused = paused;
        if let Some(session) = self.race_session.as_mut() {
            if paused {
                session.pause();
            } else {
                session.resume();
            }
        }
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn update_car(&mut self, dt: f32, mut throttle: f32, steer: f32, handbrake: bool) {
        if self.paused {
            return;
        }
        // MIRROR `[0x65742c]` mirrors the steering input (`docs/re/vehicle.md`); the page
        // flips the picture.
        let steer = if self.race_options.mirror { -steer } else { steer };
        let previous_contacts = self.vehicle_contact_proxies();
        let original = self.original_active();
        let edges = &self.road_edges;

        // Check race session state and restrict inputs during countdown
        if self.is_mission_mode && (self.mission_timed_out || self.get_mission_goal_reached()) {
            return;
        }
        if let Some(session) = self.race_session.as_mut().filter(|_| !self.is_mission_mode) {
            // The original model holds itself at the start (`Car_ApplyControls` gating:
            // brake 0xff until the green light, gas from `+0xdb0 = 0x40`, so the engine
            // revs in neutral); otherwise no gas while driving is not allowed.
            let held_by_gating =
                original && matches!(session.phase, nfs_assets::RacePhase::Countdown { .. });
            if !session.phase.allows_driving_input() && !held_by_gating {
                throttle = 0.0;
            }
            session.step(dt);
        }

        let mut player_pos = [0.0; 3];
        let mut player_fwd = [0.0, 0.0, -1.0];
        // Approximation A19: the original light inputs come from the vehicle
        // (`car+0xd80` brake, `car+0xd82` gear, `car+0xd87` switches).
        let mut player_light_inputs = nfs_assets::lights::LightInputs {
            light_switch: self.light_switch,
            ..Default::default()
        };

        if original {
            // Stepped below with the collision pass (scheduler order).
        } else if let (true, Some(sim)) = (self.sim_mode, &mut self.sim_car) {
            let controls = sim.controls_from_signed_pedal(throttle, steer, handbrake);
            let tel = sim.step(self.road_surface.as_ref(), &controls, dt);
            player_light_inputs.brake = brake_byte(controls.brake);
            player_light_inputs.reverse_gear = sim.powertrain.current_gear < 0;

            // Barrier collision resolution for 6 DOF simulation
            let mut pos = sim.body.position.to_array();
            let mut vel = sim.body.linear_velocity.to_array();
            if self.collision_model
                == nfs_assets::race::original_collision::CollisionModel::Prototype
                && nfs_assets::BarrierCollider::resolve_collision(
                    &mut pos,
                    &mut vel,
                    edges,
                    &self.barrier_config,
                )
            {
                sim.body.position = Vec3::from(pos);
                sim.body.linear_velocity = Vec3::from(vel);
                sim.sync_wheel_spin_to_body();
            }

            player_pos = sim.body.position.to_array();
            player_fwd = sim.body.forward().to_array();

            self.sim_telemetry = Some(tel);
        } else if let Some(car) = &mut self.car {
            let reference_y = car.pos.y;
            let surface = self.road_surface.as_ref();
            car.update(dt, throttle, steer, handbrake, edges, |x, z| {
                match surface {
                    // Prototype support window, not recovered physics. On a miss,
                    // do not snap to another deck through the old edge estimate.
                    Some(surface) => surface
                        .query(x, z, reference_y, 2.0, 4.0)
                        .map(|hit| hit.height),
                    None => sample_road_elevation_from_edges(edges, x, z),
                }
            });
            player_pos = car.pos.to_array();
            player_fwd = car.forward().to_array();
            // Arcade prototype: a negative pedal brakes or reverses.
            player_light_inputs.brake = brake_byte(-throttle);

            if self.camera.mode == CameraMode::Drive {
                self.camera.use_world_view();
                self.camera.drive_pos = car.camera_eye;
                self.camera.drive_target = car.camera_target;
                self.camera.drive_fov = match car.view_mode {
                    crate::arcade::DriveViewMode::Chase => {
                        58.0 + (car.speed.abs() / 50.0).clamp(0.0, 1.0) * 10.0
                    }
                    crate::arcade::DriveViewMode::Bumper => {
                        68.0 + (car.speed.abs() / 50.0).clamp(0.0, 1.0) * 12.0
                    }
                    crate::arcade::DriveViewMode::Free => 55.0,
                };
            }
        }

        self.update_lights(dt, player_light_inputs);
        self.update_sparks(dt);
        self.update_weather(dt);
        self.update_particles(dt);

        // Advance opponents before resolving all vehicle pairs. Collision response
        // is applied back to their controller, rather than discarded next frame.
        if let (Some(course), Some(session)) = (&self.track_course, &self.race_session)
            && session.phase.is_racing()
            && !(original && self.original_ai.is_some())
        {
            let surface = self.road_surface.as_ref();
            for ai in &mut self.ai_opponents {
                let reference_y = ai.position[1];
                let normal = std::cell::Cell::new(None);
                ai.step_kinematics(dt, course, |x, z| {
                    let hit = surface.and_then(|s| s.query(x, z, reference_y, 2.0, 4.0));
                    normal.set(hit.as_ref().map(|h| h.normal));
                    hit.map(|h| h.height).unwrap_or(reference_y)
                });
                ai.update_road_up(dt, normal.get());
            }
        }
        if original {
            // The original model always runs the original collision pass, in its queue.
            self.run_original_vehicle(dt, throttle, steer, handbrake);
        } else if self.collision_model
            == nfs_assets::race::original_collision::CollisionModel::Original
            && self.sim_mode
        {
            self.run_original_collision(dt);
        } else {
            self.resolve_vehicle_contacts(&previous_contacts);
        }
        self.smash_clock += dt;
        self.process_smash_events();
        self.advance_smackables(dt);
        // Track-object contacts are `0x5xxxx` codes: the original's contact effects
        // make no sparks for them (`docs/re/contact-effects.md`), only a sound
        // (not wired); the hit list is dropped.
        if let Some(world) = self.track_world.as_mut() {
            world.hits.clear();
        }
        if let (true, Some(sim)) = (self.sim_mode, &self.sim_car) {
            player_pos = sim.body.position.to_array();
            player_fwd = sim.body.forward().to_array();
        } else if let Some(car) = &self.car {
            player_pos = car.pos.to_array();
        }
        // The camera runs after the car callbacks (scheduler priority 100).
        self.update_original_camera(dt);

        // `Car_ResetWatch 0x40f740` runs in `Car_ContactEffectsTick` (32 Hz, prio 0x32).
        if self.tick_car_reset(dt) {
            if let (true, Some(sim)) = (self.sim_mode, &self.sim_car) {
                player_pos = sim.body.position.to_array();
                player_fwd = sim.body.forward().to_array();
            } else if let Some(car) = &self.car {
                player_pos = car.pos.to_array();
                player_fwd = car.forward().to_array();
            }
        }

        self.sync_session_from_race();

        // Progress tracking along course
        if let (Some(course), Some(tracker), Some(session)) = (
            &self.track_course,
            &mut self.course_tracker,
            self.race_session.as_mut().filter(|_| !self.is_mission_mode),
        ) {
            let lap_res = tracker.update(player_pos, player_fwd, course, dt);
            self.is_wrong_way = tracker.is_wrong_way;
            // HWrongWay condition (`car+0xd30` counts while the car's forward axis `+0x37c`
            // points against the forward `+0x1c` of its track node, negated on reverse tracks
            // `0x657430`; reset when finished `+0xb50 == 2`) [VA 0x4a7660]; the HUD shows it
            // while the count is non-zero [VA 0x425950]. Tracks without a node graph keep the
            // course heading test.
            // Read from the decompile, not recorded: only with `experimental-original-port`.
            if let Some(t) = self
                .original_ai_track
                .as_ref()
                .filter(|t| !t.nodes.nodes.is_empty())
                .filter(|_| cfg!(feature = "experimental-original-port"))
            {
                let n = t.nodes.nodes.len() as i32;
                let pos = nfs_assets::physics::original_adapter::to_original(Vec3::from(player_pos));
                self.wrong_way_node = t.nodes.locate(pos, self.wrong_way_node.clamp(0, n - 1));
                let node = &t.nodes.nodes[self.wrong_way_node.clamp(0, n - 1) as usize];
                let fwd = nfs_assets::physics::original_adapter::to_original(Vec3::from(player_fwd));
                let mut d = fwd[0] * node.forward_1c[0] + fwd[1] * node.forward_1c[1] + fwd[2] * node.forward_1c[2];
                if t.reverse {
                    d = -d;
                }
                let finished = session
                    .participants
                    .iter()
                    .any(|p| p.is_player && p.total_time_secs.is_some());
                self.is_wrong_way = d < 0.0 && !finished;
            }

            // With the original model the laps and the finish come from `race::finish`.
            if lap_res == Some(true) && self.race_table.is_none() {
                session.on_player_lap_completed();
            }

            let dist = course.distance_along_course(player_pos);
            if let Some(p) = session.participants.iter_mut().find(|p| p.is_player) {
                p.distance_along_track = dist;
            }

            // Update AI opponents
            if session.phase.is_racing() {
                for ai in &self.ai_opponents {
                    if let Some(p) = session.participants.iter_mut().find(|p| p.id == ai.id) {
                        p.distance_along_track = ai.distance_along_course;
                        p.laps_completed = ai.laps_completed;
                    }
                }
            }

            session.update_standings();
        }

        // Mission mode tracking and prop cone collisions
        if self.is_mission_mode {
            if !self.mission_timed_out && !self.get_mission_goal_reached() {
                self.mission_elapsed_time += dt;
                if self.mission_time_limit > 0.0
                    && self.mission_elapsed_time > self.mission_time_limit
                {
                    self.mission_timed_out = true;
                } else if let Some(vehicle) = self.trigger_vehicle()
                    && let Some(progress) = &mut self.mission_progress
                {
                    let previous = progress.passed_gates();
                    progress.observe(&vehicle);
                    if progress.passed_gates() != previous
                        && let Some(target) = progress.last_linked_prop()
                    {
                        self.activate_scenario_prop(target);
                    }
                }
            }
            if !self.mission_timed_out {
                // Check prop (cone) collision detection
                for i in 0..self.scenario_props.len() {
                    if !self.prop_hit[i] {
                        let p = self.scenario_props[i].target.position;
                        let dx = player_pos[0] - p[0];
                        let dy = player_pos[1] - p[1];
                        let dz = player_pos[2] - p[2];
                        if dx * dx + dy * dy + dz * dz < 2.2 * 2.2 {
                            self.prop_hit[i] = true;
                            if let Some(detector) = &mut self.stunt_detector {
                                detector.cone_hits += 1;
                            }
                        }
                    }
                }

                // Update stunt detector
                if let Some(detector) = &mut self.stunt_detector {
                    let speed_mps = if self.sim_mode {
                        self.sim_telemetry
                            .as_ref()
                            .map(|t| t.speed_mps)
                            .unwrap_or(0.0)
                    } else {
                        self.car.as_ref().map(|c| c.speed).unwrap_or(0.0)
                    };
                    let heading = if let (true, Some(sim)) = (self.sim_mode, &self.sim_car) {
                        let fwd = sim.body.forward();
                        (-fwd.x).atan2(-fwd.z)
                    } else if let Some(car) = &self.car {
                        car.yaw
                    } else {
                        0.0
                    };
                    let is_rev = if let (true, Some(tel)) = (self.sim_mode, &self.sim_telemetry) {
                        tel.current_gear < 0
                    } else if let Some(car) = &self.car {
                        car.is_reversing
                    } else {
                        false
                    };
                    detector.update(dt, speed_mps, heading, is_rev, handbrake, 0.0);
                }
            }
        }
    }

    /// Camera uniform with the track's car lighting.
    fn scene_uniform(&self) -> CameraUniform {
        let mut uniform = self.camera.uniform(self.width, self.height);
        if let Some(lighting) = &self.car_lighting {
            lighting.apply(&mut uniform, [1.0; 4], false);
            uniform.specular[3] = if self.car_reflection { 1.0 } else { 0.0 };
        }
        self.apply_fog(&mut uniform);
        uniform
    }

    /// `SkyManager_Draw` 0x45d4f0: the camera's track node (`TrackNodes_Locate` 0x481400 from
    /// the last node) selects the weather of `Sky/<track>.bin` (`docs/re/weather.md`).
    fn update_weather(&mut self, dt: f32) {
        use nfs_assets::precipitation::{Precipitation, RAIN, SNOW};
        let (Some(w), Some(t)) = (&self.sky_weather, &self.original_ai_track) else {
            return;
        };
        let n = t.nodes.nodes.len() as i32;
        if n == 0 {
            return;
        }
        let eye = nfs_assets::physics::original_adapter::to_original(self.camera.eye());
        self.weather_node = t.nodes.locate(eye, self.weather_node.clamp(0, n - 1));
        self.weather = w.at(self.weather_node, n);
        // A280: the viewer's precipitation initialization uses an unproved seed.
        // Weather lookup and fog remain available independently of precipitation.
        if !cfg!(feature = "experimental-original-port") {
            return;
        }
        // 0x459020: snow takes the snow key (0x45cfd0), rain the rain key (0x45d000).
        if self.precipitation.is_empty() {
            // Render init order (0x468fb0): the sky manager (0x45dbd0) draws before the
            // weather systems (0x458b80, 0x459260).
            if let Some(sky) = &mut self.sky {
                sky.anim.build(&mut self.game_random);
            }
            let g = &mut self.game_random;
            self.precipitation = vec![Precipitation::new(SNOW, g), Precipitation::new(RAIN, g)];
        }
        let intensities = [self.weather.snow, self.weather.rain];
        let pose = self.precipitation_pose();
        let random = &mut self.particle_manager.random;
        if !self.precipitation_filled {
            // 0x459260 at render init: it reads the sky manager's node `+0x50`, which
            // SkyManager_Ctor 0x45d800 clears and no frame has set yet, so the boxes fill at
            // the weather of node 0, not the camera's (read, not recorded).
            self.precipitation_filled = true;
            let start = w.at(0, n);
            for (s, i) in self.precipitation.iter_mut().zip([start.snow, start.rain]) {
                s.fill(i, random, &mut self.game_random);
            }
            // 0x459260 ends with the windscreen drop reset 0x4581a0(rain, snow) on the drop
            // object of 0x4577a0 (render-init quad of 0x458c90): 2 unit draws per drop. The
            // drops are not updated or drawn (A283).
            let drops = self
                .screen_drops
                .get_or_insert_with(|| nfs_assets::screen_drops::ScreenDrops::new(nfs_assets::screen_drops::RENDER_INIT_QUAD));
            drops.reset(start.rain, start.snow, &mut self.game_random);
        }
        let ticks = self.weather_clock.advance(dt);
        for (s, i) in self.precipitation.iter_mut().zip(intensities) {
            s.update(ticks, i, pose, random, &mut self.game_random);
        }
    }

    /// The camera's world-to-camera rows (right, up, forward) and eye in original axes.
    fn precipitation_pose(&self) -> nfs_assets::precipitation::CameraPose {
        use nfs_assets::physics::original_adapter::to_original;
        let f = crate::effects::CameraFrame::look(self.camera.eye(), self.camera.target());
        nfs_assets::precipitation::CameraPose {
            rows: [to_original(f.right), to_original(f.up), to_original(f.forward)],
            eye: to_original(f.eye),
        }
    }

    /// Debug: track node centre and forward in scene axes (6 floats), empty without nodes.
    pub fn node_pose(&self, node: usize) -> Vec<f32> {
        use nfs_assets::physics::original_adapter::from_original;
        let Some(n) = self.original_ai_track.as_ref().and_then(|t| t.nodes.nodes.get(node)) else {
            return Vec::new();
        };
        let (p, f) = (from_original(n.pos_04), from_original(n.forward_1c));
        vec![p.x, p.y, p.z, f.x, f.y, f.z]
    }

    /// Debug: live snow and rain particles.
    pub fn precipitation_stats(&self) -> [f32; 2] {
        let live = |i: usize| self.precipitation.get(i).map_or(0.0, |s| s.live() as f32);
        [live(0), live(1)]
    }

    /// World fog after the sky (`0x45d3b0`): EXP table fog, density = key³, colour of the keys.
    fn apply_fog(&self, uniform: &mut CameraUniform) {
        let w = &self.weather;
        if w.world_fog_density > 0.0 {
            let [r, g, b] = argb_unit(w.world_fog_color);
            uniform.fog = [r, g, b, w.world_fog_density];
        }
    }

    /// Sky-map light state of a car this frame (the sky-map part of `R3DCar_UpdateLighting`
    /// 0x43a560, recorded: `nfs_assets::car_env::update_light`): `ai_slot` None is the player.
    /// Inputs from the original vehicle runtime: `car+0x330`, the locator node `car+8`, the node
    /// frame `car+0x3b8`, covered road from 0x473330 on the locator (`overhead_flags` with the
    /// locator's cell cache). Returns the light state and the car position (scene axes).
    ///
    /// Without the original vehicle (arcade and prototype modes, AI without the original field)
    /// the car's nearest track node and that node's frame stand in (A274).
    fn env_light(&self, ai_slot: Option<usize>) -> Option<(nfs_assets::car_env::EnvLight, String)> {
        use nfs_assets::physics::original_adapter::to_original;
        let track = self.original_ai_track.as_ref()?;
        let nodes = &track.nodes;
        let vehicle = match ai_slot {
            None => self.original_vehicle.as_ref().filter(|_| self.original_active()),
            Some(slot) => self.original_ai.as_ref().and_then(|f| f.cars.get(slot)).map(|c| &c.vehicle),
        };
        let car = match vehicle {
            Some(v) => {
                let node = v.locator.track.node_00;
                let covered = self
                    .road_surface
                    .as_ref()
                    .and_then(|s| s.original_arena())
                    .map(|(tree, polygons)| {
                        tree.overhead_flags(polygons, v.car.position_330, v.locator.owner.node).0 & 0xc000 != 0
                    })
                    .unwrap_or(false);
                crate::env_map::env_car(&v.car, node, covered, nodes)?
            }
            None => {
                // A274: no original runtime: the nearest node and its frame.
                if !cfg!(feature = "experimental-original-port") {
                    return None;
                }
                let pos = match ai_slot {
                    None => self.car.as_ref().map(|c| c.model_matrix().w_axis.truncate())?,
                    Some(slot) => Vec3::from(self.ai_opponents.get(slot)?.position),
                };
                let p = to_original(pos);
                let (k, n) = nodes.nodes.iter().enumerate().min_by(|a, b| {
                    let da = Vec3::from(a.1.pos_04).distance_squared(Vec3::from(p));
                    let db = Vec3::from(b.1.pos_04).distance_squared(Vec3::from(p));
                    da.total_cmp(&db)
                })?;
                nfs_assets::car_env::EnvCar {
                    position: p,
                    node: k as i16,
                    covered: false,
                    node_pos: n.pos_04,
                    node_lat: n.lateral_28,
                    node_fwd: n.forward_1c,
                    frame: [n.lateral_28, n.up_10, n.forward_1c],
                }
            }
        };
        let light = nfs_assets::car_env::update_light(&self.env_sections, &car, true);
        let sel = nfs_assets::car_env::select_section(&self.env_sections, i32::from(car.node));
        let names: Vec<String> = light
            .slots
            .iter()
            .map(|t| {
                t.map_or("-".to_string(), |c| {
                    let name = String::from_utf8_lossy(&c.to_le_bytes()).trim_end().to_string();
                    let alpha = self
                        .env_layers
                        .get(&name.to_ascii_lowercase())
                        .and_then(|&l| self.env_max_alpha.get(l as usize))
                        .map_or("-".to_string(), |a| a.to_string());
                    format!("{name}(a{alpha})")
                })
            })
            .collect();
        let report = format!(
            "node {} sec {} {} covered {} o {:.2},{:.2}{}{}",
            car.node,
            sel.map_or("-".to_string(), |i| format!("{}..{}", self.env_sections[i].start, self.env_sections[i].end)),
            names.join(" "),
            car.covered,
            light.offsets[0],
            light.offsets[1],
            if vehicle.is_none() { " (nearest node, A274)" } else { "" },
            if self.env_boost != 1.0 { format!(" x{}", self.env_boost) } else { String::new() }
        );
        Some((light, report))
    }

    /// Set the sky-map state of the car about to be drawn (`ai_slot` None: the player);
    /// `draw_gpu_meshes_with` applies it to every mesh of that car until [`Self::end_car_env`].
    fn begin_car_env(&self, ai_slot: Option<usize>, origin: Vec3) {
        self.car_light_inputs.set(Some(self.light_inputs_at(origin)));
        let state = self.env_map_on.then(|| self.env_light(ai_slot)).flatten();
        if ai_slot.is_none() {
            *self.env_debug.borrow_mut() = state.as_ref().map_or("off".to_string(), |(_, r)| r.clone());
        }
        self.env_car.set(state.map(|(light, _)| (light, origin)));
    }

    fn end_car_env(&self) {
        self.env_car.set(None);
        self.car_light_inputs.set(None);
    }

    /// The planar sky-map layer (`R3DSkyMapTextureLayer` 0x445b10) of the current car into the
    /// camera uniform: texture-array layers of the slot FourCCs (exact `.env` names), the
    /// projection and the car's node frame. Not in the mirror view (camera type 1: light state
    /// `+0x190`, 0x43ad4e, recorded early return of 0x445b10).
    fn apply_env_map(&self, uniform: &mut CameraUniform) {
        let Some((light, origin)) = self.env_car.get() else {
            return;
        };
        if self.mirror_pass {
            return;
        }
        let layer = |k: usize| {
            light.slots[k]
                .and_then(|c| {
                    let name = String::from_utf8_lossy(&c.to_le_bytes()).trim_end().to_ascii_lowercase();
                    self.env_layers.get(&name).copied()
                })
                .map_or(-1.0, |l| l as f32)
        };
        let u = crate::env_map::uniform(&light);
        uniform.env_layers = [layer(0), layer(1), layer(2), 1.0];
        uniform.env_proj = u.proj;
        uniform.env_origin = [origin.x, origin.y, origin.z, u.push];
        uniform.env_axis_u = [u.axis_u.x, u.axis_u.y, u.axis_u.z, self.env_boost];
        uniform.env_axis_v = [u.axis_v.x, u.axis_v.y, u.axis_v.z, 0.0];
    }

    /// Debug: the player car's sky-map layer state of the last frame.
    pub fn env_map_report(&self) -> String {
        self.env_debug.borrow().clone()
    }

    /// Camera uniform for a car at `model`, lit with the road colour under it.
    fn car_uniform(&self, model: Mat4) -> CameraUniform {
        let mut uniform = self.camera.uniform(self.width, self.height);
        if let Some(lighting) = &self.car_lighting {
            let (road, covered) = self
                .car_light_inputs
                .get()
                .unwrap_or_else(|| self.light_inputs_at(model.w_axis.truncate()));
            lighting.apply(&mut uniform, road, covered);
            uniform.specular[3] = if self.car_reflection { 1.0 } else { 0.0 };
        }
        uniform.model = model.to_cols_array_2d();
        self.apply_fog(&mut uniform);
        uniform
    }

    /// Road colour `S` and covered road at a car position (scene axes), the per-car inputs of
    /// `R3DCar_UpdateLighting` 0x43a560: `Road_SampleColour` 0x4746a0 on the original support
    /// polygon there (recorded), the overhead query 0x473330 `& 0xc000` (recorded). Tracks
    /// without the original support keep the nearest prelit track vertex (A23).
    fn light_inputs_at(&self, origin: Vec3) -> ([f32; 4], bool) {
        let p = nfs_assets::physics::original_adapter::to_original(origin);
        let surface = self.road_surface.as_ref();
        let road = surface.and_then(|s| s.original_road_colour(p)).unwrap_or_else(|| {
            let [r, g, b] = self
                .shade_grid
                .as_ref()
                .and_then(|grid| grid.sample(origin))
                .map(crate::shade_sample::desaturate)
                .unwrap_or([1.0; 3]);
            [1.0, r, g, b]
        });
        let covered = surface
            .and_then(|s| s.original_arena())
            .is_some_and(|(tree, polygons)| tree.overhead_flags(polygons, p, None).0 & 0xc000 != 0);
        (road, covered)
    }

    /// Light groups of the player and AI cars (`R3DCar_UpdateLights` 0x439360).
    fn update_lights(&mut self, dt: f32, player: nfs_assets::lights::LightInputs) {
        use nfs_assets::lights::{blink_phase, LightInputs};
        self.light_clock_s += f64::from(dt.max(0.0));
        let now_ms = (self.light_clock_s * 1000.0) as u32;
        self.light_now_ms = now_ms;
        let blink = blink_phase(self.light_clock_s);
        let mut player = player;
        if let Some(v) = self.original_vehicle.as_ref().filter(|_| self.original_active()) {
            // The original vehicle has the fields R3DCar_UpdateLights 0x439360 reads.
            let car = &v.car;
            player.brake = if car.reverse_d98 != 0 { car.gas_eff_d7f } else { car.brake_eff_d80 };
            player.reverse_gear = car.gear_d82 == 0;
            // Broken lights: 0x4398c6..0x4399eb compares the raw zones car+0x4e4 (not the
            // model's capped ones) with 30.0 [0x5b2408] and switches the zone's groups off;
            // the glare draw 0x43d800 only reads the lit flag (no size change). Read from code,
            // not recorded: behind the feature (evidence gate).
            if cfg!(feature = "experimental-original-port") {
                player.damage.copy_from_slice(&car.damage_4e4[..9]);
            }
        }
        self.player_lights.update(&player, now_ms, blink);
        self.ai_lights.resize(
            self.ai_opponents.len(),
            nfs_assets::lights::LightGroups::with_headlight_extent(self.headlight_extent),
        );
        for (lights, ai) in self.ai_lights.iter_mut().zip(&self.ai_opponents) {
            // Approximation A19: AI cars drive with their lights off.
            let inputs = LightInputs {
                brake: brake_byte(ai.current_controls.brake),
                ..Default::default()
            };
            lights.update(&inputs, now_ms, blink);
        }
    }

    /// `Car_ContactEffects` 0x40f740 sparks: each collide tick whose strongest
    /// barrier contact exceeds 1.5 bursts the emitter; particles tick at 32 Hz.
    fn update_sparks(&mut self, dt: f32) {
        let contacts = std::mem::take(&mut self.spark_contacts);
        for c in &contacts {
            self.max_barrier_impact = self.max_barrier_impact.max(c.impact);
        }
        let Some(emitter) = &mut self.spark_emitter else {
            return;
        };
        if let Some(hit) = contacts
            .iter()
            .filter(|c| c.impact > nfs_assets::sparks::SPARK_MIN_IMPACT)
            .max_by(|a, b| a.impact.total_cmp(&b.impact))
        {
            emitter.burst(hit.point, hit.velocity);
            self.spark_bursts += 1;
        }
        self.spark_clock += dt.max(0.0);
        let step = 1.0 / nfs_assets::sparks::PARTICLE_HZ;
        while self.spark_clock >= step {
            self.spark_clock -= step;
            emitter.tick();
        }
    }

    /// Track emitters (0x4689c0 tick, then the requests of the drawn
    /// articles, 0x450d10) and the player's wheel emitters (0x43ef80, 32 Hz).
    fn update_particles(&mut self, dt: f32) {
        if !cfg!(feature = "experimental-original-port") {
            return;
        }
        use nfs_assets::particles::*;
        use nfs_assets::physics::original_adapter::from_original;
        for _ in 0..self.particle_clock.advance(dt) {
            self.particle_manager.tick();
        }
        let view_projection = self.camera.view_projection(self.width, self.height);
        let eye = self.camera.eye();
        for (key, e) in self.particle_emitters.iter().enumerate() {
            let Some(def) = self.particle_defs.iter().find(|d| d.tag == e.tag) else {
                continue;
            };
            let p = from_original(e.frame.position);
            let distance_sq = p.distance_squared(eye);
            // Approximation A250: requested when inside the view frustum
            // (margin: jitter + 30) and within PARTICLE_REQUEST_RANGE.
            if distance_sq > PARTICLE_REQUEST_RANGE * PARTICLE_REQUEST_RANGE {
                continue;
            }
            let margin = def.emit[0].max(def.emit[2]) + 30.0;
            let clip = view_projection * p.extend(1.0);
            let slack = clip.w.abs() + margin * 2.0;
            if clip.w < -margin || clip.x.abs() > slack || clip.y.abs() > slack {
                continue;
            }
            self.particle_manager.request(key, def, e.frame, distance_sq);
        }
        if !self.original_active() {
            return;
        }
        let (Some(car_particles), Some(v)) = (&mut self.car_particles, self.original_vehicle.as_ref()) else {
            return;
        };
        let car = &v.car;
        let mut input = CarParticleInput {
            velocity: car.velocity_33c,
            forward: car.axes_364[2],
            speed: car.vel_fwd_d60(),
            // Rain key of the camera node above 0.1 (0x45d000); `0x6197aa` is the driver's
            // capability flag (0x44eb98), set on hardware renderers.
            raining: self.weather.raining(),
            rain_spray: true,
            distance_sq: from_original(car.position_330).distance_squared(eye),
            ..Default::default()
        };
        for (w, src) in input.wheels.iter_mut().zip(&car.wheels) {
            *w = WheelParticleInput {
                contact: src.point_40,
                surface: (src.tyre.surface_8c & 0xf) as u32,
                skid: src.tyre.skid_b8,
            };
        }
        car_particles.update(&input);
        self.car_particle_clock += dt.max(0.0);
        let step = 1.0 / nfs_assets::sparks::PARTICLE_HZ;
        while self.car_particle_clock >= step {
            self.car_particle_clock -= step;
            car_particles.tick(self.particle_manager.far, &mut self.particle_manager.random);
        }
    }

    /// Debug: skid mark strips in use (not free, more than 2 vertices) and their vertices, then feed built, max skid, surface.
    pub fn skid_stats(&self) -> [f32; 5] {
        // Also: feed built (1/0), player's largest wheel skid `w+0xb8`, wheel 0 surface.
        let (skid, surface) = self.original_vehicle.as_ref().map_or((-1.0, -1.0), |v| {
            let max = v.car.wheels.iter().map(|w| w.tyre.skid_b8).fold(0.0, f32::max);
            (max, v.car.wheels[0].tyre.surface_8c as f32)
        });
        let built = f32::from(self.skid_feed.is_some());
        let Some(feed) = &self.skid_feed else { return [0.0, 0.0, built, skid, surface] };
        let strips = feed.store.buckets.iter().filter_map(|b| b.strips.as_ref()).flatten();
        let used = strips.filter(|s| s.state() != nfs_assets::skid_marks::STRIP_FREE && s.count() > 2);
        let (n, v) = used.fold((0, 0), |(n, v), s| (n + 1, v + s.count()));
        [n as f32, v as f32, built, skid, surface]
    }

    /// Debug: drawn track systems, their live particles, emitters, car particles.
    pub fn particle_stats(&self) -> [f32; 5] {
        let drawn: Vec<_> = self.particle_manager.drawn().collect();
        [
            drawn.len() as f32,
            drawn.iter().map(|s| s.particles.len()).sum::<usize>() as f32,
            self.particle_emitters.len() as f32,
            self.car_particles
                .as_ref()
                .map_or(0, |c| c.drawn().map(|s| s.particles.len()).sum::<usize>()) as f32,
            // Bit i: car system i active (SMRT×4, CSPK, WTSP×2, RDDT×4).
            self.car_particles.as_ref().map_or(-1.0, |c| {
                c.systems.iter().enumerate().filter(|(_, s)| s.active).map(|(i, _)| 1u32 << i).sum::<u32>() as f32
            }),
        ]
    }

    /// Debug: camera track node, rain, snow, sky fog density, world fog density, sky-map
    /// blend, lightning, then the surface nibble (`polygon flags & 0xf`, the `g_GripTable`
    /// row) under the four wheels of the original car (−1 without it).
    pub fn weather_stats(&self) -> [f32; 11] {
        let w = &self.weather;
        let mut out = [
            self.weather_node as f32,
            w.rain,
            w.snow,
            w.sky_fog_density,
            w.world_fog_density,
            w.region_b,
            w.lightning,
            -1.0,
            -1.0,
            -1.0,
            -1.0,
        ];
        if let Some(v) = self.original_vehicle.as_ref().filter(|_| self.original_active()) {
            for (o, wheel) in out[7..].iter_mut().zip(&v.car.wheels) {
                *o = (wheel.tyre.surface_8c & 0xf) as f32;
            }
        }
        out
    }

    /// Debug: live sparks, bursts so far, strongest barrier contact strength.
    pub fn spark_stats(&self) -> [f32; 6] {
        let first = self
            .spark_emitter
            .as_ref()
            .and_then(|e| e.sparks().first())
            .map(|s| nfs_assets::physics::original_adapter::from_original(s.position))
            .unwrap_or(Vec3::ZERO);
        [
            self.spark_emitter.as_ref().map_or(0, |e| e.sparks().len()) as f32,
            self.spark_bursts as f32,
            self.max_barrier_impact,
            first.x,
            first.y,
            first.z,
        ]
    }

    /// Toggle the player's light switch (original `Controller.Lights`).
    pub fn toggle_lights(&mut self) -> bool {
        self.light_switch = !self.light_switch;
        self.light_switch
    }

    /// Debug: the last solid track object the player hit ("name [tag] size at x,y,z").
    pub fn object_hit_report(&self) -> String {
        let Some(world) = &self.track_world else {
            return String::new();
        };
        let Some(o) = world.last_hit.and_then(|i| world.objects().get(i)) else {
            return String::new();
        };
        let size = [0, 1, 2].map(|i| o.bounds_max[i] - o.bounds_min[i]);
        let c = o.centre();
        format!(
            "{} [{}] {:.1}x{:.1}x{:.1} at {:.0},{:.0},{:.0}",
            o.name,
            String::from_utf8_lossy(&o.tag.to_le_bytes()).trim_end_matches('\0'),
            size[0], size[1], size[2], c[0], c[1], c[2]
        )
    }

    /// Debug (headless checks): smackable objects as `[count, awake, hit, smashed crates]`.
    pub fn smack_stats(&self) -> [f32; 4] {
        let b = &self.smack_world.bodies;
        [
            b.len() as f32,
            b.iter().filter(|x| !x.asleep).count() as f32,
            b.iter().filter(|x| x.car.pair.active_7c).count() as f32,
            self.track_world.as_ref().map_or(0.0, |w| {
                (0..w.objects().len())
                    .filter(|&i| w.state(i) == nfs_assets::physics::original_track_smash::SmashState::Smashed)
                    .count() as f32
            }),
        ]
    }

    /// Debug: place the car at `pos` heading `yaw` (radians) and restart the original model.
    pub fn debug_start(&mut self, pos: [f32; 3], yaw: f32) -> f32 {
        let mut car_pos = Vec3::from(pos);
        let hit = self
            .road_surface
            .as_ref()
            .and_then(|s| s.query(car_pos.x, car_pos.z, car_pos.y, 200.0, 400.0));
        if let Some(hit) = &hit {
            car_pos.y = hit.height;
        }
        if let Some(car) = &mut self.car {
            car.set_pose(car_pos, yaw);
        }
        if let Some(sim) = &mut self.sim_car {
            sim.reset(car_pos + Vec3::Y * sim.resting_height(), yaw);
        }
        self.restart_original_vehicle();
        hit.map_or(-1000.0, |h| h.height)
    }

    /// Debug (tools/browser-shot.mjs): start the car at track node `node`, facing along it.
    pub fn debug_start_node(&mut self, node: usize) -> f32 {
        use nfs_assets::physics::original_adapter::from_original;
        let Some(n) = self.original_ai_track.as_ref().and_then(|t| t.nodes.nodes.get(node)) else {
            return -1000.0;
        };
        let pos = from_original(n.pos_04);
        let f = from_original(n.forward_1c);
        self.debug_start([pos.x, pos.y + 1.0, pos.z], (-f.x).atan2(-f.z))
    }

    pub fn reset_car(&mut self) {
        self.player_camera.restart();
        self.choose_intro_camera();
        self.proto_view = None;
        self.body_support_owner = Default::default();
        self.collision_clock = Default::default();
        self.vehicle_contact_count = 0;
        // Smashed objects come back [VA 0x476170].
        if let Some(world) = &mut self.track_world {
            world.reset();
        }
        self.crate_smash.reset();
        let records: Vec<_> = self.smack_props.iter().map(|p| p.record.clone()).collect();
        self.smack_world.reset(&records);
        self.reset_scenario_props();
        if let Some(course) = &self.track_course {
            let (pos, _, yaw) = nfs_assets::calculate_grid_slot(0, course);
            let mut car_pos = Vec3::from(pos);
            let mut car_yaw = yaw;
            // The original start: the player's grid slot on the node graph at the start line.
            if !self.is_mission_mode {
                let racers = 1 + self.ai_opponents.len() as i32;
                if let Some(slot) = self.start_slot(racers, racers) {
                    let p = nfs_assets::physics::original_adapter::from_original(slot.position);
                    let f = nfs_assets::physics::original_adapter::from_original(slot.forward);
                    car_pos = p;
                    car_yaw = (-f.x).atan2(-f.z);
                }
            }
            let scenario_start = self.scenario_start.filter(|_| self.is_mission_mode);
            if let Some(start) = scenario_start {
                let (position, heading) = scenario_start_pose(start);
                car_pos = position;
                car_yaw = heading;
            }
            let hit = self
                .road_surface
                .as_ref()
                .and_then(|surface| surface.query(car_pos.x, car_pos.z, car_pos.y, 25.0, 50.0))
                .or_else(|| {
                    if scenario_start.is_some() {
                        return None;
                    }
                    let gate0 = &course.checkpoints[0];
                    let fwd_pos = [
                        gate0.center[0] + gate0.forward[0] * 5.0,
                        gate0.center[1],
                        gate0.center[2] + gate0.forward[2] * 5.0,
                    ];
                    if let Some(h) = self
                        .road_surface
                        .as_ref()
                        .and_then(|s| s.query(fwd_pos[0], fwd_pos[2], fwd_pos[1], 50.0, 100.0))
                    {
                        car_pos.x = fwd_pos[0];
                        car_pos.z = fwd_pos[2];
                        return Some(h);
                    }
                    let h = self.road_surface.as_ref().and_then(|s| {
                        s.query(
                            gate0.center[0],
                            gate0.center[2],
                            gate0.center[1],
                            50.0,
                            100.0,
                        )
                    });
                    if h.is_some() {
                        car_pos.x = gate0.center[0];
                        car_pos.z = gate0.center[2];
                    }
                    h
                });
            let road_up = hit.as_ref().map(|h| Vec3::from(h.normal));
            if let Some(hit) = hit {
                car_pos.y = hit.height;
            }
            if let Some(car) = &mut self.car {
                car.set_pose(car_pos, car_yaw);
                self.camera.drive_pos = car.camera_eye;
                self.camera.drive_target = car.camera_target;
            }
            if let Some(sim) = &mut self.sim_car {
                // `Car_PlaceOnNode` 0x49b090: the frame is the road's (up = the support plane
                // normal, forward along the heading), so a start on a slope is level with it.
                let up = road_up.filter(|u| u.y > 0.05).unwrap_or(Vec3::Y);
                sim.reset(car_pos + up * sim.resting_height(), car_yaw);
                sim.body.orientation =
                    Quat::from_mat3(&nfs_assets::race::ai::tilted_basis(car_yaw, up)).normalize();
            }
            if let Some(progress) = &mut self.mission_progress {
                progress.reset(car_pos.to_array());
            }
            self.mission_timed_out = false;
            self.course_tracker = Some(nfs_assets::CourseProgressTracker::new(car_pos.to_array()));
            if let Some(session) = &mut self.race_session {
                session.restart(nfs_assets::audio::START_SECS);
            }
            for (i, ai) in self.ai_opponents.iter_mut().enumerate() {
                let slot = i + 1;
                let (ai_pos, ai_fwd, ai_yaw) = nfs_assets::calculate_grid_slot(slot, course);
                let mut p = ai_pos;
                if let Some(hit) = self
                    .road_surface
                    .as_ref()
                    .and_then(|surface| surface.query(p[0], p[2], p[1], 25.0, 50.0))
                {
                    p[1] = hit.height;
                }
                ai.position = p;
                ai.forward = ai_fwd;
                ai.yaw = ai_yaw;
                ai.apply_collision_velocity([0.0; 3]);
                ai.wheel_distance = 0.0;
                ai.current_controls = Default::default();
                ai.lookahead_wp_idx = 1;
                ai.tracker = nfs_assets::CourseProgressTracker::new(p);
                ai.distance_along_course = 0.0;
                ai.laps_completed = 0;
            }
            self.restart_original_vehicle();
            return;
        }

        if let Some(car) = &mut self.car {
            car.reset_to_road(&self.road_edges);
            if let Some(hit) = self
                .road_surface
                .as_ref()
                .and_then(|surface| surface.query(car.pos.x, car.pos.z, car.pos.y, 2.0, 4.0))
            {
                car.pos.y = hit.height;
            }
            if let Some(sim) = &mut self.sim_car {
                sim.reset(car.pos + Vec3::Y * sim.resting_height(), car.yaw);
            }
            if let Some(progress) = &mut self.mission_progress {
                progress.reset(car.pos.to_array());
            }
            self.mission_timed_out = false;
            if self.camera.mode == CameraMode::Drive {
                self.camera.drive_pos = car.camera_eye;
                self.camera.drive_target = car.camera_target;
            }
        }
        self.restart_original_vehicle();
    }

    /// R: the reset key (`C1_RESET`, event 5 of the input word). The next 32 Hz reset tick
    /// takes it and drops it when the original gates refuse (cooldown, speed, race start,
    /// finished), as the original drops the event.
    pub fn request_car_reset(&mut self) {
        self.reset_request = true;
    }

    /// Player position and up axis, from the model that drives.
    fn player_pose(&self) -> Option<(Vec3, Vec3)> {
        if let (true, Some(sim)) = (self.sim_mode, &self.sim_car) {
            return Some((sim.body.position, sim.body.up()));
        }
        self.car.as_ref().map(|c| (c.pos, Vec3::Y))
    }

    /// `g_SchedStep [0x606ac4]` and `+0xb50 != 0` for the reset gates. The scheduler step
    /// counts from the race start: [`START_SCHED_STEP`] at the green light (approximation
    /// A97). Free driving has no race gate.
    ///
    /// [`START_SCHED_STEP`]: nfs_assets::physics::original_vehicle::driver::START_SCHED_STEP
    fn reset_race_clock(&self) -> (i32, bool) {
        use nfs_assets::RacePhase;
        use nfs_assets::physics::original_vehicle::driver::START_SCHED_STEP;
        let Some(session) = self.race_session.as_ref().filter(|_| !self.is_mission_mode) else {
            return (i32::MAX, false);
        };
        match &session.phase {
            RacePhase::Racing { elapsed_secs } => {
                (START_SCHED_STEP + (elapsed_secs * 64.0) as i32, false)
            }
            RacePhase::Finished { .. } | RacePhase::Results => (i32::MAX, true),
            _ => (0, false),
        }
    }

    /// `g_SchedStep` of the original car for the current race phase: counting from 0 at the
    /// start of the countdown to `START_SCHED_STEP` at the green light (approximation A29),
    /// then on with the race time; outside a race, past the start.
    fn original_race_sched(&self) -> i32 {
        use nfs_assets::RacePhase;
        use nfs_assets::physics::original_vehicle::driver::START_SCHED_STEP;
        let Some(session) = self.race_session.as_ref().filter(|_| !self.is_mission_mode) else {
            return START_SCHED_STEP;
        };
        match &session.phase {
            RacePhase::Countdown { remaining_secs, .. } => {
                START_SCHED_STEP - (remaining_secs.max(0.0) * 64.0) as i32
            }
            RacePhase::Racing { elapsed_secs } => {
                START_SCHED_STEP + (elapsed_secs * 64.0) as i32
            }
            _ => START_SCHED_STEP,
        }
    }

    /// Car state for one tick of the reset watch. The original model gives its own fields;
    /// the 6 DOF prototype and the arcade car give equivalents (approximation A96).
    fn reset_watch_inputs(
        &self,
        course: &nfs_assets::TrackCourse,
    ) -> Option<nfs_assets::race::reset::WatchInputs> {
        use nfs_assets::physics::original_adapter::{
            angular_to_original, from_original, speed_estimate, to_original,
        };
        let (pos, up) = self.player_pose()?;
        let (sched_step, out_b50) = self.reset_race_clock();
        let surface = self.road_surface.as_ref();
        let (node, _) = course.find_closest_waypoint(pos.to_array());
        let wp = course.waypoints[node].position;
        let node_up = surface
            .and_then(|s| s.query(wp[0], wp[2], wp[1], 25.0, 50.0))
            .map_or(Vec3::Y, |h| Vec3::from(h.normal));
        let ground = surface.and_then(|s| s.query(pos.x, pos.z, pos.y, 2.0, 6.0));
        // `+0x464 = +0x2c & 0xf` of the support polygon under the car; the legacy grid
        // has no flags (surface 1).
        let surface_464 = match (&ground, surface) {
            (Some(h), _) => h.flags_word_a.map_or(1, |f| (f & 0xf) as i32),
            (None, Some(_)) => 0,
            (None, None) => 1,
        };
        let mut inputs = nfs_assets::race::reset::WatchInputs {
            request: self.reset_request,
            sched_step,
            out_b50,
            speed_35c: 0.0,
            node_up_dot: node_up.dot(up) as f64,
            ground_up_3a0: ground
                .as_ref()
                .map_or(up.y, |h| Vec3::from(h.normal).dot(up)),
            controls_db0: true,
            surface_464,
            angular_388: [0.0; 3],
            wheels_off_418: 0,
            height_424: 0.0,
            locator_12: true,
        };
        if let (true, Some(v)) = (self.original_active(), &self.original_vehicle) {
            let car = &v.car;
            inputs.speed_35c = car.speed_35c;
            inputs.node_up_dot = node_up.dot(from_original(car.axes_364[1])) as f64;
            inputs.ground_up_3a0 = car.ground_up_3a0;
            inputs.controls_db0 = car.start_db0 != 0;
            inputs.angular_388 = car.angular_388;
            inputs.wheels_off_418 = car.wheels_off_418;
            inputs.height_424 = car.height_424;
            if self.original_ai_track.is_some() {
                // `Car_TrackLocate` runs (prio 6): node up `+0x3c4`, surface `+0x464`
                // and the body owner's "no polygon" byte `car+0x12`.
                inputs.node_up_dot = nfs_assets::race::reset::dot_532910(
                    car.track.node_up_3c4,
                    car.axes_364[1],
                );
                inputs.surface_464 = car.surface_464;
                inputs.locator_12 = v.locator.missing_12();
            }
        } else if let (true, Some(sim)) = (self.sim_mode, &self.sim_car) {
            let body = &sim.body;
            inputs.speed_35c = speed_estimate(to_original(body.linear_velocity));
            inputs.angular_388 = angular_to_original(body.orientation * body.angular_velocity);
            inputs.height_424 = ground
                .as_ref()
                .map_or(2.0, |h| (pos.y - sim.resting_height() - h.height).max(0.0));
        } else if let Some(car) = &self.car {
            inputs.speed_35c = car.speed.abs();
        }
        Some(inputs)
    }

    /// Runs the 32 Hz reset ticks due after `dt`; true if the car was moved.
    fn tick_car_reset(&mut self, dt: f32) -> bool {
        const TICK: f32 = 1.0 / 32.0;
        let Some(course) = self.track_course.take() else {
            self.reset_request = false;
            return false;
        };
        let mut moved = false;
        if !course.waypoints.is_empty() {
            self.reset_clock += dt.clamp(0.0, 0.25);
            while self.reset_clock >= TICK {
                self.reset_clock -= TICK;
                let Some(inputs) = self.reset_watch_inputs(&course) else {
                    break;
                };
                self.reset_request = false;
                // `+0x1100` is the car's (a hard hit of `Car_ApplyImpact` arms it).
                let original = self.original_active();
                if original {
                    if let Some(v) = &self.original_vehicle {
                        self.reset_watch.timer_1100 = v.car.timer_1100;
                    }
                }
                let fired = self.reset_watch.tick(&inputs);
                if original {
                    if let Some(v) = &mut self.original_vehicle {
                        v.car.timer_1100 = self.reset_watch.timer_1100;
                    }
                }
                if fired.is_some() {
                    moved |= self.reset_car_to_track(&course);
                }
            }
        }
        self.track_course = Some(course);
        moved
    }

    /// `Car_ResetToTrack 0x40f540` for the player: the car's track node (the nearest course
    /// waypoint), else the next free one, on the road there facing along the track, at rest.
    /// Lap, checkpoint and race state stay. Works for both vehicle models.
    /// `Car_ResetToTrack` 0x40f540 for the original model on the node graph: the locator
    /// node `car+8`, the first free node (`0x40f480`: support polygon at the node centre,
    /// no original AI car on it), `0x49e220`, `Car_PlaceOnNode` 0x49b090 with its own ground
    /// queries, `0x40f400` ([`reset_to_track`], recorded). False without the original model
    /// or the graph.
    fn reset_original_on_nodes(&mut self) -> bool {
        use nfs_assets::physics::original_vehicle::locate::reset_to_track;
        if !self.original_active() {
            return false;
        }
        let (Some(track), Some(surface)) =
            (self.original_ai_track.as_ref(), self.road_surface.as_ref())
        else {
            return false;
        };
        if surface.original_arena().is_none() {
            return false;
        }
        let others: Vec<i16> = self
            .original_ai
            .as_ref()
            .map(|f| f.cars.iter().map(|c| c.ai.locator_08.node_00).collect())
            .unwrap_or_default();
        let racers: Vec<[f32; 3]> = self
            .original_ai
            .as_ref()
            .map(|f| f.cars.iter().map(|c| c.vehicle.car.position_330).collect())
            .unwrap_or_default();
        let Some(v) = self.original_vehicle.as_mut() else {
            return false;
        };
        let mut racers = racers;
        racers.push(v.car.position_330);
        // Recorded (`forest_bank_reset_watch_matches_the_original`): node search,
        // `0x49e220`, `0x49b090` with its ground queries, `0x40f400`. The gear after the
        // reset takes `res+0xc` as the automatic box flag (A98).
        let first_gear = v.car.globals.auto_box_658098 == 1;
        reset_to_track(
            &mut v.car,
            &mut v.locator,
            &mut v.owners,
            &track.nodes,
            surface,
            &mut v.lcg,
            first_gear,
            track.reverse,
            &others,
            &racers,
        );
        v.ground = Default::default();
        self.body_support_owner = Default::default();
        self.sync_sim_from_original(false);
        true
    }

    /// Debug (headless checks of the finish): put the original player car `nodes_before`
    /// nodes before the finish trigger's node, facing the race direction, at `speed` m/s.
    pub fn debug_place_before_finish(&mut self, nodes_before: i32, speed: f32) -> bool {
        let Some(track) = self.original_ai_track.as_ref() else {
            return false;
        };
        let Some(finish) = self.finish_trigger else {
            return false;
        };
        let (reverse, from) = (track.reverse, self.original_vehicle.as_ref().map_or(0, |v| v.locator.track.node_00 as i32));
        let goal = track.nodes.locate(finish, from);
        let dir = if reverse { 1 } else { -1 };
        let node = track.nodes.step(goal, dir * nodes_before, -1);
        self.debug_place_on_node(node, speed)
    }

    pub fn debug_lap_nodes(&self) -> i32 {
        self.original_ai_track.as_ref().map_or(0, |t| t.nodes.lap_nodes_04)
    }

    /// Debug: put the original player car on graph node `node` (0 .. nodes per lap), facing the
    /// race direction, at `speed` m/s. Circuits: hop in steps under 0.4 lap, running between hops,
    /// as a teleport across more reads as driving backwards to the lap counter.
    pub fn debug_place_on_node(&mut self, node: i32, speed: f32) -> bool {
        use nfs_assets::physics::original_vehicle::RoadGround;
        use nfs_assets::physics::original_vehicle::locate::place_on_node;
        if !self.original_active() {
            return false;
        }
        let (Some(track), Some(surface)) = (
            self.original_ai_track.as_ref(),
            self.road_surface.as_ref(),
        ) else {
            return false;
        };
        let Some(support) = surface.original_arena() else {
            return false;
        };
        let Some(v) = self.original_vehicle.as_mut() else {
            return false;
        };
        let nodes = &track.nodes;
        let racers = vec![v.car.position_330];
        place_on_node(
            &mut v.car,
            &mut v.locator,
            &mut v.owners,
            nodes,
            Some(support),
            node,
            track.reverse,
            &racers,
        );
        let (pos, axes) = (v.car.position_330, v.car.axes_364);
        let vel = axes[2].map(|f| f * speed);
        let mut owners = v.owners.clone();
        v.set_pose(pos, axes, vel, [0.0; 3], &mut RoadGround { surface, owners: &mut owners });
        v.owners = owners;
        self.body_support_owner = Default::default();
        self.drawn_states = None;
        self.sync_sim_from_original(false);
        true
    }

    /// The race results of the original bookkeeping as JSON (`null` without it): per car in
    /// grid order (0 = player) the state `+0xb50`, place (`+0xcd4` after the race end,
    /// else the live place `+0xb48`), race time `+0xb24` and best lap in 1/64 s steps, laps.
    pub fn race_results_json(&self) -> String {
        let Some(t) = &self.race_table else {
            return "null".into();
        };
        let cars: Vec<String> = t
            .cars
            .iter()
            .map(|c| {
                let place = if t.globals.leave_606a8c { c.place_cd4 } else { c.place_b48 };
                format!(
                    r#"{{"index":{},"state":{},"place":{},"time":{},"best":{},"laps":{},"finishStep":{},"progress":{},"finishAt":{},"node":{}}}"#,
                    c.index_520, c.state_b50, place, c.time_b24,
                    if t.globals.leave_606a8c { c.best_cfc } else { 0 }, c.laps_b20, c.step_b14,
                    c.progress_af8, c.finish_b04, c.node_08
                )
            })
            .collect();
        format!(
            r#"{{"ended":{},"laps":{},"linear":{},"step":{},"cars":[{}]}}"#,
            t.globals.leave_606a8c,
            t.globals.laps_6573f0,
            t.globals.linear_657494,
            t.globals.step_606ac4,
            cars.join(",")
        )
    }

    fn reset_car_to_track(&mut self, course: &nfs_assets::TrackCourse) -> bool {
        use nfs_assets::race::reset::{reset_node, reset_pose};
        if self.reset_original_on_nodes() {
            if let Some(view) = self.camera_car() {
                self.player_camera
                    .snap_to_car(&view, &mut camera_world(self.road_surface.as_ref(), self.original_ai_track.as_ref().map(|t| &t.nodes)));
            }
            self.car_resets += 1;
            return true;
        }
        let Some((pos, _)) = self.player_pose() else {
            return false;
        };
        let surface = self.road_surface.as_ref();
        let query = |p: [f32; 3]| surface.and_then(|s| s.query(p[0], p[2], p[1], 25.0, 50.0));
        // `0x40f480`: a road surface at the node and no other active car on it.
        let ai_nodes: Vec<usize> = self
            .ai_opponents
            .iter()
            .map(|a| course.find_closest_waypoint(a.position).0)
            .collect();
        let (start, _) = course.find_closest_waypoint(pos.to_array());
        let node = reset_node(course, start, |k| {
            !ai_nodes.contains(&k)
                && (surface.is_none()
                    || query(course.waypoints[k].position)
                        .is_some_and(|h| h.flags_word_a.is_none_or(|f| f & 0xf != 0)))
        });
        let hit = query(course.waypoints[node].position);
        let pose = reset_pose(
            course,
            node,
            hit.as_ref().map(|h| Vec3::from(h.normal)),
            hit.as_ref().map(|h| h.height),
        );
        if let Some(car) = &mut self.car {
            car.set_pose(pose.position, pose.yaw);
            if self.camera.mode == CameraMode::Drive && !self.sim_mode {
                self.camera.drive_pos = car.camera_eye;
                self.camera.drive_target = car.camera_target;
            }
        }
        if let Some(sim) = &mut self.sim_car {
            let lift = sim.resting_height();
            sim.reset(pose.position + pose.up * lift, pose.yaw);
            sim.body.orientation = Quat::from_mat3(&pose.basis()).normalize();
        }
        self.body_support_owner = Default::default();
        if self.original_active() {
            // `0x49e220` + `0x40f400`, then `Car_PlaceOnNode 0x49b090`: the probe placement of
            // approximation A39 lowers the car onto the road.
            if let Some(v) = &mut self.original_vehicle {
                v.reset_drive_state();
            }
            self.sync_original_from_sim(false);
            self.sync_sim_from_original(false);
        }
        // `0x4618b0(0)`: the player camera snaps to the car.
        if let Some(view) = self.camera_car() {
            self.player_camera
                .snap_to_car(&view, &mut camera_world(self.road_surface.as_ref(), self.original_ai_track.as_ref().map(|t| &t.nodes)));
        }
        self.car_resets += 1;
        true
    }

    pub fn get_race_phase(&self) -> u32 {
        if self.paused {
            return 3;
        }
        if self.is_mission_mode {
            return if self.mission_timed_out || self.get_mission_goal_reached() {
                4
            } else {
                2
            };
        }
        match self.race_session.as_ref().map(|s| &s.phase) {
            None | Some(nfs_assets::RacePhase::Loading) => 0,
            Some(nfs_assets::RacePhase::Countdown { .. }) => 1,
            Some(nfs_assets::RacePhase::Racing { .. }) => 2,
            Some(nfs_assets::RacePhase::Paused { .. }) => 3,
            Some(nfs_assets::RacePhase::Finished { .. }) => 4,
            Some(nfs_assets::RacePhase::Results) => 5,
        }
    }

    pub fn get_countdown_remaining(&self) -> f32 {
        if self.is_mission_mode {
            return 0.0;
        }
        match self.race_session.as_ref().map(|s| &s.phase) {
            Some(nfs_assets::RacePhase::Countdown { remaining_secs, .. }) => *remaining_secs,
            _ => 0.0,
        }
    }

    pub fn get_player_position(&self) -> usize {
        // The original place: `+0xcd4` after the race end, else `+0xb48` (`0x415fc0`).
        if let Some(t) = &self.race_table {
            let c = &t.cars[0];
            let place = if t.globals.leave_606a8c { c.place_cd4 } else { c.place_b48 };
            if place > 0 {
                return place as usize;
            }
        }
        self.race_session
            .as_ref()
            .map(|s| s.player_position())
            .unwrap_or(1)
    }

    pub fn get_total_participants(&self) -> usize {
        self.race_session
            .as_ref()
            .map(|s| s.participants.len())
            .unwrap_or(1)
    }

    pub fn get_current_lap(&self) -> u32 {
        self.race_session
            .as_ref()
            .map(|s| s.lap_tracker.current_lap)
            .unwrap_or(1)
    }

    pub fn get_total_laps(&self) -> u32 {
        self.race_session
            .as_ref()
            .map(|s| s.lap_tracker.total_laps)
            .unwrap_or(1)
    }

    pub fn get_current_lap_time(&self) -> f32 {
        if self.is_mission_mode {
            return self.mission_elapsed_time;
        }
        self.race_session
            .as_ref()
            .map(|s| s.lap_tracker.current_lap_time)
            .unwrap_or(0.0)
    }

    pub fn get_best_lap_time(&self) -> f32 {
        self.race_session
            .as_ref()
            .and_then(|s| s.lap_tracker.best_lap_time)
            .unwrap_or(0.0)
    }

    pub fn is_wrong_way(&self) -> bool {
        self.is_wrong_way
    }

    pub fn restart_race(&mut self) {
        self.replay_words = None;
        self.set_paused(false);
        self.reset_car();
        if self.is_mission_mode {
            self.mission_elapsed_time = 0.0;
            self.prop_hit.fill(false);
            if let Some(detector) = &mut self.stunt_detector {
                let initial_yaw = if let Some(c) = &self.car { c.yaw } else { 0.0 };
                detector.reset(initial_yaw);
            }
        }
    }

    /// Race intro (`Camera_RaceInit 0x4640b0` starts in AnimCam): the next of the track's
    /// `CmAn` animations (`CamAnimList_NewPlayer 0x471a50`: `(index + 1) % count`, the index
    /// is static across races). Only for races with a start countdown; free driving and
    /// factory missions start in the cycle camera (approximation A284).
    fn choose_intro_camera(&mut self) {
        let racing = self.race_session.is_some() && !self.is_mission_mode;
        let anim = if racing {
            advance_intro_index(&INTRO_CAMERA_INDEX, self.intro_cameras.len())
                .map(|index| self.intro_cameras[index].clone())
        } else {
            None
        };
        self.player_camera.set_intro(anim);
    }

    /// Debug: the armed intro animation, its list index and the steps played
    /// ("camera04 #1/5 12"), or "-" without one.
    pub fn intro_camera_info(&self) -> String {
        use std::sync::atomic::Ordering;
        match self.player_camera.intro() {
            Some(anim) => format!(
                "{} #{}/{} {}",
                anim.name,
                INTRO_CAMERA_INDEX.load(Ordering::Relaxed),
                self.intro_cameras.len(),
                self.player_camera.intro_steps()
            ),
            None => format!("- (0/{})", self.intro_cameras.len()),
        }
    }

    /// The replay after the race end (`0x4b6a50`: the race is set up again and re-run in
    /// replay mode, the player's car driven by the recorded input words, every other car
    /// simulated again). False without a recorded original race.
    /// The replay re-run is read from the decompile, not recorded: only with
    /// `experimental-original-port`.
    pub fn start_replay(&mut self) -> bool {
        if !cfg!(feature = "experimental-original-port")
            || self.race_table.is_none()
            || self.input_record.is_empty()
        {
            return false;
        }
        let words = std::mem::take(&mut self.input_record);
        self.restart_race();
        self.replay_words = Some(words);
        true
    }

    /// Ends the replay (the race stays where it is).
    pub fn stop_replay(&mut self) {
        self.replay_words = None;
    }

    /// The replay runs (`[0x5e99f4] == 2`).
    pub fn is_replay(&self) -> bool {
        self.replay_words.is_some()
    }

    /// Start a standalone race on the loaded course with the selected grid size.
    pub fn configure_quick_race(&mut self, laps: u32, opponents: u32) -> Result<(), String> {
        if !(1..=8).contains(&laps) {
            return Err("Quick Race laps must be 1 to 8".into());
        }
        if opponents > 7 {
            return Err("Quick Race opponents must be 0 to 7".into());
        }
        let course = self
            .track_course
            .as_ref()
            .ok_or("Quick Race requires a track course")?;
        if course.checkpoints.is_empty() {
            return Err("Quick Race track course has no starting grid".into());
        }
        let (session, ai) = quick_race_grid(course, laps, opponents);
        self.paused = false;
        self.race_session = Some(session);
        self.ai_opponents = ai;
        for ai in &mut self.ai_opponents {
            ai.speed_limit = self.ai_speed_limit;
            ai.performance = self.ai_performance;
        }
        self.is_mission_mode = false;
        self.mission_progress = None;
        self.mission_timed_out = false;
        self.mission_time_limit = 0.0;
        self.mission_elapsed_time = 0.0;
        self.stunt_detector = None;
        self.prop_hit.fill(false);
        self.is_wrong_way = false;
        self.reset_car();
        Ok(())
    }

    pub fn configure_mission(&mut self, is_factory: bool, time_limit: f32, has_opponent: bool) {
        self.is_mission_mode = is_factory;
        self.mission_progress = None;
        self.mission_timed_out = false;
        self.mission_time_limit = time_limit;
        self.mission_elapsed_time = 0.0;
        self.prop_hit.fill(false);
        if is_factory {
            let mut det = nfs_game::factory_driver::StuntDetector::new();
            let initial_yaw = if let Some(c) = &self.car { c.yaw } else { 0.0 };
            det.reset(initial_yaw);
            self.stunt_detector = Some(det);
            if !has_opponent {
                self.ai_opponents.clear();
                if let Some(session) = &mut self.race_session {
                    session.participants.retain(|p| p.is_player);
                    session.lap_tracker.total_laps = 1;
                }
            } else {
                self.ai_opponents.truncate(1);
                if let Some(session) = &mut self.race_session {
                    session.participants.truncate(2);
                    session.lap_tracker.total_laps = 1;
                }
            }
        } else {
            self.stunt_detector = None;
        }
    }

    /// Selects the only mission route whose SCN trigger order has been audited.
    /// Other mission codes remain unsupported and cannot win via generic laps.
    pub fn configure_mission_code(&mut self, code: &str) {
        self.mission_progress = None;
        self.mission_timed_out = false;
        if self.is_mission_mode
            && code.eq_ignore_ascii_case("0M01")
            && self.trigger_half_extents.is_some()
            && self.scenario_name.as_deref() == Some("skidpad_st1.scn")
        {
            let start = self
                .car
                .as_ref()
                .map(|c| c.pos.to_array())
                .unwrap_or([0.0; 3]);
            self.mission_progress =
                nfs_assets::scenario::ScenarioProgress::new(self.scenario_gates.clone(), start);
        }
        self.reset_scenario_props();
    }

    fn activate_scenario_prop(&mut self, target: nfs_assets::scenario::PropTarget) {
        nfs_assets::scenario::select_triggerable_prop(&mut self.scenario_props, target);
        self.sync_scenario_prop_transforms();
    }

    fn trigger_vehicle(&self) -> Option<nfs_assets::scenario::TriggerVehicle> {
        let half_extents = self.trigger_half_extents?;
        let (position, forward, right, up, velocity) = if self.sim_mode {
            let body = &self.sim_car.as_ref()?.body;
            (
                body.position,
                body.forward(),
                body.right(),
                body.up(),
                body.linear_velocity,
            )
        } else {
            let car = self.car.as_ref()?;
            (
                car.pos + Vec3::Y * half_extents.y,
                car.forward(),
                car.right(),
                Vec3::Y,
                car.forward() * car.speed,
            )
        };
        Some(nfs_assets::scenario::TriggerVehicle {
            position,
            forward,
            right,
            up,
            velocity,
            half_extents,
            expanded: false,
        })
    }

    fn sync_scenario_prop_transforms(&mut self) {
        for (draw, prop) in self.prop_draws.iter_mut().zip(&self.scenario_props) {
            draw.model.w_axis.y = prop.target.position[1];
        }
    }

    fn reset_scenario_props(&mut self) {
        nfs_assets::scenario::hide_triggerable_props(&mut self.scenario_props);
        if self.is_mission_mode
            && self.mission_progress.is_some()
            && let Some(target) = self.scenario_start.and_then(|start| start.linked_prop)
        {
            nfs_assets::scenario::select_triggerable_prop(&mut self.scenario_props, target);
        }
        self.sync_scenario_prop_transforms();
    }

    pub fn get_mission_goal_supported(&self) -> bool {
        self.mission_progress.is_some()
    }

    pub fn get_mission_passed_gates(&self) -> u32 {
        self.mission_progress
            .as_ref()
            .map_or(0, |p| p.passed_gates() as u32)
    }

    pub fn get_scenario_prop_positions(&self) -> Vec<f32> {
        self.scenario_props
            .iter()
            .filter(|p| p.triggerable)
            .flat_map(|p| p.target.position)
            .collect()
    }

    pub fn get_mission_goal_reached(&self) -> bool {
        !self.mission_timed_out && self.mission_progress.as_ref().is_some_and(|p| p.complete())
    }

    pub fn get_mission_timed_out(&self) -> bool {
        self.mission_timed_out
    }

    pub fn get_mission_elapsed_time(&self) -> f32 {
        self.mission_elapsed_time
    }

    pub fn get_cone_hits(&self) -> u32 {
        self.stunt_detector
            .as_ref()
            .map(|d| d.cone_hits)
            .unwrap_or(0)
    }

    pub fn get_stunt_180(&self) -> bool {
        self.stunt_detector
            .as_ref()
            .map(|d| d.has_done_180)
            .unwrap_or(false)
    }

    pub fn get_stunt_360(&self) -> bool {
        self.stunt_detector
            .as_ref()
            .map(|d| d.has_done_360)
            .unwrap_or(false)
    }

    pub fn get_stunt_jturn(&self) -> bool {
        self.stunt_detector
            .as_ref()
            .map(|d| d.has_done_jturn)
            .unwrap_or(false)
    }

    pub fn is_mission_mode(&self) -> bool {
        self.is_mission_mode
    }

    /// Camera input of the 6 DOF player car: the collision-box car of the original
    /// collisions (`camera_car_from_sim`).
    fn camera_car(&self) -> Option<nfs_assets::camera::CarView> {
        use nfs_assets::physics::original_adapter::camera_car_from_sim;
        if let (true, Some(v)) = (self.original_active(), &self.original_vehicle) {
            let mut view = nfs_assets::physics::original_vehicle::driver::camera_car(
                &v.car,
                v.half_extents,
            );
            view.node_08 = v.locator.track.node_00;
            return Some(view);
        }
        let (true, Some(sim)) = (self.sim_mode, self.sim_car.as_ref()) else {
            return None;
        };
        let (center, half) = self
            .car_collision_box
            .unwrap_or((Vec3::ZERO, FALLBACK_HALF_EXTENTS));
        let adapter = self
            .car_render
            .as_ref()
            .map(|r| car_chassis_adapter_body(sim, r))
            .unwrap_or(Vec3::ZERO);
        Some(camera_car_from_sim(sim, center + adapter, half))
    }

    /// Steps the original camera at 64 Hz and builds this frame's view from it.
    fn update_original_camera(&mut self, dt: f32) {
        use nfs_assets::physics::original_adapter::from_original;
        let Some(car) = self.camera_car() else {
            return;
        };
        // No track nodes or ceilings yet: flat slope, no clamp (approximation). The
        // original vehicle model steps the camera in its scheduler.
        if !self.original_active() {
            // The prototype car moves per frame; the 64 Hz camera steps see it where it was at
            // the step's time (A106).
            let prev = self.proto_prev_car.replace(car).unwrap_or(car);
            let mut states = self.proto_view.take();
            let mut steps = Vec::new();
            self.player_camera.advance_sampled(
                dt,
                |f| nfs_assets::render_interp::blend_car_view(&prev, &car, f),
                &mut camera_world(self.road_surface.as_ref(), self.original_ai_track.as_ref().map(|t| &t.nodes)),
                |c, car| steps.push(c.peek_view(car.pos_330)),
            );
            let current = self.player_camera.peek_view(car.pos_330);
            let st = states.get_or_insert_with(|| nfs_assets::render_interp::ViewStates::new(current));
            for v in steps {
                st.push(v);
            }
            st.alpha = self.player_camera.fraction();
            self.proto_view = states;
        } else {
            self.proto_view = None;
            self.proto_prev_car = None;
        }
        if self.camera.mode != CameraMode::Drive {
            return;
        }
        if let Some((eye, target)) = self.debug_look {
            self.camera.use_world_view();
            self.camera.drive_fov = 60.0;
            self.camera.drive_pos = eye;
            self.camera.drive_target = target;
            return;
        }
        if self.free_camera {
            self.camera.use_world_view();
            self.camera.drive_fov = 55.0;
            let target = match (self.original_active(), &self.drawn_states) {
                (true, Some(d)) => d.car_pose().position,
                _ => car.pos_330,
            };
            self.camera.drive_target = from_original(target);
            return;
        }
        let mut view = self.player_camera.view(car.pos_330);
        if let (true, Some(d)) = (self.original_active(), &self.drawn_states) {
            view = d.camera_view();
        } else if let Some(d) = &self.proto_view {
            view = d.camera_view();
        }
        if self.side_view_deg != 0.0 {
            let pivot = match (self.original_active(), &self.drawn_states) {
                (true, Some(d)) => d.car_pose().position,
                _ => car.pos_330,
            };
            view = swing_view(&view, pivot, self.side_view_deg);
        }
        apply_original_view(&mut self.camera, &view);
    }

    /// Shift+V (debug): drive view off, swung `SIDE_VIEW_DEG` one way, then the other. Returns the angle.
    pub fn cycle_side_view(&mut self) -> f32 {
        self.side_view_deg = match self.side_view_deg {
            a if a == 0.0 => SIDE_VIEW_DEG,
            a if a > 0.0 => -SIDE_VIEW_DEG,
            _ => 0.0,
        };
        self.side_view_deg
    }

    /// Name of the drive camera shown in the HUD.
    pub fn camera_name(&self) -> String {
        if self.sim_mode && self.sim_car.is_some() {
            if self.free_camera {
                return "Free".into();
            }
            return self.player_camera.name().into();
        }
        match self.car.as_ref().map(|c| c.view_mode) {
            Some(crate::arcade::DriveViewMode::Bumper) => "Bumper".into(),
            Some(crate::arcade::DriveViewMode::Free) => "Free".into(),
            _ => "Chase".into(),
        }
    }

    /// Held camera keys of this frame (B = `I_LOOKBEHIND`, `fe.txt`): the look flags
    /// `Race_MainLoop` 0x4152e0 reads as levels each poll (`camera::input`, verified). The
    /// cameras use them as recorded: TailCam/HeliCam jump to the mirrored front point and
    /// look back at the car, the cockpit cams turn the look angle to 180° (`re/camera.md`).
    /// Read once per frame like the drive keys (A200). The chase/heli eye flips within one
    /// 64 Hz step both ways (recorded), so there a change restarts the render blend and the
    /// flip is not interpolated through the car (A296); the cockpit turn is animated by the
    /// original (a quarter of the rest per step) and stays blended. Not called while paused:
    /// the original keeps the flags in the pause menu.
    pub fn set_camera_keys(&mut self, keys: nfs_assets::camera::CameraKeys) {
        let look = nfs_assets::camera::look_keys(keys.interface_word());
        if self.player_camera.keys != look {
            self.player_camera.keys = look;
            if !self.player_camera.is_in_car() {
                self.drawn_states = None;
                self.proto_view = None;
            }
        }
    }

    /// C key: in 6 DOF driving the original cycle (`Camera_Cycle` over the Options →
    /// Kameras defaults BumperCam, BumperCam2, TailCam0, TailCam1, with the settle period), otherwise the arcade views. Leaves the
    /// free camera. Returns the new camera name.
    pub fn cycle_car_view(&mut self) -> String {
        if let Some(car) = self.camera_car() {
            self.free_camera = false;
            self.player_camera
                .cycle(&car, &mut camera_world(self.road_surface.as_ref(), self.original_ai_track.as_ref().map(|t| &t.nodes)));
            self.drawn_states = None;
            self.proto_view = None;
            if self.camera.mode == CameraMode::Drive {
                let view = self.player_camera.view(car.pos_330);
                apply_original_view(&mut self.camera, &view);
            }
        } else if let Some(car) = &mut self.car {
            car.cycle_view_mode();
            if self.camera.mode == CameraMode::Drive {
                self.camera.drive_pos = car.camera_eye;
                self.camera.drive_target = car.camera_target;
            }
        }
        self.camera_name()
    }

    /// V key (debug): free camera on/off. The eye stays where it is and keeps looking at the
    /// car; the original camera keeps stepping underneath.
    pub fn toggle_free_camera(&mut self) -> bool {
        self.free_camera = !self.free_camera;
        self.free_camera
    }

    pub fn cycle_car_paint(&mut self) -> usize {
        if let (Some(car), Some(car_render)) = (&mut self.car, &mut self.car_render) {
            let color_idx = car.cycle_paint();
            let color = crate::car_mesh::CAR_COLORS[color_idx];
            let material_uniform = [
                color[0],
                color[1],
                color[2],
                color[3],
                alpha_mode_code(AlphaMode::Opaque),
                0.0,
                0.0,
                0.0,
            ];
            self.queue.write_buffer(
                &car_render.materials[crate::car_mesh::MAT_BODY].color_buffer,
                0,
                bytemuck::cast_slice(&material_uniform),
            );
            color_idx
        } else {
            0
        }
    }

    pub fn get_car_speed_kmh(&self) -> f32 {
        if let Some(v) = self
            .original_vehicle
            .as_ref()
            .filter(|_| self.original_active())
        {
            return Self::original_speed_kmh(&v.car);
        }
        if let (true, Some(tel)) = (self.sim_mode, &self.sim_telemetry) {
            return tel.speed_kmh;
        }
        self.car.as_ref().map(|c| c.speed_kmh()).unwrap_or(0.0)
    }

    pub fn get_car_gear(&self) -> i32 {
        if let Some(v) = self
            .original_vehicle
            .as_ref()
            .filter(|_| self.original_active())
        {
            return v.hud_gear();
        }
        if let (true, Some(tel)) = (self.sim_mode, &self.sim_telemetry) {
            return tel.current_gear;
        }
        self.car.as_ref().map(|c| c.gear).unwrap_or(0)
    }

    pub fn get_car_rpm(&self) -> f32 {
        if let Some(v) = self
            .original_vehicle
            .as_ref()
            .filter(|_| self.original_active())
        {
            return (v.car.rpm_db4 / 7000.0).clamp(0.0, 1.0);
        }
        if let (true, Some(tel)) = (self.sim_mode, &self.sim_telemetry) {
            return (tel.engine_rpm / 7000.0).clamp(0.0, 1.0);
        }
        self.car.as_ref().map(|c| c.rpm).unwrap_or(0.0)
    }

    /// Engine RPM (not normalised). Without the SIM model the arcade RPM fraction is scaled by 7000.
    pub fn get_car_engine_rpm(&self) -> f32 {
        if let Some(v) = self
            .original_vehicle
            .as_ref()
            .filter(|_| self.original_active())
        {
            return v.car.rpm_db4.max(0.0);
        }
        if let (true, Some(tel)) = (self.sim_mode, &self.sim_telemetry) {
            return tel.engine_rpm.max(0.0);
        }
        self.car.as_ref().map(|c| c.rpm * 7000.0).unwrap_or(0.0)
    }

    /// Original race HUD telemetry: `[speed_ec4 m/s, engine_rpm, gear_raw, redline_rpm,
    /// damage x9]`. `speed_ec4` is the original car+0xec4 (VA 0x40eec0):
    /// `max(|vx|,|vz|) + 0.25*min(|vx|,|vz|)` of the world velocity. `gear_raw` is the
    /// car+0xd82 encoding (0 R, 1 N, 2.. 1st..). Damage is car+0x4e4..0x504, 9 zones (VA 0x422470)
    /// for the original model, zeros otherwise.
    pub fn get_hud_telemetry(&self) -> Vec<f32> {
        let mut damage = [0.0f32; 9];
        let (vx, vz, gear_raw);
        if let Some(v) = self
            .original_vehicle
            .as_ref()
            .filter(|_| self.original_active())
        {
            vx = v.car.velocity_33c[0];
            vz = v.car.velocity_33c[2];
            gear_raw = v.car.gear_d82 as f32;
            damage.copy_from_slice(&v.car.damage_4e4[..9]);
        } else if let (true, Some(sim)) = (self.sim_mode, &self.sim_car) {
            vx = sim.body.linear_velocity.x;
            vz = sim.body.linear_velocity.z;
            gear_raw = (self.get_car_gear() + 1).max(0) as f32;
        } else {
            let fwd = self.car.as_ref().map(|c| c.forward());
            let ms = self.get_car_speed_kmh() / 3.6;
            vx = fwd.map(|f| f.x * ms).unwrap_or(0.0);
            vz = fwd.map(|f| f.z * ms).unwrap_or(0.0);
            gear_raw = (self.get_car_gear() + 1).max(0) as f32;
        }
        // `car+0xec4` (0x40eec0, recorded: tests/original_hud_speed.rs).
        let speed = nfs_assets::cockpit::speed_ec4([vx, 0.0, vz]);
        let mut out = vec![
            speed,
            self.get_car_engine_rpm(),
            gear_raw,
            self.get_car_redline_rpm(),
        ];
        out.extend_from_slice(&damage);
        out
    }

    /// Race standings as a JSON array, one object per participant:
    /// `{"name","slot","player","rank","laps","progress","finished"}` (`slot` is the stable
    /// grid slot, 0 = player, i + 1 = AI i, the index of the car markers and paints, whereas
    /// the array itself is in rank order; `finished` is the total time in seconds or null). Empty array without a race.
    pub fn get_race_standings_json(&self) -> String {
        let Some(session) = &self.race_session else {
            return "[]".to_string();
        };
        let items: Vec<String> = session
            .participants
            .iter()
            .map(|p| {
                let name: String = p
                    .name
                    .chars()
                    .flat_map(|c| match c {
                        '"' => "\\\"".chars().collect::<Vec<_>>(),
                        '\\' => "\\\\".chars().collect(),
                        c if (c as u32) < 0x20 => " ".chars().collect(),
                        c => vec![c],
                    })
                    .collect();
                let fin = match p.total_time_secs {
                    Some(t) if t.is_finite() => format!("{t}"),
                    _ => "null".to_string(),
                };
                let progress = if p.distance_along_track.is_finite() {
                    p.distance_along_track
                } else {
                    0.0
                };
                format!(
                    "{{\"name\":\"{}\",\"slot\":{},\"player\":{},\"rank\":{},\"laps\":{},\"progress\":{},\"finished\":{}}}",
                    name, p.id, p.is_player, p.current_position, p.laps_completed, progress, fin
                )
            })
            .collect();
        format!("[{}]", items.join(","))
    }

    /// HUD track map: 4 header floats (bounding box centre x, z, extent, 1 for a
    /// circuit) then line segments `x0, z0, x1, z1` in engine world units. Built from the
    /// node graph as `HTrackMap_BuildOutline` 0x432230 builds it (one polyline per
    /// section plus junction connectors); without a node graph (A87) the `.lsp`
    /// racing line of the course, one polyline.
    pub fn get_course_map(&self) -> Vec<f32> {
        use nfs_assets::race::track_map::TrackMap;
        if let Some(t) = self.original_ai_track.as_ref() {
            let n = &t.nodes.nodes;
            if n.len() >= 2 {
                let m = TrackMap::build(&t.nodes);
                let (a, b) = (n[0].pos_04, n[n.len() - 1].pos_04);
                let closed = ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt() < 100.0;
                // Node coordinates are the original's; the engine world has z negated
                // (`from_original`), like the car markers.
                let mut out = vec![m.centre[0] as f32, -(m.centre[1] as f32), m.extent, closed as u8 as f32];
                out.extend(m.segments().iter().flat_map(|s| [s[0], -s[1], s[2], -s[3]]));
                return out;
            }
        }
        let Some(c) = self.track_course.as_ref() else {
            return Vec::new();
        };
        let pts: Vec<[f32; 2]> = c.waypoints.iter().map(|w| [w.position[0], w.position[2]]).collect();
        if pts.len() < 3 {
            return Vec::new();
        }
        let (mut x0, mut x1, mut z0, mut z1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for p in &pts {
            x0 = x0.min(p[0]);
            x1 = x1.max(p[0]);
            z0 = z0.min(p[1]);
            z1 = z1.max(p[1]);
        }
        let (a, b) = (pts[0], pts[pts.len() - 1]);
        let closed = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt() < 100.0;
        let mut out = vec![(x0 + x1) / 2.0, (z0 + z1) / 2.0, (x1 - x0).max(z1 - z0), closed as u8 as f32];
        for w in pts.windows(2) {
            out.extend([w[0][0], w[0][1], w[1][0], w[1][1]]);
        }
        out
    }

    /// Car markers, 8 floats per car, player first then AI:
    /// `x, z, forward_x, forward_z, half_width, half_length, is_player, paint index or -1`.
    /// Half extents come from the original car `+0x3a8` when the original model drives,
    /// else 0.9 / 2.1.
    pub fn get_car_markers(&self) -> Vec<f32> {
        let mut out = Vec::new();
        let (mut hw, mut hl) = (0.9f32, 2.1f32);
        if let Some(v) = self
            .original_vehicle
            .as_ref()
            .filter(|_| self.original_active())
        {
            hw = v.car.half_extents_3a8[0];
            hl = v.car.half_extents_3a8[2];
        }
        let paint = self
            .car
            .as_ref()
            .map(|c| c.paint_color_idx as f32)
            .unwrap_or(-1.0);
        let pose = if self.sim_mode {
            self.sim_car
                .as_ref()
                .map(|s| (s.body.position, s.body.forward()))
        } else {
            self.car.as_ref().map(|c| (c.pos, c.forward()))
        };
        if let Some((p, f)) = pose {
            out.extend_from_slice(&[p.x, p.z, f.x, f.z, hw, hl, 1.0, paint]);
        }
        for ai in &self.ai_opponents {
            out.extend_from_slice(&[
                ai.position[0],
                ai.position[2],
                ai.forward[0],
                ai.forward[2],
                0.9,
                2.1,
                0.0,
                -1.0,
            ]);
        }
        out
    }

    /// SIM redline RPM of the loaded car (7000 when the arcade car is driven).
    /// Car state for the tyre sounds as 16 floats (`tyre_audio::inputs_from_slice`): skids of
    /// the front and rear pairs, `+0x78`, height, ground normal, surface, `+0x540`, tyre type,
    /// `+0x52c` bit 4, forward speed, rpm, redline, wheels off, `res+0xc == 1`. The original
    /// model gives its own fields; the 6 DOF prototype gives equivalents (approximations A108,
    /// A112); the arcade car makes no tyre sounds.
    pub fn get_tyre_sound_inputs(&self) -> Vec<f32> {
        if let Some(v) = self
            .original_vehicle
            .as_ref()
            .filter(|_| self.original_active())
        {
            let c = &v.car;
            let skid = |i: usize| c.wheels[i].tyre.skid_b8;
            return vec![
                skid(0),
                skid(1),
                skid(2),
                skid(3),
                c.track.dist_78,
                c.height_424,
                c.ground_up_3a0,
                (c.body_surface_2c & 0xf) as f32,
                (c.field_540 != 0) as u8 as f32,
                c.specs.tyre_type_1c0 as f32,
                (c.flags_52c & 4 != 0) as u8 as f32,
                c.vel_fwd_d60(),
                c.rpm_db4,
                c.specs.redline_94,
                (c.wheels_off_418 > 5) as u8 as f32,
                1.0,
            ];
        }
        let (true, Some(tel), Some(sim)) = (self.sim_mode, &self.sim_telemetry, &self.sim_car)
        else {
            return Vec::new();
        };
        let moving = tel.speed_mps.abs() > 2.0;
        let skid = |i: usize| -> f32 {
            if !moving || !tel.wheels_in_contact[i] {
                return 0.0;
            }
            let angle = ((tel.wheel_slip_angles[i].abs() - 0.14) / 0.20).clamp(0.0, 1.0);
            let ratio = ((tel.wheel_slip_ratios[i].abs() - 0.25) / 0.5).clamp(0.0, 1.0);
            angle.max(ratio)
        };
        let surface = match (self.player_pose(), self.road_surface.as_ref()) {
            (Some((pos, _)), Some(road)) => road
                .query(pos.x, pos.z, pos.y, 2.0, 6.0)
                .map_or(0, |h| h.flags_word_a.map_or(1, |f| (f & 0xf) as i32)),
            _ => 1,
        };
        let airborne = !tel.wheels_in_contact.iter().any(|&c| c);
        vec![
            skid(0),
            skid(1),
            skid(2),
            skid(3),
            0.0,
            if airborne { 1.0 } else { 0.0 },
            1.0,
            surface as f32,
            0.0,
            0.0,
            0.0,
            tel.speed_mps,
            tel.engine_rpm,
            sim.powertrain.redline_rpm,
            0.0,
            1.0,
        ]
    }

    pub fn get_car_redline_rpm(&self) -> f32 {
        if let Some(v) = self
            .original_vehicle
            .as_ref()
            .filter(|_| self.original_active())
        {
            return v.car.specs.redline_94;
        }
        if let (true, Some(sim)) = (self.sim_mode, &self.sim_car) {
            return sim.powertrain.redline_rpm;
        }
        7000.0
    }

    /// Current drive camera for the engine sound: 0 Chase, 1 Bumper (in-car), 2 Free (other
    /// exterior views). The original cameras map TailCam to Chase, BumperCam/BumperCam2 to
    /// Bumper and HeliCam to Free.
    pub fn get_car_view(&self) -> u32 {
        if self.sim_mode && self.sim_car.is_some() {
            return match self.player_camera.id() {
                _ if self.free_camera => 2,
                0 | 1 => 1,
                2..=4 => 0,
                _ => 2,
            };
        }
        match self.car.as_ref().map(|c| c.view_mode) {
            Some(crate::arcade::DriveViewMode::Bumper) => 1,
            Some(crate::arcade::DriveViewMode::Free) => 2,
            _ => 0,
        }
    }

    pub fn get_car_wheel_render_state(&self) -> Vec<f32> {
        let (Some(sim), Some(car_render)) = (&self.sim_car, &self.car_render) else {
            return Vec::new();
        };
        let adapter = car_chassis_adapter_body(sim, car_render);
        let mut state = Vec::with_capacity(3 + car_render.wheels.len() * 9);
        state.extend_from_slice(&adapter.to_array());
        for wheel in &car_render.wheels {
            let world_center = prototype_wheel_world_matrix(
                sim,
                wheel.wheel_index,
                wheel.source_center,
                adapter,
            )
            .map(|matrix| matrix.transform_point3(Vec3::ZERO))
            .unwrap_or(Vec3::ZERO);
            state.extend_from_slice(&[
                wheel.wheel_index as f32,
                wheel.source_center.x,
                wheel.source_center.y,
                wheel.source_center.z,
                wheel.radius,
                world_center.x,
                world_center.y,
                world_center.z,
                wheel.mesh_indices.len() as f32,
            ]);
        }
        state
    }

    pub fn get_car_wheel_visuals(&self) -> Vec<f32> {
        let (Some(sim), Some(car_render)) = (&self.sim_car, &self.car_render) else {
            return Vec::new();
        };
        if car_render.wheels.len() != 4 {
            return Vec::new();
        }
        let adapter = car_chassis_adapter_body(sim, car_render);
        let mut visuals = Vec::with_capacity(4 * 16);
        for wheel_index in 0..4 {
            let Some(wheel) = car_render
                .wheels
                .iter()
                .find(|wheel| wheel.wheel_index == wheel_index)
            else {
                return Vec::new();
            };
            let Some(wheel_matrix) = prototype_wheel_world_matrix(
                sim,
                wheel.wheel_index,
                wheel.source_center,
                adapter,
            ) else {
                return Vec::new();
            };
            let render_matrix = wheel_matrix * Mat4::from_translation(-wheel.source_center);
            visuals.extend_from_slice(&render_matrix.to_cols_array());
        }
        visuals
    }

    pub fn get_car_wheel_mesh_count(&self) -> u32 {
        self.car_render
            .as_ref()
            .map(|car_render| {
                car_render
                    .wheels
                    .iter()
                    .map(|wheel| wheel.mesh_indices.len() as u32)
                    .sum()
            })
            .unwrap_or(0)
    }

    /// Original collision passes due this frame (32 Hz), on the player car
    /// and the AI cars. See nfs_assets::race::original_collision.
    /// Starts the crate animations of the smashes the last collision passes found.
    fn process_smash_events(&mut self) {
        // A172: the baked smash animation's rate and placement are still inferred.
        if !cfg!(feature = "experimental-original-port") {
            self.smash_events.clear();
            return;
        }
        for event in std::mem::take(&mut self.smash_events) {
            if let Some(i) = self
                .smashables
                .iter()
                .position(|s| s.object_index == event.object_index)
            {
                self.crate_smash.smash(
                    i,
                    self.smash_clock,
                    event.speed,
                    &self.smashables,
                    &self.smash_props,
                );
            }
        }
    }

    fn run_original_collision(&mut self, dt: f32) {
        use nfs_assets::physics::original_adapter::apply_pair_car_to_sim;
        use nfs_assets::race::original_collision::{
            apply_barrier_state, apply_pair_car_to_ai, barrier_state,
        };
        let passes = self.collision_clock.advance(dt);
        let wheel_points_for_objects = self.original_wheel_points();
        let (Some(sim), Some((center, half))) = (self.sim_car.as_mut(), self.car_collision_box)
        else {
            return;
        };
        let adapter = self
            .car_render
            .as_ref()
            .map(|r| car_chassis_adapter_body(sim, r))
            .unwrap_or(Vec3::ZERO);
        let surface = self
            .road_surface
            .as_ref()
            .filter(|s| s.uses_original_support());
        let wheel_points = wheel_points_for_objects;
        for _ in 0..passes {
            let mut cars =
                build_collision_pair_cars(sim, &self.ai_opponents, center, adapter, half);
            let n_cars = cars.len();
            let awake = if cfg!(feature = "experimental-original-port") {
                self.smack_world.awake()
            } else {
                Vec::new()
            };
            cars.extend(
                awake
                    .iter()
                    .map(|&i| self.smack_world.bodies[i].car.pair.clone()),
            );
            let before = cars.clone();
            let owner = &mut self.body_support_owner;
            let contacts = &mut self.spark_contacts;
            let mut world = self.track_world.as_mut()
                .filter(|_| cfg!(feature = "experimental-original-port"));
            let events = &mut self.smash_events;
            nfs_assets::race::original_collision::collide_pass_with(&mut cars, &mut self.pair_globals, |index, car, globals| {
                // AI cars are kinematic and follow the course: no barrier or
                // object pass (approximations A6, A173). The object pass
                // follows the edge pass [VA 0x498ff0].
                if index != 0 {
                    return;
                }
                if let Some(surface) = surface {
                    let mut state = barrier_state(car);
                    if let Ok(Some(hit)) =
                        surface.original_barrier_contact(&mut state, car.extents_3a8, owner)
                    {
                        apply_barrier_state(car, &state);
                        contacts.push(SparkContact {
                            impact: hit.magnitude,
                            point: hit.point,
                            velocity: state.velocity_33c,
                        });
                    }
                }
                if let Some(world) = world.as_deref_mut() {
                    let mut o = nfs_assets::physics::original_track_pass::object_car_from_pair(
                        car,
                        &wheel_points,
                    );
                    world.pass(&mut o, globals, events);
                    *car = o.pair;
                }
            });
            if cars[0] != before[0] {
                apply_pair_car_to_sim(sim, &before[0], &cars[0]);
                // The original pair/barrier response doesn't touch wheels; the
                // 6 DOF body needs them matched (approximation A2).
                sim.sync_wheel_spin_to_body();
            }
            for (i, ai) in self.ai_opponents.iter_mut().enumerate() {
                apply_pair_car_to_ai(ai, &before[i + 1], &cars[i + 1]);
            }
            for (k, &i) in awake.iter().enumerate() {
                let body = &mut self.smack_world.bodies[i];
                body.car.pair = cars[n_cars + k].clone();
                body.update_world_points();
            }
        }
    }

    /// Runs the smackable objects' own steps and returns nothing; the
    /// pair collisions with them happen in the collision passes.
    fn advance_smackables(&mut self, dt: f32) {
        if !cfg!(feature = "experimental-original-port") {
            return;
        }
        use nfs_assets::physics::original_adapter::to_original;
        if self.smack_world.bodies.is_empty() {
            return;
        }
        let mut cars: Vec<[f32; 3]> = Vec::new();
        if let Some(v) = self.original_vehicle.as_ref().filter(|_| self.original_active()) {
            cars.push(v.car.position_330);
        } else if let Some(sim) = &self.sim_car {
            cars.push(to_original(sim.body.position));
        }
        cars.extend(
            self.ai_opponents
                .iter()
                .map(|a| to_original(Vec3::from(a.position))),
        );
        let surface = self.road_surface.as_ref();
        let owners = &mut self.smack_owners;
        let mut ground = |p: [f32; 3]| {
            surface.and_then(|surface| {
                use nfs_assets::physics::original_vehicle::ground::{GroundQuery, RoadGround};
                RoadGround { surface, owners }.wheel_ground(0, p)
            })
        };
        self.smack_world
            .advance(dt, &cars, &mut ground, &mut self.pair_globals);
    }

    /// Draw calls of the smackable objects at their poses.
    /// Animated scenery (`WAnimBundle` 0x4777f0): each article's `CamAnim` player started at
    /// the scene build, so in a race its clock is `g_SchedStep` (0 at the countdown start, A29
    /// timing); outside a race the wall clock at 64 steps/s. Pose from `0x470e90`/`0x470f70`
    /// (looping, 0.1 s per key): `world = local * rows + pos` in original coordinates.
    fn scenery_draws(&self) -> Vec<PropDraw> {
        use glam::{Mat4, Vec4};
        if self.animated_scenery.is_empty() {
            return Vec::new();
        }
        let steps = self.scenery_steps();
        let flip = Mat4::from_scale(Vec3::new(1.0, 1.0, -1.0));
        self.animated_scenery
            .iter()
            .filter_map(|a| {
                let (rows, pos) = nfs_assets::camera::anim::sample_scenery(&a.keys, steps)?;
                let m = Mat4::from_cols(
                    Vec3::from(rows[0]).extend(0.0),
                    Vec3::from(rows[1]).extend(0.0),
                    Vec3::from(rows[2]).extend(0.0),
                    Vec4::new(pos[0], pos[1], pos[2], 1.0),
                );
                Some(PropDraw {
                    model: flip * m * flip,
                    mesh_range: a.meshes.clone(),
                })
            })
            .collect()
    }

    /// Clock of the scenery players: the race `g_SchedStep`, else the wall clock at 64 Hz.
    fn scenery_steps(&self) -> i32 {
        if self.race_session.is_some() && !self.is_mission_mode {
            self.original_race_sched()
        } else {
            (animation_seconds() * 64.0).rem_euclid(1.0e8) as i32
        }
    }

    /// See `browser::debug_scenery`.
    pub fn debug_scenery(&self) -> Vec<f32> {
        let mut out = vec![
            self.animated_scenery.len() as f32,
            self.meshes.len() as f32,
            self.scenery_steps() as f32,
        ];
        for d in self.scenery_draws() {
            let t = d.model.w_axis;
            out.extend([
                d.mesh_range.start as f32,
                d.mesh_range.len() as f32,
                t.x,
                t.y,
                t.z,
                d.model.x_axis.x,
                d.model.x_axis.z,
            ]);
        }
        out
    }

    fn smack_draws(&self) -> Vec<PropDraw> {
        use glam::{Mat3, Mat4};
        let flip = Mat4::from_scale(Vec3::new(1.0, 1.0, -1.0));
        self.smack_props
            .iter()
            .zip(&self.smack_world.bodies)
            .map(|(prop, body)| {
                let cols = |a: [[f32; 3]; 3]| {
                    Mat3::from_cols(Vec3::from(a[0]), Vec3::from(a[1]), Vec3::from(a[2]))
                };
                let home = cols(prop.record.axes);
                let pair = &body.car.pair;
                let now = cols([pair.axis_r_364, pair.axis_u_370, pair.axis_f_37c]);
                let model = if body.moved || pair.position_330 != prop.record.position {
                    let rot = Mat4::from_mat3(now * home.transpose());
                    flip * Mat4::from_translation(Vec3::from(pair.position_330))
                        * rot
                        * Mat4::from_translation(-Vec3::from(prop.record.position))
                        * flip
                } else {
                    Mat4::IDENTITY
                };
                PropDraw {
                    model,
                    mesh_range: prop.meshes.clone(),
                }
            })
            .collect()
    }

    /// Whether the original vehicle model drives the player car now (6 DOF driving, `O`
    /// switched on, and an original car built from the car's `.sim`).
    pub fn original_active(&self) -> bool {
        self.sim_mode
            && self.vehicle_model == nfs_assets::physics::original_vehicle::VehicleModel::Original
            && self.original_vehicle.is_some()
            && self.sim_car.is_some()
    }

    fn collision_box_or_fallback(&self) -> (Vec3, [f32; 3]) {
        self.car_collision_box
            .unwrap_or((Vec3::ZERO, FALLBACK_HALF_EXTENTS))
    }

    /// Ground points of the drawn car's wheels (wheel centre minus radius) relative to the
    /// collision box centre, in the original car axes (R, U, F) and the body point order of
    /// `0x49abc0`: FL, FR, RL, RR (picked by position, `original_wheel_index`). Without wheel
    /// meshes: points inside the box at its bottom.
    fn original_wheel_points(&self) -> [[f32; 3]; 4] {
        let (center, half) = self.collision_box_or_fallback();
        let (x, z) = (half[0] - 0.1, half[2] * 0.6);
        let mut points = [
            [-x, -half[1], z],
            [x, -half[1], z],
            [-x, -half[1], -z],
            [x, -half[1], -z],
        ];
        if let Some(render) = &self.car_render {
            for w in &render.wheels {
                let p = w.source_center - Vec3::Y * w.radius - center;
                points[original_wheel_index(p)] = [p.x, p.y, -p.z];
            }
        }
        points
    }

    /// The car model's body points (CRP `BndP`, `Car_ReadTpgCameraKeys` 0x441a10) relative
    /// to the collision box centre in the original car axes (R, U, F), with the same
    /// mapping as [`Self::original_wheel_points`]. Empty without a model.
    fn original_body_points(&self) -> Vec<[f32; 3]> {
        let (center, _) = self.collision_box_or_fallback();
        self.car_body_points
            .iter()
            .map(|&q| {
                let p = q - center;
                [p.x, p.y, -p.z]
            })
            .collect()
    }

    /// Rebuilds the original car from the loaded `.sim` and the drawn car (box, wheels).
    fn rebuild_original_vehicle(&mut self) {
        use nfs_assets::physics::original_vehicle::OriginalVehicle;
        let Some((bytes, model)) = &self.original_sim else {
            self.original_vehicle = None;
            return;
        };
        let (_, half) = self.collision_box_or_fallback();
        // The career tuning hand-off is recorded up to the resource words (`Fe_ApplyRecord`
        // 0x4b4b80); that the FE keys are applied after fe.txt (0x4b4dfe) is read, so it is
        // gated (evidence gate, A30).
        let fe_tuning = if cfg!(feature = "experimental-original-port") { self.original_fe_tuning.as_ref() } else { None };
        self.original_vehicle = OriginalVehicle::from_sim_with_tuning(
            bytes,
            model,
            half,
            self.original_wheel_points(),
            self.car_setup,
            self.original_parts.as_deref().unwrap_or(&[]),
            fe_tuning,
        )
        .ok();
        let body = self.original_body_points();
        if let Some(v) = &mut self.original_vehicle {
            if let Some((ids, zones, wear)) = self.original_race_start {
                v.set_race_start(ids, zones, wear);
            }
            v.set_body_points(&body);
            v.car.flags_52c |= 4;
        }
        self.sync_original_from_sim(false);
    }

    /// Chassis adapter offset of the 6 DOF body (see `car_chassis_adapter_body`).
    fn sim_adapter(&self) -> Vec3 {
        match (&self.sim_car, &self.car_render) {
            (Some(sim), Some(render)) => car_chassis_adapter_body(sim, render),
            _ => Vec3::ZERO,
        }
    }

    /// Puts the original car where the 6 DOF body is (box centre, axes, velocity, angular
    /// velocity; with `with_gear` also gear and rpm) and on the ground there.
    fn sync_original_from_sim(&mut self, with_gear: bool) {
        use nfs_assets::physics::original_vehicle::{FlatGround, RoadGround};
        let (center, _) = self.collision_box_or_fallback();
        let adapter = self.sim_adapter();
        let (Some(sim), Some(v)) = (self.sim_car.as_ref(), self.original_vehicle.as_mut()) else {
            return;
        };
        let (centre, axes, velocity, angular) =
            original_pose_from_body(&sim.body, center + adapter);
        let mut owners = Default::default();
        match self.road_surface.as_ref() {
            Some(surface) => v.set_pose(
                centre,
                axes,
                velocity,
                angular,
                &mut RoadGround {
                    surface,
                    owners: &mut owners,
                },
            ),
            None => v.set_pose(
                centre,
                axes,
                velocity,
                angular,
                &mut FlatGround {
                    height: 0.0,
                    surface: nfs_assets::physics::original_vehicle::ground::LEGACY_SURFACE,
                },
            ),
        }
        v.owners = owners;
        if with_gear {
            v.set_gear(
                (sim.powertrain.current_gear + 1).clamp(0, i8::MAX as i32) as i8,
                sim.powertrain.current_rpm,
            );
        }
    }

    /// Mirrors the original car into the 6 DOF body (pose, velocity, angular velocity, gear,
    /// rpm), so the code reading the body (camera fallback, triggers, course progress, pose
    /// telemetry) follows it and the prototype continues from there after a switch. HUD
    /// telemetry comes from the original car.
    fn sync_sim_from_original(&mut self, switching: bool) {
        use nfs_assets::physics::original_adapter::angular_from_original;
        let (center, _) = self.collision_box_or_fallback();
        let adapter = self.sim_adapter();
        let (Some(sim), Some(v)) = (self.sim_car.as_mut(), self.original_vehicle.as_ref()) else {
            return;
        };
        let car = &v.car;
        set_body_from_original(&mut sim.body, car, center + adapter);
        sim.powertrain.current_gear = v.hud_gear();
        sim.powertrain.current_rpm = car.rpm_db4.max(sim.powertrain.idle_rpm);
        if switching {
            sim.prev_linear_velocity = sim.body.linear_velocity;
            sim.sync_wheel_spin_to_body();
        }
        let mut tel = sim.telemetry(&nfs_assets::physics::VehicleControls::default());
        tel.speed_mps = car.vel_fwd_d60();
        tel.speed_kmh = Self::original_speed_kmh(car);
        tel.engine_rpm = car.rpm_db4;
        tel.current_gear = v.hud_gear();
        tel.yaw_rate_rad_s = angular_from_original(car.angular_388).y;
        self.sim_telemetry = Some(tel);
    }

    /// HUD speed of the original car: `+0x35c` (the original's speed field; the
    /// speedometer's source is not located).
    fn original_speed_kmh(car: &nfs_assets::physics::original_vehicle::OriginalCar) -> f32 {
        car.speed_35c * 3.6
    }

    /// Car setup screen: manual box (`.TRANSMISSION` 0) and the damage option (`Game.Damage`,
    /// `[0x657a2c]`, which also gates the zone damage of collisions). Applied to the original
    /// car at once; the manual box changes the derived drive factors, so the car is rebuilt.
    /// Difficulty, mirror and the opponents' driver skills of the next race (call before
    /// `configure_quick_race`). `skills` is 8 values per opponent.
    pub fn set_race_options(
        &mut self,
        difficulty: i32,
        mirror: bool,
        skills: &[f32],
        player_paint: &[f32],
        opponent_paints: &[f32],
    ) {
        let rgba = |c: &[f32]| -> [f32; 4] { c.try_into().unwrap() };
        self.race_options = RaceOptions {
            difficulty: difficulty.clamp(0, 2),
            mirror,
            opponent_skills: skills
                .chunks_exact(8)
                .map(|c| c.try_into().unwrap())
                .collect(),
            player_paint: (player_paint.len() == 4).then(|| rgba(player_paint)),
            opponent_paints: opponent_paints.chunks_exact(4).map(rgba).collect(),
        };
        self.rebuild_original_ai();
    }

    /// Whether the track record marks the track as point to point (LINEAR_TRACK).
    pub fn set_linear_track(&mut self, linear: bool) {
        self.linear_track = Some(linear);
    }

    /// Original start placement of grid value `grid` (the player has `racers`, the last
    /// opponent 1) on the node graph (`race::original_ai::start`); `None` without a node graph.
    pub fn start_slot(
        &self,
        grid: i32,
        racers: i32,
    ) -> Option<nfs_assets::race::original_ai::start::StartSlot> {
        use nfs_assets::race::original_ai::start;
        let track = self.original_ai_track.as_ref()?;
        let nodes = &track.nodes;
        if nodes.nodes.len() < 2 {
            return None;
        }
        let linear = self
            .linear_track
            .unwrap_or_else(|| !self.track_course.as_ref().is_some_and(|c| c.is_circuit));
        let node = match self.start_trigger {
            Some(t) => start::start_node(nodes, t),
            // `FUN_00410730`: no start trigger: node 1, 50 on a long point-to-point track.
            None if linear && nodes.lap_nodes_04 > 99 => 50,
            None => 1,
        };
        Some(start::slot(nodes, node, track.reverse, linear, racers, grid))
    }

    pub fn set_car_setup(&mut self, manual_box: bool, damage: bool) {
        use nfs_assets::physics::original_vehicle::CarSetup;
        let setup = CarSetup { manual_box, damage };
        let rebuild = setup.manual_box != self.car_setup.manual_box;
        self.car_setup = setup;
        self.pair_globals.damage_on_657a2c = damage;
        if rebuild && self.original_sim.is_some() {
            self.rebuild_original_vehicle();
        } else if let Some(v) = &mut self.original_vehicle {
            v.set_setup(setup);
        }
    }

    /// Gear event for the manual box: +1 SHIFTUP, -1 SHIFTDOWN (`Input_GearRequest 0x413890`).
    pub fn shift_gear(&mut self, direction: i32) {
        use nfs_assets::physics::original_vehicle::controls::{EVENT_SHIFT_DOWN, EVENT_SHIFT_UP};
        if self.car_setup.manual_box && direction != 0 {
            let code = if direction > 0 { EVENT_SHIFT_UP } else { EVENT_SHIFT_DOWN };
            self.pending_shift = (code, 2);
        }
    }

    /// Race (re)start of the original car at the 6 DOF body's spawn pose.
    fn restart_original_vehicle(&mut self) {
        // `Race_Init` 0x414eb0 clears the skid store (0x479dd0) and resets the trackers.
        self.skid_feed = None;
        self.drawn_states = None;
        self.input_record.clear();
        if let Some(v) = &mut self.original_vehicle {
            v.restart();
            // The human car: `0x40f160` sets `+0x52c` bits 0 and 2 (with 0x100) for res+8
            // bit 0; bit 2 enables the finish cut of `Car_ApplyControls` 0x49dd20.
            v.car.flags_52c |= 4;
            self.sync_original_from_sim(false);
        }
        self.rebuild_original_ai();
    }

    /// O key: switch the player car between the prototype and the original vehicle model.
    /// The car continues from its current pose and speed. Without an original car (no
    /// `.sim` loaded) the prototype stays.
    pub fn toggle_vehicle_model(&mut self) -> nfs_assets::physics::original_vehicle::VehicleModel {
        use nfs_assets::physics::original_vehicle::VehicleModel;
        match self.vehicle_model {
            VehicleModel::Prototype if self.original_vehicle.is_some() => {
                self.drawn_states = None;
                self.sync_original_from_sim(true);
                let sched = self.original_race_sched();
                if let Some(v) = &mut self.original_vehicle {
                    v.set_race_clock(sched);
                }
                self.vehicle_model = VehicleModel::Original;
                self.rebuild_original_ai();
            }
            VehicleModel::Prototype => {}
            VehicleModel::Original => {
                self.sync_sim_from_original(true);
                self.sim_telemetry = None;
                self.vehicle_model = VehicleModel::Prototype;
                self.rebuild_original_ai();
            }
        }
        self.vehicle_model
    }

    /// One frame of the original model: the 64 Hz scheduler steps due after `dt`, with the
    /// ground adapter, the original collision pass (player barrier and AI pairs) in the 32 Hz
    /// queue and the player camera on every step. Signed `throttle`: gas forward, brake
    /// backward (the automatic box reverses when stopped).
    fn run_original_vehicle(&mut self, dt: f32, throttle: f32, steer: f32, handbrake: bool) {
        use nfs_assets::physics::original_lcg::OriginalLcg;
        use nfs_assets::physics::original_vehicle::{
            OriginalCar, OriginalVehicle, RoadGround, StepQueue,
            driver::camera_car,
            input_word, scheduler_step,
        };
        use nfs_assets::race::original_collision::{apply_pair_car_to_ai, pair_car_from_ai_original};
        let (center, half) = self.collision_box_or_fallback();
        let mut word = input_word(throttle.max(0.0), (-throttle).max(0.0), steer, handbrake);
        if self.pending_shift.1 > 0 {
            word |= u32::from(self.pending_shift.0) << 3;
            self.pending_shift.1 -= 1;
        }
        if self.original_ai.is_some() {
            // Player and original AI cars in the original order (original_ai_view).
            self.run_original_field(dt, word);
            self.sync_sim_from_original(false);
            return;
        }
        let drawn = self.drawn_states.take();
        let Some(v) = self.original_vehicle.as_mut() else {
            self.drawn_states = drawn;
            return;
        };
        let OriginalVehicle {
            car,
            lcg,
            ground,
            owners,
            locator,
            clock,
            half_extents,
            ..
        } = v;

        struct Queue<'a> {
            surface: Option<&'a nfs_assets::RoadSurface>,
            ground: &'a mut nfs_assets::physics::original_vehicle::GroundAdapter,
            owners: &'a mut [nfs_assets::physics::original_support_owner::OriginalSupportOwner; 4],
            /// `car+8`: track locator and body support owner (also the barrier pass).
            locator: &'a mut nfs_assets::physics::original_vehicle::BodyLocator,
            nodes: Option<&'a nfs_assets::race::original_ai::track::TrackNodes>,
            pair_globals: &'a mut nfs_assets::physics::original_pair::PairGlobals,
            ai: &'a mut [nfs_assets::AiOpponent],
            ai_box: (Vec3, [f32; 3]),
            half: [f32; 3],
            camera: &'a mut nfs_assets::camera::PlayerCamera,
            /// Barrier contacts of the player per collide tick (sparks).
            contacts: &'a mut Vec<SparkContact>,
            /// Track objects and the smashes that start (`Car_CollideTrackObjects`).
            world: Option<&'a mut nfs_assets::physics::original_track_pass::TrackObjectWorld>,
            smack: &'a mut nfs_assets::physics::original_smackable::SmackWorld,
            events: &'a mut Vec<nfs_assets::physics::original_track_pass::SmashEvent>,
            /// The race bookkeeping (`race::finish`), the player alone.
            race: Option<&'a mut nfs_assets::race::finish::RaceTable>,
        }
        impl StepQueue for Queue<'_> {
            fn progress(&mut self, car: &mut OriginalCar) {
                if let (Some(t), Some(nodes)) = (self.race.as_deref_mut(), self.nodes) {
                    let me = (self.locator.track.node_00 as i32, car.vel_ground_d58[2]);
                    t.even_step(car.globals.sched_step_606ac4, &[me], nodes);
                    car.field_b50 = t.cars[0].state_b50;
                }
            }
            fn odd_tail(&mut self, car: &mut OriginalCar) {
                if let Some(t) = self.race.as_deref_mut() {
                    // Speech queue taken as idle (approximation A290).
                    t.odd_step(car.globals.sched_step_606ac4, true);
                }
            }
            fn track_locate(&mut self, car: &mut OriginalCar) {
                if let Some(nodes) = self.nodes {
                    let me = car.position_330;
                    nfs_assets::physics::original_vehicle::track_locate(
                        car,
                        self.locator,
                        nodes,
                        self.surface.and_then(|s| s.original_arena()),
                        &[me],
                    );
                }
            }
            fn ground(&mut self, car: &mut OriginalCar, lcg: &mut OriginalLcg) {
                match self.surface {
                    Some(surface) => self.ground.ground_step(
                        car,
                        &mut RoadGround {
                            surface,
                            owners: self.owners,
                        },
                        lcg,
                    ),
                    None => self.ground.ground_step(
                        car,
                        &mut nfs_assets::physics::original_vehicle::FlatGround {
                            height: 0.0,
                            surface: nfs_assets::physics::original_vehicle::ground::LEGACY_SURFACE,
                        },
                        lcg,
                    ),
                }
            }
            fn collide(&mut self, car: &mut OriginalCar, lcg: &mut OriginalLcg) {
                // AI cars are kinematic (approximation A6): no barrier pass, the player's box.
                let mut ai: Vec<_> = self
                    .ai
                    .iter()
                    .map(|a| pair_car_from_ai_original(a, self.ai_box.0, self.ai_box.1))
                    .collect();
                // Awake smackable objects are cars in the pair test.
                let n_ai = ai.len();
                let awake = if cfg!(feature = "experimental-original-port") {
                    self.smack.awake()
                } else {
                    Vec::new()
                };
                ai.extend(awake.iter().map(|&i| self.smack.bodies[i].car.pair.clone()));
                let before = ai.clone();
                let barrier = self.surface.filter(|s| s.uses_original_support());
                let (half, owner) = (self.half, &mut self.locator.owner);
                let contacts = &mut *self.contacts;
                let objects = self.world.as_deref_mut().map(|w| (w, &mut *self.events));
                nfs_assets::physics::original_vehicle::driver::collide_player_objects(car, half, &mut ai, self.pair_globals, lcg, objects, |state| {
                    let s = barrier?;
                    match s.original_barrier_contact(state, half, owner) {
                        Ok(Some(hit)) => {
                            contacts.push(SparkContact {
                                impact: hit.magnitude,
                                point: hit.point,
                                velocity: state.velocity_33c,
                            });
                            Some(hit.into())
                        }
                        _ => None,
                    }
                });
                for (a, (b, c)) in self.ai.iter_mut().zip(before.iter().zip(&ai)) {
                    apply_pair_car_to_ai(a, b, c);
                }
                for (k, &i) in awake.iter().enumerate() {
                    let body = &mut self.smack.bodies[i];
                    body.car.pair = ai[n_ai + k].clone();
                    body.update_world_points();
                }
            }
            fn camera(&mut self, car: &OriginalCar) {
                let mut view = camera_car(car, self.half);
                view.node_08 = self.locator.track.node_00;
                self.camera.step(&view, &mut camera_world(self.surface, self.nodes));
            }
        }

        let (skid_feed, track_nodes) = (&mut self.skid_feed, self.original_ai_track.as_ref().map(|t| &t.nodes));
        let mut queue = Queue {
            surface: self.road_surface.as_ref(),
            ground,
            owners,
            locator,
            nodes: self.original_ai_track.as_ref().map(|t| &t.nodes),
            pair_globals: &mut self.pair_globals,
            ai: &mut self.ai_opponents,
            ai_box: (center, half),
            half: *half_extents,
            camera: &mut self.player_camera,
            contacts: &mut self.spark_contacts,
            world: self.track_world.as_mut()
                .filter(|_| cfg!(feature = "experimental-original-port")),
            smack: &mut self.smack_world,
            events: &mut self.smash_events,
            race: self.race_table.as_mut(),
        };
        // Starts the camera (end of the race intro) on the first call; no steps.
        let mut view = camera_car(car, *half_extents);
        view.node_08 = queue.locator.track.node_00;
        queue.camera.advance(0.0, &view, &mut camera_world(queue.surface, queue.nodes));
        let sample = |car: &OriginalCar, camera: &nfs_assets::camera::PlayerCamera| {
            (car_pose(car), camera.peek_view(car.position_330))
        };
        let mut states = drawn.unwrap_or_else(|| {
            let (pose, view) = sample(car, queue.camera);
            nfs_assets::render_interp::DrawnStates::new(pose, view)
        });
        for _ in 0..clock.advance(dt) {
            let word = replay_word(
                &mut self.input_record,
                self.replay_words.as_deref(),
                car.globals.sched_step_606ac4,
                word,
            );
            scheduler_step(car, word, lcg, &mut queue);
            if cfg!(feature = "experimental-original-port") {
                skid_step(skid_feed, track_nodes, &[&*car]);
            }
            let (pose, view) = sample(car, queue.camera);
            states.push(pose, view);
        }
        states.alpha = clock.fraction();
        self.drawn_states = Some(states);
        self.sync_sim_from_original(false);
    }

    /// Cycle the debug AI speed cap: none -> 30 km/h -> parked -> none.
    /// Returns the cap in km/h, or a negative value for none.
    pub fn cycle_ai_speed_limit(&mut self) -> f32 {
        self.ai_speed_limit = match self.ai_speed_limit {
            None => Some(30.0 / 3.6),
            Some(limit) if limit > 0.0 => Some(0.0),
            Some(_) => None,
        };
        for ai in &mut self.ai_opponents {
            ai.speed_limit = self.ai_speed_limit;
        }
        self.ai_speed_limit.map_or(-1.0, |limit| limit * 3.6)
    }

    pub fn toggle_collision_model(
        &mut self,
    ) -> nfs_assets::race::original_collision::CollisionModel {
        use nfs_assets::race::original_collision::CollisionModel;
        self.collision_model = match self.collision_model {
            CollisionModel::Prototype => CollisionModel::Original,
            CollisionModel::Original => CollisionModel::Prototype,
        };
        self.collision_clock = Default::default();
        self.collision_model
    }

    /// Debug panel: the original vehicle model is selected.
    pub fn vehicle_model_is_original(&self) -> bool {
        self.vehicle_model == nfs_assets::physics::original_vehicle::VehicleModel::Original
    }

    /// Debug panel: the original collision response is selected.
    pub fn collision_model_is_original(&self) -> bool {
        self.collision_model == nfs_assets::race::original_collision::CollisionModel::Original
    }

    /// Debug panel: AI speed cap in km/h, negative for none.
    pub fn ai_speed_limit_kmh(&self) -> f32 {
        self.ai_speed_limit.map_or(-1.0, |limit| limit * 3.6)
    }

    /// Debug panel: the light switch.
    pub fn lights_on(&self) -> bool {
        self.light_switch
    }

    /// Debug panel: the free camera is on.
    pub fn is_free_camera(&self) -> bool {
        self.free_camera
    }

    /// Debug panel: side view angle in degrees (0 = off).
    pub fn side_view_degrees(&self) -> f32 {
        self.side_view_deg
    }

    pub fn toggle_sim_mode(&mut self) -> bool {
        self.sim_mode = !self.sim_mode;
        self.sim_mode
    }

    pub fn is_sim_mode(&self) -> bool {
        self.sim_mode
    }

    pub fn has_car(&self) -> bool {
        self.car.is_some()
    }

    /// Replace the active physics profile with a parsed original .sim file.
    /// Parse and validate first so malformed input cannot discard the current car.
    /// `sim_name` (the `.sim` file stem) selects the model name `res+0x2a8` of the original
    /// model's SIM derivation (`model_for_sim`); without it the defaults apply.
    pub fn set_car_sim(&mut self, bytes: &[u8], sim_name: Option<&str>) -> Result<(), String> {
        let car = self.car.as_ref().ok_or("No car on the current track")?;
        let mut sim = simulation_from_bytes_at_pose(bytes, car.pos, car.yaw)?;
        self.apply_car_render_wheels_to_sim(&mut sim)?;
        self.sim_car = Some(sim);
        self.sim_telemetry = None;
        let stem = sim_name
            .map(|n| n.rsplit(['/', '\\']).next().unwrap_or(n))
            .map(|n| {
                n.strip_suffix(".sim")
                    .or(n.strip_suffix(".SIM"))
                    .unwrap_or(n)
            })
            .unwrap_or("default");
        let model = nfs_assets::physics::original_vehicle::driver::model_for_sim(stem);
        self.original_sim = Some((bytes.to_vec(), model.to_string()));
        // A new `.sim`: its parts follow (`set_car_parts`), none until then.
        self.original_parts = None;
        self.original_race_start = None;
        self.original_fe_tuning = None;
        self.rebuild_original_vehicle();
        // The original model is the default whenever a `.sim` is loaded (O switches to the
        // prototype for comparison).
        if self.original_vehicle.is_some() {
            self.vehicle_model = nfs_assets::physics::original_vehicle::VehicleModel::Prototype;
            self.toggle_vehicle_model();
        }
        self.ai_performance = nfs_formats::parse_sim(bytes)
            .ok()
            .and_then(|spec| nfs_assets::AiPerformance::from_sim(&spec));
        for ai in &mut self.ai_opponents {
            ai.performance = self.ai_performance;
        }
        Ok(())
    }

    /// Installs the stock parts of catalogue record `record` (`FEData/Data/nfs5.car` index,
    /// the Quick Race car) on the original car, as the original does in every game type: the
    /// front end builds the car object (`OwnedCar_Construct` 0x4ee3b0, stock parts in
    /// `Part_Less` order), `FE_WriteCarConfig` 0x4eeda0 passes the first 20 ids (wear and zones
    /// zero in a Quick Race) and the race loads them (`Car_LoadPartRecords` 0x49c4c0) before
    /// `Sim_DeriveFields` 0x49cb50 applies them. All links recorded. Call after
    /// [`Self::set_car_sim`]; the AI opponents drive a copy of the player's car (A40), so they get
    /// the same parts. Returns the number of filled slots.
    pub fn set_car_parts(&mut self, catalogue: &[u8], parts_table: &[u8], record: usize) -> Result<usize, String> {
        use nfs_game::career::{CarCatalogue, OwnedCar, PartsCatalogue};
        let cars = CarCatalogue::from_bytes(catalogue);
        let rec = cars.records.get(record).ok_or_else(|| format!("no catalogue record {record}"))?;
        let parts = PartsCatalogue::from_bytes(parts_table);
        // Game type 0 (Quick Race): ids only, wear and zones zero.
        let config = OwnedCar::new(rec, [0; 6], &parts, false).race_config(0);
        let loaded = nfs_assets::physics::original_vehicle::load_part_records(&config.part_index, parts_table);
        let filled = loaded.ids_bf8.iter().filter(|&&id| id != 0).count();
        self.original_parts = Some(loaded.slots);
        self.original_race_start = None;
        self.original_fe_tuning = None;
        self.rebuild_original_vehicle();
        self.rebuild_original_ai();
        Ok(filled)
    }

    /// Installs an owned (career garage) car's race keys on the original car: the ids of its
    /// first 20 installed parts, their wear and its ten zone words, as
    /// `OwnedCar::race_config(4)` gives them (`FE_WriteCarConfig` 0x4eeda0 `.PARTINDEX`,
    /// `.PARTDAMAGE`, `.DAMAGEZONES`). The race loads the slots (`Car_LoadPartRecords`
    /// 0x49c4c0), `Sim_DeriveFields` applies them, and every (re)start runs the part slice of
    /// `Car_RaceInit` 0x410730 with the wear and zones; the whole chain is recorded
    /// (`nfs-game/tests/career_race_wear.rs`). The opponents keep driving a copy of the car
    /// with its parts (A40) but start fresh (wear and zones 0, as their own new car objects).
    /// Call after [`Self::set_car_sim`]. Returns the number of filled slots.
    pub fn set_car_race_config(
        &mut self,
        parts_table: &[u8],
        ids: &[i32; 20],
        wear: &[f32; 20],
        zones: &[f32; 10],
        tuning: Option<&[i32; 17]>,
    ) -> usize {
        let loaded = nfs_assets::physics::original_vehicle::load_part_records(ids, parts_table);
        let filled = loaded.ids_bf8.iter().filter(|&&id| id != 0).count();
        self.original_race_start = Some((loaded.race_car_ids(), *zones, *wear));
        self.original_fe_tuning = tuning.copied();
        self.original_parts = Some(loaded.slots);
        self.rebuild_original_vehicle();
        self.rebuild_original_ai();
        filled
    }

    /// What the race hands back to the owned car (`Race_FinalResults` 0x416ac0 human branch,
    /// the result block of 0x4b68f0; recorded): `{"ids":[20],"wear":[20],"zones":[10]}` from
    /// the player's current zones and part wear, for `OwnedCar::apply_race_damage`
    /// (`Record_LoadZoneDamage` 0x4edd40). `null` without the original car model.
    pub fn race_damage_json(&self) -> String {
        let Some(v) = self.original_vehicle.as_ref().filter(|_| self.original_active()) else {
            return "null".into();
        };
        let d = v.race_end_damage();
        let list = |v: &[f32]| v.iter().map(|x| format!("{x:?}")).collect::<Vec<_>>().join(",");
        let ids: Vec<String> = d.ids.iter().map(|x| x.to_string()).collect();
        format!(r#"{{"ids":[{}],"wear":[{}],"zones":[{}]}}"#, ids.join(","), list(&d.wear), list(&d.zones))
    }

    /// The career tuning keys the original car was derived with (`None` without them or
    /// without `experimental-original-port`).
    pub fn original_fe_tuning(&self) -> Option<[i32; 17]> {
        self.original_vehicle.as_ref()?;
        self.original_fe_tuning.filter(|_| cfg!(feature = "experimental-original-port"))
    }

    /// The number of installed part slots of the original car (0 without parts).
    pub fn original_part_count(&self) -> usize {
        self.original_vehicle
            .as_ref()
            .map_or(0, |v| v.part_slots.iter().filter(|p| p.kind_26 != 0).count())
    }

    fn apply_car_render_wheels_to_sim(
        &self,
        sim: &mut nfs_assets::physics::VehicleSimulation,
    ) -> Result<(), String> {
        let Some(car_render) = &self.car_render else {
            return Ok(());
        };
        if car_render.wheels.is_empty() {
            return Ok(());
        }
        let wheels: Vec<nfs_assets::CarWheel> = car_render
            .wheels
            .iter()
            .map(|wheel| nfs_assets::CarWheel {
                wheel_index: wheel.wheel_index,
                center: wheel.source_center.to_array(),
                radius: wheel.radius,
                mesh_indices: wheel.mesh_indices.clone(),
            })
            .collect();
        sim.apply_model_wheels(&wheels)?;
        if let Some(bounds) = car_render.body_bounds {
            let offset = car_chassis_adapter_body(sim, car_render);
            sim.apply_model_chassis_bounds(bounds.map(|p| (p + offset).to_array()))?;
        }
        Ok(())
    }

    /// Load genuine Porsche car model geometry, textures, and simulation profile onto the track.
    /// The loaded car has a moving part of this channel (1 top, 8 hood, 9 trunk lid).
    pub fn car_render_has_part(&self, channel: u8) -> Option<bool> {
        self.car_render
            .as_ref()
            .map(|c| c.anim_parts.iter().any(|p| p.channel == channel))
    }

    /// Moves the car loaded last (`set_car_model`) to the compare screen's second spot.
    pub fn stash_compare_car(&mut self) {
        if !cfg!(feature = "experimental-original-port") {
            return;
        }
        self.fe_compare2 = self.car_render.take().map(|render| CompareCar {
            render,
            collision_box: self.car_collision_box,
        });
    }

    pub fn set_car_model(&mut self, scene: &Scene, car_name: &str) -> Result<(), String> {
        // The car loader divides raw geometry by five; driving rendering below
        // restores it. This adapter uses that same visible body's dimensions.
        let extents = (Vec3::from(scene.bounds[1]) - Vec3::from(scene.bounds[0])) * 2.5;
        self.trigger_half_extents =
            (extents.is_finite() && extents.min_element() > 0.0).then_some(extents);
        if scene.meshes.is_empty() {
            return Err("Car scene has no geometry".into());
        }

        let sampler = self.device.create_sampler(&mipmapped_sampler("car texture sampler"));

        let material_layout =
            self.device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("car material layout"),
                    entries: &[
                        wgpu::BindGroupLayoutEntry {
                            binding: 0,
                            visibility: wgpu::ShaderStages::FRAGMENT,
                            ty: wgpu::BindingType::Texture {
                                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                                view_dimension: wgpu::TextureViewDimension::D2,
                                multisampled: false,
                            },
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 1,
                            visibility: wgpu::ShaderStages::FRAGMENT,
                            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 2,
                            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                            ty: wgpu::BindingType::Buffer {
                                ty: wgpu::BufferBindingType::Uniform,
                                has_dynamic_offset: false,
                                min_binding_size: None,
                            },
                            count: None,
                        },
                    ],
                });

        let white = upload_texture(&self.device, &self.queue, 1, 1, &[255; 4]);
        let mut texture_views = Vec::new();
        for texture in &scene.textures {
            texture_views.push(upload_texture_mipmapped(
                &self.device,
                &self.queue,
                texture.width,
                texture.height,
                &texture.rgba,
            ));
        }

        let mut car_materials = Vec::new();
        let wheel_part_materials: BTreeSet<usize> = scene
            .car_wheels
            .iter()
            .flat_map(|w| w.mesh_indices.iter().map(|&m| scene.meshes[m].material))
            .collect();
        for (i, material) in scene.materials.iter().enumerate() {
            let view = match material.texture {
                Some(idx) => texture_views.get(idx).unwrap_or(&white),
                None => &white,
            };
            let material_uniform = [
                material.base_color[0],
                material.base_color[1],
                material.base_color[2],
                material.base_color[3],
                alpha_mode_code(material.alpha_mode),
                material.alpha_cutoff,
                if material.paintable { 1.0 } else { 0.0 },
                // 3 + k = reflection layer with texture slot k (`CarExtEnv`, `CarWindow`).
                if let Some(slot) = material.env_slot {
                    3.0 + f32::from(slot)
                } else {
                    0.0
                },
                0.0,
                0.0,
                0.0,
                0.0,
                // light: `R3DLightLayer` slot, kA, kD of the `mt` record (0x446530, recorded:
                // nfs_assets::car_light), w = 1 per-vertex original lighting.
                material.light.map_or(0.0, |l| l.params.slot.min(2) as f32),
                material.light.map_or(1.0, |l| l.params.ka),
                material.light.map_or(1.0, |l| l.params.kd),
                1.0,
            ];
            let color = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(&format!("car mat {i}")),
                    contents: bytemuck::cast_slice(&material_uniform),
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                });
            let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(&format!("car mat group {i}")),
                layout: &material_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: color.as_entire_binding(),
                    },
                ],
            });
            car_materials.push(GpuMaterial {
                group,
                color_buffer: color,
                uv_scroll: material.uv_scroll,
                paintable: material.paintable,
                tail: material_uniform[7],
                alpha_mode: material.alpha_mode,
                alpha_cutoff: material.alpha_cutoff,
                double_sided: material.double_sided,
                depth_bias: material.depth_bias,
                light: material.light,
                wheel_pass: if wheel_part_materials.contains(&i) {
                    WheelPass::Wheel
                } else if material.name.ends_with(":CarWheel") {
                    WheelPass::Shadow
                } else {
                    WheelPass::Body
                },
            });
        }

        let mut car_meshes = Vec::new();
        let mut mesh_index_map = vec![None; scene.meshes.len()];
        let wheel_source_meshes: BTreeSet<usize> = scene
            .car_wheels
            .iter()
            .flat_map(|w| w.mesh_indices.iter().copied())
            .collect();
        let mut body_min = Vec3::splat(f32::INFINITY);
        let mut body_max = Vec3::splat(f32::NEG_INFINITY);
        for (scene_mesh_index, mesh) in scene.meshes.iter().enumerate() {
            if mesh.vertices.is_empty() || mesh.indices.is_empty() {
                continue;
            }
            const CAR_SCALE: f32 = 5.0;
            let vertices: Vec<GpuVertex> = body_vertices(mesh);
            let material_name = scene
                .materials
                .get(mesh.material)
                .map(|m| m.name.as_str())
                .unwrap_or("");
            if !wheel_source_meshes.contains(&scene_mesh_index)
                && !mesh.name.to_ascii_lowercase().contains("shadow")
                && (material_name.contains("CarExt") || material_name.contains("CarInt"))
            {
                for vertex in &vertices {
                    let p = Vec3::from(vertex.position);
                    body_min = body_min.min(p);
                    body_max = body_max.max(p);
                }
            }
            let center = mesh
                .vertices
                .iter()
                .map(|v| {
                    Vec3::new(
                        -v.position[0] * CAR_SCALE,
                        v.position[1] * CAR_SCALE,
                        -v.position[2] * CAR_SCALE,
                    )
                })
                .sum::<Vec3>()
                / mesh.vertices.len() as f32;
            mesh_index_map[scene_mesh_index] = Some(car_meshes.len());
            car_meshes.push(GpuMesh {
                vertex: self
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some(&mesh.name),
                        contents: bytemuck::cast_slice(&vertices),
                        usage: wgpu::BufferUsages::VERTEX,
                    }),
                index: self
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some(&mesh.name),
                        contents: bytemuck::cast_slice(&mesh.indices),
                        usage: wgpu::BufferUsages::INDEX,
                    }),
                count: mesh.indices.len() as u32,
                material: mesh.material,
                center,
                sky: sky_group(mesh),
            });
        }

        let wheels: Vec<CarWheelRender> = scene
            .car_wheels
            .iter()
            .filter_map(|wheel| {
                let mesh_indices: Vec<usize> = wheel
                    .mesh_indices
                    .iter()
                    .filter_map(|&mesh_index| mesh_index_map.get(mesh_index).and_then(|v| *v))
                    .collect();
                (!mesh_indices.is_empty()).then(|| CarWheelRender {
                    wheel_index: wheel.wheel_index,
                    source_center: Vec3::from(wheel.center),
                    radius: wheel.radius,
                    mesh_indices,
                })
            })
            .collect();
        let wheel_mesh_indices: BTreeSet<usize> = wheels
            .iter()
            .flat_map(|wheel| wheel.mesh_indices.iter().copied())
            .collect();
        let chassis_mesh_indices: Vec<usize> = (0..car_meshes.len())
            .filter(|mesh_index| !wheel_mesh_indices.contains(mesh_index))
            .collect();

        let anim_parts: Vec<CarAnimRender> = scene
            .car_anim_parts
            .iter()
            .map(|part| CarAnimRender {
                channel: part.channel,
                axis: part.axis,
                pivot: Vec3::from(part.pivot),
                open_sign: part.open_sign,
                extent: part.extent,
                base: part
                    .base_meshes
                    .iter()
                    .filter_map(|&i| mesh_index_map.get(i).and_then(|v| *v))
                    .collect(),
                morph: (!part.frames.is_empty()).then(|| {
                    let base: Vec<Vec<GpuVertex>> = part
                        .base_meshes
                        .iter()
                        .map(|&i| body_vertices(&scene.meshes[i]))
                        .collect();
                    let mut frames = vec![base];
                    frames.extend(
                        part.frames
                            .iter()
                            .map(|set| set.iter().map(body_vertices).collect::<Vec<_>>()),
                    );
                    CarMorph {
                        dynamic: part
                            .base_meshes
                            .iter()
                            .map(|&i| dynamic_car_mesh(&self.device, &scene.meshes[i]))
                            .collect(),
                        frames,
                    }
                }),
            })
            .collect();
        let roof_up: Vec<usize> = scene
            .car_roof_up
            .iter()
            .filter_map(|&i| mesh_index_map.get(i).and_then(|v| *v))
            .collect();
        let roof_down: Vec<GpuMesh> = scene
            .car_roof_down
            .iter()
            .map(|m| dynamic_car_mesh(&self.device, m))
            .collect();
        // With a closed top at rest the morph's frame 0 would be a second copy of it.
        let hidden: BTreeSet<usize> = if !cfg!(feature = "experimental-original-port") || roof_up.is_empty() {
            BTreeSet::new()
        } else {
            anim_parts
                .iter()
                .filter(|p| p.channel == 1)
                .flat_map(|p| p.base.iter().copied())
                .collect()
        };
        let (wheel_shadow_mesh_indices, chassis_mesh_indices): (Vec<usize>, Vec<usize>) = chassis_mesh_indices
            .into_iter()
            .filter(|i| !hidden.contains(i))
            .partition(|&i| car_materials[car_meshes[i].material].wheel_pass == WheelPass::Shadow);
        // Race meshes map raw CRP (x, y, z) to body (-x, y, z), see CAR_SCALE above.
        let intro = self.player_camera.intro_handle();
        // A new car is a new race init: the cycle starts again at list[0] (0x4640b0).
        self.player_camera = nfs_assets::camera::PlayerCamera::new(
            scene.car_driver_camera.unwrap_or_default(),
            START_CYCLE_INDEX,
        );
        self.player_camera.set_intro(intro);
        self.car_body_points = scene
            .car_body_points
            .iter()
            .map(|p| Vec3::new(-p[0], p[1], p[2]))
            .collect();
        self.car_collision_box = scene.car_collision_box.map(|b| {
            (
                Vec3::new(-b.center[0], b.center[1], b.center[2]),
                b.half_extents,
            )
        });
        // Pipelines for the car's (blend, cull, z bias) combinations; without them the
        // draw fell back to bias 0 and the decals z-fought with the body.
        for m in &car_materials {
            let key = (pipe_mode(m.alpha_mode), m.double_sided, m.depth_bias);
            if !self.pipelines.contains_key(&key) {
                let pipeline = self.pipeline_factory.create(&self.device, key.0, key.1, key.2);
                self.pipelines.insert(key, pipeline);
            }
        }
        self.car_render = Some(CarRenderState {
            meshes: car_meshes,
            materials: car_materials,
            chassis_mesh_indices,
            wheels,
            wheel_shadow_mesh_indices,
            body_bounds: (body_min.is_finite()
                && body_max.is_finite()
                && (body_max - body_min).min_element() > 0.0)
                .then_some([body_min, body_max]),
            in_car: crate::in_car::build(&self.device, &scene.car_in_car),
            driver: crate::in_car::build(&self.device, &scene.car_driver_exterior),
            anim_parts,
            roof_up,
            roof_down,
            hidden,
            interior_tint: if cfg!(feature = "experimental-original-port") {
                InteriorTint::new(scene, &sampler, &material_layout)
            } else {
                None
            },
            damage: CarDamageRender::new(&self.device, scene, &mesh_index_map),
            ai_damage: Vec::new(),
        });

        self.car_glares = scene.car_glares.clone();
        // `R3DCar+0x70` comes with the car (0x441cf5); the lamp state restarts with it.
        self.headlight_extent = scene.car_headlight_extent;
        self.player_lights = nfs_assets::lights::LightGroups::with_headlight_extent(self.headlight_extent);
        self.ai_lights.clear();
        // `FlareDb_ResolveTextures` 0x452120 (recorded): sky pack first, then `common.fsh`.
        let sky_names = (!self.sky_fsh.0.is_empty()).then_some(&self.sky_fsh.0[..]);
        let resolved = scene.flare.as_ref().map(|f| f.resolve_textures(sky_names, &scene.flare_registry));
        // Reflection texture slots SPC1..SPC3 of `Car_Load` 0x441a10, side by side.
        if let Some((width, height, rgba)) = specular_atlas(&scene.effect_textures) {
            let view = upload_texture(&self.device, &self.queue, width, height, &rgba);
            self.camera_group = camera_bind_group(
                &self.device,
                &self.camera_layout,
                &self.camera_buffer,
                &view,
                &self.specular_sampler,
                &self.env,
            );
        }
        self.spark_emitter = scene
            .particle_defs
            .iter()
            .find(|d| &d.tag == b"CSPK")
            .map(|d| nfs_assets::sparks::SparkEmitter::new(*d));
        self.particle_defs = scene.particle_defs.clone();
        self.car_particles = nfs_assets::particles::CarParticles::new(
            &scene.particle_defs,
            nfs_assets::particles::DETAIL_FULL,
        );
        self.effects
            .set_textures(&self.device, &self.queue, &scene.effect_textures);
        self.flare = resolved.map(|(flare, sky_entries)| {
            for entry in sky_entries {
                if let Some(texture) = self.sky_fsh.1.get(entry) {
                    let key = format!("sky:{}", texture.name);
                    self.effects.add_texture(&self.device, &self.queue, key, texture);
                }
            }
            flare
        });

        self.configure_sim_for_model(car_name);
        if let Some(mut sim) = self.sim_car.take() {
            self.apply_car_render_wheels_to_sim(&mut sim)?;
            self.sim_car = Some(sim);
            self.sim_telemetry = None;
        }
        // A new car: its `.sim` and parts follow (`set_car_sim`, `set_car_parts`).
        self.original_sim = None;
        self.original_parts = None;
        self.original_race_start = None;
        self.original_fe_tuning = None;
        self.original_vehicle = None;
        Ok(())
    }

    /// Configure realistic vehicle simulation parameters for specified model.
    pub fn configure_sim_for_model(&mut self, model_name: &str) {
        let name_lower = model_name.to_lowercase();
        let (name, mass, gears, ratios, final_drive, redline, torque_max, cg_offset) =
            if name_lower.contains("356") {
                (
                    "1950 Porsche 356 Ferdinand",
                    810.0,
                    4,
                    vec![3.18, 1.76, 1.13, 0.81],
                    4.375,
                    4500.0,
                    80.0,
                    [0.0, 0.28, -0.2],
                )
            } else if name_lower.contains("911")
                || name_lower.contains("901")
                || name_lower.contains("rs")
            {
                (
                    "1973 Porsche 911 Carrera RS 2.7",
                    960.0,
                    5,
                    vec![3.18, 1.83, 1.26, 0.96, 0.76],
                    3.875,
                    7300.0,
                    255.0,
                    [0.0, 0.32, -0.3],
                )
            } else if name_lower.contains("930") || name_lower.contains("turbo") {
                (
                    "1978 Porsche 911 Turbo 3.3",
                    1300.0,
                    4,
                    vec![2.25, 1.30, 0.89, 0.65],
                    4.22,
                    6800.0,
                    412.0,
                    [0.0, 0.34, -0.35],
                )
            } else if name_lower.contains("996") || name_lower.contains("gt3") {
                (
                    "1999 Porsche 911 GT3 (996)",
                    1350.0,
                    6,
                    vec![3.82, 2.15, 1.56, 1.21, 0.97, 0.83],
                    3.44,
                    7900.0,
                    370.0,
                    [0.0, 0.33, -0.25],
                )
            } else if name_lower.contains("993") {
                (
                    "1995 Porsche 911 Carrera (993)",
                    1370.0,
                    6,
                    vec![3.82, 2.05, 1.41, 1.12, 0.92, 0.77],
                    3.44,
                    6800.0,
                    330.0,
                    [0.0, 0.33, -0.28],
                )
            } else {
                (
                    "1997 Porsche Boxster 2.5L",
                    1252.0,
                    5,
                    vec![3.50, 2.12, 1.43, 1.03, 0.79],
                    3.89,
                    6700.0,
                    245.0,
                    [0.0, 0.35, -0.1],
                )
            };

        let mut torque_curve = [0.0f32; 21];
        for (i, val) in torque_curve.iter_mut().enumerate().take(14) {
            let t = i as f32 / 13.0;
            *val = torque_max * (0.6 + 0.4 * (1.0 - (t - 0.7).powi(2) * 2.0).clamp(0.0, 1.0));
        }

        let sim_spec = nfs_formats::sim::SimCar {
            name: name.to_string(),
            mass_kg: mass,
            wheelbase_m: 2.40,
            gear_count: gears,
            drive_flags: 2,
            reverse_gear: -3.5,
            forward_gears: ratios,
            final_drive,
            redline_rpm: redline,
            idle_or_step_rpm: 800.0,
            torque_curve,
            brake_bias: 0.62,
            drag_coeff: 0.31,
            swaybar_stiffness: 14000.0,
            suspension_stiffness: 30.0,
            front_track_m: 1.45,
            rear_track_m: 1.48,
            damping_compression: 2.5,
            damping_rebound: 3.2,
            tire_grip: 0.95,
            cg_offset_m: cg_offset,
            raw: [0u8; 328],
        };

        let spawn_pos = self.car.as_ref().map(|c| c.pos).unwrap_or(glam::Vec3::ZERO);
        let spawn_yaw = self.car.as_ref().map(|c| c.yaw).unwrap_or(0.0);
        let mut sim = nfs_assets::physics::VehicleSimulation::from_sim(&sim_spec);
        sim.reset(spawn_pos + Vec3::Y * sim.resting_height(), spawn_yaw);
        self.sim_car = Some(sim);
    }
}

fn simulation_from_bytes_at_pose(
    bytes: &[u8],
    road_position: Vec3,
    yaw: f32,
) -> Result<nfs_assets::physics::VehicleSimulation, String> {
    let spec = nfs_formats::parse_sim(bytes).map_err(|e| format!("Invalid car SIM: {e}"))?;
    // The format parser checks structure and length. Guard the fields used by
    // physics as well: a correctly sized damaged file can contain NaN or zeroes.
    if !spec.mass_kg.is_finite()
        || spec.mass_kg <= 0.0
        || !spec.wheelbase_m.is_finite()
        || spec.wheelbase_m <= 0.0
        || !(1..=6).contains(&spec.gear_count)
        || spec
            .forward_gears
            .iter()
            .any(|ratio| !ratio.is_finite() || *ratio <= 0.0)
        || !spec.reverse_gear.is_finite()
        || !spec.final_drive.is_finite()
        || spec.final_drive <= 0.0
        || !spec.redline_rpm.is_finite()
        || spec.redline_rpm <= 0.0
        || !spec.idle_or_step_rpm.is_finite()
        || !spec.torque_curve.iter().all(|torque| torque.is_finite())
        || !spec.brake_bias.is_finite()
        || !spec.drag_coeff.is_finite()
        || !spec.swaybar_stiffness.is_finite()
        || !spec.suspension_stiffness.is_finite()
        || !spec.front_track_m.is_finite()
        || spec.front_track_m <= 0.0
        || !spec.rear_track_m.is_finite()
        || spec.rear_track_m <= 0.0
        || !spec.damping_compression.is_finite()
        || !spec.damping_rebound.is_finite()
        || !spec.tire_grip.is_finite()
        || !spec.cg_offset_m.iter().all(|offset| offset.is_finite())
    {
        return Err("Invalid car SIM: nonphysical or nonfinite parameters".into());
    }
    let mut sim = nfs_assets::physics::VehicleSimulation::from_sim(&spec);
    sim.reset(road_position + Vec3::Y * sim.resting_height(), yaw);
    Ok(sim)
}

pub fn sample_road_elevation_from_edges(
    road_edges: &[nfs_assets::TopologyEdge],
    x: f32,
    z: f32,
) -> Option<f32> {
    if road_edges.is_empty() {
        return None;
    }
    let mut best_dist_sq = 1e9_f32;
    let mut best_y = 0.0_f32;

    for edge in road_edges {
        let x1 = edge.p1[0];
        let z1 = edge.p1[2];
        let x2 = edge.p2[0];
        let z2 = edge.p2[2];

        if (x - x1).abs() > 45.0 && (x - x2).abs() > 45.0 {
            continue;
        }
        if (z - z1).abs() > 45.0 && (z - z2).abs() > 45.0 {
            continue;
        }

        let dx = x2 - x1;
        let dz = z2 - z1;
        let seg_len_sq = dx * dx + dz * dz;
        let t = if seg_len_sq < 1e-6 {
            0.0
        } else {
            (((x - x1) * dx + (z - z1) * dz) / seg_len_sq).clamp(0.0, 1.0)
        };

        let proj_x = x1 + t * dx;
        let proj_z = z1 + t * dz;
        let dist_sq = (x - proj_x) * (x - proj_x) + (z - proj_z) * (z - proj_z);
        if dist_sq < best_dist_sq {
            best_dist_sq = dist_sq;
            let y1 = edge.p1[1];
            let y2 = edge.p2[1];
            best_y = y1 + t * (y2 - y1);
        }
    }

    if best_dist_sq < 625.0 {
        return Some(best_y);
    }

    if best_dist_sq > 1e8 {
        for edge in road_edges {
            let x1 = edge.p1[0];
            let z1 = edge.p1[2];
            let x2 = edge.p2[0];
            let z2 = edge.p2[2];

            let dx = x2 - x1;
            let dz = z2 - z1;
            let seg_len_sq = dx * dx + dz * dz;
            let t = if seg_len_sq < 1e-6 {
                0.0
            } else {
                (((x - x1) * dx + (z - z1) * dz) / seg_len_sq).clamp(0.0, 1.0)
            };

            let proj_x = x1 + t * dx;
            let proj_z = z1 + t * dz;
            let dist_sq = (x - proj_x) * (x - proj_x) + (z - proj_z) * (z - proj_z);
            if dist_sq < best_dist_sq {
                best_dist_sq = dist_sq;
                let y1 = edge.p1[1];
                let y2 = edge.p2[1];
                best_y = y1 + t * (y2 - y1);
            }
        }
    }

    if best_dist_sq < 6400.0 {
        Some(best_y)
    } else {
        None
    }
}

/// Wall clock for the texture animations (the original uses its 128 Hz game timer, which does
/// not stop in menus either).
fn animation_seconds() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now() / 1000.0
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0)
    }
}

/// Pipeline kind of a material: 0 opaque/masked, 1 blended without depth write (glass),
/// 2 blended with depth write (`AlphaMode::BlendTest`: the shader discards alpha <= 10/255).
fn pipe_mode(mode: AlphaMode) -> u8 {
    match mode {
        AlphaMode::Blend => 1,
        AlphaMode::BlendTest => 2,
        _ => 0,
    }
}

fn is_blended(mode: AlphaMode) -> bool {
    pipe_mode(mode) != 0
}

fn alpha_mode_code(mode: AlphaMode) -> f32 {
    match mode {
        AlphaMode::Opaque => 0.0,
        AlphaMode::Mask => 1.0,
        AlphaMode::Blend => 2.0,
        AlphaMode::BlendTest => 3.0,
    }
}

/// A barrier contact of one collide pass: strength (`+0x430`), point (`+0x440`)
/// and car velocity (`+0x33c`), original space.
/// Approximation A250: track emitters further than this from the eye are
/// not requested (the original requests the emitters of drawn articles).
const PARTICLE_REQUEST_RANGE: f32 = 1500.0;

#[derive(Clone, Copy, Debug)]
struct SparkContact {
    impact: f32,
    point: [f32; 3],
    velocity: [f32; 3],
}

/// Shader, layout and target format of the mesh pipelines (`car.wgsl`).
struct MeshPipelineFactory {
    shader: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
}

impl MeshPipelineFactory {
    fn create(
        &self,
        device: &wgpu::Device,
        blend_mode: u8,
        double_sided: bool,
        depth_bias: i32,
    ) -> wgpu::RenderPipeline {
        let blend = blend_mode != 0;
        let (shader, layout, format) = (&self.shader, &self.layout, self.format);
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("car"), layout: Some(layout),
            vertex: wgpu::VertexState { module: shader, entry_point: Some("vs_main"), compilation_options: Default::default(), buffers: &[Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<GpuVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x4, 4 => Float32x3] })] },
            fragment: Some(wgpu::FragmentState { module: shader, entry_point: Some("fs_main"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend: if blend { Some(wgpu::BlendState::ALPHA_BLENDING) } else { None }, write_mask: wgpu::ColorWrites::ALL })] }),
            primitive: wgpu::PrimitiveState { cull_mode: if double_sided { None } else { Some(wgpu::Face::Back) }, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState { format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: Some(blend_mode != 1), depth_compare: Some(wgpu::CompareFunction::LessEqual), stencil: Default::default(), bias: depth_bias_state(depth_bias) }),
            multisample: Default::default(), multiview_mask: None, cache: None,
        })
    }
}

/// Per-material z bias `mt+0x114` as a GPU depth bias. Approximation A72: one unit of the
/// original bias is taken as one LSB of a 16-bit z buffer (D3D7 `ZBIAS`), i.e. 256 ulp of
/// the 24-bit float mantissa near the far end of the depth range; negative = closer.
fn depth_bias_state(bias: i32) -> wgpu::DepthBiasState {
    wgpu::DepthBiasState {
        constant: bias.saturating_mul(Z_BIAS_UNIT),
        ..Default::default()
    }
}
const Z_BIAS_UNIT: i32 = 256;

/// Reflection texture slots 0..2 of `Car_Load` 0x441a10 in a race (`carcmn.fsh`).
const SPECULAR_MAPS: [&str; 3] = ["SPC1", "SPC2", "SPC3"];

/// The three reflection textures side by side (slot k in the k-th third), so a
/// material picks its slot by `u` (`car.wgsl`). `None` unless all three are present
/// with the same size.
fn specular_atlas(textures: &[nfs_assets::Texture]) -> Option<(u32, u32, Vec<u8>)> {
    let maps = SPECULAR_MAPS.map(|name| textures.iter().find(|t| t.name == name));
    let first = maps[0]?;
    let (w, h) = (first.width, first.height);
    let row = w as usize * 4;
    let mut rgba = vec![0u8; row * 3 * h as usize];
    for (k, map) in maps.iter().enumerate() {
        let map = (*map)?;
        if map.width != w || map.height != h || map.rgba.len() != row * h as usize {
            return None;
        }
        for y in 0..h as usize {
            let dst = y * row * 3 + k * row;
            rgba[dst..dst + row].copy_from_slice(&map.rgba[y * row..(y + 1) * row]);
        }
    }
    Some((w * 3, h, rgba))
}

fn camera_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    buffer: &wgpu::Buffer,
    specular: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    env: &(wgpu::TextureView, wgpu::Sampler),
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("camera"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(specular),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(&env.0),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::Sampler(&env.1),
            },
        ],
    })
}

/// Lower-case name → array layer of the `.env` textures that fit a 64×64 layer.
fn env_layer_names(textures: &[nfs_assets::Texture]) -> std::collections::BTreeMap<String, u32> {
    textures
        .iter()
        .filter(|t| t.width == ENV_SIZE && t.height == ENV_SIZE && t.rgba.len() == (ENV_SIZE * ENV_SIZE * 4) as usize)
        .enumerate()
        .map(|(i, t)| (t.name.trim().to_ascii_lowercase(), i as u32))
        .collect()
}
/// Size of the `.env` textures (all shipped ones are 64×64).
const ENV_SIZE: u32 = 64;

/// The `.env` textures as one texture array (layer order of `env_layer_names`) and a
/// repeating sampler; one transparent layer when there are none.
fn env_texture_array(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    textures: &[nfs_assets::Texture],
) -> (wgpu::TextureView, wgpu::Sampler) {
    let names = env_layer_names(textures);
    let mut layers: Vec<&[u8]> = textures
        .iter()
        .filter(|t| t.width == ENV_SIZE && t.height == ENV_SIZE && t.rgba.len() == (ENV_SIZE * ENV_SIZE * 4) as usize)
        .map(|t| t.rgba.as_slice())
        .collect();
    let empty = vec![0u8; (ENV_SIZE * ENV_SIZE * 4) as usize];
    if layers.is_empty() {
        layers.push(&empty);
    }
    debug_assert!(names.len() <= layers.len());
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("car env textures"),
        size: wgpu::Extent3d { width: ENV_SIZE, height: ENV_SIZE, depth_or_array_layers: layers.len() as u32 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (i, rgba) in layers.iter().enumerate() {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x: 0, y: 0, z: i as u32 },
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * ENV_SIZE), rows_per_image: Some(ENV_SIZE) },
            wgpu::Extent3d { width: ENV_SIZE, height: ENV_SIZE, depth_or_array_layers: 1 },
        );
    }
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    // 0x4408c0 + 0x536240 -> dx7z (recorded): ADDRESS WRAP, MAG / MIN LINEAR, MIP NONE.
    let s = nfs_assets::car_env::ENV_SAMPLER;
    let address = if s.wrap { wgpu::AddressMode::Repeat } else { wgpu::AddressMode::ClampToEdge };
    let filter = if s.linear { wgpu::FilterMode::Linear } else { wgpu::FilterMode::Nearest };
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("car env sampler"),
        address_mode_u: address,
        address_mode_v: address,
        mag_filter: filter,
        min_filter: filter,
        ..Default::default()
    });
    (view, sampler)
}

/// Brake pedal 0..1 as the original's brake byte (`car+0xd80`, 0..255).
fn brake_byte(pedal: f32) -> u8 {
    (pedal.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Repeat sampler with trilinear and anisotropic filtering for mipmapped textures.
/// Approximation A74: the original's `MIPMAPPING` option filters minified textures
/// (driver filter modes not read); without mips distant/grazing faces shimmer and smear.
fn mipmapped_sampler(label: &str) -> wgpu::SamplerDescriptor<'_> {
    wgpu::SamplerDescriptor {
        label: Some(label),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        anisotropy_clamp: 8,
        ..Default::default()
    }
}

/// Box-filtered mip chain (RGBA8, sRGB bytes averaged).
fn mip_chain(width: u32, height: u32, rgba: &[u8]) -> Vec<(u32, u32, Vec<u8>)> {
    let mut levels = vec![(width, height, rgba.to_vec())];
    while let Some(&(w, h, ref src)) = levels.last() {
        if w == 1 && h == 1 {
            break;
        }
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut dst = vec![0u8; (nw * nh * 4) as usize];
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..4 {
                    let mut sum = 0u32;
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let sx = (x * 2 + dx).min(w - 1);
                        let sy = (y * 2 + dy).min(h - 1);
                        sum += u32::from(src[((sy * w + sx) * 4 + c) as usize]);
                    }
                    dst[((y * nw + x) * 4 + c) as usize] = ((sum + 2) / 4) as u8;
                }
            }
        }
        levels.push((nw, nh, dst));
    }
    levels
}

pub(crate) fn upload_texture_mipmapped(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> wgpu::TextureView {
    let levels = mip_chain(width, height, rgba);
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("mipmapped texture"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: levels.len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (level, (w, h, data)) in levels.iter().enumerate() {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: level as u32,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * w),
                rows_per_image: Some(*h),
            },
            wgpu::Extent3d { width: *w, height: *h, depth_or_array_layers: 1 },
        );
    }
    texture.create_view(&Default::default())
}

pub(crate) fn upload_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> wgpu::TextureView {
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("car texture"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * width),
            rows_per_image: Some(height),
        },
        size,
    );
    texture.create_view(&Default::default())
}

fn depth_view(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("depth"),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            // Sampled by the lens flare for the sun's visibility.
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

/// ARGB to sRGB-encoded unit RGB.
fn argb_unit(c: u32) -> [f32; 3] {
    [(c >> 16) & 0xff, (c >> 8) & 0xff, c & 0xff].map(|v| v as f32 / 255.0)
}

// --- Sky dome ---

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SkyUniform {
    view_projection: [[f32; 4]; 4],
    /// rotation (turns), base height, band height, tile rows.
    horizon: [f32; 4],
    /// tile columns, first `hzcl` column, 0, 0.
    grid: [f32; 4],
    /// per ring segment: tile index, mirrored.
    tiles: [[f32; 4]; 16],
    /// `hzcl` colours of the ring vertices, upper and lower edge, indexed by segment.
    top_colors: [[f32; 4]; 16],
    bottom_colors: [[f32; 4]; 16],
    /// Sky-map dome (`FUN_00460f40`): angle (turns), size, curvature, height.
    dome: [f32; 4],
    /// Dome scale, dome present (1/0), layer 0 `1/x scale`, `1/y scale` (0 = no layer).
    dome2: [f32; 4],
    /// Layer 1 `1/x scale`, `1/y scale` (0 = no layer); 1 when the layers are `MULTI*`
    /// (maps are dome vertex colours times the cloud textures), 0.
    dome3: [f32; 4],
    /// Texture offsets of the two layers (u0, v0, u1, v1), wind drift (A194).
    drift: [f32; 4],
    /// Sky fog of the weather keys (`0x45d2e0`): sRGB colour, EXP density (0 = off).
    fog: [f32; 4],
    /// Camera forward in scene axes (fog depth).
    forward: [f32; 4],
    /// Clear colour (`0x459a70`): sRGB, `w = 1` when known.
    clear: [f32; 4],
    /// Region B `1/x`, `1/y` scales of layers 0 and 1 (0 = no region B map).
    dome_b: [f32; 4],
    /// Sky-map blend A → B of the weather keys (`0x45a350`; texels `0x45e160`, scales
    /// `0x45f0a0`), 0, 0, 0.
    blend: [f32; 4],
    /// Wedge planes of the layer draw's cell cull (`nfs_formats::sky_cull_planes`, 0x45aaf0).
    cull: [f32; 4],
    /// Cull the cells other than the centre (1/0), the centre cell (1/0)
    /// (`nfs_formats::sky_cell_tested`, 0x45bd40), 0, 0.
    cull2: [f32; 4],
    /// `MULTI*` layer 0 and 1 `1 / scale` of the animated UV grid (`SkyAnim`, used when
    /// `blend.y = 1`).
    uv_inv: [f32; 4],
    /// Warp offsets of the 256 grid vertices (`SkyGridAnim::warp`), two per entry.
    warp: [[f32; 4]; 128],
}

/// The cell cull of the `MULTI*` layer draw for this camera (recorded, `replay-sky-draw.py`):
/// planes from the view direction (original axes: scene z negated) and the horizontal half
/// field of view, and which cells the nearly level camera tests. `basic`: the BASIC render
/// 0x45b380 rule (`sky_basic_cell_tested`).
fn sky_cull(forward: Vec3, hfov_deg: f32, basic: bool) -> ([f32; 4], [f32; 4]) {
    let f = [forward.x, forward.y, -forward.z];
    let planes = nfs_formats::sky_cull_planes(f, hfov_deg * 0.5);
    let tested = |cell| {
        if basic { nfs_formats::sky_basic_cell_tested(cell, f[1]) } else { nfs_formats::sky_cell_tested(cell, f[1]) }
    };
    let on = |cell| if tested(cell) { 1.0 } else { 0.0 };
    (planes, [on(0), on(4), 0.0, 0.0])
}

impl SkyUniform {
    /// Horizon ring of `Sky/<track>.bin` (`SkyHorizon_Build` 0x459d30); the vertex colours are
    /// the 16x2 `hzcl` strip, column `(start + k) & 15` for ring vertex `k`.
    fn new(
        view_projection: Mat4,
        horizon: &nfs_formats::SkyHorizon,
        hzcl: Option<&nfs_assets::SkyTexture>,
        dome: Option<&nfs_formats::SkyDome>,
        map: Option<&nfs_formats::SkyMapBlock>,
        layers: [bool; 2],
        map_b: Option<&nfs_formats::SkyMapBlock>,
        layers_b: [bool; 2],
        blends: [bool; 2],
    ) -> Self {
        let pixel = |column: usize, row: usize| -> [f32; 4] {
            let Some(t) = hzcl.filter(|t| t.width == 16 && t.height >= 2 && t.rgba.len() >= 16 * 2 * 4)
            else {
                return [1.0; 4];
            };
            let i = (row * 16 + (column & 15)) * 4;
            [0, 1, 2, 3].map(|c| f32::from(t.rgba[i + c]) / 255.0)
        };
        let mut u = SkyUniform::zeroed();
        u.view_projection = view_projection.to_cols_array_2d();
        u.horizon = [horizon.rotation, horizon.base, horizon.height, horizon.rows as f32];
        u.grid = [horizon.columns as f32, horizon.start as f32, 0.0, 0.0];
        for k in 0..16 {
            u.tiles[k] = [f32::from(horizon.tiles[k].0), f32::from(u8::from(horizon.tiles[k].1)), 0.0, 0.0];
            // Vertex k carries column start + k; the shader interpolates to vertex k + 1.
            u.top_colors[k] = pixel(horizon.start as usize + k, 0);
            u.bottom_colors[k] = pixel(horizon.start as usize + k, 1);
        }
        if let Some(d) = dome {
            // Without the txt the layers repeat once per cell.
            let inv = |scale: f32| if scale > 0.0 { 1.0 / scale } else { 0.0 };
            let (x, y) = map.map_or(([1.0; 3], [1.0; 3]), |m| (m.x_scale, m.y_scale));
            let multi = sky_dome_layers(map);
            // MULTI*: the original draws as many layers as there are cloud textures that are not
            // `none` (`SkyMapBlock::drawn_layers`, recorded); BASIC on the dome: one.
            let drawn = if multi { map.map_or(2, |m| m.drawn_layers()) } else { 2 };
            let on = |k: usize| if layers[k] && k < drawn { (inv(x[k]), inv(y[k])) } else { (0.0, 0.0) };
            let (l0, l1) = (on(0), on(1));
            u.dome = [d.angle, d.size, d.curvature, d.height];
            u.dome2 = [d.scale, 1.0, l0.0, l0.1];
            // dome3.w: material blending of layer 0 (bit 0) and 1 (bit 1), `sky_layer_blends`.
            let bits = f32::from(u8::from(blends[0]) | (u8::from(blends[1]) << 1));
            u.dome3 = [l1.0, l1.1, if multi { 1.0 } else { 0.0 }, bits];
            if let Some(b) = map_b {
                let on_b = |k: usize| {
                    if layers[k] && layers_b[k] { (inv(b.x_scale[k]), inv(b.y_scale[k])) } else { (0.0, 0.0) }
                };
                let (b0, b1) = (on_b(0), on_b(1));
                u.dome_b = [b0.0, b0.1, b1.0, b1.1];
            }
        }
        u
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SkyVertex {
    position: [f32; 3],
}

fn generate_sky_sphere() -> (Vec<SkyVertex>, Vec<u16>) {
    let stacks = 16u16;
    let slices = 32u16;
    let radius = 1.0f32;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    for i in 0..=stacks {
        let phi = std::f32::consts::PI * i as f32 / stacks as f32;
        for j in 0..=slices {
            let theta = 2.0 * std::f32::consts::PI * j as f32 / slices as f32;
            let x = radius * phi.sin() * theta.cos();
            let y = radius * phi.cos();
            let z = radius * phi.sin() * theta.sin();
            vertices.push(SkyVertex {
                position: [x, y, z],
            });
        }
    }

    for i in 0..stacks {
        for j in 0..slices {
            let first = i * (slices + 1) + j;
            let second = first + slices + 1;
            // Inverted winding (CW) so faces point inward
            indices.extend_from_slice(&[first, second, first + 1]);
            indices.extend_from_slice(&[first + 1, second, second + 1]);
        }
    }
    (vertices, indices)
}

#[allow(clippy::too_many_arguments)]
fn sky_layer_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

#[allow(clippy::too_many_arguments)]
fn create_sky_state(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: wgpu::TextureFormat,
    camera: &Camera,
    width: u32,
    height: u32,
    tex_width: u32,
    tex_height: u32,
    tex_rgba: &[u8],
    layers: &[Option<nfs_assets::SkyTexture>; 3],
    horizon: &nfs_formats::SkyHorizon,
    dome: Option<&nfs_formats::SkyDome>,
    map: Option<&nfs_formats::SkyMapBlock>,
    layers_b: &[Option<nfs_assets::SkyTexture>; 2],
    map_b: Option<&nfs_formats::SkyMapBlock>,
    clouds: &[Option<nfs_assets::SkyTexture>; 2],
    blends: [bool; 2],
) -> SkyState {
    let sky_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("sky shader"),
        source: wgpu::ShaderSource::Wgsl(sky_shader_wgsl(map)),
    });

    let sky_camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("sky camera"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });

    let sky_texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("sky texture"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            sky_layer_entry(2),
            sky_layer_entry(3),
            sky_layer_entry(4),
            sky_layer_entry(6),
            sky_layer_entry(7),
            sky_layer_entry(8),
            sky_layer_entry(9),
            wgpu::BindGroupLayoutEntry {
                binding: 5,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });

    let sky_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("sky"),
        bind_group_layouts: &[Some(&sky_camera_layout), Some(&sky_texture_layout)],
        immediate_size: 0,
    });

    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("sky"),
        layout: Some(&sky_pipeline_layout),
        vertex: wgpu::VertexState {
            module: &sky_shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<SkyVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3],
            })],
        },
        fragment: Some(wgpu::FragmentState {
            module: &sky_shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });

    let vp = camera.view_projection(width, height);
    let sky_uniform = SkyUniform::new(
        vp,
        horizon,
        layers[2].as_ref(),
        dome,
        map,
        [layers[0].is_some(), layers[1].is_some()],
        map_b,
        [layers_b[0].is_some(), layers_b[1].is_some()],
        blends,
    );
    let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("sky camera"),
        contents: bytemuck::bytes_of(&sky_uniform),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let camera_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("sky camera"),
        layout: &sky_camera_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: camera_buffer.as_entire_binding(),
        }],
    });

    let sky_tex_view = upload_texture(device, queue, tex_width, tex_height, tex_rgba);
    let sky_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("sky sampler"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    // Layers missing from the pack: plain blue sky map, no clouds, no haze.
    let fallbacks: [[u8; 4]; 3] = [[140, 170, 210, 255], [0; 4], [0; 4]];
    let layer_views: Vec<wgpu::TextureView> = layers
        .iter()
        .zip(fallbacks)
        .map(|(layer, fallback)| match layer {
            // Mipmapped: the dome squeezes the 16x16 maps towards the horizon, and
            // unfiltered minification there shimmered into moving stripes.
            Some(t) if t.rgba.len() as u64 == u64::from(t.width) * u64::from(t.height) * 4 => {
                upload_texture_mipmapped(device, queue, t.width, t.height, &t.rgba)
            }
            _ => upload_texture(device, queue, 1, 1, &fallback),
        })
        .collect();
    // Region B maps; without one the region A view stands in (its scale is 0 then).
    let layer_b_views: Vec<wgpu::TextureView> = layers_b
        .iter()
        .map(|layer| match layer {
            Some(t) if t.rgba.len() as u64 == u64::from(t.width) * u64::from(t.height) * 4 => {
                upload_texture_mipmapped(device, queue, t.width, t.height, &t.rgba)
            }
            _ => upload_texture(device, queue, 1, 1, &[0; 4]),
        })
        .collect();
    // Cloud textures of the MULTI* layers; `flat` (and a missing one) is the blank texture of
    // the pack, white under the vertex colours.
    let cloud_views: Vec<wgpu::TextureView> = clouds
        .iter()
        .map(|layer| match layer {
            Some(t) if t.rgba.len() as u64 == u64::from(t.width) * u64::from(t.height) * 4 => {
                upload_texture_mipmapped(device, queue, t.width, t.height, &t.rgba)
            }
            _ => upload_texture(device, queue, 1, 1, &[255; 4]),
        })
        .collect();
    let layer_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("sky layer sampler"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    });
    let texture_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("sky texture"),
        layout: &sky_texture_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&sky_tex_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sky_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&layer_views[0]),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(&layer_views[1]),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(&layer_views[2]),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::Sampler(&layer_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::TextureView(&layer_b_views[0]),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: wgpu::BindingResource::TextureView(&layer_b_views[1]),
            },
            wgpu::BindGroupEntry {
                binding: 8,
                resource: wgpu::BindingResource::TextureView(&cloud_views[0]),
            },
            wgpu::BindGroupEntry {
                binding: 9,
                resource: wgpu::BindingResource::TextureView(&cloud_views[1]),
            },
        ],
    });

    let (sphere_vertices, sphere_indices) = generate_sky_sphere();
    let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("sky vertices"),
        contents: bytemuck::cast_slice(&sphere_vertices),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("sky indices"),
        contents: bytemuck::cast_slice(&sphere_indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    let index_count = sphere_indices.len() as u32;

    SkyState {
        pipeline,
        vertex_buffer,
        index_buffer,
        index_count,
        camera_buffer,
        camera_group,
        texture_group,
        uniform: sky_uniform,
        anim: SkyAnim::new(map, dome),
        basic: sky_dome_layers(map) && map.is_some_and(|m| m.is_basic()),
    }
}

/// `SkyConfig_Upgrade` 0x459700 defaults of a config without horizon fields.
fn default_sky_horizon() -> nfs_formats::SkyHorizon {
    nfs_formats::SkyHorizon {
        rotation: 0.0,
        start: 0,
        columns: 2,
        rows: 2,
        base: -100.0,
        height: 250.0,
        tiles: [(0, false); 16],
    }
}

/// The original start lasts 0x1c0 scheduler steps at 64 Hz (7 s): the announcer says "3" at
/// 4 s and "Go" at 7 s when the car is released (`Sched_Step` 0x414ff0, `docs/re/audio.md`).
fn original_start_countdown(session: &mut nfs_assets::RaceSession) {
    session.phase = nfs_assets::RacePhase::Countdown {
        remaining_secs: nfs_assets::audio::START_SECS,
        initial_secs: nfs_assets::audio::START_SECS,
    };
}

#[cfg(test)]
mod sim_loading_tests {
    use super::*;

    #[test]
    fn intro_index_cycles_across_starts_and_tracks() {
        // Same counter for every renderer: program start picks 1, then 2, 3, 4, 0, 1 ...
        let counter = std::sync::atomic::AtomicU32::new(0);
        let picks: Vec<_> = (0..6).map(|_| advance_intro_index(&counter, 5).unwrap()).collect();
        assert_eq!(picks, [1, 2, 3, 4, 0, 1]);
        // A track without CmAn entries arms no intro and keeps the index.
        assert_eq!(advance_intro_index(&counter, 0), None);
        assert_eq!(advance_intro_index(&counter, 5), Some(2));
    }

    fn put_f32(data: &mut [u8], offset: usize, value: f32) {
        data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    #[test]
    fn original_sim_preserves_road_pose_and_rejects_damage() {
        let mut data = [0u8; nfs_formats::SIM_FILE_SIZE];
        data[..4].copy_from_slice(b"Test");
        put_f32(&mut data, 0x40, 1100.0);
        put_f32(&mut data, 0x44, 2400.0);
        data[0x50..0x54].copy_from_slice(&1i32.to_le_bytes());
        put_f32(&mut data, 0x68, 3.2);
        put_f32(&mut data, 0x80, 3.9);
        put_f32(&mut data, 0x94, 6000.0);
        put_f32(&mut data, 0x10c, 1450.0);
        put_f32(&mut data, 0x110, 1450.0);

        let position = Vec3::new(30.0, 4.0, -12.0);
        let sim = simulation_from_bytes_at_pose(&data, position, 1.2).unwrap();
        assert_eq!(sim.body.mass, 1100.0);
        assert_eq!(sim.body.position.x, position.x);
        assert_eq!(sim.body.position.z, position.z);
        assert!((sim.body.position.y - position.y - sim.resting_height()).abs() < 1e-5);
        assert_eq!(sim.body.orientation, glam::Quat::from_rotation_y(1.2));
        assert!(simulation_from_bytes_at_pose(&data[..100], position, 1.2).is_err());
        put_f32(&mut data, 0x40, f32::NAN);
        assert!(simulation_from_bytes_at_pose(&data, position, 1.2).is_err());
    }

    #[test]
    fn quick_race_grid_respects_laps_sprint_and_opponents() {
        let mut course = nfs_assets::TrackCourse {
            waypoints: Vec::new(),
            checkpoints: Vec::new(),
            total_length: 0.0,
            is_circuit: true,
        };
        let (session, ai) = quick_race_grid(&course, 5, 3);
        assert_eq!(session.lap_tracker.total_laps, 5);
        assert_eq!(session.participants.len(), 4);
        assert_eq!(ai.len(), 3);
        let (session, ai) = quick_race_grid(&course, 3, 0);
        assert_eq!(session.lap_tracker.total_laps, 3);
        assert_eq!(session.participants.len(), 1);
        assert!(ai.is_empty());
        let (session, ai) = quick_race_grid(&course, 8, 7);
        assert_eq!(session.lap_tracker.total_laps, 8);
        assert_eq!((session.participants.len(), ai.len()), (8, 7));
        course.is_circuit = false;
        let (session, _) = quick_race_grid(&course, 5, 0);
        assert_eq!(session.lap_tracker.total_laps, 1);
    }
}

#[cfg(test)]
mod sky_tests {
    use super::*;

    fn block(kind: &str, clouds: [&str; 3]) -> nfs_formats::SkyMapBlock {
        nfs_formats::SkyMapBlock {
            capability: "HIGH".into(),
            kind: kind.into(),
            maps: ["st1a".into(), "sc1a".into(), "none".into()],
            alpha: String::new(),
            x_scale: [1.0, 2.0, 0.0],
            y_scale: [1.0, 2.0, 0.0],
            move_ratio: 400.0,
            wind_speed: [0.0, 2.0, 0.0],
            wind_direction: [90.0, 40.0, 0.0],
            warp_speed: 0.0,
            warp_amount: 0.0,
            clouds: clouds.map(String::from),
            region_b: None,
        }
    }

    #[test]
    fn basic_sky_is_a_dome_layer() {
        let mut basic = block("BASIC", ["flat", "none", "none"]);
        basic.maps = ["st1a".into(), "none".into(), "none".into()];
        assert!(BASIC_SKY_PORT && sky_dome_layers(Some(&basic)));
        assert!(sky_dome_layers(Some(&block("MULTINORMAL", ["flat", "cc1a", "none"]))));
        // BasicSky 0x45b380: a camera looking down tests every cell, MULTI* none.
        let down = Vec3::new(0.0, -0.8, -0.6);
        assert_eq!(sky_cull(down, 60.0, true).1[..2], [1.0, 1.0]);
        assert_eq!(sky_cull(down, 60.0, false).1[..2], [0.0, 0.0]);
        // forward.y 0.45: BASIC tests the outer cells only.
        let up = Vec3::new(0.0, 0.45, -0.893);
        assert_eq!(sky_cull(up, 60.0, true).1[..2], [1.0, 0.0]);
    }

    #[test]
    fn multi_sky_uses_the_original_dome_in_every_build() {
        let multi = block("MULTINORMAL", ["flat", "cc1a", "none"]);
        let basic = block("BASIC", ["", "", ""]);
        assert_eq!(sky_shader_source(Some(&multi)), SKY_SHADER);
        // BASIC on the dome is recorded too.
        assert_eq!(sky_shader_source(Some(&basic)), SKY_SHADER);
        let expect_none = if cfg!(feature = "experimental-original-port") { SKY_SHADER } else { SKY_BASELINE_SHADER };
        assert_eq!(sky_shader_source(None), expect_none);
    }

    #[test]
    fn sky_anim_moves_the_cloud_layer_once_per_frame() {
        // Alps-like: layer 1 wind 2 at 40 degrees, ratio 400 (camera offset).
        let mut multi = block("MULTINORMAL", ["flat", "cc1a", "none"]);
        multi.region_b = Some(Box::new(multi.clone()));
        let dome = nfs_formats::SkyDome { angle: 0.0, size: 1000.0, curvature: 0.0002, height: 125.0, scale: 1.5 };
        let mut anim = SkyAnim::new(Some(&multi), Some(&dome));
        let mut random = nfs_assets::precipitation::GameRandom::default();
        anim.frame(10.0, [0.0; 3], 0.0, &mut random);
        // Frame 2 at 60 fps: the 64 Hz step advanced by 1 -> one tick of the wind step.
        anim.frame(10.0 + 1.0 / 60.0, [0.0; 3], 0.0, &mut random);
        let g = anim.grid.as_ref().unwrap();
        let (step, moves) = nfs_formats::sky_wind_step(2.0, 40.0);
        assert!(moves);
        let one = nfs_formats::sky_drift_advance([0.0; 2], step, 1);
        assert_eq!(g.drift[1], nfs_formats::sky_drift_advance(one, step, 1));
        assert_eq!(g.drift[0], [0.0; 2], "the map layer has no wind");
        let mut u = SkyUniform::zeroed();
        anim.fill(&mut u);
        assert_eq!(u.blend[1], 1.0);
        assert_eq!(u.uv_inv, [1.0, 1.0, 0.5, 0.5]);
    }

    #[test]
    fn multi_sky_draws_one_layer_per_cloud_texture_with_its_blending() {
        let horizon = default_sky_horizon();
        let dome = nfs_formats::SkyDome { angle: 0.62, size: 1500.0, curvature: 0.0002, height: 44.4, scale: 0.236 };
        let one = block("MULTINORMAL", ["flat", "none", "none"]);
        let u = SkyUniform::new(Mat4::IDENTITY, &horizon, None, Some(&dome), Some(&one), [true, true], None, [false; 2], [false, true]);
        // Layer 1 has a map but no cloud texture: not drawn (`drawn_layers` = 1).
        assert_eq!((u.dome2[2], u.dome3[0]), (1.0, 0.0));
        assert_eq!((u.dome3[2], u.dome3[3]), (1.0, 2.0));
        let two = block("MULTINORMAL", ["flat", "cc1a", "none"]);
        let u = SkyUniform::new(Mat4::IDENTITY, &horizon, None, Some(&dome), Some(&two), [true, true], None, [false; 2], [true, true]);
        assert_eq!((u.dome2[2], u.dome3[0], u.dome3[1]), (1.0, 0.5, 0.5));
        assert_eq!(u.dome3[3], 3.0);
    }

    fn drive_camera(target: Vec3) -> Camera {
        let mut cam = Camera::new([[-1.0; 3], [1.0; 3]]);
        cam.mode = CameraMode::Drive;
        cam.drive_pos = Vec3::new(500.0, 3.0, -200.0);
        cam.drive_target = target;
        // Stale orbit center must not influence the sky.
        cam.center = Vec3::new(0.0, 0.0, 0.0);
        cam
    }

    #[test]
    fn sky_view_ignores_translation() {
        let a = drive_camera(Vec3::new(500.0, 3.0, -210.0)).sky_view();
        assert_eq!(a.col(3), glam::Vec4::new(0.0, 0.0, 0.0, 1.0));
    }

    #[test]
    fn sky_view_rotates_with_drive_yaw() {
        // Looking along -Z, the world +X direction appears on the right of the screen.
        let fwd = drive_camera(Vec3::new(500.0, 3.0, -210.0)).sky_view();
        let east = fwd.transform_vector3(Vec3::X);
        assert!(east.x > 0.99);
        // After turning to look along +X, world +X is straight ahead (-Z in view space).
        let turned = drive_camera(Vec3::new(510.0, 3.0, -200.0)).sky_view();
        let east = turned.transform_vector3(Vec3::X);
        assert!(east.z < -0.99, "{east:?}");
    }

    /// car.wgsl `vs_main` lighting (f32, world axes) against the recorded 0x446530 colours of
    /// the synthetic draws (nfs-assets fixtures/car-light.tsv): every channel within one step.
    #[test]
    fn shader_vertex_lighting_matches_recorded_0x446530_within_one_step() {
        const FIXTURE: &str = include_str!("../../nfs-assets/tests/fixtures/car-light.tsv");
        let f = |w: &str| f32::from_bits(u32::from_str_radix(w, 16).unwrap());
        let mut state = None;
        let mut checked = 0;
        for line in FIXTURE.lines().filter(|l| !l.starts_with('#')) {
            let c: Vec<&str> = line.splitn(4, '\t').collect();
            if c.len() < 4 {
                continue;
            }
            let x: std::collections::HashMap<&str, &str> = c[3].split(';').filter_map(|p| p.split_once('=')).collect();
            match c[0] {
                "light" => {
                    let w: Vec<u32> = x["state"].split(',').map(|v| u32::from_str_radix(v, 16).unwrap()).collect();
                    state = Some(nfs_assets::car_light::CarLightState::from_words(&w.try_into().unwrap(), false));
                }
                "vertex" if x["flags"] == "0" && x["index"] == "-" && x["skip"] == "-" => {
                    let st = state.as_ref().unwrap();
                    let p: Vec<&str> = x["param"].split(',').collect();
                    let (ka, kd, slot) = (f(p[0]), f(p[1]), p[2].parse::<usize>().unwrap());
                    if slot > 2 || kd <= 0.0 {
                        continue;
                    }
                    let m: Vec<f32> = x["model"].split(',').map(f).collect();
                    let rot = glam::Mat3::from_cols_array(&[m[0], m[1], m[2], m[4], m[5], m[6], m[8], m[9], m[10]]);
                    // Uniform: towards the light, ambient / diffuse of the slot (CarLighting::apply).
                    let sun = -Vec3::new(st.light_dir[0], st.light_dir[1], st.light_dir[2]);
                    let a = st.ambient[slot];
                    let d = st.diffuse[slot];
                    let bytes = |v: Vec3| v.to_array().map(|c| if c < -0.5 { 255.0 } else { c.round_ties_even().min(255.0) });
                    for (n, want) in x["normals"].split('|').zip(x["colour"].split('|')) {
                        let n: Vec<f32> = n.split(',').map(f).collect();
                        let nw = (rot * Vec3::new(n[0], n[1], n[2])).normalize();
                        let amb = Vec3::new(a[1], a[2], a[3]) * (ka * 255.0);
                        let dot = nw.dot(sun) * 255.0;
                        let got = if dot >= 0.0 { bytes(Vec3::new(d[1], d[2], d[3]) * kd * dot + amb) } else { bytes(amb) };
                        let w = u32::from_str_radix(want, 16).unwrap();
                        let want = [(w >> 16) & 255, (w >> 8) & 255, w & 255].map(|v| v as f32);
                        for k in 0..3 {
                            assert!((got[k] - want[k]).abs() <= 1.0, "{} {}: {got:?} vs {want:?}", c[1], c[2]);
                        }
                        checked += 1;
                    }
                }
                _ => {}
            }
        }
        assert!(checked > 500, "{checked}");
    }

    #[test]
    fn car_lighting_passes_the_reflection_alpha_scale() {
        let q = |v: f32| [1.0, v, v, v];
        let lighting = CarLighting {
            header: nfs_assets::car_light::TrackLightHeader {
                tint: q(0.7),
                ambient: q(0.3),
                interior: q(1.0),
                interior_diffuse: q(1.0),
                light_decal: q(1.0),
            },
            sun: [0.0, 10.0, 0.0, 1.0],
        };
        let mut uniform = CameraUniform::zeroed();
        lighting.apply(&mut uniform, [1.0, 0.5, 0.5, 0.5], false);
        assert_eq!(uniform.specular, [REFLECTION_ALPHA_SCALE, 0.0, 0.0, 1.0]);
        assert!(REFLECTION_ALPHA_SCALE > 0.0 && REFLECTION_ALPHA_SCALE <= 1.0);
        assert_eq!(uniform.ambient[0], [0.15, 0.15, 0.15, 1.0]);
        assert_eq!(uniform.sun, [0.0, 1.0, 0.0, 1.0]);
        // Covered road: the light comes from straight above whatever the sun.
        let covered = CarLighting { sun: [5.0, -3.0, 1.0, 1.0], ..lighting };
        covered.apply(&mut uniform, [1.0, 0.5, 0.5, 0.5], true);
        assert_eq!(uniform.sun, [0.0, 1.0, 0.0, 1.0]);
    }

    #[test]
    fn specular_atlas_puts_slot_k_in_the_kth_third() {
        let map = |name: &str, value: u8| nfs_assets::Texture {
            name: name.into(),
            width: 2,
            height: 2,
            rgba: vec![value; 16],
        };
        let textures = [map("SPC3", 30), map("SPC1", 10), map("SPC2", 20)];
        let (w, h, rgba) = specular_atlas(&textures).unwrap();
        assert_eq!((w, h), (6, 2));
        for y in 0..2 {
            for x in 0..6 {
                assert_eq!(rgba[(y * 6 + x) * 4], [10, 20, 30][x / 2]);
            }
        }
        assert!(specular_atlas(&textures[..2]).is_none());
    }
}

#[cfg(test)]
mod original_camera_tests {
    use super::*;
    use nfs_assets::camera::{DriverCamera, FlatWorld, PlayerCamera};
    use nfs_assets::physics::original_adapter::camera_car_from_sim;

    fn sim(yaw: f32) -> nfs_assets::physics::VehicleSimulation {
        let mut data = [0u8; nfs_formats::SIM_FILE_SIZE];
        data[..4].copy_from_slice(b"Test");
        for (offset, value) in [
            (0x40, 1100.0_f32),
            (0x44, 2400.0),
            (0x68, 3.2),
            (0x80, 3.9),
            (0x94, 6000.0),
            (0x10c, 1450.0),
            (0x110, 1450.0),
        ] {
            data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        data[0x50..0x54].copy_from_slice(&1i32.to_le_bytes());
        simulation_from_bytes_at_pose(&data, Vec3::new(20.0, 0.0, -50.0), yaw).unwrap()
    }

    #[test]
    fn original_pose_round_trips_through_the_6dof_body() {
        let mut sim = sim(0.7);
        sim.body.linear_velocity = Vec3::new(3.0, -0.5, -18.0);
        sim.body.angular_velocity = Vec3::new(0.1, 0.8, -0.05);
        let box_body = Vec3::new(0.02, 0.45, 0.1);
        let (pos, axes, vel, ang) = original_pose_from_body(&sim.body, box_body);
        let mut car = nfs_assets::physics::original_vehicle::OriginalCar::new(
            nfs_assets::physics::original_vehicle::CarSpecs::from_bytes(&[0u8; 0x1c4]),
        );
        car.position_330 = pos;
        car.axes_364 = axes;
        car.velocity_33c = vel;
        car.angular_388 = ang;
        let mut body = sim.body.clone();
        body.position = Vec3::ZERO;
        body.orientation = Quat::IDENTITY;
        set_body_from_original(&mut body, &car, box_body);
        let close = |a: Vec3, b: Vec3| (a - b).length() < 1e-4;
        assert!(close(body.position, sim.body.position));
        assert!(close(body.forward(), sim.body.forward()));
        assert!(close(body.up(), sim.body.up()));
        assert!(close(body.linear_velocity, sim.body.linear_velocity));
        assert!(close(body.angular_velocity, sim.body.angular_velocity));
        // The drawn original car uses the same frame as the body.
        let m = original_body_matrix(&car) * Mat4::from_translation(-box_body);
        let b = sim.body.transform_matrix();
        for p in [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::NEG_Z] {
            assert!(close(m.transform_point3(p), b.transform_point3(p)), "{p:?}");
        }
    }

    #[test]
    fn widescreen_keeps_the_4_3_vertical_fov() {
        let at_4_3 = hor_plus_vertical_fov(75.0, 4.0 / 3.0).to_degrees();
        assert!((at_4_3 - 59.84).abs() < 0.01, "{at_4_3}");
        for wide in [16.0 / 9.0, 21.0 / 9.0] {
            let v = hor_plus_vertical_fov(75.0, wide).to_degrees();
            assert!((v - at_4_3).abs() < 1e-4, "{wide}: {v}");
        }
        // Narrower than 4:3 keeps the horizontal 75 degrees instead.
        let narrow = hor_plus_vertical_fov(75.0, 1.0).to_degrees();
        assert!(narrow > at_4_3, "{narrow}");
    }

    #[test]
    fn horizontal_fov_75_is_59_8_vertical_at_4_3() {
        let v = vertical_fov(75.0, 640.0 / 480.0).to_degrees();
        assert!((v - 59.84).abs() < 0.01, "{v}");
        // perspective_rh x scale = 1 / tan(37.5 deg) at any aspect.
        for aspect in [4.0 / 3.0, 16.0 / 9.0, 0.5] {
            let p = Mat4::perspective_rh(vertical_fov(75.0, aspect), aspect, 0.5, 100.0);
            let expected = 1.0 / 37.5_f32.to_radians().tan();
            assert!((p.col(0).x - expected).abs() < 1e-5);
        }
    }

    #[test]
    fn tail_cam_sits_behind_and_above_the_6dof_body() {
        let half = [0.9, 0.65, 2.1];
        for yaw in [0.0_f32, 1.1, -2.5] {
            let sim = sim(yaw);
            // Index 2 of the cycle list = TailCam0 (a race starts at index 0, BumperCam).
            let mut player = PlayerCamera::new(DriverCamera::DEFAULT, 2);
            let car = camera_car_from_sim(&sim, Vec3::ZERO, half);
            for _ in 0..200 {
                player.advance(1.0 / 60.0, &car, &mut FlatWorld);
            }
            assert_eq!(player.name(), "TailCam0");
            let mut cam = Camera::new([[-1.0; 3], [1.0; 3]]);
            cam.mode = CameraMode::Drive;
            apply_original_view(&mut cam, &player.view(car.pos_330));
            let rel = cam.drive_pos - sim.body.position;
            // 3.30 m behind the rear bumper, 1.15 m up, along the scene body axes.
            let back = -rel.dot(sim.body.forward());
            assert!((back - (3.3 + half[2])).abs() < 0.01, "yaw {yaw}: {back}");
            assert!((rel.y - 1.15).abs() < 0.01, "yaw {yaw}: {rel:?}");
            assert!(rel.dot(sim.body.right()).abs() < 0.01);
            // Looks toward the car, horizon level, 75 deg horizontal, near 0.5.
            let fwd = (cam.drive_target - cam.drive_pos).normalize();
            assert!(fwd.dot(sim.body.forward()) > 0.9);
            assert!(cam.drive_up.y > 0.95);
            let right = fwd.cross(cam.drive_up);
            assert!(right.y.abs() < 1e-5);
            assert_eq!((cam.drive_hfov, cam.drive_near), (Some(75.0), 0.5));
        }
    }

    #[test]
    fn bumper_cam_is_rigid_in_scene_body_axes() {
        let sim = sim(0.7);
        let mut player = PlayerCamera::new(DriverCamera::DEFAULT, 0);
        let car = camera_car_from_sim(&sim, Vec3::ZERO, [0.9, 0.65, 2.1]);
        player.advance(0.1, &car, &mut FlatWorld);
        assert_eq!(player.name(), "BumperCam");
        let mut cam = Camera::new([[-1.0; 3], [1.0; 3]]);
        apply_original_view(&mut cam, &player.view(car.pos_330));
        let rel = cam.drive_pos - sim.body.position;
        assert!((rel - (sim.body.up() * 0.4 + sim.body.forward() * 0.9)).length() < 1e-4);
        let fwd = (cam.drive_target - cam.drive_pos).normalize();
        assert!((fwd - sim.body.forward()).length() < 1e-4);
        assert!((cam.drive_up - sim.body.up()).length() < 1e-4);
    }
}


#[cfg(test)]
mod wheel_placement_tests {
    use super::*;

    /// A car's SIM on its CRP model wheel pivots, or `None` without local game data.
    fn car_with_model_wheels(
        car: &str,
        sim_file: &str,
    ) -> Option<(
        nfs_assets::physics::VehicleSimulation,
        Vec<nfs_assets::CarWheel>,
    )> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../../local/game/GameData");
        let models = root.join("CarModel");
        if !models.join(format!("{car}.crp")).exists() {
            return None;
        }
        let mut files = nfs_assets::AssetFiles::new();
        for entry in std::fs::read_dir(&models).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            let lower = name.to_ascii_lowercase();
            // The car's own files and the shared (non-car) FSH packs.
            if lower.starts_with(&car.to_ascii_lowercase())
                || (lower.ends_with(".fsh") && !lower.ends_with("d.fsh") && !lower.ends_with("l.fsh"))
            {
                files.insert(name, std::fs::read(&path).unwrap());
            }
        }
        let scene = nfs_assets::load_car(&files, car).unwrap();
        let bytes = std::fs::read(root.join("Simulation/CarData").join(sim_file)).unwrap();
        let mut sim = simulation_from_bytes_at_pose(&bytes, Vec3::ZERO, 0.0).unwrap();
        sim.apply_model_wheels(&scene.car_wheels).unwrap();
        Some((sim, scene.car_wheels))
    }

    /// The drawn wheel centre, in the drawn chassis frame (`body * adapter`), is the CRP wheel
    /// part's pivot with only y moved by the compression, at rest, in a turn, and after the
    /// body was moved by something other than the step (barrier push-out, contact response).
    #[test]
    fn prototype_wheels_stay_at_the_model_pivots() {
        for (car, sim_file) in [
            ("964", "964coupe36.sim"),
            ("993", "993cabrio36.sim"),
            ("356a", "356Acoupe16.sim"),
        ] {
            let Some((mut sim, wheels)) = car_with_model_wheels(car, sim_file) else {
                continue;
            };
            let adapter = chassis_adapter_from_wheels(
                &sim,
                wheels.iter().map(|w| (w.wheel_index, Vec3::from(w.center))),
            );
            let controls = nfs_assets::physics::VehicleControls::default();
            let turn = nfs_assets::physics::VehicleControls {
                steer: 0.6,
                throttle: 0.3,
                ..Default::default()
            };
            for phase in 0..3 {
                for _ in 0..120 {
                    sim.step(None, if phase == 0 { &controls } else { &turn }, 1.0 / 60.0);
                }
                if phase == 2 {
                    sim.body.position += Vec3::new(0.7, 0.2, -0.4);
                    sim.body.orientation = Quat::from_rotation_y(0.3) * sim.body.orientation;
                }
                let chassis = sim.body.transform_matrix() * Mat4::from_translation(adapter);
                for w in &wheels {
                    let source = Vec3::from(w.center);
                    let m = prototype_wheel_world_matrix(&sim, w.wheel_index, source, adapter)
                        .unwrap();
                    let local = chassis.inverse().transform_point3(m.transform_point3(Vec3::ZERO));
                    let compression = sim.suspension.wheels[w.wheel_index].compression;
                    let at = format!("{car} wheel {} phase {phase}: {local:?} vs {source:?}", w.wheel_index);
                    assert!((local.x - source.x).abs() < 1e-4, "x {at}");
                    assert!((local.z - source.z).abs() < 1e-4, "z {at}");
                    assert!((local.y - source.y - compression).abs() < 1e-4, "y {at}");
                }
            }
        }
    }
}

/// The input word of the even 64 Hz step `step` (index `step / 2` from the race start at step
/// 0): recorded during the race (`Replay_RecordInput` 0x4143f0, the original packs 8 words per
/// record, 0x414060), read back in the replay (`Replay_ReadInput` 0x4144b0; no input after
/// the recorded end). Odd steps read no input.
fn replay_word(record: &mut Vec<u32>, replay: Option<&[u32]>, step: i32, live: u32) -> u32 {
    if step & 1 == 1 || step < 0 {
        return live;
    }
    let k = (step / 2) as usize;
    if let Some(words) = replay {
        return words.get(k).copied().unwrap_or(0);
    }
    if record.len() > k {
        record[k] = live;
    } else {
        record.resize(k, 0);
        record.push(live);
    }
    live
}

/// One 64 Hz step of the skid marks (`Car_WheelEffects` 0x4a2880 for every car that is active,
/// not frozen and not a track object `+0x52c & 0x80`; `SkidMarks_Fade` on odd steps). The store is
/// built on the first call over the track node bounds (approximation A324). Read, not recorded.
fn skid_step(
    feed: &mut Option<nfs_assets::skid_feed::SkidFeed>,
    nodes: Option<&nfs_assets::race::original_ai::track::TrackNodes>,
    cars: &[&nfs_assets::physics::original_vehicle::OriginalCar],
) {
    use nfs_assets::skid_feed::{SkidFeed, WheelInput};
    let feed = feed.get_or_insert_with(|| {
        let mut min = [f32::MAX; 2];
        let mut max = [f32::MIN; 2];
        let points = nodes.into_iter().flat_map(|n| n.nodes.iter().map(|n| n.pos_04));
        for p in points.chain(cars.iter().map(|c| c.position_330)) {
            min = [min[0].min(p[0]), min[1].min(p[2])];
            max = [max[0].max(p[0]), max[1].max(p[2])];
        }
        // SPECIALFX >= 2: the viewer has no such setting, marks are always on (A324).
        SkidFeed::new(min, max, true)
    });
    for (index, car) in cars.iter().enumerate() {
        if car.active_7f == 0 || car.frozen_7d != 0 || car.flags_52c & 0x80 != 0 {
            continue;
        }
        let wheels: [WheelInput; 4] = std::array::from_fn(|i| {
            let w = &car.wheels[i];
            WheelInput {
                contact: w.point_40,
                surface: w.tyre.surface_8c as u32,
                alt_grip: w.tyre.alt_grip_80 != 0,
                skid: w.tyre.skid_b8,
            }
        });
        feed.step_car(index, car.specs.tyre_width_84, car.vel_dir_348, &wheels);
    }
    feed.end_step();
}
