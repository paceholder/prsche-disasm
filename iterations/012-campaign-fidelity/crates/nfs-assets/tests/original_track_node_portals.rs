//! `TrackNodes::step` / `TrackNodes::junction_ahead` against the original
//! `TrackNodes_Step` 0x4817d0 and `TrackNodes_JunctionAhead` 0x4816f0, recorded
//! in Unicorn on a synthetic 20-node graph (scripts/research/replay-track-node-portals.py;
//! layout in its docstring). No game data needed.
//!
//! Original behaviour not copied by the port:
//! - 0x4817d0 returns an `i16` (AX); the recorder sign-extends it, the port
//!   returns `i32`. Node counts here are far below the i16 range.
//! - Neither original function guards an unknown section (the section lookup
//!   returns -1 and the code indexes with it); our port returns `node` (step)
//!   or `None` (junction_ahead). The fixture has no such rows.

use nfs_assets::race::original_ai::track::{
    Junction, Section, SectionEnd, TrackNode, TrackNodes, NO_JUNCTION,
};

static FIXTURE: &str = include_str!("fixtures/track-node-portals.tsv");

fn end(node: i32, section: i32, end: i32) -> SectionEnd {
    SectionEnd { node, section, weight: 1.0, end }
}

fn graph() -> TrackNodes {
    let sections = vec![
        Section { ends: [end(0, 0, 0), end(9, 0, 1)], ..Default::default() },
        Section { ends: [end(10, 1, 0), end(19, -1, 1)], ..Default::default() },
    ];
    let mut end_junction_14 = vec![NO_JUNCTION; 20];
    end_junction_14[9] = 0;
    end_junction_14[10] = 1;
    let junction = |ends: Vec<(usize, usize)>| {
        let mut slots = [None; 8];
        for (i, e) in ends.iter().enumerate() {
            slots[i] = Some(*e);
        }
        Junction { ends, slots, ..Default::default() }
    };
    TrackNodes {
        nodes: vec![TrackNode::default(); 20],
        end_junction_14,
        sections,
        // J0: [section 1 start, section 0 end]; J1: [section 0 end, section 1 end]
        junctions: vec![junction(vec![(1, 0), (0, 1)]), junction(vec![(0, 1), (1, 1)])],
        ..Default::default()
    }
}

#[test]
fn matches_recorded_original() {
    let t = graph();
    let mut rows = 0;
    for line in FIXTURE.lines().filter(|l| !l.starts_with('#')).skip(1) {
        let f: Vec<&str> = line.split('\t').collect();
        let (node, delta, branch, out): (i32, i32, i32, i32) = (
            f[1].parse().unwrap(),
            f[2].parse().unwrap(),
            f[3].parse().unwrap(),
            f[4].parse().unwrap(),
        );
        match f[0] {
            "step" => assert_eq!(t.step(node, delta, branch), out, "step {node} {delta} {branch}"),
            "ahead" => {
                let got = t.junction_ahead(node, delta).map_or(-1, |j| j as i32);
                assert_eq!(got, out, "ahead {node} {delta}");
            }
            q => panic!("unknown query {q}"),
        }
        rows += 1;
    }
    assert!(rows >= 100, "fixture too small: {rows}");
}
