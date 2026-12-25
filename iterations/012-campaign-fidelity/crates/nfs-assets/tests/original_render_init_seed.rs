//! Render-init seeding against the original: `GameRandom::render_init` (0x44f240) replayed on
//! `fixtures/render-init-seed.tsv`, recorded by `scripts/research/replay-render-init-seed.py`
//! (Unicorn, x87 CW 0x27f; 50 generator states: the data-section state, seeds plus draws,
//! random states, carry chains). Bit-exact: the generator state after the call, the 267
//! gradients and the 4096-word permutation (first four cases).
//!
//! Spec: weather "Snow and rain boxes" (generator seeding at render init).

use std::collections::HashMap;

use nfs_assets::precipitation::GameRandom;

const RECORDING: &str = include_str!("fixtures/render-init-seed.tsv");

fn words(s: &str) -> Vec<u32> {
    s.split(',').map(|v| u32::from_str_radix(v, 16).unwrap()).collect()
}

fn bytes(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

#[test]
fn render_init_seeding_matches_the_original() {
    let mut cases = 0;
    for line in RECORDING.lines().filter(|l| l.starts_with("case\t")) {
        let c: Vec<&str> = line.splitn(4, '\t').collect();
        let f: HashMap<&str, &str> = c[3].split(';').filter_map(|kv| kv.split_once('=')).collect();
        let w = words(f["start"]);
        let mut g = GameRandom::from_state([w[0], w[1], w[2], w[3], w[4], w[5]]);
        let (gradients, permutation) = g.render_init();
        assert_eq!(g.state().to_vec(), words(f["after"]), "case {}: generator after", c[2]);
        if let Some(gr) = f.get("gradients") {
            let ours: Vec<u8> = gradients.iter().flat_map(|v| v.to_le_bytes()).collect();
            assert_eq!(ours, bytes(gr), "case {}: gradients", c[2]);
            let ours: Vec<u8> = permutation.iter().flat_map(|v| v.to_le_bytes()).collect();
            assert_eq!(ours, bytes(f["permutation"]), "case {}: permutation", c[2]);
        }
        cases += 1;
    }
    assert_eq!(cases, 50);
}
