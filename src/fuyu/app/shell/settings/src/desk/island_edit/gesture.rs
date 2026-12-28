#[cfg(test)]
mod tests;

use app_shell_core::bar::gestures::{BarGestures, Gesture};

use super::{
    Conflict, Input, Invalid, IslandEdit, IslandError, IslandSettings, IslandSnapshot, Operation,
    Unavailable, Value, fields,
};

pub(crate) struct Snapshot<'a> {
    raw: Result<&'a Value, IslandError>,
    shown: &'a BarGestures,
}

impl<'a> From<&'a IslandSnapshot> for Snapshot<'a> {
    fn from(snapshot: &'a IslandSnapshot) -> Self {
        let raw = if snapshot.trouble.is_some() {
            Err(Unavailable)
        } else {
            snapshot.raw.as_ref().map_err(Clone::clone)
        };
        Self { raw, shown: &snapshot.shown.gestures }
    }
}

fn action<'a>(
    gestures: &'a BarGestures,
    key: &str,
) -> Result<(&'static str, &'a Gesture), IslandError> {
    match key {
        "island/gestures.double_click" => Ok(("double_click", &gestures.double_click)),
        "island/gestures.middle_click" => Ok(("middle_click", &gestures.middle_click)),
        "island/gestures.wheel_up" => Ok(("wheel_up", &gestures.wheel_up)),
        "island/gestures.wheel_down" => Ok(("wheel_down", &gestures.wheel_down)),
        _ => Err(Invalid),
    }
}

pub(super) fn plan(
    raw: &Value,
    shown: &IslandSettings,
    proposed: &IslandSettings,
    key: &str,
    value: &Input,
) -> Result<IslandEdit, IslandError> {
    let Input::Text(target) = value else { return Err(Invalid) };
    let (name, next) = action(&proposed.gestures, key)?;
    if next.name() != target.as_ref() {
        return Err(Invalid);
    }
    let snapshot = Snapshot { raw: Ok(raw), shown: &shown.gestures };
    let before = fields::at(raw, &["gestures", name])?.and_then(Value::as_str);
    IslandEdit::gesture(snapshot, key, before, Some(target.as_ref()))
}

impl IslandEdit {
    pub(crate) fn gesture<'a>(
        snapshot: impl Into<Snapshot<'a>>,
        key: &str,
        expected: Option<&str>,
        target: Option<&str>,
    ) -> Result<Self, IslandError> {
        let snapshot = snapshot.into();
        let (name, shown) = action(snapshot.shown, key)?;
        let before = match fields::at(snapshot.raw?, &["gestures", name])? {
            None if *shown == Gesture::Nothing => None,
            Some(Value::String(value)) if *value == shown.name() && Gesture::from_name(value) == *shown => {
                Some(value.as_str())
            }
            _ => return Err(Invalid),
        };
        if before != expected {
            return Err(Conflict);
        }
        match target {
            None if before.is_none() => return Err(Invalid),
            Some(value) if Gesture::from_name(value).name() != value => return Err(Invalid),
            _ => {}
        }
        let patch = fields::Patch::gesture(name, before, target);
        Ok(Self { op: Operation::Fields(patch), wings: None })
    }
}
