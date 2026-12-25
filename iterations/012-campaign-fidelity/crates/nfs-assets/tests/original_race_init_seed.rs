//! The race-start seeding against the original race init, executed in Unicorn by
//! `scripts/research/replay-rand-seed.py --race-init-out` (fixture
//! `tests/fixtures/race-init-seed.tsv`).
//!
//! Per case the recorder sets `RAND_SEED` [0x657a34] through the original option path (key
//! stream `{37, value}` → duplicate filter 0x4b6560 → applier 0x4b4b80), then runs the race init
//! 0x414eb0 from its entry to 0x414f03, so `Rand_Seed` 0x4a4780 and the particle seed 0x44fd00
//! run for real. Cases: the `fe.txt` value 8165, two command-line overrides after it, a restart
//! (race init again after 50 draws) and the five 500-value input blocks of upstream run 851.
use nfs_assets::physics::original_lcg::{
    OriginalLcg, FE_RAND_SEED, SEED_MULTIPLIER, SEED_STATE, SHIPPED_MULTIPLIER, SHIPPED_STATE,
};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/race-init-seed.tsv");
const RAND_SEED_KEY: u32 = 37;

fn hex(s: &str) -> Vec<u32> {
    s.split(',')
        .map(|v| u32::from_str_radix(v, 16).unwrap())
        .collect()
}

/// 0x44fd00 as read (particle cells [0x5ceae0] / [0x5ceae4]): the same constants as
/// `Rand_Seed`, `seed % 500` steps of `state · 0xffffcd15 & 0xffff`. Not ported yet (task 3.1 of
/// `upstream-cpp-particles-rng`, deferred); here only to check the recording.
fn particle_seed(seed: u32) -> (u32, u32) {
    let mut state = SEED_STATE;
    for _ in 0..seed % 500 {
        state = state.wrapping_mul(0xffff_cd15) & 0xffff;
    }
    (state, SEED_MULTIPLIER)
}

#[test]
fn race_init_seeding_matches_the_original() {
    let text = std::fs::read_to_string(FIXTURE).unwrap();
    let mut lines = text.lines().filter(|l| !l.starts_with('#'));
    let header: Vec<&str> = lines.next().unwrap().split('\t').collect();
    assert_eq!(
        header,
        ["case", "stream", "option", "prior", "restart", "after"]
    );
    let shipped = [SHIPPED_STATE, SHIPPED_MULTIPLIER, 0, 0, SHIPPED_STATE, SHIPPED_MULTIPLIER];
    let (mut rows, mut fe_rows, mut run851) = (0, 0, 0);
    for line in lines {
        let c: Vec<&str> = line.split('\t').collect();
        let name = c[0];
        let (stream, option) = (hex(c[1]), hex(c[2])[0]);
        let (prior, after) = (hex(c[3]), hex(c[5]));
        // The option holds the last RAND_SEED entry of the stream (0x4b6560 keeps the last).
        let last = stream
            .chunks(2)
            .filter(|e| e[0] == RAND_SEED_KEY)
            .last()
            .unwrap()[1];
        assert_eq!(option, last, "{name}: RAND_SEED after the option path");

        let mut lcg = OriginalLcg {
            state_5d1028: prior[0],
            multiplier_5d102c: prior[1],
            product_655a0c: prior[2],
        };
        lcg.reseed(option);
        if c[4] != "0" {
            // A restart: draws in between, then the race init seeds again from the option. With
            // seed % 500 != 0 the last product is overwritten, so the draws leave no trace.
            assert_ne!(option % 500, 0);
            for _ in 0..c[4].parse::<usize>().unwrap() {
                lcg.next_word();
            }
            lcg.reseed(option);
        }
        assert_eq!(
            [lcg.state_5d1028, lcg.multiplier_5d102c, lcg.product_655a0c],
            [after[0], after[1], after[2]],
            "{name}: generator after the race init"
        );
        assert_eq!(after[3], 0, "{name}: [0x655a10]");
        let (ps, pm) = particle_seed(option);
        assert_eq!([after[4], after[5]], [ps, pm], "{name}: particle cells");

        if prior == shipped {
            // A fresh process: the race start of the engine.
            assert_eq!(OriginalLcg::seeded(option), lcg, "{name}: seeded()");
            if option == FE_RAND_SEED {
                assert_eq!(OriginalLcg::race_start(), lcg, "{name}: race_start()");
                fe_rows += 1;
            }
        }
        if name.starts_with("run851-") {
            run851 += 1;
        }
        rows += 1;
    }
    assert_eq!((rows, fe_rows, run851), (2504, 2, 2500));
}
