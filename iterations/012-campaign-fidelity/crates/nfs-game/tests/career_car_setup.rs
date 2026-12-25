//! The car setup screen (`carsetup.lay`) replayed against the original nfs5.exe code
//! (`scripts/research/replay-career-car-setup.py`): the installed/spare parts list with
//! select, install and uninstall, the required-parts check, every index of the 17 tuning
//! accessors (value, text, 16.16), set/step, the tuning defaults/load/save, the screen copies
//! between the car and the accessors, and the tuning keys `FE_WriteCarConfig` writes with the
//! `res` words `Fe_ApplyRecord` stores them in.

#[macro_use]
mod support;

use nfs_assets::physics::original_vehicle::Tuning;
use nfs_game::career::car_setup::{
    accessors_from_car, car_from_accessors, fixed_16_16, missing_required_parts, required_parts_message, FloatAccessor,
    InstallList, ListEntry, PartSlot, TUNING,
};
use nfs_game::career::{CarCatalogue, Career, OwnedCar, PartsCatalogue};
use support::career_fixture::{fnv64, parse_tables};
use support::local_fixtures::Fixture;

const SYNTHETIC: &str = include_str!("fixtures/career-car-setup-synthetic.tsv");
static LOCAL: Fixture = Fixture::new("career-car-setup-car.tsv");

const SENTINEL: i32 = 0x7f7f7f7f;

fn ids(v: impl Iterator<Item = i16>) -> String {
    let v: Vec<String> = v.map(|i| i.to_string()).collect();
    if v.is_empty() { "-".into() } else { v.join(",") }
}

fn state(c: &Career, car: Option<usize>) -> String {
    let Some(k) = car else { return "-".into() };
    let o = &c.garage.cars[k];
    let tun: String = (0x6d0..0x758).step_by(4).map(|off| format!("{:08x}", o.i32(off) as u32)).collect();
    let s = format!("{}|{}|{}", ids(c.spare_parts.iter().map(|p| p.id())), ids(o.installed.iter().map(|p| p.id())), tun);
    format!("{:016x}", fnv64(s.as_bytes()))
}

fn entry(e: &ListEntry) -> String {
    let (s, i) = match e.part {
        PartSlot::Installed(i) => ('I', i),
        PartSlot::Spare(k) => ('S', k),
    };
    format!("{s}{i}:{}", e.installed as u8)
}

fn selected(l: &InstallList) -> String {
    l.selected().map_or("-".into(), |e| entry(&e))
}

fn list_text(c: &Career, l: &InstallList, car: usize) -> String {
    let e: Vec<String> = l.rows().iter().map(entry).collect();
    let h: Vec<String> = (0..l.rows().len()).map(|r| l.row_height(c, car, r).to_string()).collect();
    let dash = |v: Vec<String>, sep: &str| if v.is_empty() { "-".to_string() } else { v.join(sep) };
    let sel = l.selected_row().map_or(-1, |r| r as i32);
    format!("{};{};{};{};{}", dash(e, "/"), dash(h, ","), l.total_height(c, car), l.rows().len(), sel)
}

fn acc_value(a: &FloatAccessor) -> String {
    let v = a.value();
    let f = a.value_f32();
    format!("{}:{:016x}:{:08x}:{}:{}", a.index(), v.to_bits(), f.to_bits(), a.text(), fixed_16_16(f))
}

/// The race resource words `res+0xf0..+0x144` after the tuning keys: a `Tuning` whose fields
/// all hold the sentinel gets the keys, the words without a field keep it.
fn res_words(keys: &[i32; 17]) -> String {
    let s = SENTINEL;
    let mut t = Tuning {
        final_ratio_f0: s,
        gear_ratio_f4: [s; 8],
        front_downforce_114: s,
        rear_downforce_118: s,
        brake_bias_11c: s,
        ride_height_120: s,
        suspension_travel_124: s,
        steering_toe_128: s,
        suspension_stiffness_134: s,
        front_tyre_pressure_13c: s,
        rear_tyre_pressure_140: s,
        ..Tuning::default()
    };
    t.apply_fe_tuning(keys);
    let mut w = [s; 22];
    w[0] = t.final_ratio_f0;
    w[1..9].copy_from_slice(&t.gear_ratio_f4);
    w[1 + 1] = s; // gear slot 1 (neutral, res+0xf8) has no key
    for (o, v) in [
        (0x114, t.front_downforce_114),
        (0x118, t.rear_downforce_118),
        (0x11c, t.brake_bias_11c),
        (0x120, t.ride_height_120),
        (0x124, t.suspension_travel_124),
        (0x128, t.steering_toe_128),
        (0x134, t.suspension_stiffness_134),
        (0x13c, t.front_tyre_pressure_13c),
        (0x140, t.rear_tyre_pressure_140),
    ] {
        w[(o - 0xf0) / 4] = v;
    }
    w.iter().map(|v| format!("{:08x}", *v as u32)).collect::<Vec<_>>().join(",")
}

#[derive(Default)]
struct Counts {
    rows: usize,
    index: usize,
    install: usize,
    missing: usize,
    config: usize,
}

fn replay(text: &str) -> Counts {
    let fx = parse_tables(text);
    let cat = CarCatalogue::from_bytes(&fx.cars);
    let parts = PartsCatalogue::from_bytes(&fx.parts);
    let mut c = Career::new(&[]);
    c.cash = 50_000_000;
    let mut lists: Vec<InstallList> = Vec::new();
    let mut acc = FloatAccessor::car_setup();
    let mut n = Counts::default();
    for row in &fx.rows {
        let args: Vec<&str> = if row["args"] == "-" { vec![] } else { row["args"].split(',').collect() };
        let i = |k: usize| -> i32 { args[k].parse().unwrap() };
        let u = |k: usize| -> usize { args[k].parse().unwrap() };
        let bits = |k: usize| -> f32 { f32::from_bits(u32::from_str_radix(args[k], 16).unwrap()) };
        let ctx = format!("step {} {} {}", row["step"], row["op"], row["args"]);
        let mut car = None;
        let ret: String = match row["op"].as_str() {
            "newcar" => {
                let alive = !c.garage.cars.is_empty();
                c.garage.cars.push(OwnedCar::new(&cat.records[u(0)], [1, 2, 3, 4, 5, 6], &parts, alive));
                lists.push(InstallList::new());
                car = Some(c.garage.cars.len() - 1);
                c.garage.cars.len().to_string()
            }
            "buy" => {
                c.buy_part(&parts.records[u(0)], i(1));
                c.cash.to_string()
            }
            "refresh" => {
                car = Some(u(0));
                lists[u(0)].refresh(&c, u(0));
                list_text(&c, &lists[u(0)], u(0))
            }
            "select" => {
                car = Some(u(0));
                lists[u(0)].select(i(1));
                format!("{};{}", lists[u(0)].selected_row().map_or(-1, |r| r as i32), selected(&lists[u(0)]))
            }
            "deselect" => {
                car = Some(u(0));
                lists[u(0)].deselect();
                selected(&lists[u(0)])
            }
            op @ ("install" | "uninstall") => {
                car = Some(u(0));
                let mut l = std::mem::take(&mut lists[u(0)]);
                if op == "install" {
                    l.install_selected(&mut c, u(0));
                } else {
                    l.uninstall_selected(&mut c, u(0));
                }
                let t = list_text(&c, &l, u(0));
                lists[u(0)] = l;
                n.install += 1;
                t
            }
            "required" => {
                car = Some(u(0));
                let o = &c.garage.cars[u(0)];
                let missing = missing_required_parts(o);
                if !missing.is_empty() {
                    n.missing += 1;
                }
                let msg = required_parts_message(o, &missing, |id| format!("<{id}>"));
                format!("{};{}", missing.is_empty() as u8, msg)
            }
            "index" => {
                acc[u(0)].select(i(1));
                n.index += 1;
                acc_value(&acc[u(0)])
            }
            "set" => {
                acc[u(0)].set(bits(1));
                acc_value(&acc[u(0)])
            }
            "step" => {
                acc[u(0)].step(i(1));
                acc_value(&acc[u(0)])
            }
            "fixed" => fixed_16_16(bits(0)).to_string(),
            op @ ("default" | "load" | "save") => {
                car = Some(u(0));
                let o = &mut c.garage.cars[u(0)];
                match op {
                    "default" => o.default_tuning(),
                    "load" => o.load_tuning(),
                    _ => o.save_tuning(),
                }
                "-".into()
            }
            op @ ("toacc" | "fromacc") => {
                car = Some(u(0));
                if op == "toacc" {
                    accessors_from_car(&mut acc, &c.garage.cars[u(0)]);
                } else {
                    car_from_accessors(&mut c.garage.cars[u(0)], &acc);
                }
                acc.iter().map(|a| a.index().to_string()).collect::<Vec<_>>().join("/")
            }
            "poke" => {
                car = Some(u(0));
                let off = usize::from_str_radix(args[1], 16).unwrap();
                c.garage.cars[u(0)].set_f32(off, bits(2));
                "-".into()
            }
            "config" => {
                car = Some(u(0));
                let keys = c.garage.cars[u(0)].race_config(i(1)).tuning;
                n.config += 1;
                format!("{};{}", keys.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(","), res_words(&keys))
            }
            op => panic!("unknown op {op}"),
        };
        assert_eq!(ret, row["ret"], "ret, {ctx}");
        assert_eq!(state(&c, car), row["state"], "state, {ctx}");
        n.rows += 1;
    }
    n
}

#[test]
fn tuning_table_matches_the_accessor_offsets() {
    for (k, s) in TUNING.iter().enumerate() {
        assert_eq!(s.offset, 0x6d0 + 4 * k);
    }
    assert_eq!(FloatAccessor::new(TUNING[12]).count(), 17); // Gear3: max 0.405
}

#[test]
fn synthetic_car_setup_matches_the_original() {
    let n = replay(SYNTHETIC);
    assert!(n.rows > 2000 && n.index == 775 && n.install > 50 && n.missing > 10 && n.config > 40);
}

#[test]
fn catalogue_car_setup_matches_the_original() {
    skip_without_local_fixtures!(LOCAL);
    let n = replay(&LOCAL);
    assert!(n.rows > 5000 && n.install > 500 && n.missing > 100 && n.config > 300);
}
