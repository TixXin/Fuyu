use app_kernel::Preferences;
use app_shell_core::{
    bar::room::WidthMode,
    settings::{BAR_EXTRA_RANGE, BAR_FIXED_RANGE, BAR_STRIP_RANGE, IslandSettings},
};
use futures::channel::mpsc::UnboundedSender;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{app::Event, tastes::ISLAND};

#[cfg(test)]
mod tests;

#[derive(Deserialize)]
#[serde(default)]
pub(super) struct Width {
    #[serde(rename = "bar_mode")]
    pub(super) mode: WidthMode,
    #[serde(rename = "bar_fixed_width")]
    pub(super) fixed: f64,
    #[serde(rename = "bar_width_extra")]
    pub(super) extra: f64,
    #[serde(rename = "bar_strip_percent")]
    pub(super) percent: f64,
}

impl Default for Width {
    fn default() -> Self {
        let settings = IslandSettings::default();
        Self {
            mode: settings.bar_mode,
            fixed: settings.bar_fixed_width,
            extra: settings.bar_width_extra,
            percent: settings.bar_strip_percent,
        }
    }
}

fn valid(value: f64, (min, max): (f64, f64)) -> bool {
    value.is_finite() && (min..=max).contains(&value)
}

impl Width {
    fn valid(&self) -> bool {
        valid(self.fixed, BAR_FIXED_RANGE)
            && valid(self.extra, BAR_EXTRA_RANGE)
            && valid(self.percent, BAR_STRIP_RANGE)
    }

    fn read(all: &Map<String, Value>) -> Option<Self> {
        let Some(raw) = all.get(ISLAND) else { return Some(Self::default()) };
        if !raw.is_object() || raw.get("bar_mode").is_some_and(|mode| !mode.is_string()) {
            return None;
        }
        Self::deserialize(raw).ok().filter(Self::valid)
    }

    fn matches(&self, original: &Self, target: Option<f64>) -> bool {
        let uses_fixed = original.mode == WidthMode::Fixed || target.is_some();
        self.mode == original.mode
            && (!uses_fixed || self.fixed == original.fixed)
            && (original.mode != WidthMode::Auto || self.extra == original.extra)
            && (original.mode != WidthMode::Strip || self.percent == original.percent)
    }
}

enum Outcome {
    Saved,
    Unchanged,
    Conflict,
    Invalid,
}

pub(super) fn save(
    kept: &Preferences,
    events: &UnboundedSender<Event>,
    original: Option<Width>,
    target: Option<f64>,
) -> Result<(), String> {
    let result = kept.edit(|all| {
        if original.as_ref().is_some_and(|before| !before.valid())
            || target.is_some_and(|width| !valid(width, BAR_FIXED_RANGE))
        {
            return Ok(Outcome::Invalid);
        }
        let Some(now) = Width::read(all) else { return Ok(Outcome::Invalid) };
        let mode = if target.is_some() { WidthMode::Fixed } else { WidthMode::Auto };
        if now.mode == mode && target.is_none_or(|width| width == now.fixed) {
            return Ok(Outcome::Unchanged);
        }
        if original.as_ref().is_some_and(|before| !now.matches(before, target)) {
            return Ok(Outcome::Conflict);
        }
        let island = all.entry(ISLAND).or_insert_with(|| json!({}));
        island["bar_mode"] = json!(mode);
        if let Some(width) = target {
            island["bar_fixed_width"] = json!(width);
        }
        Ok(Outcome::Saved)
    });
    if !matches!(result, Ok(Outcome::Saved)) {
        drop(events.unbounded_send(Event::Tastes));
    }
    match result? {
        Outcome::Saved | Outcome::Unchanged => Ok(()),
        Outcome::Conflict => Err("bar width changed before the choice was saved".into()),
        Outcome::Invalid => Err("invalid bar width settings or request".into()),
    }
}
