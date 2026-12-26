use app_kit::{
    Lang,
    form::{Control, Field, Section, Value as FormValue},
};
use app_shell_core::settings::LookSettings;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    Fields, LookError,
    LookError::{InvalidColor, InvalidData, InvalidInput, InvalidKey, NonFinite, OutOfRange},
};
use crate::{Word, look};

const FONT: &str = "font";
const FACE: &str = "face";

pub(super) fn names(name: &str) -> impl Iterator<Item = &str> {
    std::iter::once(name).chain((name == FONT).then_some(FACE))
}

pub(super) fn selected(fields: &Fields, name: &str) -> Fields {
    names(name)
        .filter_map(|part| fields.get(part).map(|value| (part.to_owned(), value.clone())))
        .collect()
}

pub(super) fn decode(raw: &Value) -> Result<LookSettings, LookError> {
    if ["shade", FACE].iter().any(|name| raw.get(*name).is_some_and(|v| !v.is_string())) {
        return Err(InvalidData);
    }
    let settings = LookSettings::deserialize(raw).map_err(|_| InvalidData)?;
    let bad_font = |font: &str| font.starts_with("face:") || font.contains(char::is_control);
    if settings.font.as_deref().is_some_and(bad_font) || settings.clone().cleaned() != settings {
        return Err(InvalidData);
    }
    Ok(settings)
}

fn field(settings: &LookSettings, key: &str) -> Result<Field, LookError> {
    look::sections(settings, &[], Lang::Zh)
        .into_iter()
        .flat_map(|section| section.fields)
        .find(|field| field.key == key)
        .ok_or(InvalidKey)
}

#[derive(Clone)]
pub struct LookSnapshot {
    pub(super) raw: Fields,
    settings: LookSettings,
    invalid: Vec<String>,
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
        Ok(Self { raw, settings, invalid })
    }

    pub fn settings(&self) -> &LookSettings {
        &self.settings
    }

    pub(super) fn valid(&self, name: &str) -> bool {
        !names(name).any(|part| self.invalid.iter().any(|bad| bad == part))
    }

    pub fn value(&self, key: &str) -> Result<FormValue, LookError> {
        let field = field(&self.settings, key)?;
        if !self.valid(key.strip_prefix(look::PREFIX).ok_or(InvalidKey)?) {
            return Err(InvalidData);
        }
        field.control.value().ok_or(InvalidKey)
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

pub(super) struct Proposal {
    pub(super) settings: LookSettings,
    pub(super) same_form_value: bool,
}

pub(super) fn proposal(
    original: &LookSnapshot,
    key: &str,
    value: Option<&FormValue>,
) -> Result<Proposal, LookError> {
    let field = field(original.settings(), key)?;
    let mut settings = LookSettings::default();
    let Some(value) = value else {
        return Ok(Proposal { settings, same_form_value: false });
    };
    match (&field.control, value) {
        (Control::Color { .. }, FormValue::Text(text)) if !text.is_empty() => {
            let digits = text.strip_prefix('#').ok_or(InvalidColor)?;
            if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err(InvalidColor);
            }
        }
        (Control::Select { .. }, FormValue::Text(name))
            if name.trim() != name.as_ref() || name.contains(char::is_control) =>
        {
            return Err(InvalidInput);
        }
        (Control::Slider { limits, .. } | Control::Number { limits, .. }, FormValue::Number(n)) => {
            if !n.is_finite() {
                return Err(NonFinite);
            }
            if !(limits.min..=limits.max).contains(n) {
                return Err(OutOfRange);
            }
        }
        _ => {}
    }
    if !look::store(&mut settings, key, value) {
        return Err(InvalidInput);
    }
    Ok(Proposal { settings, same_form_value: field.control.value().as_ref() == Some(value) })
}
