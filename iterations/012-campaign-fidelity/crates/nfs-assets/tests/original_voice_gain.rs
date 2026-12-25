//! `voice_gain_byte` against `Audio_VoiceRecomputeGain 0x589df0`, executed in Unicorn by
//! `scripts/research/replay-voice-gain.py` (fixture `tests/fixtures/voice-gain.tsv`, synthetic
//! voice records): the gain byte (voice +0x3d) must match exactly, with and without the
//! envelope table (+0x5c) and the lookup table (+0x54).
use nfs_assets::audio::{voice_gain_byte, GainTables};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/voice-gain.tsv");

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

#[test]
fn gain_byte_matches_the_original_bit_exact() {
    let text = std::fs::read_to_string(FIXTURE).unwrap();
    let mut n = 0;
    for line in text.lines().skip(1) {
        let c: Vec<&str> = line.split('\t').collect();
        let (env, vol, level, master, idx): (i32, i32, i32, i32, u8) = (
            c[0].parse().unwrap(),
            c[1].parse().unwrap(),
            c[2].parse().unwrap(),
            c[3].parse().unwrap(),
            c[4].parse().unwrap(),
        );
        let envelope: Option<Vec<i8>> = (c[5] != "-").then(|| unhex(c[5]).iter().map(|&b| b as i8).collect());
        let lookup: Option<[u8; 256]> = (c[6] != "-").then(|| unhex(c[6]).try_into().unwrap());
        let tables = GainTables {
            envelope: envelope.as_deref().map(|t| (t, idx)),
            lookup: lookup.as_ref(),
        };
        let got = voice_gain_byte(env, vol, level as i8, master as i8, tables);
        assert_eq!(got, c[7].parse::<u8>().unwrap(), "row {}: {line:.60}", n + 1);
        n += 1;
    }
    assert!(n >= 300, "{n} rows");
}

#[test]
fn level_127_keeps_the_volume() {
    for v in 0..=127 {
        assert_eq!(voice_gain_byte(127, v, 127, 127, GainTables::default()), v as u8);
    }
    assert_eq!(voice_gain_byte(127, 127, 40, 127, GainTables::default()), 40);
}
