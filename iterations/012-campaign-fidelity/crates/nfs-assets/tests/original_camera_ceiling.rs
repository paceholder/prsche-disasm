//! `Camera_ClampUnderCeiling` 0x461370 on real tracks, recorded by executing nfs5.exe in
//! Unicorn (`scripts/research/replay-camera.py --ceiling`; workspace notes `docs/re/camera.md`
//! "Ceiling clamp").
//!
//! The recorder builds the track's type-1 support polygons with the original constructors and
//! the retained tree with the original insertion (polygon-only, as
//! `replay-road-support.py`), then calls 0x461370 (player 0, origin, dy) under the pure-ceiling
//! polygons of the Coastal tunnel, Forest and Alps. The port builds the same arena
//! (`RoadSurface::from_original_scene_support` without edges) and must return the same flag and
//! the same `dy` bit for bit. Needs `local/game` and the local fixture (skipped otherwise).
//!
//! Spec: player-camera "Camera stays under ceilings".

#[macro_use]
#[path = "support/local_fixtures.rs"]
mod local_fixtures;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use local_fixtures::Fixture;
use nfs_assets::camera::clamp_under_ceiling;
use nfs_assets::physics::original_support_loader::assemble_initial_track_support;
use nfs_assets::RoadSurface;

static CEILING: Fixture = Fixture::new("camera-ceiling.tsv");

fn game() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../local/game/GameData/Track")
}

fn load(name: &str) -> RoadSurface {
    let dir = game();
    let raw = std::fs::read(dir.join(format!("{name}.crp"))).unwrap();
    let crp = nfs_formats::track::parse_track_crp(&raw).unwrap();
    let anim_text = std::fs::read_to_string(dir.join("animdefs.txt")).unwrap();
    let anim = nfs_formats::animdefs::parse_animdefs(&anim_text).unwrap();
    let load = assemble_initial_track_support(&crp, &anim).unwrap();
    let names = vec![String::new(); crp.articles.len()];
    RoadSurface::from_original_scene_support(load, &names, vec![]).unwrap()
}

fn floats(s: &str) -> Vec<f32> {
    s.split(',')
        .map(|h| f32::from_bits(u32::from_str_radix(h, 16).unwrap()))
        .collect()
}

fn v3(s: &str) -> [f32; 3] {
    let v = floats(s);
    [v[0], v[1], v[2]]
}

#[test]
fn ceiling_clamp_on_real_tracks_matches_the_original() {
    skip_without_local_fixtures!(CEILING);
    let mut lines = CEILING.lines().filter(|l| !l.starts_with('#'));
    let header: Vec<&str> = lines.next().unwrap().split('\t').collect();
    let col = |name: &str| header.iter().position(|h| *h == name).unwrap();
    let (c_case, c_car, c_origin, c_dy_in, c_ret, c_dy) =
        (col("case"), col("car"), col("origin"), col("dy_in"), col("ret"), col("dy"));
    let mut tracks: HashMap<String, RoadSurface> = HashMap::new();
    let (mut calls, mut clamped) = (0, 0);
    let mut per_track: HashMap<String, usize> = HashMap::new();
    for line in lines {
        let f: Vec<&str> = line.split('\t').collect();
        let case = f[c_case];
        let track = case.split('/').next().unwrap().to_string();
        let surface = tracks.entry(track.clone()).or_insert_with(|| load(&track));
        let (tree, polygons) = surface.original_arena().unwrap();
        let car = v3(f[c_car]);
        let origin = v3(f[c_origin]);
        let mut dy = floats(f[c_dy_in])[0];
        let ret = clamp_under_ceiling(tree, polygons, car[1], origin, &mut dy);
        let want_ret: u8 = f[c_ret].parse().unwrap();
        let want_dy = floats(f[c_dy])[0];
        assert_eq!(ret as u8, want_ret, "{case}: return (car {car:?}, origin {origin:?})");
        assert_eq!(dy.to_bits(), want_dy.to_bits(), "{case}: dy {dy} vs {want_dy}");
        calls += 1;
        clamped += ret as usize;
        *per_track.entry(track).or_default() += ret as usize;
    }
    eprintln!("0x461370: {calls} calls, {clamped} clamped ({per_track:?}), all bit-exact");
    assert!(calls >= 1000 && clamped >= 100, "too few cases: {calls} calls, {clamped} clamped");
    assert!(per_track.values().all(|&n| n > 0), "a track without a clamp: {per_track:?}");
}
