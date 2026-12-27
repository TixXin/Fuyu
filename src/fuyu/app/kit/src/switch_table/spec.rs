use gpui::SharedString;

use crate::{control::Draw, icon::IconSource, words::Lang};

const PAGE: usize = 10;

#[derive(Clone)]
pub struct Way {
    pub id: SharedString,
    pub title: SharedString,
    pub short: SharedString,
    pub icon: IconSource,
}

impl Way {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>, icon: impl Into<IconSource>) -> Self {
        let title = title.into();
        Self { id: id.into(), short: title.clone(), title, icon: icon.into() }
    }

    pub fn short(mut self, short: impl Into<SharedString>) -> Self {
        self.short = short.into();
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Switch {
    pub id: SharedString,
    pub title: SharedString,
    pub on: bool,
    pub blocked: SharedString,
}

impl Switch {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>, on: bool) -> Self {
        Self { id: id.into(), title: title.into(), on, blocked: SharedString::default() }
    }

    pub fn blocked(mut self, why: impl Into<SharedString>) -> Self {
        self.blocked = why.into();
        self
    }

    pub fn is_blocked(&self) -> bool {
        !self.blocked.is_empty()
    }
}

#[derive(Clone, Default)]
pub struct SwitchRow {
    pub id: SharedString,
    pub title: SharedString,
    pub note: SharedString,
    pub icon: Option<IconSource>,
    pub opens: bool,
    pub cells: Vec<Vec<Switch>>,
}

impl SwitchRow {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self { id: id.into(), title: title.into(), ..Self::default() }
    }

    pub fn icon(mut self, icon: impl Into<IconSource>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = note.into();
        self
    }

    pub fn opens(mut self, opens: bool) -> Self {
        self.opens = opens;
        self
    }

    pub fn cell(mut self, switches: Vec<Switch>) -> Self {
        self.cells.push(switches);
        self
    }

    pub(super) fn switches(&self, way: usize) -> &[Switch] {
        self.cells.get(way).map_or(&[], Vec::as_slice)
    }

    pub(super) fn spots(&self, ways: usize) -> Vec<usize> {
        let name = self.opens.then_some(0);
        name.into_iter().chain((0..ways).filter(|way| !self.switches(*way).is_empty()).map(|way| way + 1)).collect()
    }
}

#[derive(Clone, Default)]
pub struct SwitchTableSpec {
    pub name: SharedString,
    pub head: SharedString,
    pub ways: Vec<Way>,
    pub rows: Vec<SwitchRow>,
    pub on: SharedString,
    pub off: SharedString,
    pub none: SharedString,
    pub opens: SharedString,
    pub empty: Option<Draw>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SwitchEvent {
    Open(SharedString),
    Turn { row: SharedString, way: SharedString, switch: SharedString, on: bool },
}

pub(super) fn counted(switches: &[Switch]) -> (usize, usize) {
    (switches.iter().filter(|one| one.on).count(), switches.len())
}

pub(super) fn said(spec: &SwitchTableSpec, row: &SwitchRow, way: usize, lang: Lang) -> SharedString {
    let switches = row.switches(way);
    let state = match switches {
        [] => spec.none.to_string(),
        [one] if one.on => spec.on.to_string(),
        [_] => spec.off.to_string(),
        many => {
            let (on, all) = counted(many);
            lang.some_of(on, all)
        }
    };
    let title = spec.ways.get(way).map(|way| way.title.as_ref()).unwrap_or_default();
    let comma = lang.comma();
    format!("{}{comma}{title}{comma}{state}", row.title).into()
}

fn nearest(spots: &[usize], column: usize) -> Option<usize> {
    spots.iter().copied().min_by_key(|spot| (spot.abs_diff(column), *spot))
}

pub(super) fn first(rows: &[SwitchRow], ways: usize) -> Option<(usize, usize)> {
    rows.iter().enumerate().find_map(|(at, row)| row.spots(ways).first().map(|spot| (at, *spot)))
}

pub(super) fn step(rows: &[SwitchRow], ways: usize, (row, column): (usize, usize), key: &str) -> Option<(usize, usize)> {
    let spots = rows.get(row)?.spots(ways);
    let here = spots.iter().position(|spot| *spot == column)?;
    let across = |to: usize| spots.get(to).map(|spot| (row, *spot));
    let land = |at: usize| nearest(&rows[at].spots(ways), column).map(|spot| (at, spot));
    let last = rows.len() - 1;
    match key {
        "left" => here.checked_sub(1).and_then(across),
        "right" => across(here + 1),
        "home" => across(0),
        "end" => across(spots.len() - 1),
        "up" => (0..row).rev().find_map(land),
        "down" => (row + 1..rows.len()).find_map(land),
        "pageup" => (row.saturating_sub(PAGE)..row).find_map(land),
        "pagedown" => (row + 1..=(row + PAGE).min(last)).rev().find_map(land),
        _ => None,
    }
}
