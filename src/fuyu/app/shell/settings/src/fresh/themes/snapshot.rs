use app_shell_core::settings::{
    Face, FadePreset, IslandSettings, LookSettings, MAX_CORNER_RADIUS, Material, PRESETS, Preset,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Fields, ISLAND, LOOK, ThemeError, ThemeRequest};
use ThemeError::{InvalidData, InvalidPreset};

const RADIUS: &str = "corner_radius";
const FONT: &str = "font";
const COLORS: &[&str] = &["shade", "accent_from_system", "accent", "base", "ink", "face", RADIUS];
const MATERIAL: &[&str] = &["material", "opacity"];
const FADE: &[&str] = &["fade", "fade_start", "fade_end", "fade_floor", "fade_curve"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Dress {
    Colors(&'static Preset),
    Material(Material),
    Fade(FadePreset),
}

impl Dress {
    fn keys(self) -> &'static [&'static str] {
        match self {
            Self::Colors(_) => COLORS,
            Self::Material(_) => MATERIAL,
            Self::Fade(_) => FADE,
        }
    }

    pub(crate) fn style(self) -> Option<(Face, f64)> {
        let Self::Colors(preset) = self else { return None };
        Some(match preset.id {
            "obsidian" | "mica" => (Face::Usual, 24.0),
            "chalk" => (Face::Usual, 18.0),
            "frost" | "moss" => (Face::Usual, 26.0),
            "paper" => (Face::Serif, 20.0),
            "indigo" => (Face::Rounded, 30.0),
            "pixel" => (Face::Pixel, 16.0),
            "aurora" => (Face::Rounded, 32.0),
            "terminal" => (Face::Mono, 16.0),
            "vinyl" => (Face::Serif, 22.0),
            "sakura" => (Face::Rounded, 34.0),
            _ => return None,
        })
    }

    pub(crate) fn put_on(self, look: &mut LookSettings) {
        match self {
            Self::Colors(preset) => {
                look.wear(preset);
                if look.font.is_none() && let Some((face, _)) = self.style() {
                    look.face = face;
                }
            }
            Self::Material(material) => look.put_on(material),
            Self::Fade(preset) => look.fade_like(preset),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThemeSnapshot {
    raw: Fields,
    look: LookSettings,
    radius: f64,
}

fn section<'a>(parts: &'a Fields, part: &str) -> Result<Option<&'a Fields>, ThemeError> {
    parts.get(part).map(|value| value.as_object().ok_or(InvalidData)).transpose()
}

impl ThemeSnapshot {
    pub(super) fn read(parts: &Fields) -> Result<Self, ThemeError> {
        let look = section(parts, LOOK)?;
        let corner = section(parts, ISLAND)?.and_then(|island| island.get(RADIUS));
        let radius = match corner {
            Some(value) => value.as_f64().filter(|r| (0.0..=MAX_CORNER_RADIUS).contains(r)).ok_or(InvalidData)?,
            None => IslandSettings::default().corner_radius,
        };
        let mut raw = Fields::new();
        for &key in COLORS.iter().chain(MATERIAL).chain(FADE).chain(std::iter::once(&FONT)) {
            if key != RADIUS && let Some(value) = look.and_then(|fields| fields.get(key)) {
                raw.insert(key.to_owned(), value.clone());
            }
        }
        let look = LookSettings::deserialize(&Value::Object(raw.clone())).map_err(|_| InvalidData)?;
        if ["shade", "face", "fade_curve"].iter().any(|key| raw.get(*key).is_some_and(|v| !v.is_string()))
            || raw.get("material").is_some_and(|v| !v.is_null() && !v.is_string())
            || look.font.as_deref().is_some_and(|font| font.starts_with("face:") || font.contains(char::is_control))
            || look.clone().cleaned() != look
        {
            return Err(InvalidData);
        }
        if let Some(value) = corner {
            raw.insert(RADIUS.to_owned(), value.clone());
        }
        Ok(Self { raw, look, radius })
    }

    pub(crate) fn show(&self, look: &mut LookSettings, island: &mut IslandSettings) {
        let saved = &self.look;
        look.shade = saved.shade;
        look.accent_from_system = saved.accent_from_system;
        look.accent = saved.accent;
        look.base = saved.base;
        look.ink = saved.ink;
        look.face = saved.face;
        look.font.clone_from(&saved.font);
        look.material = saved.material;
        look.opacity = saved.opacity;
        look.fade = saved.fade;
        look.fade_start = saved.fade_start;
        look.fade_end = saved.fade_end;
        look.fade_floor = saved.fade_floor;
        look.fade_curve = saved.fade_curve;
        island.corner_radius = self.radius;
    }

    pub(crate) fn corner_raw(&self) -> Option<&Value> {
        self.raw.get(RADIUS)
    }

    pub(super) fn has_font(&self) -> bool {
        self.look.font.is_some()
    }

    pub(crate) fn active_preset_face(parts: &Fields) -> Option<Face> {
        let snapshot = Self::read(parts).ok()?;
        let preset = PRESETS.iter().find(|preset| snapshot.wears(Dress::Colors(preset)))?;
        Dress::Colors(preset).style().map(|(face, _)| face)
    }

    pub(crate) fn wears(&self, dress: Dress) -> bool {
        match dress {
            Dress::Colors(preset) => self.look.wears(preset)
                && dress.style().is_some_and(|(face, radius)| {
                    self.radius == radius && (self.look.font.is_some() || self.look.face == face)
                }),
            Dress::Material(material) => self.look.material() == material,
            Dress::Fade(preset) => self.look.fades_like(preset),
        }
    }

    pub(crate) fn request(&self, dress: Dress) -> ThemeRequest {
        ThemeRequest { original: self.clone(), dress }
    }

    pub(super) fn selected(&self, dress: Dress) -> Fields {
        dress.keys().iter().filter_map(|&key| Some((key.to_owned(), self.raw.get(key)?.clone()))).collect()
    }

    pub(super) fn matches(&self, dress: Dress, expected: &Fields) -> bool {
        dress.keys().iter().all(|&key| self.raw.get(key) == expected.get(key))
    }

    pub(super) fn proposed(&self, dress: Dress) -> Result<Fields, ThemeError> {
        let mut target = self.selected(dress);
        if self.wears(dress) {
            return Ok(target);
        }
        let mut look = self.look.clone();
        dress.put_on(&mut look);
        if look.clone().cleaned() != look {
            return Err(InvalidPreset);
        }
        let before = json!(self.look);
        let proposed = json!(look);
        let defaults = json!(LookSettings::default());
        let default_radius = IslandSettings::default().corner_radius;
        for &key in dress.keys() {
            if key == RADIUS {
                let (_, radius) = dress.style().ok_or(InvalidPreset)?;
                if radius != self.radius {
                    if radius == default_radius {
                        target.remove(key);
                    } else {
                        target.insert(key.to_owned(), json!(radius));
                    }
                }
            } else if before.get(key) != proposed.get(key) {
                let value = proposed.get(key).ok_or(InvalidPreset)?;
                if defaults.get(key) == Some(value) {
                    target.remove(key);
                } else {
                    target.insert(key.to_owned(), value.clone());
                }
            }
        }
        Ok(target)
    }
}

pub(super) fn replace(parts: &mut Fields, dress: Dress, before: &Fields, after: &Fields) -> Result<(), String> {
    for &key in dress.keys() {
        if before.get(key) == after.get(key) {
            continue;
        }
        let name = if key == RADIUS { ISLAND } else { LOOK };
        let part = parts.entry(name).or_insert_with(|| json!({}));
        let fields = part.as_object_mut().ok_or("invalid theme section")?;
        if let Some(value) = after.get(key) {
            fields.insert(key.to_owned(), value.clone());
        } else {
            fields.remove(key);
        }
    }
    Ok(())
}
