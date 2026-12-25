//! `cents_to_rate` / `voice_rate` against `Audio_CentsToRate 0x589e80` and
//! `Voice_UpdatePitch 0x589f40`, executed in Unicorn by `scripts/research/replay-voice-pitch.py`
//! (fixture `tests/fixtures/voice-pitch.tsv`, synthetic cents and voice records): the 4.12
//! rate, the multiplier +0x6a and the output rate +0x6e must match exactly.
use nfs_formats::{cents_to_rate, voice_pitch_cents, voice_rate, voice_rate_mul};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/voice-pitch.tsv"
);

#[test]
fn integer_pitch_matches_the_original_bit_exact() {
    let text = std::fs::read_to_string(FIXTURE).unwrap();
    let (mut rates, mut voices) = (0, 0);
    for line in text.lines() {
        let c: Vec<&str> = line.split('\t').collect();
        let n = |i: usize| c[i].parse::<i64>().unwrap();
        match c[0] {
            "rate" => {
                assert_eq!(cents_to_rate(n(1) as i32) as i64, n(2), "cents {}", n(1));
                rates += 1;
            }
            "voice" => {
                let (base, control, range, pitch, cached) = (
                    n(1) as i16,
                    n(2) as i8,
                    n(3) as i16,
                    n(4) as u16,
                    n(5) as u16,
                );
                let cents = voice_pitch_cents(base, control, range);
                let mul = if cached != 0 {
                    cached
                } else {
                    cents_to_rate(cents) as u16
                };
                assert_eq!(mul as i64, n(6), "{line}");
                let out = if cached != 0 {
                    voice_rate_mul(pitch, cached)
                } else {
                    voice_rate(pitch, cents)
                };
                assert_eq!(out as i64, n(7), "{line}");
                voices += 1;
            }
            other => panic!("row {other}"),
        }
    }
    assert!(rates > 6000 && voices > 1000, "{rates} {voices}");
}

#[test]
fn crossref_r8_cases() {
    assert_eq!(cents_to_rate(0), 4096);
    assert_eq!(cents_to_rate(1200), 8192);
    assert_eq!(cents_to_rate(-1200), 2048);
    assert_eq!(cents_to_rate(-422), 3208);
    assert_eq!(voice_rate(0x1000, 0), 0x1000);
}
