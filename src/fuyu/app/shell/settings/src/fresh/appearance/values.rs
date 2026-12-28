use app_shell_core::settings::{Face, Shade};

use super::{ACCENT, Edit, FOLLOW, FONT, IDLE, LookSettings, LookSnapshot, SECONDS, TARGET, look};

#[derive(Clone, PartialEq)]
pub(super) enum Data {
    Ratio(f64),
    Seconds(f64),
    Font(Option<String>, Face),
    Shade(Shade),
    Color(Option<u32>),
    Switch(bool),
    Picked((&'static str, &'static str)),
}

impl Data {
    fn read(key: &str, settings: &LookSettings) -> Option<Self> {
        Some(match key {
            "look/font_scale" => Self::Ratio(settings.font_scale),
            "look/opacity" => Self::Ratio(settings.opacity),
            "look/fade_start" => Self::Ratio(settings.fade_start),
            "look/fade_end" => Self::Ratio(settings.fade_end),
            "look/fade_floor" => Self::Ratio(settings.fade_floor),
            "look/fade_curve" => Self::Picked(look::curve_said(settings.fade_curve)),
            "look/fade_toward" => Self::Picked(look::toward_said(settings.fade_toward)),
            "look/fade_color" => Self::Color(settings.fade_color),
            "look/fade_bar" => Self::Switch(settings.fade_bar),
            "look/island_opacity" => Self::Ratio(settings.island_opacity),
            TARGET => Self::Ratio(settings.idle_dim_opacity),
            SECONDS => Self::Seconds(settings.idle_dim_seconds),
            FONT => Self::Font(settings.font.clone(), settings.face),
            "look/shade" => Self::Shade(settings.shade),
            ACCENT => Self::Color(settings.accent),
            "look/base" => Self::Color(settings.base),
            "look/ink" => Self::Color(settings.ink),
            FOLLOW => Self::Switch(settings.accent_from_system),
            IDLE => Self::Switch(settings.idle_dim),
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Origin {
    Default,
    ExplicitDefault,
    Custom,
}

#[derive(Clone, PartialEq)]
pub(super) struct Reading {
    pub(super) data: Data,
    pub(super) origin: Origin,
}

impl Reading {
    pub(super) fn read(snapshot: &LookSnapshot, key: &str) -> Option<Self> {
        let origin = match (snapshot.changed(key).ok()?, snapshot.is_explicit(key).ok()?) {
            (_, false) => Origin::Default,
            (false, true) => Origin::ExplicitDefault,
            (true, true) => Origin::Custom,
        };
        Some(Self { data: Data::read(key, snapshot.settings())?, origin })
    }

    fn proposed(edit: &Edit) -> Option<Self> {
        let mut settings = LookSettings::default();
        let mut origin = Origin::Default;
        if let Some(value) = &edit.value {
            if !look::store(&mut settings, &edit.key, value) {
                return None;
            }
            origin = if settings == LookSettings::default() { Origin::ExplicitDefault } else { Origin::Custom };
        }
        Some(Self { data: Data::read(&edit.key, &settings)?, origin })
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Operation {
    #[default]
    Choose,
    Reset,
    Undo,
}

#[derive(Default)]
pub(super) struct Intent {
    pub(super) before: Option<Reading>,
    pub(super) target: Option<Reading>,
    pub(super) operation: Operation,
}

impl Intent {
    pub(super) fn edit(edit: &Edit) -> Self {
        Self {
            before: Reading::read(&edit.original, &edit.key),
            target: Reading::proposed(edit),
            operation: if edit.value.is_none() { Operation::Reset } else { Operation::Choose },
        }
    }

    pub(super) fn undo(self) -> Self {
        Self { before: self.target, target: self.before, operation: Operation::Undo }
    }

    pub(super) fn reached(&self, current: Option<&Reading>) -> bool {
        current.is_some() && self.target.as_ref() == current
    }
}
