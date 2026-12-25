//! Start grid slot `FUN_00410580` against the original (`scripts/research/replay-start-grid.py`:
//! run unchanged in Unicorn with the node step 0x4817d0 stubbed to `(a + b) mod 64` and logged;
//! synthetic lanes and widths; fixture `tests/fixtures/start-grid.tsv`). The node steps exactly,
//! the lateral offset within 1e-6 relative.

use nfs_assets::race::original_ai::start::{grid_ahead, grid_lateral, grid_right};

const FIXTURE: &str = include_str!("fixtures/start-grid.tsv");

#[test]
fn grid_slot_matches_the_original() {
    let mut lines = FIXTURE.lines().filter(|l| !l.starts_with('#'));
    let header: Vec<&str> = lines.next().unwrap().split('\t').collect();
    let mut n = 0;
    let mut two_racers = 0;
    for l in lines {
        let f: Vec<&str> = l.split('\t').collect();
        let g = |name: &str| f[header.iter().position(|h| *h == name).unwrap()];
        let i = |name: &str| g(name).parse::<i32>().unwrap();
        let x = |name: &str| g(name).parse::<f64>().unwrap() as f32;
        let (reverse, linear) = (i("reverse") != 0, i("linear") != 0);
        let (racers, grid, start) = (i("racers"), i("grid"), i("start"));
        let derby = (i("game_type") == 3 && i("derby") != 0).then(|| i("numcars"));
        // The step calls the original makes, with the stub's answers.
        let step = |a: i32, b: i32| (a + b).rem_euclid(64);
        let dir = if reverse { -1 } else { 1 };
        let mut calls = Vec::new();
        let first = if reverse && !linear {
            calls.push((0, -start));
            step(0, -start)
        } else {
            start
        };
        let ahead = grid_ahead(racers, grid, derby) * dir;
        calls.push((first, ahead));
        let want_calls: Vec<(i32, i32)> = g("steps")
            .split(';')
            .map(|c| {
                let (a, b) = c.split_once(',').unwrap();
                (a.parse().unwrap(), b.parse().unwrap())
            })
            .collect();
        assert_eq!(calls, want_calls, "{l}");
        assert_eq!(step(first, ahead), i("node"), "{l}");
        let lateral = grid_lateral(
            [i("lanes_l"), i("lanes_r")],
            [x("width_l"), x("width_r")],
            i("node1_lanes") != 0,
            grid_right(grid, reverse),
        );
        let want = x("lateral");
        // A grid node without lanes divides 0/0 in both (NaN).
        let same = (lateral.is_nan() && want.is_nan())
            || (lateral - want).abs() <= 1e-6 * want.abs().max(1.0);
        assert!(same, "{lateral} vs {want}: {l}");
        assert_eq!((x("up"), x("fwd")), (0.5, 0.0));
        if racers == 2 && derby.is_none() {
            assert_eq!(ahead, dir, "two racers share the first node ahead");
            two_racers += 1;
        }
        n += 1;
    }
    assert_eq!(n, 1152);
    assert!(two_racers > 0);
}
