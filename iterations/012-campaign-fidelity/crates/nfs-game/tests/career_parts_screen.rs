//! The parts market screen (parts.lay: AllParts list, shopping basket, callbacks, purchase)
//! replayed against the original nfs5.exe code (`scripts/research/replay-career-parts-screen.py`).

#[macro_use]
mod support;

use nfs_game::career::parts_screen::{PartRef, PartsMarketScreen, PartsRow};
use nfs_game::career::{CarCatalogue, Career, OwnedCar, PartRecord, PartsCatalogue};
use support::career_fixture::{fnv64, int, parse_tables};
use support::local_fixtures::Fixture;

const SYNTHETIC: &str = include_str!("fixtures/career-parts-screen-synthetic.tsv");
static LOCAL: Fixture = Fixture::new("career-parts-screen-car.tsv");

fn part_str(p: &PartRecord) -> String {
    format!("{}:{:?}", p.id(), p.condition() as f64)
}

fn part_ref(p: PartRef) -> String {
    match p {
        PartRef::Market(k) => format!("M{k}"),
        PartRef::Spare(k) => format!("S{k}"),
    }
}

fn join(v: Vec<String>, sep: &str) -> String {
    if v.is_empty() { "-".into() } else { v.join(sep) }
}

#[derive(Default)]
struct Counts {
    ops: usize,
    bought: usize,
    refused: usize,
    long_basket: usize,
}

fn replay(text: &str) -> Counts {
    let fx = parse_tables(text);
    let cat = CarCatalogue::from_bytes(&fx.cars);
    let parts = PartsCatalogue::from_bytes(&fx.parts);
    let mut c = Career::new(&[]);
    c.cash = 5_000_000;
    c.year = 1950;
    let mut s = PartsMarketScreen::new(c.year);
    let mut car: Option<usize> = None;
    let mut n = Counts::default();
    for row in &fx.rows {
        let args: Vec<&str> = if row["args"] == "-" { vec![] } else { row["args"].split(',').collect() };
        let a = |k: usize| -> i32 { args[k].parse().unwrap() };
        let ctx = format!("step {} {} {}", row["step"], row["op"], row["args"]);
        let mut ret = "-".to_string();
        match row["op"].as_str() {
            "newcar" => {
                let alive = !c.garage.cars.is_empty();
                let mut o = OwnedCar::new(&cat.records[a(0) as usize], [1, 2, 3, 4, 5, 6], &parts, alive);
                o.handle = c.garage.cars.len() as u64 + 1;
                c.garage.cars.push(o);
            }
            "stock" => {
                let y = c.year;
                c.buy_part(&parts.records[a(0) as usize], y);
            }
            "year" => c.year = a(0),
            "cash" => c.cash = a(0),
            "car" => car = (a(0) >= 0).then(|| a(0) as usize),
            "enter" => s.enter(&c, car),
            "select" => s.select(&c, &parts, car, a(0) as usize),
            "bselect" => s.basket_select(a(0)),
            "buy" => s.buy_selected(&c, &parts),
            "sell" => s.sell_selected(&c, &parts),
            "remove" => s.remove_selected(),
            "clear" => s.clear(),
            "purchase" => {
                ret = match s.purchase(&mut c, &parts) {
                    Ok(()) => {
                        n.bought += 1;
                        "ok".into()
                    }
                    Err(id) => {
                        n.refused += 1;
                        format!("refused:{id}")
                    }
                };
            }
            op => panic!("unknown op {op}"),
        }
        // front-end frame: both refreshes, then the update
        s.refresh(&c, &parts, car);
        s.refresh_basket();
        let b = s.buttons(&c);
        n.ops += 1;
        n.long_basket += (s.basket.len() >= 4) as usize;

        assert_eq!(ret, row["ret"], "ret, {ctx}");
        let rows = s.rows(&c);
        let rs: Vec<String> = rows
            .iter()
            .map(|r| match r {
                Some(PartsRow::Header(h)) => format!("h{h}"),
                Some(PartsRow::Market(k)) => format!("M{k}"),
                Some(PartsRow::Spare(k)) => format!("S{k}"),
                None => "?".into(),
            })
            .collect();
        assert_eq!(join(rs, ","), row["rows"], "rows, {ctx}");
        let hs: String = (0..rows.len())
            .map(|r| match s.row_height(&c, &parts, r) {
                Some(14) => '.',
                Some(27) => '+',
                None => '?',
                Some(h) => panic!("height {h}"),
            })
            .collect();
        assert_eq!(if hs.is_empty() { "-".into() } else { hs }, row["heights"], "heights, {ctx}");
        assert_eq!(format!("{}:{}", s.list.has_selection as u8, s.list.index), row["sel"], "sel, {ctx}");
        let sp = s.selected_part(&c).map_or("-".into(), |(p, m)| format!("{}:{}", part_ref(p), m as u8));
        assert_eq!(sp, row["selpart"], "selpart, {ctx}");
        let basket: Vec<String> =
            s.basket.iter().map(|e| format!("{}{}", part_ref(e.part), if e.buy { "+" } else { "-" })).collect();
        assert_eq!(join(basket, ","), row["basket"], "basket, {ctx}");
        let bl = s.basket_list;
        assert_eq!(format!("{}:{}:{}", bl.has_selection as u8, bl.index, bl.count), row["bsel"], "bsel, {ctx}");
        let bh: String = (0..s.basket.len())
            .map(|r| if s.basket_row_height(&c, &parts, r) == 14 { '.' } else { '+' })
            .collect();
        assert_eq!(if bh.is_empty() { "-".into() } else { bh }, row["bheights"], "bheights, {ctx}");
        assert_eq!(s.total(&c, &parts), int(row, "total"), "total, {ctx}");
        assert_eq!(c.cash, int(row, "cash"), "cash, {ctx}");
        let spares = join(c.spare_parts.iter().map(part_str).collect(), "/");
        assert_eq!(format!("{:016x}", fnv64(spares.as_bytes())), row["spares"], "spares, {ctx}: {spares}");
        let bs: String = [b.desc, b.buy, b.sell, b.clear, b.remove, b.purchase, b.part_desc]
            .iter()
            .map(|&v| if v { '1' } else { '0' })
            .collect();
        assert_eq!(bs, row["buttons"], "buttons, {ctx}");
        let cache = format!(
            "{}:{}:{}:{}",
            s.market_car.map_or("-".into(), |h| (h - 1).to_string()),
            s.market_year,
            s.market_count,
            s.list.count
        );
        assert_eq!(cache, row["cache"], "cache, {ctx}");
    }
    n
}

fn check(n: Counts) {
    assert!(n.ops > 500 && n.bought > 3 && n.refused > 0 && n.long_basket > 0, "coverage");
}

#[test]
fn synthetic_parts_screen_matches_the_original() {
    check(replay(SYNTHETIC));
}

#[test]
fn local_parts_screen_matches_the_original() {
    skip_without_local_fixtures!(LOCAL);
    check(replay(&LOCAL));
}
