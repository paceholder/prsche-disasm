//! `Camera_ClampUnderCeiling 0x461370 (player, origin*, dy*) -> bool` on the retained support
//! tree, with its query `0x473420` ([`SupportTree::ceiling_polygons`]).
//!
//! Read from the raw x86 (Ghidra drops the third argument); it agrees with upstream
//! `runs/849-view-route-direction/entry_fe_service_849.cpp:523-671`. Notes: `docs/re/camera.md`
//! ("Ceiling clamp") of the research workspace. All positions are original world axes.
//!
//! x87 as the original (control word 0x27f): differences and compares are `f64`, the result is
//! stored to `f32`.

use super::original::{CameraWorld, Vec3};
use crate::car_light::plane_height;
use crate::physics::original_support::{SupportPolygon, SupportVertices};
use crate::physics::original_support_owner::normal;
use crate::physics::original_support_tree::SupportTree;

/// `0x461370`: may lower `dy` (eye height above `car_y`) under a pure-ceiling polygon over
/// `origin`; returns whether it did. `target_y = f32(car_y + dy)` is fixed for the whole loop
/// and the last matching polygon wins.
pub fn clamp_under_ceiling(
    tree: &SupportTree,
    polygons: &[SupportPolygon],
    car_y: f32,
    origin: Vec3,
    dy: &mut f32,
) -> bool {
    let target_y = (car_y as f64 + *dy as f64) as f32;
    let query = [origin[0], car_y, origin[2]];
    let mut found = false;
    for index in tree.ceiling_polygons(polygons, query, 1.0) {
        let polygon = &polygons[index];
        let vertices: &[[f32; 3]] = match &polygon.vertices {
            SupportVertices::Triangle(v) => v,
            SupportVertices::Quad(v) => v,
        };
        // `fsub 1.0; fcom target; ... fcomp origin.y`: kept when a vertex is more than 1 above
        // either height (ordered compares); skipped when all lie below, or with no vertices.
        let below = vertices.iter().all(|v| {
            let h = v[1] as f64 - 1.0;
            !(h > target_y as f64) && !(h > origin[1] as f64)
        });
        if below {
            continue;
        }
        // Centre band: skipped when `car.y - 2 <= c.y <= car.y + 2`.
        let cy = polygon.center[1] as f64;
        if !(car_y as f64 - 2.0 > cy) && car_y as f64 + 2.0 >= cy {
            continue;
        }
        let plane_y = plane_height(normal(polygon), vertices[0], origin);
        // `test ah, 1; je skip`: taken also when unordered.
        if plane_y - 1.0 >= target_y as f64 {
            continue;
        }
        let adjusted = (plane_y - car_y as f64) - 1.0;
        *dy = if adjusted > 1.0 { adjusted as f32 } else { 1.0 };
        found = true;
    }
    found
}

/// A camera world over a track's retained support tree: the ceiling clamp of 0x461370, no
/// track-node slope (the nodes give height 0, as [`super::FlatWorld`]).
pub struct SupportCeilingWorld<'a> {
    pub tree: &'a SupportTree,
    pub polygons: &'a [SupportPolygon],
}

impl CameraWorld for SupportCeilingWorld<'_> {
    fn node_step(&self, node: i32, delta: i32) -> i32 {
        node + delta
    }
    fn node_y(&self, _node: i32) -> f32 {
        0.0
    }
    fn clamp_under_ceiling(&mut self, car_pos: Vec3, pos: Vec3, dy: &mut f32) -> bool {
        clamp_under_ceiling(self.tree, self.polygons, car_pos[1], pos, dy)
    }
}

/// The player camera's world on a race track: the support-tree ceiling clamp when `ceiling` is
/// set, and the TailCam/HeliCam slope term from the node graph when `nodes` is set
/// (`TrackNodes_Step 0x4817d0 (node, delta, -1)`, node height `+0x08` = `pos_04[1]`); without
/// them no ceilings and slope 0.
pub struct TrackCameraWorld<'a> {
    pub ceiling: Option<SupportCeilingWorld<'a>>,
    pub nodes: Option<&'a crate::race::original_ai::track::TrackNodes>,
}

impl<'a> TrackCameraWorld<'a> {
    /// The ceiling clamp of `surface` when `ceiling` and the track has the original support
    /// backend; the node slope of `nodes` when `slope`.
    pub fn new(
        surface: Option<&'a crate::RoadSurface>,
        nodes: Option<&'a crate::race::original_ai::track::TrackNodes>,
        ceiling: bool,
        slope: bool,
    ) -> Self {
        Self {
            ceiling: surface.filter(|_| ceiling).and_then(|s| s.camera_ceiling_world()),
            nodes: nodes.filter(|n| slope && !n.nodes.is_empty()),
        }
    }
}

impl CameraWorld for TrackCameraWorld<'_> {
    fn node_step(&self, node: i32, delta: i32) -> i32 {
        match self.nodes {
            Some(nodes) => nodes.step(node, delta, -1),
            None => node + delta,
        }
    }
    fn node_y(&self, node: i32) -> f32 {
        match self.nodes {
            Some(nodes) => nodes.nodes.get(node as usize).map_or(0.0, |n| n.pos_04[1]),
            None => 0.0,
        }
    }
    fn clamp_under_ceiling(&mut self, car_pos: Vec3, pos: Vec3, dy: &mut f32) -> bool {
        match &mut self.ceiling {
            Some(world) => world.clamp_under_ceiling(car_pos, pos, dy),
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::original_support_tree::SceneRef;

    fn quad(y: f32, flags: u16) -> SupportPolygon {
        let v = [[-5.0, y, -5.0], [-5.0, y, 5.0], [5.0, y, 5.0], [5.0, y, -5.0]];
        SupportPolygon::new(SupportVertices::Quad(v), flags)
    }

    fn world(polygons: &[SupportPolygon]) -> SupportTree {
        let mut tree = SupportTree::original_scene();
        for i in 0..polygons.len() {
            tree.insert_scene(polygons, &[], SceneRef::Polygon(i)).unwrap();
        }
        tree
    }

    #[test]
    fn lowers_the_eye_under_a_pure_ceiling() {
        // Road (surface nibble 1) at 0, ceiling at 3.5.
        let polygons = [quad(0.0, 0xc001), quad(3.5, 0xc000)];
        let tree = world(&polygons);
        assert_eq!(tree.ceiling_polygons(&polygons, [0.0, 0.5, 0.0], 1.0), vec![1]);
        // Queried at the car (origin below the ceiling), target above it: clamped.
        let mut dy = 2.5;
        assert!(clamp_under_ceiling(&tree, &polygons, 0.5, [0.0, 0.5, 0.0], &mut dy));
        assert_eq!(dy, (3.5f64 - 0.5 - 1.0) as f32);
        // Target more than 1 below the ceiling: unchanged.
        let mut dy = 1.0;
        assert!(!clamp_under_ceiling(&tree, &polygons, 0.5, [0.0, 0.5, 0.0], &mut dy));
        assert_eq!(dy, 1.0);
        // An eye already within 1 of the (flat) ceiling sees every vertex "below": unchanged.
        let mut dy = 2.5;
        assert!(!clamp_under_ceiling(&tree, &polygons, 0.5, [0.0, 3.0, 0.0], &mut dy));
        assert_eq!(dy, 2.5);
        // Just outside the centre band.
        let mut dy = 2.9;
        assert!(clamp_under_ceiling(&tree, &polygons, 1.4, [0.0, 1.4, 0.0], &mut dy));
        assert_eq!(dy, ((3.5f64 - 1.4f32 as f64) - 1.0) as f32);
        // Outside the ceiling in XZ: no polygon.
        let mut dy = 2.5;
        assert!(!clamp_under_ceiling(&tree, &polygons, 0.5, [9.0, 0.5, 0.0], &mut dy));
    }

    #[test]
    fn skips_the_centre_band_and_road_polygons() {
        // Ceiling 1.5 above the car centre: inside the ±2 band.
        let polygons = [quad(2.0, 0xc000), quad(4.0, 0x8001)];
        let tree = world(&polygons);
        let mut dy = 3.0;
        assert!(!clamp_under_ceiling(&tree, &polygons, 0.5, [0.0, 0.5, 0.0], &mut dy));
        assert_eq!(dy, 3.0);
    }

    #[test]
    fn last_match_wins() {
        let polygons = [quad(4.0, 0xc000), quad(3.0, 0xc000)];
        let tree = world(&polygons);
        let mut dy = 4.0;
        assert!(clamp_under_ceiling(&tree, &polygons, 0.0, [0.0, 0.0, 0.0], &mut dy));
        assert_eq!(dy, (3.0f64 - 0.0 - 1.0) as f32);
    }
    #[test]
    fn node_slope_follows_the_graph_like_a_strip() {
        use crate::camera::{CameraWorld, NodeStrip};
        use crate::race::original_ai::track::{Section, SectionEnd, TrackNode, TrackNodes, NO_JUNCTION};
        let y: Vec<f32> = (0..12).map(|i| (i * i) as f32 * 0.25).collect();
        let end = |node, end| SectionEnd { node, section: 0, weight: 1.0, end };
        let nodes = TrackNodes {
            nodes: y
                .iter()
                .map(|&h| TrackNode { pos_04: [0.0, h, 0.0], ..Default::default() })
                .collect(),
            end_junction_14: vec![NO_JUNCTION; y.len()],
            sections: vec![Section { ends: [end(0, 0), end(11, 1)], ..Default::default() }],
            ..Default::default()
        };
        let world = TrackCameraWorld::new(None, Some(&nodes), true, true);
        let strip = NodeStrip { y: y.clone() };
        for node in [0, 1, 5, 9, 11] {
            for delta in [-3, 3] {
                let (a, b) = (world.node_step(node, delta), strip.node_step(node, delta));
                assert_eq!(a, b, "{node} {delta}");
                assert_eq!(world.node_y(a), strip.node_y(b));
            }
        }
        // Disabled: flat.
        let flat = TrackCameraWorld::new(None, Some(&nodes), true, false);
        assert_eq!(flat.node_y(5), 0.0);
    }
}
