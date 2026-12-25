//! The race keys of a car built by `OwnedCar_Construct` 0x4ee3b0 and written by
//! `FE_WriteCarConfig` 0x4eeda0 (`.PARTINDEX`, `.PARTDAMAGE`, `.DAMAGEZONES`, `.AISPECNAME`),
//! replayed against the original nfs5.exe code (`scripts/research/replay-race-car-config.py`):
//! every catalogue record, game types 0..11, player and opponent, fresh and worn cars.

#[macro_use]
mod support;

use nfs_game::career::{CarCatalogue, OwnedCar, PartsCatalogue};
use support::career_fixture::{int, parse_tables};
use support::local_fixtures::Fixture;

const SYNTHETIC: &str = include_str!("fixtures/race-car-config-synthetic.tsv");
static LOCAL: Fixture = Fixture::new("race-car-config-car.tsv");

fn words(s: &str) -> Vec<u32> {
    s.split(',').map(|w| u32::from_str_radix(w, 16).unwrap()).collect()
}

fn replay(text: &str) -> usize {
    let fx = parse_tables(text);
    let cat = CarCatalogue::from_bytes(&fx.cars);
    let parts = PartsCatalogue::from_bytes(&fx.parts);
    for row in &fx.rows {
        let k = int(row, "record") as usize;
        let mut car = OwnedCar::new(&cat.records[k], [1, 2, 3, 4, 5, 6], &parts, false);
        if row["worn"] != "-" {
            let w = words(&row["worn"]);
            let (wear, zones) = w.split_at(w.len() - 10);
            for (p, &v) in car.installed.iter_mut().zip(wear) {
                p.set_condition(f32::from_bits(v));
            }
            for (z, &v) in zones.iter().enumerate() {
                car.set_f32(0x6a8 + 4 * z, f32::from_bits(v));
            }
        }
        let ctx = format!("record {k} worn {} type {} who {}", row["worn"] != "-", row["game_type"], row["who"]);
        let c = car.race_config(int(row, "game_type"));
        let ids: Vec<String> = c.part_index.iter().map(|v| v.to_string()).collect();
        assert_eq!(ids.join(","), row["part_index"], "{ctx}");
        let bits = |v: &[f32]| v.iter().map(|x| format!("{:08x}", x.to_bits())).collect::<Vec<_>>().join(",");
        assert_eq!(bits(&c.part_damage), row["part_damage"], "{ctx}");
        assert_eq!(bits(&c.damage_zones), row["damage_zones"], "{ctx}");
        let spec = String::from_utf8_lossy(car.ai_spec_name()).into_owned();
        assert_eq!(if spec.is_empty() { "-".to_string() } else { spec }, row["ai_spec"], "{ctx}");
    }
    fx.rows.len()
}

#[test]
fn synthetic_race_config_matches_the_original() {
    assert_eq!(replay(SYNTHETIC), 672);
}

#[test]
fn catalogue_race_config_matches_the_original() {
    skip_without_local_fixtures!(LOCAL);
    assert_eq!(replay(&LOCAL), 2289);
}
