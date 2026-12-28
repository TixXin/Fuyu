use std::{cell::RefCell, collections::HashMap, rc::Rc};

use app_kit::time_text::Clock;
use app_shell_core::{
    bar::{column::ColumnHeight, items::{Placement, Zone}, lanes::Side, room::WidthMode},
    open::linger::Bounds,
    place::Notch,
    settings::{BarTextAlign, IslandSettings},
};
use gpui::SharedString;

use super::{Bar, BarFrame, TrailEntry, entry_text};
use crate::island::trail::{Drawn, Slot, TrailInput};

#[derive(PartialEq)]
struct BarItem {
    key: SharedString,
    plugin: SharedString,
    page: Option<SharedString>,
    rank: u32,
    side: Side,
    center: bool,
    icon: bool,
    progress: bool,
    time: Option<Clock>,
    text: SharedString,
}

impl From<&TrailEntry> for BarItem {
    fn from(entry: &TrailEntry) -> Self {
        Self {
            key: entry.key.clone(),
            plugin: entry.plugin.clone(),
            page: entry.page.clone(),
            rank: entry.rank,
            side: entry.side,
            center: entry.center,
            icon: entry.icon.is_some(),
            progress: entry.progress.is_some(),
            time: entry.time.clone(),
            text: entry_text(entry),
        }
    }
}

#[derive(PartialEq)]
struct BarOptions {
    scale: f64,
    side_height: ColumnHeight,
    mode: WidthMode,
    extra: f64,
    fixed: f64,
    percent: f64,
    align: BarTextAlign,
    name: bool,
    text: bool,
    more: bool,
}

impl From<&IslandSettings> for BarOptions {
    fn from(settings: &IslandSettings) -> Self {
        Self {
            scale: settings.collapsed_scale,
            side_height: settings.side_height,
            mode: settings.bar_mode,
            extra: settings.bar_width_extra,
            fixed: settings.bar_fixed_width,
            percent: settings.bar_strip_percent,
            align: settings.text_align,
            name: settings.shows_name,
            text: settings.shows_text,
            more: settings.shows_more,
        }
    }
}

#[derive(Default)]
pub(crate) struct BarSpots {
    pub(crate) input: TrailInput,
    pub(super) bounds: Vec<(SharedString, Bounds)>,
    entries: Vec<BarItem>,
    live_order: Vec<usize>,
    saved: Vec<Placement>,
    options: Option<BarOptions>,
    frame: BarFrame,
}

pub(crate) type ItemSpots = Rc<RefCell<BarSpots>>;

impl BarSpots {
    pub(crate) fn iter(&self) -> impl Iterator<Item = &(SharedString, Bounds)> {
        self.bounds.iter()
    }

    pub(crate) fn clear(&mut self) {
        self.bounds.clear();
        self.live_order.clear();
        self.options = None;
    }

    pub(crate) fn live_entries<'a>(
        &self,
        trail: &'a [TrailEntry],
        settings: &IslandSettings,
    ) -> Vec<&'a TrailEntry> {
        if self.live_order.is_empty() || trail.is_empty() {
            return Vec::new();
        }
        let mut current: HashMap<&str, Option<&TrailEntry>> = HashMap::with_capacity(self.bounds.len());
        for (key, bounds) in &self.bounds {
            if !bounds.is_empty() {
                current.insert(key.as_ref(), None);
            }
        }
        for item in &settings.bar_items {
            if !item.on_bar() {
                current.remove(item.id.as_str());
            }
        }
        for entry in trail {
            let key = entry.key.as_ref();
            if let Some(found) = current.get_mut(key) && found.replace(entry).is_some() {
                current.remove(key);
            }
        }
        self.live_order
            .iter()
            .filter_map(|&at| {
                let drawn = &self.entries[at];
                let entry = current.get(drawn.key.as_ref()).copied().flatten()?;
                let page = drawn.page.as_deref()?;
                (!page.is_empty() && drawn.plugin == entry.plugin && entry.page.as_deref() == Some(page))
                    .then_some(entry)
            })
            .collect()
    }

    pub(crate) fn contains(&self, target: &Drawn, placement: Option<&Placement>) -> bool {
        if self.options.is_none() || placement.is_some_and(|p| !p.on_bar()) {
            return false;
        }
        let key = match target.slot {
            Slot::Bar(Zone::Left, at) | Slot::Column(at) => self.frame.left.get(at),
            Slot::Bar(Zone::Center, at) => self.frame.center.get(at),
            Slot::Bar(Zone::Right, at) => self.frame.right.get(at),
            Slot::More(_) => None,
        };
        key == Some(&target.key)
            && self.saved.iter().find(|p| p.id == target.key.as_ref()) == placement
    }

    pub(crate) fn measured(
        &self,
        trail: &[TrailEntry],
        settings: &IslandSettings,
        notch: Option<Notch>,
        vertical: bool,
    ) -> Option<BarFrame> {
        let ready = !trail.is_empty()
            && self.frame.width > 0.0
            && self.frame.notch == notch
            && self.frame.vertical == vertical
            && self.options == Some(settings.into())
            && self.saved == settings.bar_items
            && self.entries.len() == trail.len()
            && self.entries.iter().zip(trail).all(|(item, entry)| {
                *item == BarItem::from(entry)
            });
        ready.then(|| self.frame.clone())
    }
}

impl Bar<'_> {
    pub(super) fn record(&self, left: &[usize], center: &[usize], vertical: bool) {
        self.buttons.borrow_mut().clear();
        let mut spots = self.items.borrow_mut();
        spots.bounds.clear();
        spots.options = Some(self.settings.into());
        if spots.saved != self.settings.bar_items {
            spots.saved.clone_from(&self.settings.bar_items);
        }
        spots.entries.clear();
        spots.entries.extend(self.trail.iter().map(BarItem::from));
        let order = [&self.plan.center, &self.plan.left, &self.plan.right];
        spots.live_order.clear();
        spots.live_order.extend(order.into_iter().flatten().copied());
        let keys = |target: &mut Vec<SharedString>, indices: &[usize]| {
            target.clear();
            target.extend(indices.iter().map(|&i| self.trail[i].key.clone()));
        };
        let frame = &mut spots.frame;
        keys(&mut frame.left, left);
        keys(&mut frame.center, center);
        keys(&mut frame.right, &self.plan.right);
        keys(&mut frame.more, &self.plan.more);
        frame.chip_on_left = !vertical && self.plan.chip_on_left;
        frame.vertical = vertical;
        frame.width = if vertical {
            app_shell_core::place::SIDE_COLUMN_WIDTH * self.settings.collapsed_scale
        } else {
            self.plan.width
        };
        frame.notch = self.notch;
        frame.notch_space = self.notch_space();
    }
}
