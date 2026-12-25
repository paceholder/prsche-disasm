//! wasm exports of the original Evolution career (`nfs-game::career`), for `web/career-host.js`.
//! Feature `experimental-original-port` (OpenSpec `original-career-screens` 2.1, A326): the
//! career logic is recorded, this accessor layer is not.
use js_sys::Uint8Array;
use nfs_game::career::host::CareerHost;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Career {
    host: CareerHost,
}

fn err(e: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&e.to_string())
}

#[wasm_bindgen]
impl Career {
    /// A new career from the bytes of `nfs5.trn`, `nfs5.car`, `nfs5.prt`.
    #[wasm_bindgen(constructor)]
    pub fn new(trn: Uint8Array, car: Uint8Array, prt: Uint8Array) -> Career {
        Career { host: CareerHost::new(&trn.to_vec(), &car.to_vec(), &prt.to_vec()) }
    }

    /// Restores a career from `save()` output.
    pub fn load(trn: Uint8Array, car: Uint8Array, prt: Uint8Array, image: Uint8Array) -> Result<Career, JsValue> {
        CareerHost::load(&trn.to_vec(), &car.to_vec(), &prt.to_vec(), &image.to_vec())
            .map(|host| Career { host })
            .map_err(err)
    }

    pub fn save(&self) -> Uint8Array {
        Uint8Array::from(self.host.save().as_slice())
    }

    pub fn state_json(&self) -> String {
        self.host.state_json()
    }
    pub fn tournaments_json(&self, list: i32) -> String {
        self.host.tournaments_json(list)
    }
    pub fn current_tournament_json(&self) -> String {
        self.host.current_tournament_json()
    }
    pub fn dealer_json(&self) -> String {
        self.host.dealer_json()
    }
    pub fn garage_json(&self) -> String {
        self.host.garage_json()
    }
    pub fn drain_events_json(&mut self) -> String {
        self.host.drain_events_json()
    }
    pub fn select_list(&mut self, list: i32) {
        self.host.select_list(list);
    }
    pub fn select_tournament(&mut self, rec: i32) {
        self.host.select_tournament(rec);
    }
    pub fn launch_tournament_race(&mut self, car_id: i32, abandon_confirmed: bool) -> String {
        self.host.launch_tournament_race(car_id, abandon_confirmed)
    }
    /// `colours`: six i32 colour words.
    pub fn buy_dealer_car(&mut self, index: u32, colours: Vec<i32>) -> String {
        let mut c = [0i32; 6];
        for (d, s) in c.iter_mut().zip(colours.iter()) {
            *d = *s;
        }
        self.host.buy_dealer_car(index as usize, c)
    }
    /// Gives the entry fee back and clears the running race (the race did not load).
    pub fn cancel_launch(&mut self) {
        self.host.cancel_launch();
    }
    /// `Race_ApplyResults` for a tournament race. `cars` = flat `[place, time, bonus_blocked]`
    /// per slot (slot 0 = the player); returns the results JSON.
    pub fn apply_race_results(&mut self, garage_pos: i32, aborted: bool, cars: Vec<i32>) -> String {
        let v: Vec<[i32; 3]> = cars.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
        self.host.apply_race_results(garage_pos, aborted, &v)
    }
    /// Race keys of garage car `garage_pos` (`{"part_index","part_damage","damage_zones"}`
    /// or `null`), for the viewer's `set_car_race_config`.
    pub fn race_car_config_json(&self, garage_pos: i32) -> String {
        self.host.race_car_config_json(garage_pos)
    }
    /// `Record_LoadZoneDamage` with the viewer's `race_damage()`: 10 zones, 20 ids, 20 wear.
    pub fn apply_race_damage(&mut self, garage_pos: i32, zones: Vec<f32>, ids: Vec<i32>, wear: Vec<f32>) -> bool {
        match (<[f32; 10]>::try_from(zones), <[i32; 20]>::try_from(ids), <[f32; 20]>::try_from(wear)) {
            (Ok(z), Ok(i), Ok(w)) => self.host.apply_race_damage(garage_pos, &z, &i, &w),
            _ => false,
        }
    }
    /// parts.lay (recorded `career::parts_screen`): screen entry for garage car `garage_pos`.
    pub fn parts_enter(&mut self, garage_pos: i32) {
        self.host.parts_enter(garage_pos);
    }
    /// Both lists, the basket, TOTAL and the button states after the per-frame refresh.
    pub fn parts_screen_json(&mut self, garage_pos: i32) -> String {
        self.host.parts_screen_json(garage_pos)
    }
    pub fn parts_select(&mut self, garage_pos: i32, row: i32) {
        self.host.parts_select(garage_pos, row);
    }
    pub fn parts_basket_select(&mut self, row: i32) {
        self.host.parts_basket_select(row);
    }
    /// BUYPARTCALLBACK / SELLPARTCALLBACK / REMOVEITEMCALLBACK / CLEARLISTCALLBACK /
    /// PURCHASECALLBACK: `{"ok":true}` or `{"ok":false,"string":810}`.
    pub fn parts_callback(&mut self, garage_pos: i32, name: &str) -> String {
        self.host.parts_callback(garage_pos, name)
    }
    /// `{"installed":[ids],"spares":[ids]}` of garage car `garage_pos`.
    pub fn parts_json(&self, garage_pos: i32) -> String {
        self.host.parts_json(garage_pos)
    }
    /// carsetup.lay (recorded `career::car_setup`): screen entry for garage car `garage_pos`.
    pub fn setup_enter(&mut self, garage_pos: i32) {
        self.host.setup_enter(garage_pos);
    }
    /// Install list, selection, buttons, the 17 tuning accessors, missing required parts.
    pub fn setup_screen_json(&self, garage_pos: i32) -> String {
        self.host.setup_screen_json(garage_pos)
    }
    pub fn setup_select(&mut self, row: i32) {
        self.host.setup_select(row);
    }
    /// INSTALLPART / UNINSTALLPART / SAVESETTINGS / LOADSETTINGS / DEFAULTSETTINGS / LEAVE.
    pub fn setup_callback(&mut self, garage_pos: i32, name: &str) -> bool {
        self.host.setup_callback(garage_pos, name)
    }
    /// A tuning accessor: `step` (CARSETTINGBUTTON) or select an index (slider).
    pub fn setup_tuning(&mut self, name: &str, step: bool, v: i32) -> bool {
        self.host.setup_tuning(name, step, v)
    }
    /// Name string ids of the stock parts without an installed counterpart (0x4f0220).
    pub fn setup_missing_json(&self, garage_pos: i32) -> String {
        self.host.setup_missing_json(garage_pos)
    }
    pub fn set_year(&mut self, year: i32) {
        self.host.set_year(year);
    }
    pub fn add_cash(&mut self, delta: i32) {
        self.host.add_cash(delta);
    }
    pub fn set_career_started(&mut self) {
        self.host.set_career_started();
    }
}
