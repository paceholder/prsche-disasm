//! `OriginalLcg` against the original generator seeding, executed in Unicorn by
//! `scripts/research/replay-rand-seed.py` (fixture `tests/fixtures/rand-seed.tsv`):
//! `Rand_Seed` 0x4a4780 from given prior globals (`[0x5d1028]`, `[0x5d102c]`, `[0x655a0c]`,
//! `[0x655a10]`), then 32 runs of the inline misfire draw of `Car_EngineDriveForce`
//! (0x49e461..0x49e496). The state, multiplier and last product after the seed and every drawn
//! word, product and state must match bit for bit.
use nfs_assets::physics::original_lcg::{OriginalLcg, FE_RAND_SEED};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/rand-seed.tsv");

fn hex(s: &str) -> Vec<u32> {
    s.split(',')
        .map(|v| u32::from_str_radix(v, 16).unwrap())
        .collect()
}

#[test]
fn rand_seed_and_draws_match_the_original() {
    let text = std::fs::read_to_string(FIXTURE).unwrap();
    let mut lines = text.lines().filter(|l| !l.starts_with('#'));
    let header: Vec<&str> = lines.next().unwrap().split('\t').collect();
    assert_eq!(
        header,
        ["case", "seed", "prior", "after", "words", "products", "states"]
    );
    let mut rows = 0;
    let mut fe_seed_seen = false;
    for line in lines {
        let c: Vec<&str> = line.split('\t').collect();
        let (name, seed) = (c[0], hex(c[1])[0]);
        let (prior, after) = (hex(c[2]), hex(c[3]));
        let (words, products, states) = (hex(c[4]), hex(c[5]), hex(c[6]));
        let mut lcg = OriginalLcg {
            state_5d1028: prior[0],
            multiplier_5d102c: prior[1],
            product_655a0c: prior[2],
        };
        lcg.reseed(seed);
        assert_eq!(
            [lcg.state_5d1028, lcg.multiplier_5d102c, lcg.product_655a0c],
            [after[0], after[1], after[2]],
            "{name}: globals after Rand_Seed"
        );
        if prior[2] == 0 {
            assert_eq!(OriginalLcg::seeded(seed), lcg, "{name}: seeded()");
        }
        if seed == FE_RAND_SEED && prior[2] == 0 {
            assert_eq!(OriginalLcg::race_start(), lcg, "{name}: race_start()");
            fe_seed_seen = true;
        }
        for (i, ((&w, &p), &s)) in words.iter().zip(&products).zip(&states).enumerate() {
            assert_eq!(lcg.next_word(), w, "{name}: word {i}");
            assert_eq!((lcg.product_655a0c, lcg.state_5d1028), (p, s), "{name}: draw {i}");
        }
        rows += 1;
    }
    assert_eq!(rows, 65);
    assert!(fe_seed_seen);
}
