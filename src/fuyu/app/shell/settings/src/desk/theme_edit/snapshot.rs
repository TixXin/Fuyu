use app_shell_core::settings::{Face, IslandSettings, LookSettings, MAX_CORNER_RADIUS, Preset, Shade};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Fields, ISLAND, LOOK, ThemeError, ThemeRequest};
use ThemeError::{InvalidData, InvalidPreset};

const LOOK_KEYS: [&str; 7] = ["shade", "accent_from_system", "accent", "base", "ink", "face", "font"];
const RADIUS: &str = "corner_radius";

#[derive(Clone, Debug, PartialEq)]
pub struct ThemeSnapshot {
    raw: Fields,
    shade: Shade,
    accent_from_system: bool,
    accent: Option<u32>,
    base: Option<u32>,
    ink: Option<u32>,
    face: Face,
    font: Option<String>,
    radius: f64,
}

fn section<'a>(parts: &'a Fields, part: &str) -> Result<Option<&'a Fields>, ThemeError> {
    parts.get(part).map(|value| value.as_object().ok_or(InvalidData)).transpose()
}

fn valid_radius(radius: f64) -> bool {
    (0.0..=MAX_CORNER_RADIUS).contains(&radius)
}

impl ThemeSnapshot {
    pub(super) fn read(parts: &Fields) -> Result<Self, ThemeError> {
        let look = section(parts, LOOK)?;
        let corner = section(parts, ISLAND)?.and_then(|island| island.get(RADIUS));
        let radius = match corner {
            Some(value) => value.as_f64().filter(|r| valid_radius(*r)).ok_or(InvalidData)?,
            None => IslandSettings::default().corner_radius,
        };
        let mut raw = Fields::new();
        for key in LOOK_KEYS {
            if let Some(value) = look.and_then(|look| look.get(key)) {
                raw.insert(key.to_owned(), value.clone());
            }
        }
        let shown = LookSettings::deserialize(&Value::Object(raw.clone())).map_err(|_| InvalidData)?;
        if ["shade", "face"].iter().any(|key| raw.get(*key).is_some_and(|v| !v.is_string()))
            || shown.font.as_deref().is_some_and(|font| font.starts_with("face:") || font.contains(char::is_control))
            || shown.clone().cleaned() != shown
        {
            return Err(InvalidData);
        }
        if let Some(value) = corner {
            raw.insert(RADIUS.to_owned(), value.clone());
        }
        Ok(Self {
            raw,
            shade: shown.shade,
            accent_from_system: shown.accent_from_system,
            accent: shown.accent,
            base: shown.base,
            ink: shown.ink,
            face: shown.face,
            font: shown.font,
            radius,
        })
    }

    fn show_look(&self, look: &mut LookSettings) {
        look.shade = self.shade;
        look.accent_from_system = self.accent_from_system;
        look.accent = self.accent;
        look.base = self.base;
        look.ink = self.ink;
        look.face = self.face;
        look.font.clone_from(&self.font);
    }

    pub fn show(&self, look: &mut LookSettings, island: &mut IslandSettings) {
        self.show_look(look);
        island.corner_radius = self.radius;
    }

    pub fn wears(&self, preset: &Preset) -> bool {
        let mut look = LookSettings::default();
        self.show_look(&mut look);
        self.radius == preset.radius && look.wears(preset)
    }

    pub fn request(&self, preset: &Preset) -> ThemeRequest {
        ThemeRequest { original: self.clone(), preset: *preset }
    }

    pub(super) fn changes(&self, preset: &Preset) -> Result<Vec<Change>, ThemeError> {
        let mut look = LookSettings::default();
        self.show_look(&mut look);
        let before = json!(look);
        look.wear(preset);
        if !valid_radius(preset.radius) || look.clone().cleaned() != look {
            return Err(InvalidPreset);
        }
        let proposed = json!(look);
        let mut changes = Vec::new();
        for key in LOOK_KEYS {
            let value = proposed.get(key).ok_or(InvalidPreset)?;
            if before.get(key) != Some(value) {
                changes.push(Change {
                    part: LOOK,
                    key,
                    before: self.raw.get(key).cloned(),
                    after: value.clone(),
                });
            }
        }
        if self.radius != preset.radius {
            changes.push(Change {
                part: ISLAND,
                key: RADIUS,
                before: self.raw.get(RADIUS).cloned(),
                after: json!(preset.radius),
            });
        }
        Ok(changes)
    }

    pub(super) fn matches(&self, changes: &[Change], state: State) -> bool {
        changes.iter().all(|change| self.raw.get(change.key) == change.value(state))
    }

    pub(super) fn applied(&self, original: Self, changes: &[Change]) -> bool {
        let mut expected = original.raw;
        for change in changes {
            expected.insert(change.key.to_owned(), change.after.clone());
        }
        self.raw == expected
    }
}

#[derive(Clone, Copy)]
pub(super) enum State {
    Before,
    After,
}

pub(super) struct Change {
    pub(super) part: &'static str,
    pub(super) key: &'static str,
    before: Option<Value>,
    after: Value,
}

impl Change {
    pub(super) fn value(&self, state: State) -> Option<&Value> {
        match state {
            State::Before => self.before.as_ref(),
            State::After => Some(&self.after),
        }
    }
}
