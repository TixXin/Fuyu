use std::collections::HashMap;

use app_shell_core::{
    bar::{items::{arrange, is_hidden}, room::WidthMode},
    settings::BAR_FIXED_RANGE,
};
use gpui::{App, SharedString};

use super::Island;
use crate::{
    SizeChange, TrailEntry, TrailTarget,
    island::{notices::{PauseFrame, QUIET}, trail::{Bindings, TrailRoute}},
};

pub(super) struct Items<'a> {
    entries: HashMap<&'a str, &'a TrailEntry>,
    saved: HashMap<&'a str, bool>,
}

impl<'a> Items<'a> {
    pub(super) fn new(island: &'a Island) -> Option<Self> {
        let mut entries = HashMap::with_capacity(island.trail.len());
        for entry in &island.trail {
            if entry.key.trim().is_empty() || entries.insert(entry.key.as_ref(), entry).is_some() {
                return None;
            }
        }
        let mut saved = HashMap::with_capacity(island.settings.bar_items.len());
        for item in &island.settings.bar_items {
            if item.id.trim().is_empty() || saved.insert(item.id.as_str(), item.hidden).is_some() {
                return None;
            }
        }
        Some(Self { entries, saved })
    }

    pub(super) fn visibility(&self, island: &Island, id: String, shown: bool) -> Option<Choice> {
        let entry = self.entries.get(id.as_str())?;
        let source = if id == QUIET && entry.plugin == "fuyu" && entry.page.is_none() {
            Source::Bell(island.pause_frame()?)
        } else {
            if entry.plugin.trim().is_empty() {
                return None;
            }
            match island.trail_route(&id) {
                TrailRoute::Bound(target) => Source::Bound(target),
                TrailRoute::Legacy => Source::Legacy(entry.plugin.clone(), island.trail_bindings.clone()?),
                TrailRoute::Rejected => return None,
            }
        };
        let saved = self.saved.contains_key(id.as_str());
        Some(Choice::Visibility { id, source, saved, hidden: shown })
    }
}

pub(super) enum Source {
    Bound(TrailTarget),
    Legacy(SharedString, Bindings),
    Bell(PauseFrame),
}

impl Source {
    fn matches(&self, island: &Island, entry: &TrailEntry) -> bool {
        match self {
            Self::Bound(held) => island.trail_target(&entry.key).as_ref() == Some(held),
            Self::Legacy(plugin, bindings) => {
                entry.plugin == *plugin
                    && island.trail_bindings.as_ref().is_some_and(|now| bindings.same_data(now))
            }
            Self::Bell(held) => {
                entry.plugin == "fuyu" && entry.page.is_none() && island.pause_frame().as_ref() == Some(held)
            }
        }
    }
}

pub(super) enum Choice {
    Visibility { id: String, source: Source, saved: bool, hidden: bool },
    Fix { width: f64, previous: f64, extra: f64 },
    FitFromFixed(f64),
    FitFromStrip(f64),
    Arrange,
    Settings,
}

impl Choice {
    pub(super) fn width(island: &Island) -> Self {
        let settings = &island.settings;
        match settings.bar_mode {
            WidthMode::Auto => Self::Fix {
                width: (island.plan.width / settings.collapsed_scale).round().clamp(BAR_FIXED_RANGE.0, BAR_FIXED_RANGE.1),
                previous: settings.bar_fixed_width,
                extra: settings.bar_width_extra,
            },
            WidthMode::Fixed => Self::FitFromFixed(settings.bar_fixed_width),
            WidthMode::Strip => Self::FitFromStrip(settings.bar_strip_percent),
        }
    }

    pub(super) fn legacy(island: &Island, act: &str, cx: &App) -> Option<Self> {
        let owner = island.window.get()?;
        if !island.accepts_bar_menu(owner) || !cx.windows().contains(&owner) {
            return None;
        }
        match act {
            "fit" => Some(Self::width(island)),
            "arrange" => Some(Self::Arrange),
            "settings" => Some(Self::Settings),
            _ => {
                let id = act.strip_prefix("show|")?;
                let items = Items::new(island)?;
                let saved = &island.settings.bar_items;
                let shown = !is_hidden(saved, &island.bar_offers_for(saved), id);
                items.visibility(island, id.to_owned(), shown)
            }
        }
    }

    pub(super) fn current(&self, island: &Island, items: Option<&Items<'_>>) -> bool {
        let settings = &island.settings;
        match self {
            Self::Visibility { id, source, saved, hidden } => {
                let Some(items) = items else { return false };
                let before = items.saved.get(id.as_str());
                (!saved || before.is_some())
                    && before != Some(hidden)
                    && items.entries.get(id.as_str()).is_some_and(|entry| source.matches(island, entry))
            }
            Self::Fix { width, previous, extra } => {
                island.bar_resizable() && settings.bar_mode == WidthMode::Auto && width.is_finite()
                    && settings.bar_fixed_width == *previous && settings.bar_width_extra == *extra
            }
            Self::FitFromFixed(width) => {
                island.bar_resizable() && settings.bar_mode == WidthMode::Fixed && settings.bar_fixed_width == *width
            }
            Self::FitFromStrip(percent) => {
                island.bar_resizable() && settings.bar_mode == WidthMode::Strip && settings.bar_strip_percent == *percent
            }
            Self::Arrange | Self::Settings => true,
        }
    }

    pub(super) fn apply(self, island: &mut Island, legacy: bool, cx: &mut App) -> bool {
        if !self.current(island, Items::new(island).as_ref()) {
            return false;
        }
        let change = match self {
            Self::Visibility { id, hidden, .. } => {
                let offered = island.bar_offers_for(&island.settings.bar_items);
                let mut proposed = arrange(&offered, &island.settings.bar_items);
                let Some(item) = proposed.iter_mut().find(|item| item.id == id) else { return false };
                if item.hidden == hidden {
                    return false;
                }
                item.hidden = hidden;
                let original = std::mem::replace(&mut island.settings.bar_items, proposed.clone());
                if legacy {
                    SizeChange::BarItems(proposed)
                } else {
                    SizeChange::BarVisibility { id, original, offered, proposed }
                }
            }
            Self::Fix { width, .. } => {
                island.settings.bar_mode = WidthMode::Fixed;
                island.settings.bar_fixed_width = width;
                SizeChange::Bar(width)
            }
            Self::FitFromFixed(_) | Self::FitFromStrip(_) => {
                island.settings.bar_mode = WidthMode::Auto;
                SizeChange::BarFits
            }
            Self::Arrange => {
                island.ask_fresh_settings(cx);
                return true;
            }
            Self::Settings => {
                island.ask_settings(cx);
                return true;
            }
        };
        island.host.resized(change, cx);
        true
    }
}
