//! Part loading and part modifiers of the car derivation, recorded by executing nfs5.exe
//! `Car_LoadPartRecords` 0x49c4c0 and `Sim_Load` 0x49c82f .. `Sim_DeriveFields` 0x49cb50 in
//! Unicorn (`scripts/research/replay-vehicle-parts.py`), compared bit for bit with
//! `load_part_records` + `derive_with_parts`: carSpecs, `car+0x10d8`, the `.GEOMCONFIG`
//! overrides and the slot ids `car+0xbf8`.
//!
//! - synthetic (committed): synthetic `.sim` files and part records, all kinds and names;
//! - local (`vehicle-parts.tsv`): every catalogue car with its stock parts, each market part
//!   swapped in, and the stock list reversed; reads `nfs5.prt` and the `.sim` files from the
//!   game install at `local/game` (skipped without it).

#[macro_use]
#[path = "support/local_fixtures.rs"]
mod local_fixtures;
#[allow(unused_imports)]
use local_fixtures::Fixture;

use std::collections::HashMap;
use std::path::PathBuf;

use nfs_assets::physics::original_vehicle::sim::{derive, derive_with_parts, load_part_records, Tuning};

const SYNTHETIC: &str = include_str!("fixtures/sim-parts-synthetic.tsv");
static LOCAL: Fixture = Fixture::new("vehicle-parts.tsv");

fn hex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|k| u8::from_str_radix(&s[2 * k..2 * k + 2], 16).unwrap()).collect()
}

fn game_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../local/game")
}

/// Replays the rows; `sim` resolves the row's `sim` column to the file bytes.
fn replay(text: &str, table: &[u8], sim: impl Fn(&str) -> Vec<u8>) -> usize {
    let mut header: Vec<&str> = Vec::new();
    let mut rows = 0;
    let mut mismatches = Vec::new();
    let mut changed = Vec::new();
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = line.split('\t').collect();
        if matches!(f[0], "sim" | "part") && f.len() == 3 {
            continue;
        }
        if header.is_empty() {
            header = f;
            continue;
        }
        let row: HashMap<&str, &str> = header.iter().copied().zip(f.iter().copied()).collect();
        let ids: Vec<i32> = row["ids"].split(',').map(|v| v.parse().unwrap()).collect();
        let ids: [i32; 20] = ids.try_into().unwrap();
        let family = if row["family"] == "-" { "" } else { row["family"] };
        let tuning = match row["tuning"] {
            "qr" => Tuning::quick_race(family),
            _ => Tuning::for_model(family),
        };
        let loaded = load_part_records(&ids, table);
        let (specs, ratio) = derive_with_parts(&sim(row["sim"]), &tuning, &loaded.slots);
        let bytes = specs.to_bytes();
        let case = row["case"];
        if case.ends_with("-stock") && derive(&sim(row["sim"]), &tuning) != specs {
            changed.push(format!("{case} {}", row["sim"]));
        }
        for (i, w) in row["specs"].split(',').enumerate() {
            let want = u32::from_str_radix(w, 16).unwrap();
            let got = u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap());
            if got != want {
                mismatches.push(format!(
                    "{case} +{:#x}: port {got:#010x} ({}), original {want:#010x} ({})",
                    4 * i,
                    f32::from_bits(got),
                    f32::from_bits(want)
                ));
            }
        }
        let want_ratio = u32::from_str_radix(row["mu_ratio"], 16).unwrap();
        if ratio.to_bits() != want_ratio {
            mismatches.push(format!("{case} car+0x10d8: port {:#010x}, original {want_ratio:#010x}", ratio.to_bits()));
        }
        let geom: Vec<String> = loaded
            .geometry_32c
            .iter()
            .enumerate()
            .filter(|(_, &v)| v != -1)
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        let geom = if geom.is_empty() { "-".to_string() } else { geom.join(",") };
        assert_eq!(geom, row["geom"], "{case} geometry");
        let bf8: Vec<String> = loaded.ids_bf8.iter().map(|v| v.to_string()).collect();
        assert_eq!(bf8.join(","), row["ids_bf8"], "{case} car+0xbf8");
        rows += 1;
    }
    if !changed.is_empty() {
        eprintln!("{} cars whose stock parts change carSpecs: {}", changed.len(), changed.join(", "));
    }
    assert!(mismatches.is_empty(), "{} mismatches:\n{}", mismatches.len(), mismatches[..mismatches.len().min(40)].join("\n"));
    rows
}

#[test]
fn synthetic_parts_match_the_original_bit_for_bit() {
    let mut sims = HashMap::new();
    let mut table = Vec::new();
    for line in SYNTHETIC.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        match f[0] {
            "sim" if f.len() == 3 => {
                sims.insert(format!("#{}", f[1]), hex(f[2]));
            }
            "part" if f.len() == 3 => table.extend(hex(f[2])),
            _ => {}
        }
    }
    let rows = replay(SYNTHETIC, &table, |k| sims[k].clone());
    assert_eq!(rows, 312);
}

#[test]
fn catalogue_cars_with_stock_and_market_parts_match_the_original() {
    skip_without_local_fixtures!(LOCAL);
    let dir = game_dir();
    let Ok(table) = std::fs::read(dir.join("FEData/Data/nfs5.prt")) else {
        eprintln!("skipped: no game install at {}", dir.display());
        return;
    };
    let cars = dir.join("GameData/Simulation/CarData");
    let rows = replay(&LOCAL, &table, |name| std::fs::read(cars.join(name)).unwrap());
    assert_eq!(rows, 3773);
}

/// The race car keeps its part slots: `OriginalVehicle::from_sim_with_parts` derives with them,
/// and the race restart and the mid-race drive-state reset keep `parts_768`.
#[test]
fn vehicle_keeps_its_parts_across_restarts() {
    use nfs_assets::physics::original_vehicle::OriginalVehicle;
    let mut sims = HashMap::new();
    let mut table = Vec::new();
    for line in SYNTHETIC.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        match f[0] {
            "sim" if f.len() == 3 => {
                sims.insert(f[1].to_string(), hex(f[2]));
            }
            "part" if f.len() == 3 => table.extend(hex(f[2])),
            _ => {}
        }
    }
    let ids: Vec<i32> = (0..20).map(|k| i32::from(i16::from_le_bytes([table[k * 0x168], table[k * 0x168 + 1]]))).collect();
    let ids: [i32; 20] = ids.try_into().unwrap();
    let loaded = load_part_records(&ids, &table);
    let sim = &sims["0"];
    let tuning = Tuning::quick_race("356");
    let (specs, _) = derive_with_parts(sim, &tuning, &loaded.slots);
    let wheels = [[-0.7, -0.3, 1.1], [0.7, -0.3, 1.1], [-0.7, -0.3, -1.1], [0.7, -0.3, -1.1]];
    let mut v = OriginalVehicle::from_sim_with_parts(sim, "356", [0.9, 0.6, 2.1], wheels, Default::default(), &loaded.slots)
        .unwrap();
    assert_eq!(v.car.specs, specs);
    let kinds: Vec<u16> = loaded.slots.iter().map(|p| p.kind_26()).collect();
    let car_kinds = |v: &OriginalVehicle| v.car.parts_768.iter().map(|p| p.kind_26).collect::<Vec<_>>();
    assert_eq!(car_kinds(&v), kinds);
    assert!(kinds.iter().any(|&k| k != 0));
    v.restart();
    assert_eq!(car_kinds(&v), kinds);
    v.reset_drive_state();
    assert_eq!(car_kinds(&v), kinds);
    assert!(v.car.parts_768.iter().all(|p| p.wear_164 == 0.0), "Quick Race wear stays 0");
}
