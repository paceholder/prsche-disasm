//! Voice set-up against the original `Audio_PlayPatchLayers 0x5907b0` (with `0x599100`,
//! `0x590420`, the library PRNG `0x598ff0` and the jitter `0x5990c0`), executed in Unicorn by
//! `scripts/research/replay-voice-setup.py`:
//! - `tests/fixtures/voice-setup-synth.tsv`: PRNG steps from chosen states, jitter ranges and 400
//!   plays of synthetic tag streams (synthetic, committed);
//! - `local/fixtures/voice-setup-banks.tsv`: every slot of `SND_coll.bnk`, `fesfx.bnk` and
//!   `sd1b.bnk` with five play params (game-derived, skipped without it).
//! Every voice field and the PRNG state after each play must match exactly.
#[macro_use]
#[path = "support/local_fixtures.rs"]
mod local_fixtures;
#[allow(unused_imports)]
use local_fixtures::Fixture;

use std::collections::HashMap;
use std::path::Path;

use nfs_assets::audio::{play_patch, AudioPrng, PlayParams, VoiceSetup};
use nfs_formats::{parse_viv, patch_header_offset, patch_records, viv_file};

const SYNTH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/voice-setup-synth.tsv");
static BANKS: Fixture = Fixture::new("voice-setup-banks.tsv");

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn fields(v: &VoiceSetup) -> Vec<i64> {
    vec![
        v.cents as i64, v.range as i64, v.mul as i64, v.rate as i64, v.pitch as i64, v.level as i64,
        v.gain as i64, v.pan as i64, v.control as i64, v.spread as i64, v.volume as i64, v.env as i64,
        v.env_ticks as i64, v.env_step as i64, v.idx4a as i64, v.idx4b as i64, v.pan_word as i64,
        v.pan_aux as i64, v.send as i64, v.send2 as i64, v.b40 as i64, v.b42 as i64, v.b48 as i64,
        v.b49 as i64, v.w4c as i64, v.w64 as i64, v.desc_pan as i64,
    ]
}

fn state(c: &[&str]) -> [u32; 6] {
    std::array::from_fn(|i| c[i].parse().unwrap())
}

/// Replays a fixture; `bank(source)` gives the bytes and the PT header offset of a slot.
fn replay(text: &str, bank: &dyn Fn(&str, usize) -> (Vec<u8>, usize)) -> (usize, usize) {
    let mut prng = AudioPrng::default();
    let mut pending: Vec<VoiceSetup> = Vec::new();
    let mut ctx = String::new();
    let (mut plays, mut voices) = (0, 0);
    let mut jitter_started = false;
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        let c: Vec<&str> = line.split('\t').collect();
        let n = |i: usize| c[i].parse::<i64>().unwrap();
        match c[0] {
            "next" => {
                let mut p = AudioPrng { s: state(&c[1..7]) };
                assert_eq!(p.next() as i64, n(7), "{line}");
                assert_eq!(p.s, state(&c[8..14]), "{line}");
            }
            "jitter" => {
                if !jitter_started {
                    prng = AudioPrng::default();
                    jitter_started = true;
                }
                assert_eq!(prng.jitter(n(1) as i32) as i64, n(2), "{line}");
            }
            "play" => {
                assert!(pending.is_empty(), "{ctx}: fewer voices recorded than ported");
                let (d, at) = bank(c[1], n(2) as usize);
                let records = patch_records(&d, at).unwrap();
                let params = PlayParams {
                    note: n(3) as i8,
                    velocity: n(4) as i8,
                    pan: n(5) as i8,
                    volume: n(6) as i8,
                    control: n(7) as i8,
                    send: n(8) as i8,
                    explicit_pan: n(9) != 0,
                    pitch: n(10) as u16,
                    pan18: n(11) as i16,
                    ..PlayParams::default()
                };
                pending = play_patch(&d, &records, &params, &mut prng);
                pending.reverse();
                ctx = format!("{} slot {} {:?}", &c[1][..c[1].len().min(40)], c[2], params);
                plays += 1;
            }
            "voice" => {
                let got = pending.pop().unwrap_or_else(|| panic!("{ctx}: missing voice"));
                let want: Vec<i64> = c[1..].iter().map(|x| x.parse().unwrap()).collect();
                assert_eq!(fields(&got), want, "{ctx}");
                voices += 1;
            }
            "prng" => {
                assert!(pending.is_empty(), "{ctx}: more voices ported than recorded");
                assert_eq!(prng.s, state(&c[1..7]), "{ctx}: PRNG state");
            }
            other => panic!("row {other}"),
        }
    }
    (plays, voices)
}

#[test]
fn synthetic_voice_setup_matches_the_original_bit_exact() {
    let text = std::fs::read_to_string(SYNTH).unwrap();
    let (plays, voices) = replay(&text, &|src, _| (unhex(src.strip_prefix("blob:").unwrap()), 0));
    assert!(plays == 400 && voices > 150, "{plays} {voices}");
}

#[test]
fn shipped_bank_voice_setup_matches_the_original_bit_exact() {
    skip_without_local_fixtures!(BANKS);
    let sounds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../local/game/GameData/Sounds");
    let mut banks: HashMap<&str, Vec<u8>> = HashMap::new();
    banks.insert("SND_coll.bnk", std::fs::read(sounds.join("SND_coll.bnk")).unwrap());
    banks.insert("fesfx.bnk", std::fs::read(sounds.join("fesfx.bnk")).unwrap());
    let viv = std::fs::read(sounds.join("sd1b.viv")).unwrap();
    let entries = parse_viv(&viv).unwrap();
    banks.insert("sd1b.bnk", viv_file(&viv, &entries, "sd1b.bnk").unwrap().to_vec());
    let (plays, voices) = replay(&BANKS, &|src, slot| {
        let d = banks[src].clone();
        let at = patch_header_offset(&d, slot).unwrap().unwrap();
        (d, at)
    });
    assert!(plays > 800 && voices > 900, "{plays} {voices}");
}
