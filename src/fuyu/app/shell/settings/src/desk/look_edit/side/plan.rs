use app_shell_core::settings::{APART, LookSettings, Side};
use serde_json::{Value, json};

use super::{
    FadePreset, Fields, LookError, LookSnapshot, Scope, SideAction, SidePlan,
    raw::{CLOSED, PEEK},
};
use crate::look;
use LookError::{Conflict, InvalidData, InvalidInput, InvalidKey};

fn name(key: &str) -> Result<&'static str, LookError> {
    let name = key.strip_prefix(look::PREFIX).ok_or(InvalidKey)?;
    APART.into_iter().find(|part| *part == name).ok_or(InvalidKey)
}

impl SideAction<'_> {
    fn scope(&self, side: Side) -> Result<Scope, LookError> {
        let table = match side {
            Side::Peek => PEEK,
            Side::Closed => CLOSED,
            Side::Open => return Err(InvalidKey),
        };
        let mut guards = Vec::new();
        let keys = match self {
            Self::Colors(_) => vec!["shade", "accent_from_system", "accent", "base", "ink"],
            Self::Material(_) => vec!["material", "opacity"],
            Self::Fade(FadePreset::Off) => vec!["fade"],
            Self::Fade(_) => vec!["fade", "fade_start", "fade_end", "fade_floor", "fade_curve"],
            Self::Set(key, _) | Self::Follow(key) => {
                let field = name(key)?;
                if let Some((parent, _)) = LookSnapshot::prerequisite(key) {
                    guards.push(name(parent)?);
                }
                match field {
                    "base" => guards.push("shade"),
                    "ink" | "fade_color" => guards.extend(["base", "shade"]),
                    "material" => guards.push("opacity"),
                    "opacity" => guards.push("material"),
                    _ => {}
                }
                vec![field]
            }
        };
        Ok(Scope { table, keys, guards })
    }

    fn apply(&self, settings: &mut LookSettings) -> Result<(), LookError> {
        match self {
            Self::Colors(preset) => settings.wear(preset),
            Self::Material(material) => settings.put_on(*material),
            Self::Fade(preset) => settings.fade_like(*preset),
            Self::Set(key, value) => {
                if look::validate(settings, key, value)? {
                    return Ok(());
                }
                if !look::store(settings, key, value) {
                    return Err(InvalidInput);
                }
            }
            Self::Follow(_) => {}
        }
        if settings.clone().cleaned() != *settings {
            return Err(InvalidInput);
        }
        Ok(())
    }
}

impl SidePlan {
    pub(in crate::desk::look_edit) fn prepare(
        raw: &Fields,
        side: Side,
        action: SideAction<'_>,
    ) -> Result<Self, LookError> {
        let scope = action.scope(side)?;
        let (before, open, mut own) = scope.inspect(raw)?;
        let current = json!(own);
        if let SideAction::Set(key, _) = &action
            && let Some((parent, required)) = LookSnapshot::prerequisite(key)
            && current.get(name(parent)?).and_then(Value::as_bool) != Some(required)
        {
            return Err(Conflict);
        }
        action.apply(&mut own)?;
        let (open, next) = (json!(open), json!(own));
        let mut target = scope.selected(&before);
        let follow = matches!(action, SideAction::Follow(_));
        for &key in &scope.keys {
            let value = next.get(key).ok_or(InvalidData)?;
            if !follow && current.get(key) == Some(value) {
                continue;
            }
            if follow || open.get(key) == Some(value) {
                target.remove(key);
            } else {
                target.insert(key.to_owned(), value.clone());
            }
        }
        let mut bar = before.bar;
        let inherits_fade = current.get("fade") != next.get("fade") && !target.contains_key("fade");
        if scope.keys.contains(&"fade") && bar == Some(false) && (follow || own.fade || inherits_fade) {
            bar = None;
        }
        Ok(Self { scope, before, target, bar })
    }
}
