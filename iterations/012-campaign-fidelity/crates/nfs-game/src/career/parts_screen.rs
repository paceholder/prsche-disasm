//! The parts market screen `parts.lay` (`docs/re/career.md` "Parts"): the
//! `FEPartsAllPartsAccessor` list (vtable 0x5ba270: market of the selected owned car and the
//! spare parts, collapsible), the `FEPartsShoppingBasket` (vtable 0x5ba2e0) and the callbacks
//! of the screen's callback list (vtable 0x5ba694). Recorded against the original
//! (`scripts/research/replay-career-parts-screen.py`).
//!
//! Identity: the original compares pointers. Market parts are parts-table records
//! ([`PartRef::Market`] = table index), spare parts are heap objects
//! ([`PartRef::Spare`] = index into [`Career::spare_parts`] when the entry was added), the cars
//! are compared by [`OwnedCar::handle`](super::OwnedCar). The basket keeps spare indices: while
//! it holds spare entries, [`Career::spare_parts`] may only grow at the end (anything else that
//! removes or reorders spares must also clear the basket or fix the indices).

use super::catalogue::{PartRecord, PartsCatalogue};
use super::garage::part_less;
use super::parts::{inflated_price, part_value};
use super::Career;

/// IDS_NOTENOUGHCASH... string the purchase shows when the cash is short (`0x516350`).
pub const NOT_ENOUGH_CASH_PARTS: i32 = 810;

/// A part shown on the screen or held by the basket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartRef {
    /// A parts-table record (`[0x628f84]` index).
    Market(usize),
    /// A spare part (index into [`Career::spare_parts`]).
    Spare(usize),
}

/// A basket entry (12 bytes in the original: part pointer, buy flag, car = 0 on this screen).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BasketEntry {
    pub part: PartRef,
    /// Buy (price −inflated) or sell (+value).
    pub buy: bool,
}

/// A row of the AllParts list (`0x5152e0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartsRow {
    /// Header: 0 market ("PARTS AVAILABLE FOR %s", 2550), 1 inventory ("PARTS INVENTORY", 2551).
    Header(u8),
    /// Market part (parts-table index).
    Market(usize),
    /// Spare part (index into [`Career::spare_parts`]).
    Spare(usize),
}

/// Enabled buttons of the screen update `0x519410`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PartsButtons {
    /// `ID_PARTSDESC`: a part row is selected.
    pub desc: bool,
    /// `ID_BUYPARTBUTTON`: a market part is selected.
    pub buy: bool,
    /// `ID_SELLPARTBUTTON`: a spare part is selected.
    pub sell: bool,
    /// `ID_CLEARLIST`: basket count > 0.
    pub clear: bool,
    /// `ID_REMOVEFROMLIST`: a basket row is selected.
    pub remove: bool,
    /// `ID_PURCHASEPART`: basket count > 0.
    pub purchase: bool,
    /// `ID_PARTDESCRIPBUTTON`: as `buy`.
    pub part_desc: bool,
}

/// The base list accessor state (`0x4bc1f0`: count +0x14, selection +0x18, deselected +0x1d).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ListState {
    pub count: i32,
    pub index: i32,
    pub has_selection: bool,
}

impl ListState {
    /// Base select `0x4bc240`: an empty list deselects (+0x1c is set for both lists), else
    /// the row is clamped to `0..count` and selected.
    fn select(&mut self, row: i32) {
        if self.count == 0 {
            self.has_selection = false;
            return;
        }
        self.index = row.min(self.count - 1).max(0);
        self.has_selection = true;
    }

    /// SetCount `0x4bc310`: a selection index past the new count becomes 0 (the selected flag
    /// stays).
    fn set_count(&mut self, n: i32) {
        self.count = n;
        if self.index >= n {
            self.index = 0;
        }
    }

    /// `0x4bc4b0`.
    pub fn selected(&self) -> Option<usize> {
        self.has_selection.then_some(self.index as usize)
    }
}

/// State of the two accessors (both live for the whole front end) and `[0x69a128]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartsMarketScreen {
    /// AllParts +0x2c: market rows shown.
    pub market_open: bool,
    /// AllParts +0x2d: spare rows shown.
    pub inventory_open: bool,
    /// AllParts list state.
    pub list: ListState,
    /// AllParts +0x30: the car the market was built for (handle; `None` = 0).
    pub market_car: Option<u64>,
    /// AllParts +0xb8: the year it was built for (constructor: the career year).
    pub market_year: i32,
    /// AllParts +0x38: the market (parts-table indices).
    pub market: Vec<usize>,
    /// AllParts +0x3c: its count when built.
    pub market_count: i32,
    /// Basket +0x24.
    pub basket: Vec<BasketEntry>,
    /// Basket list state.
    pub basket_list: ListState,
    /// `[0x69a128]`: the car the basket belongs to (handle; `None` = 0).
    pub basket_car: Option<u64>,
}

/// String id of a part category (`0x518d60`; categories 6 and 7 share one, others 0).
pub fn category_string(p: &PartRecord) -> i32 {
    match p.category() {
        c @ 1..=6 => 0x9f9 + c as i32,
        c @ 7..=10 => 0x9f8 + c as i32,
        _ => 0,
    }
}

/// Row height: 14, or 13 + 14 (`0x518ea0` + 14) when the row opens a category.
const ROW: i32 = 14;
const ROW_WITH_TITLE: i32 = 13 + 14;

impl PartsMarketScreen {
    /// The accessors as constructed: `FEPartsAllPartsAccessor` 0x515160 (collapsed, market
    /// year = the career year, deselected) and `FEPartsShoppingBasket` 0x515df0.
    pub fn new(year: i32) -> Self {
        PartsMarketScreen {
            market_open: false,
            inventory_open: false,
            list: ListState::default(),
            market_car: None,
            market_year: year,
            market: Vec::new(),
            market_count: 0,
            basket: Vec::new(),
            basket_list: ListState::default(),
            basket_car: None,
        }
    }

    fn handle(c: &Career, car: Option<usize>) -> Option<u64> {
        car.map(|k| c.garage.cars[k].handle)
    }

    fn record<'a>(c: &'a Career, parts: &'a PartsCatalogue, p: PartRef) -> &'a PartRecord {
        match p {
            PartRef::Market(k) => &parts.records[k],
            PartRef::Spare(k) => &c.spare_parts[k],
        }
    }

    /// Screen entry (the parts part of the callback-list constructor 0x5192c0): `0x515ca0`
    /// (deselect, collapse both), then the basket is cleared (`0x5162f0`) when the selected
    /// owned car is not the one of `[0x69a128]`, which then takes it.
    pub fn enter(&mut self, c: &Career, car: Option<usize>) {
        self.list.has_selection = false;
        self.market_open = false;
        self.inventory_open = false;
        let h = Self::handle(c, car);
        if h != self.basket_car {
            self.clear();
            self.basket_car = h;
        }
    }

    /// AllParts Refresh `0x5153a0`: when the market is open and a car is selected, the market
    /// is rebuilt (`Parts_BuildMarket` 0x517d10) if the car or the career year changed; the
    /// count is 2 headers + the market count when open (the stored count: it stays when no car
    /// is selected) + the listed spares when open (`SetCount` 0x4bc310).
    pub fn refresh(&mut self, c: &Career, parts: &PartsCatalogue, car: Option<usize>) {
        let mut n = 2;
        if self.market_open {
            if let Some(k) = car {
                let h = Some(c.garage.cars[k].handle);
                if h != self.market_car || c.year != self.market_year {
                    self.market_car = h;
                    self.market = c.parts_market(&c.garage.cars[k], parts, c.year);
                    self.market_count = self.market.len() as i32;
                    self.market_year = c.year;
                }
            }
            n = self.market_count + 2;
        }
        if self.inventory_open {
            n += c.listed_spares().len() as i32;
        }
        self.list.set_count(n);
    }

    /// Basket Refresh `0x515f30`: count = entries.
    pub fn refresh_basket(&mut self) {
        self.basket_list.set_count(self.basket.len() as i32);
    }

    /// Row model `0x5152e0`: header 0, the market rows when open (built list), header 1, the
    /// listed spares (`0x518b80`) when open; `None` past the rows (the original leaves its
    /// outputs unset).
    pub fn row(&self, c: &Career, row: usize) -> Option<PartsRow> {
        if row == 0 {
            return Some(PartsRow::Header(0));
        }
        let mut h = 1;
        if self.market_open {
            h = self.market.len() + 1;
            if row < h {
                return Some(PartsRow::Market(self.market[row - 1]));
            }
        }
        if row == h {
            return Some(PartsRow::Header(1));
        }
        if self.inventory_open {
            let listed = c.listed_spares();
            if row < listed.len() + 1 + h {
                return Some(PartsRow::Spare(listed[row - h - 1]));
            }
        }
        None
    }

    /// The rows of the list count.
    pub fn rows(&self, c: &Career) -> Vec<Option<PartsRow>> {
        (0..self.list.count.max(0) as usize).map(|r| self.row(c, r)).collect()
    }

    fn row_part(&self, row: Option<PartsRow>) -> Option<PartRef> {
        match row {
            Some(PartsRow::Market(k)) => Some(PartRef::Market(k)),
            Some(PartsRow::Spare(k)) => Some(PartRef::Spare(k)),
            _ => None,
        }
    }

    /// RowHeight `0x515b80`: 14; 27 for a part row after a header or whose category string
    /// differs from the previous row's (`0x518d60`). `None` for rows outside the model.
    pub fn row_height(&self, c: &Career, parts: &PartsCatalogue, row: usize) -> Option<i32> {
        let cur = self.row(c, row)?;
        if matches!(cur, PartsRow::Header(_)) || row == 0 {
            return Some(ROW);
        }
        let prev = self.row(c, row - 1)?;
        if matches!(prev, PartsRow::Header(_)) {
            return Some(ROW_WITH_TITLE);
        }
        let a = category_string(Self::record(c, parts, self.row_part(Some(prev))?));
        let b = category_string(Self::record(c, parts, self.row_part(Some(cur))?));
        Some(if a != b { ROW_WITH_TITLE } else { ROW })
    }

    /// Basket row height `0x516080`: 27 for row 0 and when the category string changes.
    pub fn basket_row_height(&self, c: &Career, parts: &PartsCatalogue, row: usize) -> i32 {
        if row == 0 {
            return ROW_WITH_TITLE;
        }
        let a = category_string(Self::record(c, parts, self.basket[row - 1].part));
        let b = category_string(Self::record(c, parts, self.basket[row].part));
        if a != b { ROW_WITH_TITLE } else { ROW }
    }

    /// Select `0x515440`: a row past the count selects row 0; base select (`0x4bc240`); a
    /// header toggles its section (0 market, 1 inventory), deselects and refreshes; a spare
    /// row whose spare is in the basket is deselected (market rows are not checked).
    pub fn select(&mut self, c: &Career, parts: &PartsCatalogue, car: Option<usize>, row: usize) {
        let row = if row as i64 > self.list.count as i64 { 0 } else { row };
        self.list.select(row as i32);
        match self.row(c, row) {
            Some(PartsRow::Header(h)) => {
                if h == 0 {
                    self.market_open = !self.market_open;
                } else if h == 1 {
                    self.inventory_open = !self.inventory_open;
                }
                self.list.has_selection = false;
                self.refresh(c, parts, car);
            }
            Some(PartsRow::Spare(k)) => {
                if self.basket.iter().any(|e| e.part == PartRef::Spare(k)) {
                    self.list.has_selection = false;
                }
            }
            _ => {}
        }
    }

    /// `0x515580`: the selected part and whether it is a market part.
    pub fn selected_part(&self, c: &Career) -> Option<(PartRef, bool)> {
        let row = self.list.selected()?;
        match self.row(c, row)? {
            PartsRow::Market(k) => Some((PartRef::Market(k), true)),
            PartsRow::Spare(k) => Some((PartRef::Spare(k), false)),
            PartsRow::Header(_) => None,
        }
    }

    /// Basket Add `0x5160e0`: append, then the exchange sort `for i, for j > i: swap if
    /// Part_Less(e[j], e[i]) or (e[j] buy and e[i] sell)` (the original calls `Part_Less` with
    /// the same operands twice, at 0x51621b and 0x516229, so the tie test never runs).
    pub fn add(&mut self, c: &Career, parts: &PartsCatalogue, part: PartRef, buy: bool) {
        self.basket.push(BasketEntry { part, buy });
        let n = self.basket.len();
        for i in 0..n {
            for j in i + 1..n {
                let (a, b) = (self.basket[j], self.basket[i]);
                if part_less(Self::record(c, parts, a.part), Self::record(c, parts, b.part)) || (a.buy && !b.buy) {
                    self.basket.swap(i, j);
                }
            }
        }
    }

    /// BUYPARTCALLBACK `0x519550`: with a selection, the selected part joins the basket as a
    /// buy; AllParts is deselected. (The original adds a NULL part when a header is selected;
    /// the button is disabled then and the port adds nothing.)
    pub fn buy_selected(&mut self, c: &Career, parts: &PartsCatalogue) {
        self.add_selected(c, parts, true);
    }

    /// SELLPARTCALLBACK `0x5195a0`: as [`Self::buy_selected`], as a sell.
    pub fn sell_selected(&mut self, c: &Career, parts: &PartsCatalogue) {
        self.add_selected(c, parts, false);
    }

    fn add_selected(&mut self, c: &Career, parts: &PartsCatalogue, buy: bool) {
        if !self.list.has_selection {
            return;
        }
        if let Some((p, _)) = self.selected_part(c) {
            self.add(c, parts, p, buy);
        }
        self.list.has_selection = false;
    }

    /// REMOVEITEMCALLBACK `0x519610`: the selected basket row is removed (`0x516290`), the
    /// basket deselected.
    pub fn remove_selected(&mut self) {
        if let Some(r) = self.basket_list.selected() {
            if r < self.basket.len() {
                self.basket.remove(r);
            }
            self.basket_list.has_selection = false;
        }
    }

    /// A click on basket row `row` (base select `0x4bc240` on the basket list).
    pub fn basket_select(&mut self, row: i32) {
        self.basket_list.select(row);
    }

    /// CLEARLISTCALLBACK `0x519600` → `0x5162f0`: empty the basket, deselect it.
    pub fn clear(&mut self) {
        self.basket.clear();
        self.basket_list.has_selection = false;
    }

    /// `0x516500` (key "TOTAL"): Σ buy −inflated price, sell +`Part_Value`, at the career year.
    pub fn total(&self, c: &Career, parts: &PartsCatalogue) -> i32 {
        self.basket.iter().fold(0i32, |t, e| {
            let p = Self::record(c, parts, e.part);
            t.wrapping_add(if e.buy { inflated_price(p, c.year).wrapping_neg() } else { part_value(p, c.year) })
        })
    }

    /// PURCHASECALLBACK `0x519650` → `0x516350`: cash below −TOTAL refuses (string 810,
    /// nothing changes); else per entry in order `Parts_BuySpare` 0x5183c0 (buy) or
    /// `Parts_SellSpare` 0x5182c0 (sell: the spare object, when still a spare) at the career
    /// year, then the basket is emptied and deselected (its count stays until the refresh).
    pub fn purchase(&mut self, c: &mut Career, parts: &PartsCatalogue) -> Result<(), i32> {
        let need = self.total(c, parts).wrapping_neg();
        if c.cash < need {
            return Err(NOT_ENOUGH_CASH_PARTS);
        }
        let year = c.year;
        let mut sold: Vec<usize> = Vec::new();
        // Current position of a spare that was at `k` before the purchase (sells remove,
        // buys append after the old spares).
        let current = |sold: &[usize], k: usize| -> Option<usize> {
            (!sold.contains(&k)).then(|| k - sold.iter().filter(|&&s| s < k).count())
        };
        for e in std::mem::take(&mut self.basket) {
            match (e.part, e.buy) {
                (PartRef::Market(k), true) => c.buy_part(&parts.records[k], year),
                (PartRef::Spare(k), true) => {
                    if let Some(i) = current(&sold, k) {
                        let p = c.spare_parts[i].clone();
                        c.buy_part(&p, year);
                    }
                }
                (PartRef::Spare(k), false) => {
                    if let Some(i) = current(&sold, k) {
                        c.sell_spare_part(i, year);
                        sold.push(k);
                    }
                }
                (PartRef::Market(_), false) => {} // not a spare object: 0x5182c0 does nothing
            }
        }
        self.basket_list.has_selection = false;
        Ok(())
    }

    /// The screen update `0x519410` (button enabling).
    pub fn buttons(&self, c: &Career) -> PartsButtons {
        let part = self.selected_part(c);
        let market = matches!(part, Some((_, true))) && self.list.has_selection;
        PartsButtons {
            desc: part.is_some(),
            buy: market,
            sell: matches!(part, Some((_, false))),
            clear: self.basket_list.count > 0,
            remove: self.basket_list.has_selection,
            purchase: self.basket_list.count > 0,
            part_desc: market,
        }
    }
}
