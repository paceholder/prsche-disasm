//! The original flare texture resolve `FlareDb_ResolveTextures` 0x452120 recorded in Unicorn
//! (scripts/research/replay-flare-resolve.py): the track sky FSH cache 0x460b50 (40 slots,
//! archive lookup 0x53c680) and the `common.fsh` registry lookup 0x44d320 run unmodified.
//! Synthetic packs (fixtures/flare-resolve.tsv) and every shipped sky FSH with the real
//! `common.fsh` and `flare.dat` (local/fixtures/flare-resolve-tracks.tsv), compared with
//! `nfs_formats::flare::resolve_flare_texture` on one `SkyTextureCache` per case.
//!
//! Recorder outputs: a sky entry is `0x70000000 | directory offset`, a registry entry
//! `0x60000000 + index`, missing 0.
//!
//! Spec: original-lighting (sun and lens flare).

#[macro_use]
#[path = "support/local_fixtures.rs"]
mod local_fixtures;

use nfs_formats::flare::{resolve_flare_texture, FlareTextureSource, SkyTextureCache};

fn hex(s: &str) -> Vec<u32> {
    if s == "-" {
        return Vec::new();
    }
    s.split(',').map(|v| u32::from_str_radix(v, 16).unwrap()).collect()
}

fn pairs(s: &str) -> Vec<[u32; 2]> {
    s.split(',')
        .map(|p| {
            let (a, b) = p.split_once(':').unwrap();
            [u32::from_str_radix(a, 16).unwrap(), u32::from_str_radix(b, 16).unwrap()]
        })
        .collect()
}

/// Returns (cases, resolved textures, sky hits).
fn check(text: &str) -> (usize, usize, usize) {
    let (mut cases, mut found, mut sky_hits) = (0, 0, 0);
    for line in text.lines().filter(|l| !l.starts_with('#') && !l.starts_with("case\t")) {
        let c: Vec<&str> = line.split('\t').collect();
        let (sky, offsets, registry) = (hex(c[1]), hex(c[2]), hex(c[3]));
        let prefill: usize = c[4].parse().unwrap();
        let mut cache = SkyTextureCache::prefilled(&sky, prefill);
        for (i, (tags, want)) in pairs(c[5]).into_iter().zip(pairs(c[6])).enumerate() {
            for pass in 0..2 {
                let ours = match resolve_flare_texture(tags[pass], Some((&sky, &mut cache)), &registry) {
                    None => 0,
                    Some(FlareTextureSource::Sky(e)) => {
                        sky_hits += 1;
                        0x7000_0000 | offsets[e]
                    }
                    Some(FlareTextureSource::Registry(r)) => 0x6000_0000 + r as u32,
                };
                found += usize::from(ours != 0);
                assert_eq!(ours, want[pass], "{} pair {i} pass {pass}: tag {:08x}", c[0], tags[pass]);
            }
        }
        assert_eq!(cache.len(), c[7].parse::<usize>().unwrap(), "{}: slots", c[0]);
        cases += 1;
    }
    (cases, found, sky_hits)
}

#[test]
fn synthetic_resolves_match_recording() {
    let (cases, found, sky) = check(include_str!("fixtures/flare-resolve.tsv"));
    assert_eq!(cases, 17);
    assert!(found > 60 && sky > 30, "{found} {sky}");
}

#[test]
fn shipped_sky_packs_resolve_as_recorded() {
    skip_without_local_files!("flare-resolve-tracks.tsv");
    let text = std::fs::read_to_string(local_fixtures::dir().join("flare-resolve-tracks.tsv")).unwrap();
    let (cases, _found, sky) = check(&text);
    assert_eq!(cases, 17);
    // No shipped sky pack holds a flare texture (Farmland's `suna` is lower case): every
    // texture comes from `common.fsh` or is missing (`lens`).
    assert_eq!(sky, 0);
}
