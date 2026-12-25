//! The career race wear chain, replayed against the original nfs5.exe code
//! (`scripts/research/replay-career-race-wear.py`): an owned car with bought and installed
//! parts, worn parts and saved zones → `FE_WriteCarConfig` 0x4eeda0 (game type 4) →
//! `Car_LoadPartRecords` 0x49c4c0 → `Car_RaceInit` 0x41083a..0x410890 → (zones rise) →
//! `Race_FinalResults` 0x416ac0 (`Car_PartWearApply(car, 0)`, zone copy) → result block of
//! 0x4b68f0 → `Record_LoadZoneDamage` 0x4edd40, every step compared bit for bit.

#[macro_use]
mod support;

use nfs_assets::physics::original_vehicle::{car_race_init_parts, load_part_records, race_final_damage, DamagePart};
use nfs_game::career::{CarCatalogue, OwnedCar, PartsCatalogue};
use support::career_fixture::{int, parse_tables};
use support::local_fixtures::Fixture;

const SYNTHETIC: &str = include_str!("fixtures/career-race-wear-synthetic.tsv");
static LOCAL: Fixture = Fixture::new("career-race-wear-car.tsv");

fn words(s: &str) -> Vec<u32> {
    s.split(',').map(|w| u32::from_str_radix(w, 16).unwrap()).collect()
}
fn floats<const N: usize>(s: &str) -> [f32; N] {
    let w = words(s);
    std::array::from_fn(|k| f32::from_bits(w[k]))
}
fn bits(v: &[f32]) -> String {
    v.iter().map(|x| format!("{:08x}", x.to_bits())).collect::<Vec<_>>().join(",")
}
fn ints(v: &[i32]) -> String {
    v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",")
}
fn installed_str(car: &OwnedCar) -> String {
    let s: Vec<String> =
        car.installed.iter().map(|p| format!("{}:{:08x}", p.id(), p.condition().to_bits())).collect();
    if s.is_empty() { "-".into() } else { s.join("/") }
}

fn replay(text: &str) -> usize {
    let fx = parse_tables(text);
    let cat = CarCatalogue::from_bytes(&fx.cars);
    let parts = PartsCatalogue::from_bytes(&fx.parts);
    for row in &fx.rows {
        let k = int(row, "record") as usize;
        let ctx = format!("record {k} race {}", row["race"]);
        // The owned car as the recorder left it before the race (id, wear and the zone words
        // are all the chain reads from it).
        let mut car = OwnedCar::new(&cat.records[k], [1, 2, 3, 4, 5, 6], &parts, false);
        car.installed = if row["installed"] == "-" {
            Vec::new()
        } else {
            row["installed"]
                .split('/')
                .map(|e| {
                    let (id, w) = e.split_once(':').unwrap();
                    let mut p = parts.find(id.parse().unwrap()).unwrap().clone();
                    p.set_condition(f32::from_bits(u32::from_str_radix(w, 16).unwrap()));
                    p
                })
                .collect()
        };
        for (z, v) in floats::<10>(&row["zones"]).iter().enumerate() {
            car.set_f32(0x6a8 + 4 * z, *v);
        }
        let c = car.race_config(4);
        assert_eq!(ints(&c.part_index), row["part_index"], "{ctx}");
        assert_eq!(bits(&c.part_damage), row["part_damage"], "{ctx}");
        assert_eq!(bits(&c.damage_zones), row["damage_zones"], "{ctx}");
        let loaded = load_part_records(&c.part_index, &fx.parts);
        let mut slots: Vec<DamagePart> = loaded.slots.iter().map(|p| p.damage_part()).collect();
        let zones = car_race_init_parts(&c.damage_zones, &c.part_damage, &mut slots);
        assert_eq!(bits(&zones), row["init_zones"], "{ctx}");
        let wear: Vec<f32> = slots.iter().map(|p| p.wear_164).collect();
        assert_eq!(bits(&wear), row["init_wear"], "{ctx}");
        let hit = floats::<10>(&row["hit"]);
        let damage = race_final_damage(&hit, &mut slots, &loaded.race_car_ids());
        let wear: Vec<f32> = slots.iter().map(|p| p.wear_164).collect();
        assert_eq!(bits(&wear), row["end_wear"], "{ctx}");
        assert_eq!(bits(&damage.wear), row["mirror"], "{ctx}");
        assert_eq!(bits(&damage.zones), row["end_zones"], "{ctx}");
        assert_eq!(ints(&damage.ids), row["block_ids"], "{ctx}");
        car.apply_race_damage(&damage.zones, &damage.ids, &damage.wear);
        assert_eq!(installed_str(&car), row["after"], "{ctx}");
        assert_eq!(bits(&car.damage_zones()), row["after_zones"], "{ctx}");
    }
    fx.rows.len()
}

#[test]
fn synthetic_career_race_wear_matches_the_original() {
    assert_eq!(replay(SYNTHETIC), 126);
}

#[test]
fn catalogue_career_race_wear_matches_the_original() {
    skip_without_local_fixtures!(LOCAL);
    assert_eq!(replay(&LOCAL), 558);
}
