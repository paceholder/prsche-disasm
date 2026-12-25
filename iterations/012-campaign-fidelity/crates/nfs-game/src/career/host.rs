//! Browser-facing host of the career: owns a [`Career`] with its catalogues, saves and loads
//! it as one byte image, and answers the front-end accessors as JSON strings.
//!
//! Feature `experimental-original-port` only: the career logic underneath is recorded, but
//! this layer (accessor JSON, the save container, which accessors exist) is not read from the
//! original (OpenSpec `original-career-screens` 2.1, approximation A326). The wasm wrapper is
//! `porsche-viewer::career_web`; the JS side is `web/career-host.js`.

use super::catalogue::{CarCatalogue, PartsCatalogue};
use super::garage::GAME_TYPE_EVOLUTION;
use super::save::SaveError;
use super::trn::{self, TournamentTable};
use super::used::{car_condition, market_value};
use super::car_setup::{self, accessors_from_car, car_from_accessors, slot_part, FloatAccessor, InstallList, TUNING};
use super::parts::{inflated_price, part_value};
use super::parts_screen::{category_string, PartRef, PartsMarketScreen, PartsRow};
use super::{CarResult, Career, CareerEvent, PartRecord, RaceResults};

/// Container magic and version of [`CareerHost::save`] (not the original `.sav` file).
const MAGIC: &[u8; 4] = b"NFSC";
const VERSION: u32 = 1;

pub struct CareerHost {
    pub career: Career,
    pub cars: CarCatalogue,
    pub parts: PartsCatalogue,
    /// The `Parts.AllParts` / `Parts.ShoppingList` accessors (live for the whole front end).
    pub parts_screen: PartsMarketScreen,
    /// `Parts.InstallList` and the 17 `FEdaCarSetup` tuning accessors (car setup screen).
    pub install_list: InstallList,
    pub tuning: [FloatAccessor; 17],
}

fn nums<T: std::fmt::Display>(v: impl IntoIterator<Item = T>) -> String {
    let s: Vec<String> = v.into_iter().map(|x| x.to_string()).collect();
    format!("[{}]", s.join(","))
}

fn event_json(e: &CareerEvent) -> String {
    match e {
        CareerEvent::TrackRecords { track } => format!("{{\"kind\":\"track_records\",\"track\":{track}}}"),
        CareerEvent::RebuildCarLists => "{\"kind\":\"rebuild_car_lists\"}".into(),
        CareerEvent::RaceListRefresh => "{\"kind\":\"race_list_refresh\"}".into(),
        CareerEvent::DebugPrint => "{\"kind\":\"debug_print\"}".into(),
        CareerEvent::RebuildTrackList => "{\"kind\":\"rebuild_track_list\"}".into(),
        CareerEvent::Sound(id) => format!("{{\"kind\":\"sound\",\"id\":{id}}}"),
    }
}

impl CareerHost {
    /// A new career on the game's `nfs5.trn`, `nfs5.car`, `nfs5.prt` bytes.
    pub fn new(trn: &[u8], car: &[u8], prt: &[u8]) -> Self {
        let mut host = CareerHost {
            career: Career::new(trn),
            cars: CarCatalogue::from_bytes(car),
            parts: PartsCatalogue::from_bytes(prt),
            parts_screen: PartsMarketScreen::new(0),
            install_list: InstallList::new(),
            tuning: FloatAccessor::car_setup(),
        };
        host.parts_screen = PartsMarketScreen::new(host.career.year);
        host.rebuild_lists();
        host
    }

    /// `Career_RebuildCarLists` for Evolution. The model-file check is answered "present"
    /// (the browser host has no cheap file test; approximation A326).
    pub fn rebuild_lists(&mut self) {
        self.career.rebuild_car_lists(&self.cars, GAME_TYPE_EVOLUTION, false, |_| true);
    }

    /// Restores a career from [`CareerHost::save`] output on top of a fresh one.
    pub fn load(trn: &[u8], car: &[u8], prt: &[u8], image: &[u8]) -> Result<Self, SaveError> {
        let mut host = Self::new(trn, car, prt);
        if image.len() < 8 || &image[..4] != MAGIC || u32::from_le_bytes(image[4..8].try_into().unwrap()) != VERSION {
            return Err(SaveError::Truncated { need: 8, have: image.len() });
        }
        let mut at = 8;
        let mut sections: Vec<&[u8]> = Vec::new();
        for _ in 0..4 {
            let have = image.len();
            let len = image
                .get(at..at + 4)
                .map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize)
                .ok_or(SaveError::Truncated { need: at + 4, have })?;
            at += 4;
            let s = image.get(at..at + len).ok_or(SaveError::Truncated { need: at + len, have })?;
            sections.push(s);
            at += len;
        }
        host.career.load_tournament_section(sections[0])?;
        host.career.load_player_section(sections[1], &host.parts, GAME_TYPE_EVOLUTION)?;
        host.career.load_used_market_section(sections[2], &host.parts)?;
        host.career.load_parts_section(sections[3])?;
        host.career.relist_cars(GAME_TYPE_EVOLUTION);
        host.rebuild_lists();
        Ok(host)
    }

    /// The four career sections in one image: magic, version, then `len + payload` for
    /// Tournament, PlayerInfo, UsedCarMarket, PartsMarket.
    pub fn save(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        out.extend_from_slice(&VERSION.to_le_bytes());
        for s in [
            self.career.save_tournament_section(),
            self.career.save_player_section(),
            self.career.save_used_market_section(),
            self.career.save_parts_section(),
        ] {
            out.extend_from_slice(&(s.len() as u32).to_le_bytes());
            out.extend_from_slice(&s);
        }
        out
    }

    /// Side effects logged since the last call, as a JSON array.
    pub fn drain_events_json(&mut self) -> String {
        let v: Vec<String> = self.career.drain_events().iter().map(event_json).collect();
        format!("[{}]", v.join(","))
    }

    /// Globals the screens read: year, era, cash, current tournament, completion flags.
    pub fn state_json(&self) -> String {
        let c = &self.career;
        let eras = [trn::ERA_CLASSIC, trn::ERA_GOLDEN, trn::ERA_MODERN];
        let complete = nums(eras.iter().map(|&e| c.era_is_complete(e) as i32));
        let highest = c.highest_completed_era().map_or(-1, |e| e);
        format!(
            "{{\"year\":{},\"era\":{},\"evolution_complete\":{},\"cash\":{},\"cur_tourn\":{},\"cur_id\":{},\"next_race\":{},\"running_race\":{},\"running_tourn\":{},\"era_changed\":{},\"career_started\":{},\"garage_count\":{},\"era_complete\":{},\"highest_completed_era\":{},\"era_start_year\":{},\"era_end_year\":{}}}",
            c.year,
            c.era,
            c.evolution_complete,
            c.cash,
            c.cur_tourn,
            if c.cur_tourn < 0 { -1 } else { c.current_id() },
            c.next_race,
            c.running_race,
            c.running_tourn,
            c.era_changed,
            c.player.career_started != 0,
            c.garage.cars.len(),
            complete,
            highest,
            Career::era_start_year(c.era).unwrap_or(-1),
            Career::era_end_year(c.era).unwrap_or(-1),
        )
    }

    /// Tournament records of a list (era or club list id), table order, type-2 skipped.
    /// `current` marks the selected one. Race entries carry track, laps, direction and done.
    pub fn tournaments_json(&self, list: i32) -> String {
        let t = &self.career.table;
        let mut items = Vec::new();
        for rec in 0..t.len() {
            if t.list(rec) != list || t.kind(rec) == 2 || !trn::LISTS.contains(&list) {
                continue;
            }
            items.push(self.tournament_json(t, rec));
        }
        format!("[{}]", items.join(","))
    }

    /// The current tournament record, or `null` when none is selected.
    pub fn current_tournament_json(&self) -> String {
        let c = &self.career;
        if c.cur_tourn < 0 || c.cur_tourn as usize >= c.table.len() {
            return "null".into();
        }
        self.tournament_json(&c.table, c.cur_tourn as usize)
    }

    fn tournament_json(&self, t: &TournamentTable, rec: usize) -> String {
        let info = t.record(rec);
        let races: Vec<String> = info
            .races
            .iter()
            .map(|r| {
                format!(
                    "{{\"track\":{},\"laps\":{},\"reverse\":{},\"done\":{},\"prize\":{}}}",
                    r.track,
                    r.laps,
                    r.reverse,
                    r.done,
                    nums(r.prize)
                )
            })
            .collect();
        format!(
            "{{\"index\":{},\"id\":{},\"list\":{},\"year\":{},\"current\":{},\"short_name\":{},\"title\":{},\"description\":{},\"restriction\":{},\"entry_fee\":{},\"kind\":{},\"completed\":{},\"races_left\":{},\"race_count\":{},\"overall_prize\":{},\"prize_car\":{},\"allowed_cars\":{},\"races\":[{}]}}",
            info.index,
            info.id,
            info.list,
            info.year,
            rec as i32 == self.career.cur_tourn,
            info.short_name,
            info.title,
            info.description,
            info.restriction,
            info.entry_fee,
            info.kind,
            info.completed,
            t.races_left(rec),
            t.race_count(rec),
            nums(info.overall_prize),
            info.prize_car,
            nums(info.allowed_cars.iter()),
            races.join(",")
        )
    }

    /// `Tourn_SelectList` (0 = current era, 1..3 = club lists).
    pub fn select_list(&mut self, list: i32) {
        self.career.select_list(list);
    }

    /// Selects a record of the table by index (the tournament list click).
    pub fn select_tournament(&mut self, rec: i32) {
        if rec >= 0 && (rec as usize) < self.career.table.len() {
            self.career.cur_tourn = rec;
        }
    }

    /// Launch checks and entry fee for the current tournament: `{"ok":true}` or
    /// `{"ok":false,"string":<id>}` (813 / 858 / 857). 858 asks for confirmation; call again
    /// with `abandon_confirmed`.
    pub fn launch_tournament_race(&mut self, car_id: i32, abandon_confirmed: bool) -> String {
        match self.career.launch_tournament_race(car_id, abandon_confirmed) {
            Ok(()) => "{\"ok\":true}".into(),
            Err(r) => format!("{{\"ok\":false,\"string\":{}}}", r.string_id()),
        }
    }

    /// The dealer list of the current year: catalogue index, car id, price, era string and
    /// group string (sort keys), first year.
    pub fn dealer_json(&self) -> String {
        let v: Vec<String> = self
            .career
            .car_lists
            .dealer
            .iter()
            .map(|&i| {
                let r = &self.cars.records[i];
                format!(
                    "{{\"index\":{},\"car_id\":{},\"price\":{},\"era\":{},\"group\":{},\"first_year\":{}}}",
                    i,
                    r.id(),
                    super::garage::dealer_price(r, self.career.year),
                    r.era(),
                    r.group(),
                    r.first_year()
                )
            })
            .collect();
        format!("[{}]", v.join(","))
    }

    /// Owned cars (`OwnedCars.Car`): position, car id, catalogue record index (-1 when none), market value, price paid, mileage,
    /// condition (`OwnedCar_Condition` 0x4ef960), the six colour words (+0x674), whether the car is available this year.
    pub fn garage_json(&self) -> String {
        let c = &self.career;
        let v: Vec<String> = c
            .garage
            .cars
            .iter()
            .enumerate()
            .map(|(k, car)| {
                format!(
                    "{{\"index\":{},\"car_id\":{},\"record\":{},\"value\":{},\"price_paid\":{},\"mileage\":{},\"condition\":{},\"colours\":[{}],\"listed\":{},\"available\":{}}}",
                    k,
                    car.car_id(),
                    self.cars.records.iter().position(|r| r.id() as i32 == car.car_id() as i32).map_or(-1, |p| p as i64),
                    market_value(car, c.year),
                    car.price_paid(),
                    car.mileage(),
                    car_condition(car),
                    (0..6).map(|k| car.i32(0x674 + 4 * k).to_string()).collect::<Vec<_>>().join(","),
                    car.listed_flag() != 0,
                    c.garage.available.contains(&k)
                )
            })
            .collect();
        format!("[{}]", v.join(","))
    }

    /// `Garage_BuyDealerCar`: `{"ok":true}` or `{"ok":false,"string":<id>}` (802 / 61).
    pub fn buy_dealer_car(&mut self, index: usize, colours: [i32; 6]) -> String {
        if index >= self.cars.records.len() {
            return "{\"ok\":false,\"string\":0}".into();
        }
        match self.career.buy_dealer_car(&self.cars, &self.parts, index, colours, GAME_TYPE_EVOLUTION) {
            Ok(()) => "{\"ok\":true}".into(),
            Err(r) => format!("{{\"ok\":false,\"string\":{}}}", r.string_id()),
        }
    }

    /// `Career_SetYear` (the year cheats): the era follows, the car lists are rebuilt.
    pub fn set_year(&mut self, year: i32) {
        self.career.set_year(year);
        self.rebuild_lists();
    }

    pub fn add_cash(&mut self, delta: i32) {
        self.career.add_cash(delta);
    }

    /// The race that [`Self::launch_tournament_race`] started did not load: gives the entry fee
    /// back when it was charged for this launch (first race of the tournament) and clears the
    /// running race. Web plumbing, not an original function.
    pub fn cancel_launch(&mut self) {
        let c = &mut self.career;
        if c.running_tourn >= 0 {
            let rec = c.running_tourn as usize;
            if c.table.race_count(rec) as i32 == c.table.races_left(rec) {
                let fee = c.table.entry_fee(rec);
                c.add_cash(fee);
            }
            c.clear_running();
        }
    }

    /// `Race_ApplyResults` 0x4edf00 for a tournament race (game type 4). `cars` = `[place, time,
    /// bonus_blocked]` per car slot, slot 0 = the player; `garage_pos` = the raced car's garage
    /// index (odometer and win counter, `ApplyOutcome`). Returns the screen data as JSON:
    /// `{"ok","place","points","gained","overall_prize","rank","finished","tournament","cash",
    /// "races_left","wins"}`. Without a running race nothing is changed (`ok:false`).
    pub fn apply_race_results(&mut self, garage_pos: i32, aborted: bool, cars: &[[i32; 3]]) -> String {
        let c = &mut self.career;
        if c.running_tourn < 0 || c.running_tourn as usize >= c.table.len() {
            return "{\"ok\":false}".into();
        }
        let rec = c.running_tourn as usize;
        let tournament = c.table.id(rec) as i32;
        let cash0 = c.cash;
        let results = RaceResults {
            aborted,
            ..RaceResults::tournament(
                cars.iter().map(|k| CarResult { place: k[0], time: k[1], bonus_blocked: k[2] != 0 }).collect(),
            )
        };
        let out = c.apply_race_results(&results);
        let left = c.table.races_left(rec);
        let rank = c.standing(tournament, 0);
        let finished = !aborted && left == 0;
        let overall = if finished { c.table.overall_prize(rec, rank) } else { 0 };
        let gained = c.cash.wrapping_sub(cash0);
        if !aborted {
            if let Some(car) = c.garage.cars.get_mut(garage_pos.max(0) as usize) {
                car.set_mileage(car.mileage().wrapping_add(out.odometer));
                car.set_wins(car.wins().wrapping_add(out.wins));
            }
        }
        let place = cars.first().map_or(0, |k| k[0]);
        format!(
            "{{\"ok\":true,\"aborted\":{aborted},\"place\":{place},\"points\":{},\"gained\":{gained},\"overall_prize\":{overall},\"rank\":{rank},\"finished\":{finished},\"tournament\":{tournament},\"cash\":{},\"races_left\":{left},\"wins\":{}}}",
            if aborted { 0 } else { 9 - place },
            c.cash,
            out.wins
        )
    }

    /// The race keys of garage car `garage_pos` for a tournament race (game type 4,
    /// `FE_WriteCarConfig` 0x4eeda0 via `OwnedCar::race_config`, recorded):
    /// `{"part_index":[20],"part_damage":[20],"damage_zones":[10]}`, `null` for no such car.
    pub fn race_car_config_json(&self, garage_pos: i32) -> String {
        let Some(car) = usize::try_from(garage_pos).ok().and_then(|p| self.career.garage.cars.get(p)) else {
            return "null".into();
        };
        let c = car.race_config(GAME_TYPE_EVOLUTION);
        let f = |v: &[f32]| v.iter().map(|x| format!("{x:?}")).collect::<Vec<_>>().join(",");
        format!(
            "{{\"part_index\":{},\"part_damage\":[{}],\"damage_zones\":[{}],\"tuning\":{}}}",
            nums(c.part_index),
            f(&c.part_damage),
            f(&c.damage_zones),
            nums(c.tuning)
        )
    }

    /// `Record_LoadZoneDamage` 0x4edd40 after a tournament race (recorded): the race's zones,
    /// slot ids and wear (the viewer's `race_damage`) go back into garage car `garage_pos`.
    /// Runs before [`Self::apply_race_results`] and also for a race that was left (0x4edd00
    /// calls it before `Race_ApplyResults` checks the abort). Returns false for no such car.
    pub fn apply_race_damage(&mut self, garage_pos: i32, zones: &[f32; 10], ids: &[i32; 20], wear: &[f32; 20]) -> bool {
        match usize::try_from(garage_pos).ok().and_then(|p| self.career.garage.cars.get_mut(p)) {
            Some(car) => {
                car.apply_race_damage(zones, ids, wear);
                true
            }
            None => false,
        }
    }

    // ---- parts market screen (parts.lay, `career::parts_screen`, recorded) ----

    fn garage_car(&self, garage_pos: i32) -> Option<usize> {
        (garage_pos >= 0 && (garage_pos as usize) < self.career.garage.cars.len()).then_some(garage_pos as usize)
    }

    /// Screen entry of `parts.lay` for garage car `garage_pos` (-1: none).
    pub fn parts_enter(&mut self, garage_pos: i32) {
        let car = self.garage_car(garage_pos);
        self.parts_screen.enter(&self.career, car);
        self.parts_refresh(garage_pos);
    }

    /// The per-frame refresh of both lists (AllParts 0x5153a0, basket 0x515f30).
    pub fn parts_refresh(&mut self, garage_pos: i32) {
        let car = self.garage_car(garage_pos);
        self.parts_screen.refresh(&self.career, &self.parts, car);
        self.parts_screen.refresh_basket();
    }

    fn part_json(p: &PartRecord, price: i32, h: i32) -> String {
        let name_id = i32::from_le_bytes(p.bytes()[4..8].try_into().unwrap());
        format!(
            "\"model\":\"{}\",\"name_id\":{},\"category\":{},\"cat_string\":{},\"price\":{},\"h\":{}",
            String::from_utf8_lossy(p.model()).replace(['"', '\\'], ""),
            name_id,
            p.category(),
            category_string(p),
            price,
            h
        )
    }

    /// Both lists of `parts.lay` after the refresh: AllParts rows (`header` with group and
    /// expanded flag, or `market` / `spare` with the part, its shown price (inflated / value
    /// at the career year), height and whether it is in the basket), the selection, the
    /// basket rows (price −inflated for a buy, +value for a sell), TOTAL and the buttons.
    pub fn parts_screen_json(&mut self, garage_pos: i32) -> String {
        self.parts_refresh(garage_pos);
        let (c, parts, s) = (&self.career, &self.parts, &self.parts_screen);
        let year = c.year;
        let in_basket = |r: PartRef| s.basket.iter().any(|e| e.part == r);
        let rows: Vec<String> = (0..s.list.count.max(0) as usize)
            .map(|i| {
                let h = s.row_height(c, parts, i).unwrap_or(14);
                match s.row(c, i) {
                    Some(PartsRow::Header(g)) => {
                        let open = if g == 0 { s.market_open } else { s.inventory_open };
                        format!("{{\"kind\":\"header\",\"group\":{g},\"expanded\":{open},\"h\":{h}}}")
                    }
                    Some(PartsRow::Market(k)) => {
                        let p = &parts.records[k];
                        format!("{{\"kind\":\"market\",{},\"in_basket\":{}}}", Self::part_json(p, inflated_price(p, year), h), in_basket(PartRef::Market(k)))
                    }
                    Some(PartsRow::Spare(k)) => {
                        let p = &c.spare_parts[k];
                        format!("{{\"kind\":\"spare\",{},\"in_basket\":{}}}", Self::part_json(p, part_value(p, year), h), in_basket(PartRef::Spare(k)))
                    }
                    None => "{\"kind\":\"none\",\"h\":14}".into(),
                }
            })
            .collect();
        let basket: Vec<String> = s
            .basket
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let p = match e.part {
                    PartRef::Market(k) => &parts.records[k],
                    PartRef::Spare(k) => &c.spare_parts[k],
                };
                let price = if e.buy { inflated_price(p, year).wrapping_neg() } else { part_value(p, year) };
                format!("{{\"buy\":{},{}}}", e.buy, Self::part_json(p, price, s.basket_row_height(c, parts, i)))
            })
            .collect();
        let b = s.buttons(c);
        let sel = |o: Option<usize>| o.map_or(-1, |v| v as i64);
        format!(
            "{{\"rows\":[{}],\"selected\":{},\"basket\":[{}],\"basket_selected\":{},\"total\":{},\"buttons\":{{\"desc\":{},\"buy\":{},\"sell\":{},\"clear\":{},\"remove\":{},\"purchase\":{},\"part_desc\":{}}}}}",
            rows.join(","),
            sel(s.list.selected()),
            basket.join(","),
            sel(s.basket_list.selected()),
            s.total(c, parts),
            b.desc, b.buy, b.sell, b.clear, b.remove, b.purchase, b.part_desc
        )
    }

    /// A click on AllParts row `row` (Select 0x515440).
    pub fn parts_select(&mut self, garage_pos: i32, row: i32) {
        let car = self.garage_car(garage_pos);
        self.parts_screen.select(&self.career, &self.parts, car, row.max(0) as usize);
        self.parts_refresh(garage_pos);
    }

    /// A click on basket row `row` (base select 0x4bc240).
    pub fn parts_basket_select(&mut self, row: i32) {
        self.parts_screen.basket_select(row);
    }

    /// The parts.lay callbacks: BUYPARTCALLBACK, SELLPARTCALLBACK, REMOVEITEMCALLBACK,
    /// CLEARLISTCALLBACK, PURCHASECALLBACK. `{"ok":true}` or `{"ok":false,"string":810}`.
    pub fn parts_callback(&mut self, garage_pos: i32, name: &str) -> String {
        let (c, parts) = (&mut self.career, &self.parts);
        let s = &mut self.parts_screen;
        let r = match name {
            "BUYPARTCALLBACK" => {
                s.buy_selected(c, parts);
                Ok(())
            }
            "SELLPARTCALLBACK" => {
                s.sell_selected(c, parts);
                Ok(())
            }
            "REMOVEITEMCALLBACK" => {
                s.remove_selected();
                Ok(())
            }
            "CLEARLISTCALLBACK" => {
                s.clear();
                Ok(())
            }
            "PURCHASECALLBACK" => s.purchase(c, parts),
            _ => Err(0),
        };
        self.parts_refresh(garage_pos);
        match r {
            Ok(()) => "{\"ok\":true}".into(),
            Err(id) => format!("{{\"ok\":false,\"string\":{id}}}"),
        }
    }

    // ---- car setup screen (carsetup.lay, `career::car_setup`, recorded) ----

    /// Screen entry (ctor 0x4f18d0): the tuning accessors take the car's block (0x4f1080), the
    /// install list is refreshed (0x5166e0).
    pub fn setup_enter(&mut self, garage_pos: i32) {
        if let Some(k) = self.garage_car(garage_pos) {
            accessors_from_car(&mut self.tuning, &self.career.garage.cars[k]);
            self.install_list.refresh(&self.career, k);
        }
    }

    /// The install list (entries with the part, installed flag and height), the selection,
    /// the buttons of the update 0x4f1ac0 (read) and the 17 tuning accessors.
    pub fn setup_screen_json(&self, garage_pos: i32) -> String {
        let Some(k) = self.garage_car(garage_pos) else { return "null".into() };
        let c = &self.career;
        let rows: Vec<String> = self
            .install_list
            .rows()
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let p = slot_part(c, k, e.part);
                format!("{{\"installed\":{},{}}}", e.installed, Self::part_json(p, 0, self.install_list.row_height(c, k, i)))
            })
            .collect();
        let b = self.install_list.buttons(c, k, super::garage::GAME_TYPE_EVOLUTION);
        let tuning: Vec<String> = TUNING
            .iter()
            .zip(&self.tuning)
            .map(|(t, a)| format!("{{\"name\":\"{}\",\"index\":{},\"count\":{},\"text\":\"{}\"}}", t.name, a.index(), a.count(), a.text()))
            .collect();
        format!(
            "{{\"rows\":[{}],\"selected\":{},\"buttons\":{{\"parts_desc\":{},\"install_visible\":{},\"uninstall_visible\":{},\"uninstall_enabled\":{},\"gear_panel\":{},\"test_drive\":{}}},\"tuning\":[{}],\"missing\":{}}}",
            rows.join(","),
            self.install_list.selected_row().map_or(-1, |v| v as i64),
            b.parts_desc_enabled, b.install_visible, b.uninstall_visible, b.uninstall_enabled, b.gear_panel, b.test_drive_enabled,
            tuning.join(","),
            nums(car_setup::missing_required_parts(&c.garage.cars[k]))
        )
    }

    pub fn setup_select(&mut self, row: i32) {
        self.install_list.select(row);
    }

    /// The car setup callbacks INSTALLPART 0x4f1c90, UNINSTALLPART 0x4f1c40, SAVESETTINGS
    /// 0x4f1a30, LOADSETTINGS 0x4f1a50, DEFAULTSETTINGS 0x4f1a70, and LEAVE (the dtor 0x4f1a00:
    /// the accessors go into the car, 0x4f14b0). Install / uninstall change the spares, so the
    /// parts basket is cleared (it keeps spare indices; A334).
    pub fn setup_callback(&mut self, garage_pos: i32, name: &str) -> bool {
        let Some(k) = self.garage_car(garage_pos) else { return false };
        match name {
            "INSTALLPART" | "UNINSTALLPART" => {
                if name == "INSTALLPART" {
                    self.install_list.install_selected(&mut self.career, k);
                } else {
                    self.install_list.uninstall_selected(&mut self.career, k);
                }
                self.parts_screen.clear();
            }
            "SAVESETTINGS" => {
                car_from_accessors(&mut self.career.garage.cars[k], &self.tuning);
                self.career.garage.cars[k].save_tuning();
            }
            "LOADSETTINGS" => {
                self.career.garage.cars[k].load_tuning();
                accessors_from_car(&mut self.tuning, &self.career.garage.cars[k]);
            }
            "DEFAULTSETTINGS" => {
                self.career.garage.cars[k].default_tuning();
                accessors_from_car(&mut self.tuning, &self.career.garage.cars[k]);
            }
            "LEAVE" => car_from_accessors(&mut self.career.garage.cars[k], &self.tuning),
            _ => return false,
        }
        true
    }

    /// A tuning accessor by name: `select` (index) or `step` (CARSETTINGBUTTON, `select(sel +
    /// step)`). Returns false for an unknown name.
    pub fn setup_tuning(&mut self, name: &str, step: bool, v: i32) -> bool {
        let Some(i) = TUNING.iter().position(|t| t.name == name) else { return false };
        if step {
            self.tuning[i].step(v);
        } else {
            self.tuning[i].select(v);
        }
        true
    }

    /// `650 + names` when a stock part has no installed counterpart (0x4f0220; gates GOBACK,
    /// QUIT, OPTIONS, TESTDRIVECHECK), else an empty list.
    pub fn setup_missing_json(&self, garage_pos: i32) -> String {
        self.garage_car(garage_pos).map_or("[]".into(), |k| nums(car_setup::missing_required_parts(&self.career.garage.cars[k]).into_iter().map(|m| {
            let p = &self.career.garage.cars[k].stock[m];
            i32::from_le_bytes(p.bytes()[4..8].try_into().unwrap())
        })))
    }

    /// The installed parts (`+0x758`) and the spare parts, for the web state and tests:
    /// `{"installed":[ids],"spares":[ids]}`.
    pub fn parts_json(&self, garage_pos: i32) -> String {
        let inst = self.garage_car(garage_pos).map_or(Vec::new(), |k| self.career.garage.cars[k].installed.iter().map(|p| p.id()).collect());
        format!("{{\"installed\":{},\"spares\":{}}}", nums(inst), nums(self.career.spare_parts.iter().map(|p| p.id())))
    }

    /// `Player_SetCareerStarted` 0x5015c0 (the careerfirst screen was shown).
    pub fn set_career_started(&mut self) {
        self.career.player.career_started = 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::catalogue::CAR_RECORD_SIZE;

    fn trn_bytes() -> Vec<u8> {
        let mut b = vec![0u8; 3 * trn::RECORD_SIZE];
        for (i, list) in [trn::ERA_CLASSIC, trn::ERA_CLASSIC, trn::ERA_GOLDEN].iter().enumerate() {
            let o = i * trn::RECORD_SIZE;
            b[o..o + 2].copy_from_slice(&(i as i16 + 1).to_le_bytes());
            b[o + 4..o + 8].copy_from_slice(&list.to_le_bytes());
            b[o + trn::off::RACE_COUNT..o + trn::off::RACE_COUNT + 2].copy_from_slice(&2i16.to_le_bytes());
            b[o + trn::off::ENTRY_FEE..o + trn::off::ENTRY_FEE + 4].copy_from_slice(&500i32.to_le_bytes());
            // allowed cars: id 7
            b[o + trn::off::ALLOWED_COUNT..o + trn::off::ALLOWED_COUNT + 2].copy_from_slice(&1i16.to_le_bytes());
            b[o + trn::off::ALLOWED_CARS..o + trn::off::ALLOWED_CARS + 2].copy_from_slice(&7i16.to_le_bytes());
        }
        b
    }

    fn car_bytes() -> Vec<u8> {
        let mut b = vec![0u8; CAR_RECORD_SIZE];
        b[0..2].copy_from_slice(&7i16.to_le_bytes());
        b[0x1f8..0x1fa].copy_from_slice(&1950i16.to_le_bytes());
        b[0x202..0x204].copy_from_slice(&1969i16.to_le_bytes());
        b[0x208..0x20c].copy_from_slice(&9000i32.to_le_bytes());
        b
    }

    fn host() -> CareerHost {
        CareerHost::new(&trn_bytes(), &car_bytes(), &[])
    }

    #[test]
    fn new_state_matches_new_profile() {
        let h = host();
        let s = h.state_json();
        assert!(s.contains("\"year\":1950"), "{s}");
        assert!(s.contains("\"era\":521"), "{s}");
        assert!(s.contains("\"cash\":11000"), "{s}");
        assert!(s.contains("\"garage_count\":0"), "{s}");
        assert!(s.contains("\"era_complete\":[0,0,1]"), "{s}");
    }

    #[test]
    fn tournament_list_selection_and_dealer() {
        let mut h = host();
        let l = h.tournaments_json(trn::ERA_CLASSIC);
        assert_eq!(l.matches("\"index\"").count(), 2);
        assert!(h.tournaments_json(trn::ERA_GOLDEN).contains("\"id\":3"));
        h.select_list(0);
        assert_eq!(h.career.cur_tourn, 0);
        assert!(h.current_tournament_json().contains("\"current\":true"));
        let d = h.dealer_json();
        assert!(d.contains("\"car_id\":7") && d.contains("\"price\":9000"), "{d}");
    }

    #[test]
    fn buy_then_launch_pays_fee() {
        let mut h = host();
        h.select_list(0);
        assert_eq!(h.buy_dealer_car(0, [0; 6]), "{\"ok\":true}");
        assert_eq!(h.career.cash, 2000);
        assert!(h.garage_json().contains("\"car_id\":7"));
        assert!(h.garage_json().contains("\"record\":0,"), "{}", h.garage_json());
        assert!(h.garage_json().contains("\"condition\":"), "{}", h.garage_json());
        assert!(h.garage_json().contains("\"colours\":[0,0,0,0,0,0]"), "{}", h.garage_json());
        assert_eq!(h.launch_tournament_race(9, false), "{\"ok\":false,\"string\":813}");
        assert_eq!(h.launch_tournament_race(7, false), "{\"ok\":true}");
        assert_eq!(h.career.cash, 1500);
        // too poor for the second purchase
        assert_eq!(h.buy_dealer_car(0, [0; 6]), "{\"ok\":false,\"string\":802}");
    }

    #[test]
    fn race_keys_and_race_damage_of_a_garage_car() {
        // One stock part: a "Body" (category 10) with id 500, no zone mask.
        let mut part = vec![0u8; 0x168];
        part[0..2].copy_from_slice(&500i16.to_le_bytes());
        part[0x26..0x28].copy_from_slice(&10i16.to_le_bytes());
        part[0x28..0x2c].copy_from_slice(b"Body");
        let mut car = car_bytes();
        car[0x3bc..0x3be].copy_from_slice(&1i16.to_le_bytes());
        car[0x3be..0x3c0].copy_from_slice(&500i16.to_le_bytes());
        let mut h = CareerHost::new(&trn_bytes(), &car, &part);
        assert_eq!(h.race_car_config_json(0), "null");
        assert_eq!(h.buy_dealer_car(0, [0; 6]), "{\"ok\":true}");
        let c = h.race_car_config_json(0);
        assert!(c.starts_with("{\"part_index\":[500,0,"), "{c}");
        assert!(c.contains("\"damage_zones\":[0.0,0.0,"), "{c}");
        let mut ids = [-1; 20];
        ids[0] = 500;
        let zones = [10.0f32; 10];
        assert!(h.apply_race_damage(0, &zones, &ids, &[0.0; 20]));
        assert!(!h.apply_race_damage(3, &zones, &ids, &[0.0; 20]));
        // The zones come back as the car's words; the Body part gets sum(zones) * 0.1.
        let c = h.race_car_config_json(0);
        assert!(c.contains("\"part_damage\":[10.0,0.0,"), "{c}");
        assert!(c.contains("\"damage_zones\":[10.0,10.0,"), "{c}");
    }

    #[test]
    fn parts_market_buy_then_sell_through_the_basket() {
        // One market part (id 600, "Brakes", category 2, price 100, year 1900).
        let mut part = vec![0u8; 0x168];
        part[0..2].copy_from_slice(&600i16.to_le_bytes());
        part[4..8].copy_from_slice(&5000i32.to_le_bytes());
        part[8..11].copy_from_slice(b"356");
        part[0x26..0x28].copy_from_slice(&2i16.to_le_bytes());
        part[0x28..0x2e].copy_from_slice(b"Brakes");
        part[0x46..0x48].copy_from_slice(&1900i16.to_le_bytes());
        part[0x5c..0x60].copy_from_slice(&100i32.to_le_bytes());
        let mut car = car_bytes();
        car[0x32e..0x330].copy_from_slice(&1i16.to_le_bytes());
        car[0x330..0x332].copy_from_slice(&600i16.to_le_bytes());
        let mut h = CareerHost::new(&trn_bytes(), &car, &part);
        assert_eq!(h.buy_dealer_car(0, [0; 6]), "{\"ok\":true}");
        let cash = h.career.cash;
        h.parts_enter(0);
        let j = h.parts_screen_json(0);
        assert!(j.starts_with("{\"rows\":[{\"kind\":\"header\",\"group\":0,\"expanded\":false"), "{j}");
        h.parts_select(0, 0); // open the market group
        let j = h.parts_screen_json(0);
        assert!(j.contains("\"kind\":\"market\",\"model\":\"356\",\"name_id\":5000,\"category\":2,\"cat_string\":2555"), "{j}");
        h.parts_select(0, 1);
        assert!(h.parts_screen_json(0).contains("\"buy\":true,\"sell\":false"));
        assert_eq!(h.parts_callback(0, "BUYPARTCALLBACK"), "{\"ok\":true}");
        let j = h.parts_screen_json(0);
        assert!(j.contains("\"total\":-"), "{j}");
        assert_eq!(h.parts_callback(0, "PURCHASECALLBACK"), "{\"ok\":true}");
        assert!(h.career.cash < cash);
        assert_eq!(h.parts_json(0), "{\"installed\":[],\"spares\":[600]}");
        // The spare is listed in the inventory group and can be sold back.
        h.parts_select(0, 2); // inventory header (market rows: 1)
        h.parts_select(0, 3);
        assert_eq!(h.parts_callback(0, "SELLPARTCALLBACK"), "{\"ok\":true}");
        assert_eq!(h.parts_callback(0, "PURCHASECALLBACK"), "{\"ok\":true}");
        assert_eq!(h.parts_json(0), "{\"installed\":[],\"spares\":[]}");
        // Too poor: refusal 810, nothing changes.
        h.career.cash = 0;
        h.parts_select(0, 1);
        h.parts_callback(0, "BUYPARTCALLBACK");
        assert_eq!(h.parts_callback(0, "PURCHASECALLBACK"), "{\"ok\":false,\"string\":810}");
        assert_eq!(h.career.cash, 0);
    }

    #[test]
    fn car_setup_install_and_tuning_reach_the_race_keys() {
        let mut part = vec![0u8; 0x168];
        part[0..2].copy_from_slice(&600i16.to_le_bytes());
        part[4..8].copy_from_slice(&5000i32.to_le_bytes());
        part[0x26..0x28].copy_from_slice(&2i16.to_le_bytes());
        part[0x28..0x2e].copy_from_slice(b"Brakes");
        part[0x46..0x48].copy_from_slice(&1900i16.to_le_bytes());
        part[0x5c..0x60].copy_from_slice(&100i32.to_le_bytes());
        let mut car = car_bytes();
        car[0x32e..0x330].copy_from_slice(&1i16.to_le_bytes());
        car[0x330..0x332].copy_from_slice(&600i16.to_le_bytes());
        let mut h = CareerHost::new(&trn_bytes(), &car, &part);
        assert_eq!(h.buy_dealer_car(0, [0; 6]), "{\"ok\":true}");
        h.career.cash = 10_000;
        h.parts_enter(0);
        h.parts_select(0, 0);
        h.parts_select(0, 1);
        h.parts_callback(0, "BUYPARTCALLBACK");
        assert_eq!(h.parts_callback(0, "PURCHASECALLBACK"), "{\"ok\":true}");
        h.setup_enter(0);
        let j = h.setup_screen_json(0);
        assert!(j.starts_with("{\"rows\":[{\"installed\":false,\"model\":\"\",\"name_id\":5000"), "{j}");
        h.setup_select(0);
        assert!(h.setup_callback(0, "INSTALLPART"));
        assert_eq!(h.parts_json(0), "{\"installed\":[600],\"spares\":[]}");
        assert!(h.race_car_config_json(0).starts_with("{\"part_index\":[600,0,"));
        // FDownForce 50 -> 51: the race key is ftol(51 * 65536).
        assert!(h.setup_tuning("FDownForce", true, 1));
        assert!(!h.setup_tuning("Nope", true, 1));
        assert!(h.setup_screen_json(0).contains("{\"name\":\"FDownForce\",\"index\":51,"));
        h.setup_callback(0, "LEAVE");
        assert!(h.race_car_config_json(0).contains(&format!("\"tuning\":[{},", 51 << 16)), "{}", h.race_car_config_json(0));
        h.setup_callback(0, "DEFAULTSETTINGS");
        h.setup_callback(0, "LEAVE");
        assert!(h.race_car_config_json(0).contains(&format!("\"tuning\":[{},", 50 << 16)));
        assert_eq!(h.setup_missing_json(0), "[]");
    }

    #[test]
    fn save_load_round_trip() {
        let mut h = host();
        h.select_list(0);
        h.buy_dealer_car(0, [1, 2, 3, 4, 5, 6]);
        h.set_year(1972);
        h.set_career_started();
        let img = h.save();
        let l = CareerHost::load(&trn_bytes(), &car_bytes(), &[], &img).unwrap();
        assert_eq!(l.state_json(), h.state_json());
        assert_eq!(l.garage_json(), h.garage_json());
        assert_eq!(l.save(), img);
        assert!(CareerHost::load(&trn_bytes(), &car_bytes(), &[], &img[..img.len() - 3]).is_err());
        assert!(CareerHost::load(&trn_bytes(), &car_bytes(), &[], b"junk").is_err());
    }

    #[test]
    fn set_year_moves_era_and_events_drain() {
        let mut h = host();
        h.set_year(1975);
        assert!(h.state_json().contains("\"era\":522"));
        h.buy_dealer_car(0, [0; 6]);
        let e = h.drain_events_json();
        assert!(e.contains("\"sound\"") && e.contains("rebuild_track_list"), "{e}");
        assert_eq!(h.drain_events_json(), "[]");
    }

    #[test]
    fn apply_results_pays_and_advances() {
        let mut h = host();
        h.select_list(0);
        h.buy_dealer_car(0, [0; 6]);
        assert_eq!(h.apply_race_results(0, false, &[[1, 1000, 0]]), "{\"ok\":false}");
        assert_eq!(h.launch_tournament_race(7, false), "{\"ok\":true}");
        assert_eq!(h.career.cash, 1500);
        let r = h.apply_race_results(0, false, &[[1, 1000, 0], [2, 1100, 0]]);
        assert!(r.contains("\"ok\":true") && r.contains("\"place\":1") && r.contains("\"points\":8"), "{r}");
        assert!(r.contains("\"races_left\":1") && r.contains("\"finished\":false"), "{r}");
        let t = h.current_tournament_json();
        assert!(t.contains("\"done\":true"), "{t}");
        assert!(h.garage_json().contains("\"mileage\":3000"), "{}", h.garage_json());
        // the running race is cleared: a second apply does nothing
        assert_eq!(h.apply_race_results(0, false, &[[1, 1, 0]]), "{\"ok\":false}");
    }

    #[test]
    fn aborted_race_keeps_fee_and_cancel_refunds() {
        let mut h = host();
        h.select_list(0);
        h.buy_dealer_car(0, [0; 6]);
        h.launch_tournament_race(7, false);
        h.cancel_launch();
        assert_eq!(h.career.cash, 2000);
        assert!(h.state_json().contains("\"running_tourn\":-1"));
        h.launch_tournament_race(7, false);
        let r = h.apply_race_results(0, true, &[]);
        assert!(r.contains("\"aborted\":true") && r.contains("\"gained\":0"), "{r}");
        assert_eq!(h.career.cash, 1500);
    }
}
