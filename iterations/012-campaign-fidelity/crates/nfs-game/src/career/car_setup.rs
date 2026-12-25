//! The car setup screen (`carsetup.lay`, `docs/re/career-screens.md` "Car setup"): the
//! installed / spare parts list with install and uninstall, the 17 tuning accessors, the
//! tuning block of the owned car and its hand-off to the race, and the required-parts check
//! that guards leaving the screen.
//!
//! Recorded against the original code by `scripts/research/replay-career-car-setup.py`
//! (Unicorn, bit-exact): `Parts.InstallList` refresh 0x5166e0, select 0x4bc240, GetSelected
//! 0x516bd0, row height 0x516af0, the INSTALLPART 0x4f1c90 / UNINSTALLPART 0x4f1c40 callbacks,
//! the required-parts check 0x4f0220, the `FEFloatAccessor` constructor 0x4b9a40 (17 accessors
//! of `FEdaCarSetup` 0x4f29a0), set 0x4b9c10, get 0x4b9c40, text 0x4b9ab0, step 0x4bc640,
//! the tuning defaults 0x4ef500, load 0x4ef4c0, save 0x4ef4e0, the screen copies 0x4f1080 /
//! 0x4f14b0, the 16.16 conversion 0x4a5400 and the tuning keys of `FE_WriteCarConfig`
//! 0x4eeda0. The button state of the update 0x4f1ac0 ([`InstallList::buttons`]) is read
//! from the disassembly, not recorded.

use super::catalogue::PartRecord;
use super::garage::{part_less, OwnedCar};
use super::Career;

/// Where a list row's part lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartSlot {
    /// Index into the car's installed list `+0x758`.
    Installed(usize),
    /// Index into the player's spare parts `[0x69a0ec]` ([`Career::spare_parts`]).
    Spare(usize),
}

/// One 8-byte entry `{part*, installed}` of the list vector `+0x28`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListEntry {
    pub part: PartSlot,
    /// The byte `+4`: 1 for an installed part, 0 for a spare.
    pub installed: bool,
}

/// Visible / enabled state the update 0x4f1ac0 gives the screen's widgets (bit 0x20 of the
/// widget flags `+0x10c` = hidden, bit 0x10 = disabled; read, not recorded). The install
/// button's enabled state is not touched (layout default).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ButtonState {
    /// `ID_PARTSDESC`: enabled when a row is selected.
    pub parts_desc_enabled: bool,
    /// `ID_INSTALLBUTTON`: hidden for an installed row and without a selection.
    pub install_visible: bool,
    /// `ID_UNINSTALLBUTTON`: hidden for a spare row.
    pub uninstall_visible: bool,
    /// `ID_UNINSTALLBUTTON`: disabled without a selection (shown greyed).
    pub uninstall_enabled: bool,
    /// `ID_GEARRATIOPANEL`: activated (slot +0x6c of the widget, then its child +0x78) when the
    /// car record's group `+0x1ac` is 0x1f8 (504, the race class).
    pub gear_panel: bool,
    /// `ID_TESTDRIVECARSETUP`: enabled only in game type 4.
    pub test_drive_enabled: bool,
}

/// Car record group whose setup screen shows the gear ratio panel (0x4f1ac0).
pub const GEAR_PANEL_GROUP: i32 = 0x1f8;

/// `Parts.InstallList` (`FEPartsCarSetupInventoryAccessor`, ctor 0x5165b0, vtable 0x5ba350).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstallList {
    entries: Vec<ListEntry>,
    /// Row index `+0x18`, `None` when the no-selection flag `+0x1d` is set.
    selected: Option<usize>,
}

/// Part name string id (`+4`; row text `"%s %s"` of 0x516b50 = family `+8`, string).
pub fn part_name_string(p: &PartRecord) -> i32 {
    i32::from_le_bytes(p.bytes()[4..8].try_into().unwrap())
}

/// `0x518d60`: the category heading string of a part (categories 6 and 7 share one).
pub fn part_category_string(p: &PartRecord) -> i32 {
    match p.category() {
        1 => 0x9fa,
        2 => 0x9fb,
        3 => 0x9fc,
        4 => 0x9fd,
        5 => 0x9fe,
        6 | 7 => 0x9ff,
        8 => 0xa00,
        9 => 0xa01,
        10 => 0xa02,
        _ => 0,
    }
}

fn is_body(p: &PartRecord) -> bool {
    p.category() == 10 && p.name() == b"Body"
}

/// The part of a slot.
pub fn slot_part<'a>(career: &'a Career, car: usize, slot: PartSlot) -> &'a PartRecord {
    match slot {
        PartSlot::Installed(i) => &career.garage.cars[car].installed[i],
        PartSlot::Spare(k) => &career.spare_parts[k],
    }
}

impl InstallList {
    /// A new list: empty, no selection (0x5165b0).
    pub fn new() -> Self {
        Self::default()
    }

    /// Refresh 0x5166e0: deselect, then the car's installed parts in order without the
    /// kind-10 "Body" (`{part, 1}`), the spares that fit (`0x517f70`, [`Career::fitting_spares`],
    /// `{part, 0}`, a spare listed once per matching market entry), sorted with the exchange
    /// sort `swap if Part_Less(e[j], e[i])` (0x49c350).
    pub fn refresh(&mut self, career: &Career, car: usize) {
        self.selected = None;
        let c = &career.garage.cars[car];
        let mut e: Vec<ListEntry> = (0..c.installed.len())
            .filter(|&i| !is_body(&c.installed[i]))
            .map(|i| ListEntry { part: PartSlot::Installed(i), installed: true })
            .collect();
        e.extend(career.fitting_spares(c).into_iter().map(|k| ListEntry { part: PartSlot::Spare(k), installed: false }));
        for i in 0..e.len() {
            for j in i + 1..e.len() {
                if part_less(slot_part(career, car, e[j].part), slot_part(career, car, e[i].part)) {
                    e.swap(i, j);
                }
            }
        }
        self.entries = e;
    }

    pub fn rows(&self) -> &[ListEntry] {
        &self.entries
    }

    /// Selected row (`+0x28` slot 0x4bc4b0: -1 without a selection).
    pub fn selected_row(&self) -> Option<usize> {
        self.selected
    }

    /// Select 0x4bc240 (slot +0x2c): the row is clamped to `0..count`; an empty list
    /// (allow-none `+0x1c` = 1) deselects instead.
    pub fn select(&mut self, row: i32) {
        let n = self.entries.len() as i32;
        if n == 0 {
            self.selected = None;
            return;
        }
        self.selected = Some(row.min(n - 1).max(0) as usize);
    }

    /// Deselect 0x4bc610 (slot +0x40).
    pub fn deselect(&mut self) {
        self.selected = None;
    }

    /// GetSelected 0x516bd0 (slot +0x6c): the selected entry, `None` without a selection.
    pub fn selected(&self) -> Option<ListEntry> {
        self.selected.map(|r| self.entries[r])
    }

    /// Row height 0x516af0 (slot +0x68): 13 + 14 for the first row and where the category
    /// heading (0x518d60) changes from the previous row, else 14.
    pub fn row_height(&self, career: &Career, car: usize, row: usize) -> i32 {
        const FONT: i32 = 0xd; // 0x518ea0
        if row == 0 {
            return FONT + 0xe;
        }
        let cur = part_category_string(slot_part(career, car, self.entries[row].part));
        let prev = part_category_string(slot_part(career, car, self.entries[row - 1].part));
        if cur != prev { FONT + 0xe } else { 0xe }
    }

    /// Total height 0x516ac0 (slot +0x64).
    pub fn total_height(&self, career: &Career, car: usize) -> i32 {
        (0..self.entries.len()).map(|r| self.row_height(career, car, r)).sum()
    }

    /// INSTALLPART 0x4f1c90: with a selection, `Part_Install` 0x518510 of the selected part
    /// into the car, then refresh. No cash, sound or message. The callback does not look at
    /// the installed flag: an installed row moves to the end of the installed list (or
    /// uninstalls an earlier installed part of the same kind and name).
    pub fn install_selected(&mut self, career: &mut Career, car: usize) {
        let Some(e) = self.selected() else { return };
        part_install(career, car, e.part);
        self.refresh(career, car);
    }

    /// UNINSTALLPART 0x4f1c40: with a selection, `Part_Uninstall` 0x518740 (nothing for a
    /// spare row), then refresh.
    pub fn uninstall_selected(&mut self, career: &mut Career, car: usize) {
        let Some(e) = self.selected() else { return };
        if let PartSlot::Installed(i) = e.part {
            career.uninstall_part(car, i);
        }
        self.refresh(career, car);
    }

    /// The widget state of the update 0x4f1ac0 (read, not recorded).
    pub fn buttons(&self, career: &Career, car: usize, game_type: i32) -> ButtonState {
        let sel = self.selected();
        let installed = sel.is_some_and(|e| e.installed);
        ButtonState {
            parts_desc_enabled: sel.is_some(),
            install_visible: sel.is_some() && !installed,
            uninstall_visible: sel.is_none() || installed,
            uninstall_enabled: sel.is_some(),
            gear_panel: career.garage.cars[car].record().group() == GEAR_PANEL_GROUP,
            test_drive_enabled: game_type == super::garage::GAME_TYPE_EVOLUTION,
        }
    }
}

/// `Part_Install` 0x518510 for a part in either list.
fn part_install(career: &mut Career, car: usize, slot: PartSlot) {
    match slot {
        PartSlot::Spare(k) => career.install_part(car, k),
        PartSlot::Installed(i) => {
            // The first installed part of the same kind and name (at or before `i`) goes to
            // the spares; if it was this part, it is found there and appended again.
            let c = &mut career.garage.cars[car];
            let p = c.installed[i].clone();
            let j = c.installed.iter().position(|q| q.category() == p.category() && q.name() == p.name()).unwrap();
            let old = c.installed.remove(j);
            if j == i {
                c.installed.push(old);
            } else {
                career.spare_parts.push(old);
            }
        }
    }
}

/// The required-parts check 0x4f0220 (`CarSetup_MissingRequiredParts`): indices into the
/// car's stock list `+0x75c` that have no installed part of the same name `+0x28` and kind
/// `+0x26`. Empty = the check passes; otherwise the original opens dialog 650 with
/// [`required_parts_message`] and returns false (GOBACK 0x4f1ce0, QUIT 0x4f1d00, OPTIONS
/// 0x4f1d20 and TESTDRIVECHECK 0x4f1a90 stop there).
pub fn missing_required_parts(car: &OwnedCar) -> Vec<usize> {
    (0..car.stock.len())
        .filter(|&s| {
            let st = &car.stock[s];
            !car.installed.iter().any(|p| p.name() == st.name() && p.category() == st.category())
        })
        .collect()
}

/// The dialog text 0x4f0220 builds at 0x690ae0: `"%s  "` of string 0x28a, then the name
/// strings (`+4`) of the missing stock parts, the first after a space, the others after ", ".
pub fn required_parts_message(car: &OwnedCar, missing: &[usize], string: impl Fn(i32) -> String) -> String {
    let mut s = format!("{}  ", string(0x28a));
    for (n, &k) in missing.iter().enumerate() {
        let name = string(part_name_string(&car.stock[k]));
        s = if n == 0 { format!("{s} {name}") } else { format!("{s}, {name}") };
    }
    s
}

// ---------------------------------------------------------------------------------------
// Tuning

/// One tuning accessor of `FEdaCarSetup` 0x4f29a0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TuningSpec {
    /// Accessor name (layout binding).
    pub name: &'static str,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    /// `%1.<n>f` of the text 0x4b9ab0 (0..3; other values give an empty text).
    pub decimals: i32,
    /// Offset of the float in the owned car (`+0x6d0 + 4k`, saved copy `+0x714 + 4k`).
    pub offset: usize,
    /// `FE_WriteCarConfig` key (`ftol(v · 65536)`).
    pub key: i32,
    /// `res` offset the key lands in (`Fe_ApplyRecord` 0x4b4b80, recorded).
    pub res: usize,
}

const fn spec(name: &'static str, min: u32, max: u32, step: u32, decimals: i32, k: usize, key: i32, res: usize) -> TuningSpec {
    TuningSpec {
        name,
        min: f32::from_bits(min),
        max: f32::from_bits(max),
        step: f32::from_bits(step),
        decimals,
        offset: TUNING_OFFSET + 4 * k,
        key,
        res,
    }
}

/// Owned-car offset of the tuning block (17 floats).
pub const TUNING_OFFSET: usize = 0x6d0;
/// Owned-car offset of the saved preset (17 floats, LOAD/SAVESETTINGS).
pub const TUNING_PRESET_OFFSET: usize = 0x714;

/// The 17 accessors in `FEdaCarSetup` order (constructor arguments of 0x4f29a0, as f32 bits).
pub const TUNING: [TuningSpec; 17] = [
    spec("FDownForce", 0, 0x42c80000, 0x3f800000, 0, 0, 0x22f, 0x114),
    spec("RDownForce", 0, 0x42c80000, 0x3f800000, 0, 1, 0x230, 0x118),
    spec("BrakeBias", 0x41f00000, 0x428c0000, 0x3f800000, 2, 2, 0x231, 0x11c),
    spec("RideHeight", 0xc1a00000, 0x41a00000, 0x3f800000, 2, 3, 0x232, 0x120),
    spec("Suspension", 0xc1f00000, 0x41f00000, 0x3f800000, 2, 4, 0x234, 0x124),
    spec("SteeringToe", 0xc0a00000, 0x40a00000, 0x3dcccccd, 2, 5, 0x235, 0x128),
    spec("ShockRate", 0x3f333333, 0x3fc00000, 0x3c23d70a, 2, 6, 0x236, 0x134),
    spec("FTirePressure", 0x41c80000, 0x42340000, 0x3f800000, 0, 7, 0x237, 0x13c),
    spec("RTirePressure", 0x41c80000, 0x42340000, 0x3f800000, 0, 8, 0x238, 0x140),
    spec("Gear0", 0xbf000000, 0x3f000000, 0x3d4ccccd, 2, 9, 0x22e, 0xf4),
    spec("Gear1", 0xbf000000, 0x3f000000, 0x3d4ccccd, 2, 10, 0x228, 0xfc),
    spec("Gear2", 0xbee66666, 0x3ee66666, 0x3d4ccccd, 2, 11, 0x229, 0x100),
    spec("Gear3", 0xbecccccd, 0x3ecf5c29, 0x3d4ccccd, 2, 12, 0x22a, 0x104),
    spec("Gear4", 0xbeb33333, 0x3eb33333, 0x3d4ccccd, 2, 13, 0x22b, 0x108),
    spec("Gear5", 0xbe99999a, 0x3e99999a, 0x3d4ccccd, 2, 14, 0x22c, 0x10c),
    spec("Gear6", 0xbe800000, 0x3e800000, 0x3d4ccccd, 2, 15, 0x22d, 0x110),
    spec("Gear7", 0xbf000000, 0x3f000000, 0x3d4ccccd, 2, 16, 0x227, 0xf0),
];

/// The tuning defaults of 0x4ef500 (and of the constructor 0x4eeba0).
pub const TUNING_DEFAULTS: [f32; 17] = [50.0, 50.0, 50.0, 0.0, 0.0, 0.0, 1.0, 30.0, 30.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];

/// `0x4a5400`: `ftol(v · 65536.0)` (16.16 fixed point, truncated; low 32 bits).
pub fn fixed_16_16(v: f32) -> i32 {
    (f64::from(v) * 65536.0) as i64 as i32
}

/// x87 `fistp` in the round-to-nearest mode of control word 0x27f.
fn fistp(x: f64) -> i32 {
    x.round_ties_even() as i64 as i32
}

/// `FEFloatAccessor` (ctor 0x4b9a40, vtable 0x5b4f44): a list of `count` steps
/// `min + index · step`; the selection is always set (allow-none 0, index 0 at first).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FloatAccessor {
    pub spec: TuningSpec,
    count: i32,
    index: i32,
}

impl FloatAccessor {
    /// 0x4b9a40: `count = fistp(f32((max − min) / step + 1.0))` (x87 at 53-bit precision).
    pub fn new(spec: TuningSpec) -> Self {
        let n = ((f64::from(spec.max) - f64::from(spec.min)) / f64::from(spec.step) + 1.0) as f32;
        FloatAccessor { spec, count: fistp(f64::from(n)), index: 0 }
    }

    /// The 17 accessors of `FEdaCarSetup` 0x4f29a0.
    pub fn car_setup() -> [FloatAccessor; 17] {
        TUNING.map(FloatAccessor::new)
    }

    pub fn count(&self) -> i32 {
        self.count
    }

    pub fn index(&self) -> i32 {
        self.index
    }

    /// Select 0x4bc240: clamped to `0..count`.
    pub fn select(&mut self, index: i32) {
        self.index = index.min(self.count - 1).max(0);
    }

    /// Step 0x4bc640 (slot +0x4c, the ± buttons `CARSETTINGBUTTON` 0x4c1e20): select(index + delta).
    pub fn step(&mut self, delta: i32) {
        self.select(self.index.wrapping_add(delta));
    }

    /// Get 0x4b9c40: `index · step + min` in double precision, 0 for −1e-4 < v < 1e-7
    /// (`[0x5b4fb0]`, `[0x5b4fb4]`). The callers store it as f32 ([`FloatAccessor::value_f32`]).
    pub fn value(&self) -> f64 {
        let v = f64::from(self.index) * f64::from(self.spec.step) + f64::from(self.spec.min);
        let lo = f64::from(f32::from_bits(0xb8d1b717)); // -1e-4
        let hi = f64::from(f32::from_bits(0x33d6bf95)); // 1e-7
        if v < hi && v > lo { 0.0 } else { v }
    }

    /// The value as the screen copy 0x4f14b0 stores it into the car.
    pub fn value_f32(&self) -> f32 {
        self.value() as f32
    }

    /// Set 0x4b9c10: `select(fistp(f32((v − min) / step)))`.
    pub fn set(&mut self, v: f32) {
        let i = ((f64::from(v) - f64::from(self.spec.min)) / f64::from(self.spec.step)) as f32;
        self.select(fistp(f64::from(i)));
    }

    /// Text 0x4b9ab0: `sprintf("%1.<decimals>f", value)`; empty for decimals outside 0..3.
    pub fn text(&self) -> String {
        match self.spec.decimals {
            d @ 0..=3 => format!("{:.*}", d as usize, self.value()),
            _ => String::new(),
        }
    }
}

/// Screen copy 0x4f1080 (CBL constructor 0x4f18d0, LOADSETTINGS, DEFAULTSETTINGS): each
/// accessor is set from the car's tuning float.
pub fn accessors_from_car(acc: &mut [FloatAccessor; 17], car: &OwnedCar) {
    for (a, v) in acc.iter_mut().zip(car.tuning()) {
        a.set(v);
    }
}

/// Screen copy 0x4f14b0 (SAVESETTINGS, TESTDRIVECHECK, leaving the screen: CBL destructor
/// 0x4f1a00): the car's tuning floats from the accessors.
pub fn car_from_accessors(car: &mut OwnedCar, acc: &[FloatAccessor; 17]) {
    car.set_tuning(acc.map(|a| a.value_f32()));
}

impl OwnedCar {
    /// The tuning block `+0x6d0..+0x710` (accessor order).
    pub fn tuning(&self) -> [f32; 17] {
        std::array::from_fn(|k| self.f32(TUNING_OFFSET + 4 * k))
    }

    pub fn set_tuning(&mut self, v: [f32; 17]) {
        for (k, x) in v.iter().enumerate() {
            self.set_f32(TUNING_OFFSET + 4 * k, *x);
        }
    }

    /// The saved preset `+0x714..+0x754`.
    pub fn tuning_preset(&self) -> [f32; 17] {
        std::array::from_fn(|k| self.f32(TUNING_PRESET_OFFSET + 4 * k))
    }

    pub fn set_tuning_preset(&mut self, v: [f32; 17]) {
        for (k, x) in v.iter().enumerate() {
            self.set_f32(TUNING_PRESET_OFFSET + 4 * k, *x);
        }
    }

    /// 0x4ef500 (DEFAULTSETTINGS 0x4f1a70): the default block; the preset stays.
    pub fn default_tuning(&mut self) {
        self.set_tuning(TUNING_DEFAULTS);
    }

    /// 0x4ef4c0 (LOADSETTINGS 0x4f1a50): the block from the preset (17 dwords copied).
    pub fn load_tuning(&mut self) {
        for k in 0..17 {
            let v = self.i32(TUNING_PRESET_OFFSET + 4 * k);
            self.set_i32(TUNING_OFFSET + 4 * k, v);
        }
    }

    /// 0x4ef4e0 (SAVESETTINGS 0x4f1a30, after 0x4f14b0): the preset from the block.
    pub fn save_tuning(&mut self) {
        for k in 0..17 {
            let v = self.i32(TUNING_OFFSET + 4 * k);
            self.set_i32(TUNING_PRESET_OFFSET + 4 * k, v);
        }
    }

    /// The 17 tuning keys `FE_WriteCarConfig` 0x4eeda0 writes for the race (every game type,
    /// accessor order; key ids [`TuningSpec::key`]): `0x4a5400` of each float.
    pub fn tuning_keys(&self) -> [i32; 17] {
        self.tuning().map(fixed_16_16)
    }
}
