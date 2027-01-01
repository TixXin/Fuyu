use std::{
    collections::HashMap,
    sync::{Arc, OnceLock},
};

use app_kit::{
    Lang,
    form::{Field, Section, Value as FormValue},
};
use app_shell_core::settings::{APART, LookSettings, Side};
use gpui::SharedString;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    Fields, LookError,
    LookError::{InvalidData, InvalidInput, InvalidKey},
};
use crate::{Word, desk::side_edit, look};

const FONT: &str = "font";
const FACE: &str = "face";

struct Row {
    name: &'static str,
    differs: fn(&LookSettings, &LookSettings) -> bool,
}

const ROWS: &[Row] = &[
    Row { name: "shade", differs: |a, b| a.shade != b.shade },
    Row { name: "accent_from_system", differs: |a, b| a.accent_from_system != b.accent_from_system },
    Row { name: "accent", differs: |a, b| a.accent != b.accent },
    Row { name: "base", differs: |a, b| a.base != b.base },
    Row { name: "ink", differs: |a, b| a.ink != b.ink },
    Row { name: FONT, differs: |a, b| a.font != b.font || a.face != b.face },
    Row { name: "font_scale", differs: |a, b| a.font_scale != b.font_scale },
    Row { name: "material", differs: |a, b| a.material() != b.material() },
    Row { name: "when_closed", differs: |a, b| a.when_closed != b.when_closed },
    Row { name: "when_peek", differs: |a, b| a.when_peek != b.when_peek },
    Row { name: "opacity", differs: |a, b| a.opacity != b.opacity },
    Row { name: "fade", differs: |a, b| a.fade != b.fade },
    Row { name: "fade_start", differs: |a, b| a.fade_start != b.fade_start },
    Row { name: "fade_end", differs: |a, b| a.fade_end != b.fade_end },
    Row { name: "fade_floor", differs: |a, b| a.fade_floor != b.fade_floor },
    Row { name: "fade_curve", differs: |a, b| a.fade_curve != b.fade_curve },
    Row { name: "fade_toward", differs: |a, b| a.fade_toward != b.fade_toward },
    Row { name: "fade_color", differs: |a, b| a.fade_color != b.fade_color },
    Row { name: "fade_bar", differs: |a, b| a.fade_bar != b.fade_bar },
    Row { name: "island_opacity", differs: |a, b| a.island_opacity != b.island_opacity },
    Row { name: "idle_dim", differs: |a, b| a.idle_dim != b.idle_dim },
    Row { name: "idle_dim_seconds", differs: |a, b| a.idle_dim_seconds != b.idle_dim_seconds },
    Row { name: "idle_dim_opacity", differs: |a, b| a.idle_dim_opacity != b.idle_dim_opacity },
];

pub(super) fn names(name: &str) -> impl Iterator<Item = &str> {
    std::iter::once(name).chain((name == FONT).then_some(FACE))
}

pub(super) fn selected(fields: &Fields, name: &str) -> Fields {
    names(name)
        .filter_map(|part| fields.get(part).map(|value| (part.to_owned(), value.clone())))
        .collect()
}

pub(super) fn decode(raw: &Value) -> Result<LookSettings, LookError> {
    if ["shade", "material", "fade_curve", "fade_toward", FACE].iter().any(|name| raw.get(*name).is_some_and(|v| !v.is_string())) {
        return Err(InvalidData);
    }
    let settings = LookSettings::deserialize(raw).map_err(|_| InvalidData)?;
    let bad_font = |font: &str| font.starts_with("face:") || font.contains(char::is_control);
    if settings.font.as_deref().is_some_and(bad_font) || settings.clone().cleaned() != settings {
        return Err(InvalidData);
    }
    Ok(settings)
}

fn fields(settings: &LookSettings) -> impl Iterator<Item = Field> {
    look::sections(settings, &[], Lang::Zh)
        .into_iter()
        .flat_map(|section| section.fields)
}

type FormValues = HashMap<SharedString, FormValue>;

#[derive(Clone, Copy)]
pub(super) enum Condition {
    ManualAccent,
    IdleDim,
    Fade,
}

impl Condition {
    fn for_key(key: &str) -> Option<Self> {
        match key {
            "look/accent" => Some(Self::ManualAccent),
            "look/idle_dim_seconds" | "look/idle_dim_opacity" => Some(Self::IdleDim),
            _ if key.starts_with("look/fade_") => Some(Self::Fade),
            _ => None,
        }
    }

    fn prerequisite(self) -> (&'static str, bool) {
        match self {
            Self::ManualAccent => ("look/accent_from_system", false),
            Self::IdleDim => ("look/idle_dim", true),
            Self::Fade => ("look/fade", true),
        }
    }

    pub(super) fn allows(self, raw: &Fields) -> Result<bool, LookError> {
        let (parent, required) = self.prerequisite();
        let name = parent.strip_prefix(look::PREFIX).ok_or(InvalidKey)?;
        let actual = match raw.get(name) {
            None => match self {
                Self::ManualAccent => LookSettings::default().accent_from_system,
                Self::IdleDim => LookSettings::default().idle_dim,
                Self::Fade => LookSettings::default().fade,
            },
            Some(Value::Bool(value)) => *value,
            Some(_) => return Err(InvalidData),
        };
        Ok(actual == required)
    }
}

#[derive(Clone)]
pub struct LookSnapshot {
    raw: Fields,
    original: bool,
    settings: LookSettings,
    invalid: Vec<String>,
    values: Arc<OnceLock<FormValues>>,
    require_enabled: bool,
}

impl LookSnapshot {
    pub(super) fn new(mut raw: Fields) -> Result<Self, LookError> {
        let mut shown = json!(LookSettings::default());
        raw.retain(|name, _| shown.get(name).is_some());
        let mut invalid = Vec::new();
        for (name, value) in &raw {
            if decode(&json!({(name): value})).is_ok() {
                shown[name] = value.clone();
            } else {
                invalid.push(name.clone());
            }
        }
        let settings = LookSettings::deserialize(&shown).map_err(|_| InvalidData)?;
        Ok(Self { raw, original: true, settings, invalid, values: Arc::default(), require_enabled: false })
    }

    pub(super) fn original(&self) -> Result<&Fields, LookError> {
        self.original.then_some(&self.raw).ok_or(LookError::Unavailable)
    }

    pub fn plan_side(&self, side: Side, action: side_edit::SideAction<'_>) -> Result<side_edit::SidePlan, LookError> {
        side_edit::SidePlan::prepare(self.original()?, side, action)
    }

    #[must_use]
    pub fn requiring_enabled(&self) -> Self {
        Self { require_enabled: true, ..self.clone() }
    }

    pub fn prerequisite(key: &str) -> Option<(&'static str, bool)> {
        Condition::for_key(key).map(Condition::prerequisite)
    }

    pub(super) fn condition(&self, key: &str) -> Option<Condition> {
        if self.require_enabled { Condition::for_key(key) } else { None }
    }

    pub(super) fn enabled_by(&self, condition: Condition) -> Result<bool, LookError> {
        condition.allows(&self.raw)
    }

    pub fn on(&self, side: Side) -> Self {
        let settings = self.settings.on(side);
        let mut raw = self.raw.clone();
        if let (Ok(Value::Object(mine)), Ok(Value::Object(usual))) = (serde_json::to_value(&settings), serde_json::to_value(&self.settings)) {
            raw.extend(APART.iter().filter(|name| mine.get(**name) != usual.get(**name)).filter_map(|name| Some(((*name).to_owned(), mine.get(*name)?.clone()))));
        }
        Self { raw, original: false, settings, values: Arc::default(), ..self.clone() }
    }

    pub(crate) fn preview(&mut self, before: &LookSettings, after: &LookSettings) {
        if super::apply_change(&mut self.raw, before, after, None).is_ok()
            && let Ok(next) = Self::new(self.raw.clone())
        {
            *self = next;
        }
        self.original = false;
    }

    #[cfg(test)]
    pub(crate) fn preview_clear(&mut self, keys: &[String]) {
        if keys.is_empty() {
            return;
        }
        for key in keys {
            if let Some(name) = key.strip_prefix(look::PREFIX) {
                self.raw.remove(name);
            }
        }
        if let Ok(next) = Self::new(self.raw.clone()) {
            *self = next;
        }
        self.original = false;
    }

    pub fn settings(&self) -> &LookSettings {
        &self.settings
    }

    pub(super) fn valid(&self, name: &str) -> bool {
        !names(name).any(|part| self.invalid.iter().any(|bad| bad == part))
    }

    fn row(&self, key: &str) -> Result<&'static Row, LookError> {
        let name = key.strip_prefix(look::PREFIX).ok_or(InvalidKey)?;
        let row = ROWS.iter().find(|row| row.name == name).ok_or(InvalidKey)?;
        if !self.valid(name) {
            return Err(InvalidData);
        }
        Ok(row)
    }

    pub(super) fn matches_raw(&self, name: &str, expected: &Fields) -> bool {
        names(name).all(|part| self.raw.get(part) == expected.get(part))
    }

    pub fn changed(&self, key: &str) -> Result<bool, LookError> {
        let row = self.row(key)?;
        Ok((row.differs)(&self.settings, &LookSettings::default()))
    }

    pub fn is_explicit(&self, key: &str) -> Result<bool, LookError> {
        let row = self.row(key)?;
        Ok(names(row.name).any(|part| self.raw.contains_key(part)))
    }

    pub fn same_raw(&self, key: &str, other: &Self) -> Result<bool, LookError> {
        let row = self.row(key)?;
        if !other.valid(row.name) {
            return Err(InvalidData);
        }
        Ok(self.matches_raw(row.name, &other.raw))
    }

    pub fn value(&self, key: &str) -> Result<FormValue, LookError> {
        self.row(key)?;
        let values = self.values.get_or_init(|| {
            fields(&self.settings)
                .filter_map(|field| Some((field.key, field.control.value()?)))
                .collect()
        });
        values.get(key).cloned().ok_or(InvalidKey)
    }

    pub fn sections(&self, fonts: &[String], lang: Lang) -> Vec<Section> {
        let mut sections = look::sections(&self.settings, fonts, lang);
        for field in sections.iter_mut().flat_map(|section| &mut section.fields) {
            if let Some(name) = field.key.strip_prefix(look::PREFIX)
                && !self.valid(name)
            {
                field.blocked = Word::ReadFailed.shared(lang);
            }
        }
        sections
    }
}

pub(super) enum Proposal {
    Reset,
    Edit { settings: Box<LookSettings>, same_form_value: bool },
}

impl Proposal {
    pub(super) fn stored(&self, name: &str) -> Fields {
        let settings = match self {
            Self::Reset => return Fields::new(),
            Self::Edit { settings, .. } => settings,
        };
        let part = if name == FONT && settings.font.is_none() { FACE } else { name };
        let mut values = Fields::new();
        values.insert(part.to_owned(), json!(settings)[part].take());
        values
    }
}

pub(super) fn proposal(
    original: &LookSnapshot,
    key: &str,
    value: Option<&FormValue>,
) -> Result<Proposal, LookError> {
    let Some(value) = value else {
        fields(original.settings()).find(|field| field.key == key).ok_or(InvalidKey)?;
        return Ok(Proposal::Reset);
    };
    let same_form_value = look::validate(original.settings(), key, value)?;
    let mut settings = LookSettings::default();
    if !look::store(&mut settings, key, value) {
        return Err(InvalidInput);
    }
    Ok(Proposal::Edit { settings: Box::new(settings), same_form_value })
}
