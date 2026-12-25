//! `SupportTree::insert_scene` with special objects and `SupportTree::track_objects`
//! against the original retained scene tree (0x483800 / 0x484ae0 / 0x484320 with the
//! type-0 callbacks 0x486490 / 0x486560) and the track-object query `0x473870`
//! (leaves of 0x484630 at radius 3.0, type-0 records, 0x486510 bounds test),
//! recorded in Unicorn on synthetic scenes (scripts/research/replay-track-query.py).
//! Bit for bit: tree shape and record order per node, then the returned object list
//! with its duplicates and order.

use nfs_assets::physics::{
    original_support_loader::{AssembledSupport, SupportLoad},
    original_scene_objects::{EdgeObject, SceneObject, SpecialKind, SpecialObject},
    original_support::{SupportPolygon, SupportVertices},
    original_support_tree::{SceneRef, SupportTree},
};

static TREES: &str = include_str!("fixtures/track-query-trees.tsv");
static CALLS: &str = include_str!("fixtures/track-query-calls.tsv");

fn floats(text: &str) -> Vec<f32> {
    text.split(',')
        .map(|h| f32::from_bits(u32::from_str_radix(h, 16).unwrap()))
        .collect()
}

fn points(text: &str) -> Vec<[f32; 3]> {
    floats(text).chunks(3).map(|c| [c[0], c[1], c[2]]).collect()
}

fn rows(text: &str) -> Vec<Vec<&str>> {
    let mut lines = text.lines().filter(|l| !l.starts_with('#'));
    lines.next();
    lines.map(|l| l.split('\t').collect()).collect()
}

fn canonical(tree: &SupportTree) -> String {
    fn visit(tree: &SupportTree, index: usize, rows: &mut Vec<String>) {
        let node = &tree.nodes[index];
        let mask: u32 = node
            .cell
            .children
            .iter()
            .enumerate()
            .filter(|(_, c)| c.is_some())
            .map(|(i, _)| 1 << i)
            .sum();
        let records = match &node.records {
            None => "-".into(),
            Some(v) if v.is_empty() => "_".into(),
            Some(v) => v
                .iter()
                .map(|r| match r {
                    SceneRef::Polygon(i) => format!("p{i}"),
                    SceneRef::Object(i) => format!("o{i}"),
                })
                .collect::<Vec<_>>()
                .join(","),
        };
        rows.push(format!("{}:{mask}:{records}", node.cell.packed));
        for child in node.cell.children.iter().flatten() {
            visit(tree, *child, rows);
        }
    }
    let mut rows = vec![];
    visit(tree, 0, &mut rows);
    assert_eq!(rows.len(), tree.nodes.len());
    rows.join(";")
}

struct Scene {
    tree: SupportTree,
    objects: Vec<SceneObject>,
}

fn build(row: &[&str]) -> Scene {
    let polygons: Vec<SupportPolygon> = row[1]
        .split('/')
        .map(|text| {
            let p = points(text);
            let vertices = match p.len() {
                3 => SupportVertices::Triangle(p.try_into().unwrap()),
                4 => SupportVertices::Quad(p.try_into().unwrap()),
                n => panic!("{n} vertices"),
            };
            SupportPolygon::new(vertices, 1)
        })
        .collect();
    let objects: Vec<SceneObject> = if row[2] == "-" {
        vec![]
    } else {
        row[2]
            .split('/')
            .enumerate()
            .map(|(i, text)| {
                let parts: Vec<&str> = text.split(':').collect();
                match parts[0] {
                    "e" => {
                        let p = points(parts[2]);
                        let edge = EdgeObject::from_source(
                            parts[1].parse().unwrap(),
                            [p[0], p[1]],
                            i,
                        );
                        assert_eq!(edge.endpoints, [p[0], p[1]], "EDG constructor");
                        SceneObject::Edge(edge)
                    }
                    kind => {
                        let p = points(parts[1]);
                        SceneObject::Special(SpecialObject {
                            kind: if kind == "c" {
                                SpecialKind::Cylinder
                            } else {
                                SpecialKind::Box
                            },
                            lower: p[0],
                            upper: p[1],
                        })
                    }
                }
            })
            .collect()
    };
    let mut tree = SupportTree::original_scene();
    for label in row[3].split(',') {
        let index = label[1..].parse().unwrap();
        let record = if label.starts_with('p') {
            SceneRef::Polygon(index)
        } else {
            SceneRef::Object(index)
        };
        tree.insert_scene(&polygons, &objects, record).unwrap();
    }
    assert_eq!(canonical(&tree), row[4], "{}: tree", row[0]);
    Scene { tree, objects }
}

#[test]
fn track_objects_match_original_query() {
    let scenes: Vec<(String, Scene)> = rows(TREES)
        .iter()
        .map(|row| (row[0].to_string(), build(row)))
        .collect();
    assert_eq!(scenes.len(), 4);
    let (mut calls, mut hits, mut duplicates, mut skipped_null_leaf) = (0, 0, 0, 0);
    for row in rows(CALLS) {
        let (_, scene) = scenes.iter().find(|(name, _)| name == row[0]).unwrap();
        let pos = points(row[1])[0];
        let r = floats(row[2])[0];
        let got = scene.tree.track_objects(&scene.objects, pos, r);
        let want: Vec<usize> = if row[3] == "-" {
            vec![]
        } else {
            row[3].split(',').map(|v| v.parse().unwrap()).collect()
        };
        assert_eq!(got, want, "{} pos {pos:?} r {r}", row[0]);
        calls += 1;
        hits += usize::from(!want.is_empty());
        let mut unique = want.clone();
        unique.sort_unstable();
        unique.dedup();
        duplicates += usize::from(unique.len() != want.len());
        // A special within r of pos, but only in leaves without records or outside the
        // 3.0 leaf radius: the query misses it, as in the original.
        skipped_null_leaf += usize::from(
            want.is_empty()
                && scene.objects.iter().any(|o| match o {
                    SceneObject::Special(s) => s.near_point(pos, r),
                    _ => false,
                }),
        );
    }
    assert_eq!(calls, 629);
    assert!(hits > 400 && duplicates > 100 && skipped_null_leaf > 0);
}

/// The scene build of the track loader (`RoadSurface::from_original_scene_support_with_specials`:
/// polygons and specials merged by article index, EDG after) on the recorded scenes, one
/// article per polygon or special in the recorded insertion order: `TrackObjectQuery::near`
/// returns the recorded lists (special indices relative to the first special).
#[test]
fn road_surface_scene_build_matches_original_query() {
    let calls = rows(CALLS);
    let mut checked = 0;
    for row in rows(TREES) {
        let scene = build(&row);
        let edges: Vec<SceneObject> =
            scene.objects.iter().filter(|o| matches!(o, SceneObject::Edge(_))).cloned().collect();
        let base = edges.len();
        assert!(scene.objects[..base].iter().all(|o| matches!(o, SceneObject::Edge(_))));
        let polygons: Vec<SupportPolygon> = row[1]
            .split('/')
            .map(|text| {
                let p = points(text);
                SupportPolygon::new(
                    if p.len() == 3 {
                        SupportVertices::Triangle(p.try_into().unwrap())
                    } else {
                        SupportVertices::Quad(p.try_into().unwrap())
                    },
                    1,
                )
            })
            .collect();
        // Articles = insertion order without the EDG records.
        let mut load = SupportLoad::default();
        let mut specials = vec![];
        let mut article = 0;
        for label in row[3].split(',') {
            let index: usize = label[1..].parse().unwrap();
            if label.starts_with('p') {
                assert_eq!(index, load.polygons.len(), "polygons in arena order");
                load.polygons.push(AssembledSupport {
                    polygon: polygons[index].clone(),
                    colors: vec![0; 4],
                    article_index: article,
                    primitive_index: 0,
                    polygon_index: 0,
                });
            } else if index >= base {
                assert_eq!(index - base, specials.len(), "specials in arena order");
                specials.push((article, scene.objects[index].clone()));
            } else {
                continue;
            }
            article += 1;
        }
        let names: Vec<String> = (0..article).map(|i| format!("a{i}")).collect();
        let surface = nfs_assets::RoadSurface::from_original_scene_support_with_specials(
            load, &names, edges, specials,
        )
        .unwrap();
        assert_eq!(surface.original_scene_object_count(), Some(base));
        let query = surface.track_object_query();
        for call in calls.iter().filter(|c| c[0] == row[0]) {
            let want: Vec<usize> = if call[3] == "-" {
                vec![]
            } else {
                call[3].split(',').map(|v| v.parse::<usize>().unwrap() - base).collect()
            };
            let got = query
                .as_ref()
                .map_or(vec![], |q| q.near(points(call[1])[0], floats(call[2])[0]));
            assert_eq!(got, want, "{} {}", row[0], call[1]);
            checked += 1;
        }
    }
    assert_eq!(checked, 629);
}
