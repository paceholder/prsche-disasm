//! Weather key lookup against the original: `key_pair` and `SkyWeather::at` (snow, rain)
//! replayed on `fixtures/weather-keys.tsv`, recorded by `scripts/research/replay-weather-keys.py`
//! (nfs5.exe 0x45a560 lookup, 0x45cfd0 snow and 0x45d000 rain getters in Unicorn at x87 CW 0x27f,
//! upstream run 875 grid: 4 key layouts x counts 1/2/5 x every start index x road lengths
//! 15/16/32 x 11 positions).
//!
//! Exact: the key pair (the original's cursor after the call, for every start index), the
//! branch (weight 1 for equal keys or nodes; ±inf / NaN when the span wraps to 0).
//! Tolerance: the port computes the weight and the lerp in f32, the original at double
//! precision rounded once (C3, precision only, not changed): weight within 1e-6 absolute,
//! a field within 1e-6 · (|key i| + |key next|) + 1e-6.
//!
//! Spec: weather "Weather follows the camera's track node".

use nfs_formats::{key_pair, SkyWeather, WeatherKey};

const RECORDING: &str = include_str!("fixtures/weather-keys.tsv");

fn close(ours: f64, orig: f64, tol: f64) -> bool {
    if orig.is_nan() {
        return ours.is_nan();
    }
    if orig.is_infinite() {
        return ours == orig;
    }
    (ours - orig).abs() <= tol
}

#[test]
fn weather_key_lookup_matches_the_original() {
    let mut layouts: Vec<Vec<i32>> = Vec::new();
    let (mut snow, mut rain) = (Vec::new(), Vec::new());
    let mut cases = 0;
    for line in RECORDING.lines().filter(|l| !l.starts_with('#')) {
        let c: Vec<&str> = line.split('\t').collect();
        match c[0] {
            "layout" => layouts.push(c[2].split(',').map(|v| v.parse().unwrap()).collect()),
            "fields" => {
                let words = |s: &str| -> Vec<f32> {
                    s.split(',').map(|v| f32::from_bits(u32::from_str_radix(v, 16).unwrap())).collect()
                };
                snow = words(c[1]);
                rain = words(c[2]);
            }
            "case" => {
                let n = |k: usize| c[k].parse::<i32>().unwrap();
                let (layout, size, period, pos) = (n(1) as usize, n(2) as usize, n(4), n(5));
                let st0 = f64::from_bits(u64::from_str_radix(c[7], 16).unwrap());
                let (ci, cn) = (n(8) as usize, n(9) as usize);
                let nodes = &layouts[layout][..size];
                let (i, next, w) = key_pair(nodes, pos, period);
                assert_eq!((i, next), (ci, cn), "{line}: key pair");
                let sky = SkyWeather {
                    keys: (0..size)
                        .map(|k| WeatherKey { node: nodes[k], snow: snow[k], rain: rain[k], ..Default::default() })
                        .collect(),
                    ..Default::default()
                };
                let at = sky.at(pos, period);
                let (ours, field) = match c[6] {
                    "lookup" => (w as f64, None),
                    "snow" => (at.snow as f64, Some(&snow)),
                    "rain" => (at.rain as f64, Some(&rain)),
                    f => panic!("{f}"),
                };
                let tol = match field {
                    None => 1e-6,
                    Some(v) => 1e-6 * (v[ci].abs() as f64 + v[cn].abs() as f64) + 1e-6,
                };
                assert!(close(ours, st0, tol), "{line}: ours {ours:e}, original {st0:e}");
                cases += 1;
            }
            _ => {}
        }
    }
    assert_eq!(cases, 3168);
}
