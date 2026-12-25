//! `Sched_RateQuery` 0x414b10 against the original (`scripts/research/replay-sched-rate.py`:
//! run unchanged in Unicorn over rows 0..3, distances 0..1000, phases, `g_SchedStep` and the
//! flag; fixture `tests/fixtures/sched-rate.tsv`). Exact.

use nfs_assets::physics::sched_rate::rate_query;

const FIXTURE: &str = include_str!("fixtures/sched-rate.tsv");

#[test]
fn rate_query_matches_the_original() {
    let mut lines = FIXTURE.lines().filter(|l| !l.starts_with('#'));
    let header: Vec<&str> = lines.next().unwrap().split('\t').collect();
    let mut n = 0;
    for l in lines {
        let f: Vec<&str> = l.split('\t').collect();
        let g = |name: &str| f[header.iter().position(|h| *h == name).unwrap()];
        let i = |name: &str| g(name).parse::<i32>().unwrap();
        let dist = g("dist").parse::<f64>().unwrap() as f32;
        let r = rate_query(i("row") as usize, dist, i("phase"), i("step"), i("flag") != 0);
        let want = (
            i("steps_per_second"),
            i("steps_per_call"),
            g("dt").parse::<f64>().unwrap() as f32,
            i("fires") != 0,
        );
        assert_eq!((r.steps_per_second, r.steps_per_call, r.dt, r.fires), want, "{l}");
        n += 1;
    }
    assert!(n > 20000, "{n} rows");
}
