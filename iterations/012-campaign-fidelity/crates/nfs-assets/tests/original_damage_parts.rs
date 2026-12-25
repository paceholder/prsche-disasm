//! The part-damage helpers `Car_DamageEngine` 0x4938a0, `Car_DamageTyres` 0x493980,
//! `Car_DamageBrakes` 0x493a10, `Car_DamageGearbox` 0x493aa0, `Car_DamageAero` 0x493b30,
//! `Car_AlignmentNoise` 0x493bc0, the wear update `Car_PartWearApply` 0x493cf0 and the part
//! slice of `Car_RaceInit` 0x410730 (0x41083a..0x410890) against
//! recordings of the original (`scripts/research/replay-damage-parts.py`, Unicorn, x87 CW
//! 0x27f): synthetic cars with 20 part records (kinds, zone masks, conditions, wear), including
//! the upstream run 819 vector. Helper results compare bit for bit as f64, wear as f32 bits.
use nfs_assets::physics::original_vehicle::{
    car_alignment_noise, car_damage_aero, car_damage_brakes, car_damage_engine, car_damage_gearbox,
    car_damage_tyres, car_part_wear_apply, car_race_init_parts, DamageHelpers, DamagePart,
};

const FIXTURE: &str = include_str!("fixtures/damage-parts.tsv");

fn f(hex: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(hex, 16).unwrap())
}

fn d(hex: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(hex, 16).unwrap())
}

fn part(s: &str) -> DamagePart {
    let v: Vec<&str> = s.split(':').collect();
    let mut zone_mask_48 = [0u8; 10];
    for (j, b) in zone_mask_48.iter_mut().enumerate() {
        *b = u8::from_str_radix(&v[1][2 * j..2 * j + 2], 16).unwrap();
    }
    DamagePart {
        kind_26: u16::from_str_radix(v[0], 16).unwrap(),
        zone_mask_48,
        condition_60: f(v[2]),
        wear_164: f(v[3]),
    }
}

#[test]
fn damage_helpers_match_the_original() {
    let mut cases = 0;
    let mut with_parts = 0;
    for line in FIXTURE.lines().filter(|l| !l.starts_with('#')).skip(1) {
        let c: Vec<&str> = line.split('\t').collect();
        let mut zones = [0f32; 10];
        for (z, h) in zones.iter_mut().zip(c[1].split(',')) {
            *z = f(h);
        }
        let parts: Vec<DamagePart> = c[2].split(';').map(part).collect();
        assert_eq!(parts.len(), 20, "{}", c[0]);
        let (engine, tyres) = (d(c[3]), d(c[4]));
        let got = (car_damage_engine(&zones, &parts), car_damage_tyres(&zones, &parts));
        assert_eq!(
            (got.0.to_bits(), got.1.to_bits()),
            (engine.to_bits(), tyres.to_bits()),
            "{}: got {got:?}, original ({engine}, {tyres})",
            c[0]
        );
        let h = DamageHelpers::with_parts(&zones, &parts);
        assert_eq!((h.engine.to_bits(), h.tyres.to_bits()), (engine.to_bits(), tyres.to_bits()));
        let others = [
            ("brakes", car_damage_brakes(&zones, &parts), h.brakes, c[5]),
            ("gearbox", car_damage_gearbox(&zones, &parts), h.gearbox, c[6]),
            ("aero", car_damage_aero(&zones, &parts), h.aero, c[7]),
            ("alignment", car_alignment_noise(&zones, &parts), h.alignment, c[8]),
        ];
        for (name, got, helper, want) in others {
            assert_eq!(got.to_bits(), d(want).to_bits(), "{} {name}: got {got}, original {}", c[0], d(want));
            assert_eq!(helper.to_bits(), got.to_bits(), "{} with_parts {name}", c[0]);
        }
        {
            let words = |p: &[DamagePart]| p.iter().map(|p| format!("{:08x}", p.wear_164.to_bits())).collect::<Vec<_>>().join(",");
            let noise = f32::from_bits(0xa5a5_a5a5);
            let mut init = parts.clone();
            let mut mirror = [noise; 20];
            car_part_wear_apply(&zones, &mut init, true, &mut mirror);
            assert_eq!(words(&init), c[9], "{} wear after race init", c[0]);
            assert!(mirror.iter().all(|m| m.to_bits() == noise.to_bits()), "{} mirror at init", c[0]);
            let mut end = parts.clone();
            car_part_wear_apply(&zones, &mut end, false, &mut mirror);
            assert_eq!(words(&end), c[10], "{} wear after race end", c[0]);
            let m: Vec<String> = mirror.iter().map(|v| format!("{:08x}", v.to_bits())).collect();
            assert_eq!(m.join(","), c[11], "{} mirror car+0xc48", c[0]);
            // Car_RaceInit 0x410730 slice: res+0xc8 = the zones, res+0x78[i] = wear of slot i+1.
            let wear_78: [f32; 20] = std::array::from_fn(|i| parts[(i + 1) % 20].wear_164);
            let mut raced = parts.clone();
            let z = car_race_init_parts(&zones, &wear_78, &mut raced);
            let zw: Vec<String> = z.iter().map(|v| format!("{:08x}", v.to_bits())).collect();
            assert_eq!(zw.join(","), c[12], "{} race init zones", c[0]);
            assert_eq!(words(&raced), c[13], "{} race init wear", c[0]);
        }
        if parts.iter().any(|p| p.kind_26 == 1 || p.kind_26 == 9) {
            with_parts += 1;
        } else {
            // No engine or tyre parts: the no-parts helpers give the same bits.
            let n = DamageHelpers::no_parts(&zones);
            assert_eq!((n.engine.to_bits(), n.tyres.to_bits()), (engine.to_bits(), tyres.to_bits()));
        }
        if c[0] == "upstream-819" {
            assert!((engine - 7.433_333_333).abs() < 1e-6 && (tyres - 36.35).abs() < 1e-5);
        }
        cases += 1;
    }
    assert!(cases >= 411 && with_parts >= 390, "{cases} cases, {with_parts} with parts");
}
