//! `voice_ramp` / `stream_ramp_ticks` against `Audio_FadeVoice 0x565dd0` and
//! `Audio_FadeStream 0x566ae0`, executed in Unicorn by `scripts/research/replay-voice-ramp.py`
//! (fixture `tests/fixtures/voice-ramp.tsv`, synthetic voice records): target +0x28 and step
//! +0x24 of every voice of the group, the stored stream target and the return values.
use nfs_assets::audio::{stream_ramp_ticks, voice_ramp};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/voice-ramp.tsv");

#[test]
fn ramp_law_matches_the_original_bit_exact() {
    let text = std::fs::read_to_string(FIXTURE).unwrap();
    let (mut voices, mut streams) = (0, 0);
    for line in text.lines() {
        let c: Vec<&str> = line.split('\t').collect();
        let n = |i: usize| c[i].parse::<i64>().unwrap();
        match c[0] {
            "voice" => {
                let (ticks, target, count) = (n(1) as i32, n(2) as i32, n(3) as usize);
                if count == 0 {
                    assert_eq!(n(4), -8, "unknown handle: {line}");
                    continue;
                }
                assert_eq!(n(4 + count), 3, "slot of the handle: {line}");
                for k in 0..count {
                    let cur = n(4 + k) as i32;
                    let (t, s) = c[5 + count + k].split_once(',').unwrap();
                    let r = voice_ramp(cur, target, ticks);
                    assert_eq!((r.target as i64, r.step as i64), (t.parse().unwrap(), s.parse().unwrap()), "{line}");
                    voices += 1;
                }
            }
            "stream" => {
                let (ms, target, cur) = (n(1) as i32, n(2) as i32, n(3) as i32);
                assert_eq!(n(4), 0, "{line}");
                assert_eq!(n(5), target as i8 as i64, "{line}");
                let r = voice_ramp(cur, target, stream_ramp_ticks(ms));
                assert_eq!((r.target as i64, r.step as i64), (n(6), n(7)), "{line}");
                streams += 1;
            }
            other => panic!("row {other}"),
        }
    }
    assert!(voices > 2000 && streams > 400, "{voices} {streams}");
}

#[test]
fn start_ramp_of_5_ms_is_one_tick() {
    assert_eq!(nfs_assets::audio::stream_ramp_effective_ticks(5), 1);
    assert_eq!(nfs_assets::audio::stream_ramp_effective_ticks(500), 50);
    assert_eq!(voice_ramp(127 << 16, -1, 5).step, ((-1 << 16) - (127 << 16)) / 5);
}
