use std::collections::{BTreeMap, BTreeSet};

use app_kernel::Preferences;
use app_shell_core::arbiter::{
    desk::Wishes,
    notices::{NOTICES, Notices},
};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::ISLAND;
use crate::{
    NoticeEdit, NoticeSave, NoticeSaveError,
    NoticeSaveError::{Conflict, InvalidData, WriteFailed},
};

type SourceKey = (String, String);

fn read(raw: &Value, wishes: &Value) -> Result<Notices, NoticeSaveError> {
    if !raw.is_object() || !wishes.is_object() || raw.get("mode").is_some_and(|v| !v.is_string()) {
        return Err(InvalidData);
    }
    if let Some(routes) = raw.get("routes") {
        for route in routes.as_object().ok_or(InvalidData)?.values() {
            if !route.is_object()
                || route.get("mode").is_some_and(|v| !v.is_null() && !v.is_string())
            {
                return Err(InvalidData);
            }
        }
    }
    if let Some(switches) = wishes.get("switches")
        && switches.as_object().ok_or(InvalidData)?.values().any(|v| !v.is_object())
    {
        return Err(InvalidData);
    }
    let mut now = Notices::deserialize(raw).map_err(|_| InvalidData)?;
    if raw.get("wishes").is_none() {
        now.wishes = Wishes::deserialize(wishes).map_err(|_| InvalidData)?;
    }
    Ok(now.cleaned())
}

fn changed<T: PartialEq>(
    original: T,
    current: T,
    proposed: Option<T>,
) -> Result<Option<T>, NoticeSaveError> {
    match proposed {
        None => Ok(None),
        Some(value) if value == current => Ok(None),
        Some(value) if current == original => Ok(Some(value)),
        Some(_) => Err(Conflict),
    }
}

fn globals(
    next: &mut Value,
    old: &Notices,
    now: &Notices,
    edit: &NoticeEdit,
) -> Result<(), NoticeSaveError> {
    if edit.panel_seconds.is_some_and(|seconds| !(3..=10).contains(&seconds)) {
        return Err(InvalidData);
    }
    if let Some(mode) = changed(old.mode, now.mode, edit.mode)? {
        next["mode"] = json!(mode);
    }
    if let Some(seconds) = changed(old.panel_seconds, now.panel_seconds, edit.panel_seconds)? {
        next["panel_seconds"] = json!(seconds);
    }
    if let Some(paused) = changed(old.paused, now.paused, edit.paused)? {
        next["paused"] = Value::Bool(paused);
    }
    if let Some(button) = changed(old.quiet_button, now.quiet_button, edit.quiet_button)? {
        next["quiet_button"] = Value::Bool(button);
    }
    if let Some(pulse) = changed(old.pulse, now.pulse, edit.pulse)? {
        next["pulse"] = Value::Bool(pulse);
    }
    Ok(())
}

fn valid_plugin(plugin: &str) -> bool {
    !plugin.trim().is_empty() && !plugin.contains('#')
}

fn routes(
    next: &mut Value,
    old: &Notices,
    now: &Notices,
    edit: &NoticeEdit,
) -> Result<(), NoticeSaveError> {
    for ((plugin, id), source) in &edit.sources {
        if !valid_plugin(plugin) || id.trim().is_empty() {
            return Err(InvalidData);
        }
        let key = format!("{plugin}#{id}");
        let before = old.routes.get(&key).copied().unwrap_or_default();
        let current = now.routes.get(&key).copied().unwrap_or_default();
        if let Some(mode) = changed(before.mode, current.mode, source.mode)? {
            next["routes"][&key]["mode"] = json!(mode);
        }
        if let Some(glow) = changed(before.glow, current.glow, source.glow)? {
            next["routes"][&key]["glow"] = Value::Bool(glow);
        }
        if let Some(tint) = changed(before.tint, current.tint, source.tint)? {
            next["routes"][&key]["tint"] = Value::Bool(tint);
        }
        if let Some(flash) = changed(before.flash, current.flash, source.flash)? {
            next["routes"][&key]["flash"] = Value::Bool(flash);
        }
    }
    Ok(())
}

fn switches(
    next: &mut Value,
    old: &Wishes,
    now: &Wishes,
    edit: &NoticeEdit,
) -> Result<(), NoticeSaveError> {
    for (plugin, switches) in &edit.switches {
        if !valid_plugin(plugin) {
            return Err(InvalidData);
        }
        let before = old.switches.get(plugin).copied().unwrap_or_default();
        let current = now.switches.get(plugin).copied().unwrap_or_default();
        if let Some(on) = changed(before.interrupts, current.interrupts, switches.interrupts)? {
            next["switches"][plugin]["interrupts"] = Value::Bool(on);
        }
        if let Some(on) = changed(before.lights, current.lights, switches.lights)? {
            next["switches"][plugin]["lights"] = Value::Bool(on);
        }
        if let Some(on) = changed(before.busy, current.busy, switches.busy)? {
            next["switches"][plugin]["busy"] = Value::Bool(on);
        }
        if let Some(on) = changed(before.holds, current.holds, switches.holds)? {
            next["switches"][plugin]["holds"] = Value::Bool(on);
        }
    }
    Ok(())
}

fn enabled(wishes: &Wishes, key: &SourceKey) -> Option<bool> {
    if wishes.sources_off.contains(key) {
        Some(false)
    } else {
        wishes.sources_on.contains(key).then_some(true)
    }
}

fn sources(
    next: &mut Value,
    old: &Wishes,
    now: &Wishes,
    edit: &NoticeEdit,
) -> Result<(), NoticeSaveError> {
    let mut changes = BTreeMap::new();
    for (key, source) in &edit.sources {
        if let Some(target) = changed(enabled(old, key), enabled(now, key), source.enabled)? {
            changes.insert(key, target);
        }
    }
    if changes.is_empty() {
        return Ok(());
    }
    for (name, on) in [("sources_on", true), ("sources_off", false)] {
        let mut pending: BTreeSet<_> = changes
            .iter()
            .filter_map(|(&key, &target)| (target == Some(on)).then_some(key))
            .collect();
        let mut pairs = match next.get(name) {
            Some(list) => Vec::<SourceKey>::deserialize(list).map_err(|_| InvalidData)?,
            None if pending.is_empty() => continue,
            None => Vec::new(),
        };
        pairs.retain(|key| !changes.contains_key(key) || pending.remove(key));
        pairs.extend(pending.into_iter().cloned());
        next[name] = json!(pairs);
    }
    Ok(())
}

fn order(
    next: &mut Value,
    old: &[String],
    now: &[String],
    proposed: &[String],
) -> Result<(), NoticeSaveError> {
    if proposed.is_empty() {
        return Ok(());
    }
    let scope: BTreeSet<_> = proposed.iter().collect();
    if scope.len() != proposed.len() || proposed.iter().any(|id| !valid_plugin(id)) {
        return Err(InvalidData);
    }
    let mut requested = proposed.iter();
    let mut ordered = Vec::new();
    for id in old {
        if scope.contains(id) {
            ordered.push(requested.next().ok_or(InvalidData)?.clone());
        } else {
            ordered.push(id.clone());
        }
    }
    ordered.extend(requested.cloned());
    if changed(old, now, Some(ordered.as_slice()))?.is_some() {
        next["order"] = json!(ordered);
    }
    Ok(())
}

fn apply_wishes(
    next: &mut Value,
    old: &Wishes,
    now: &Wishes,
    edit: &NoticeEdit,
) -> Result<(), NoticeSaveError> {
    switches(next, old, now, edit)?;
    sources(next, old, now, edit)?;
    if let Some(ids) = &edit.order {
        order(next, &old.order, &now.order, ids)?;
    }
    Ok(())
}

fn merge(
    parts: &mut Map<String, Value>,
    old: &Notices,
    edit: &NoticeEdit,
) -> Result<NoticeSave, NoticeSaveError> {
    let empty = json!({});
    let raw = parts.get(NOTICES).unwrap_or(&empty);
    let wishes = match raw.get("wishes") {
        Some(saved) => saved,
        None => {
            let island = parts.get(ISLAND).unwrap_or(&empty);
            island.as_object().ok_or(InvalidData)?.get("wishes").unwrap_or(&empty)
        }
    };
    let now = read(raw, wishes)?;
    let mut next = raw.clone();
    globals(&mut next, old, &now, edit)?;
    routes(&mut next, old, &now, edit)?;
    if let Some(saved) = next.get_mut("wishes") {
        apply_wishes(saved, &old.wishes, &now.wishes, edit)?;
    } else if edit.order.is_some()
        || !edit.switches.is_empty()
        || edit.sources.values().any(|source| source.enabled.is_some())
    {
        let mut updated = wishes.clone();
        apply_wishes(&mut updated, &old.wishes, &now.wishes, edit)?;
        if updated != *wishes {
            next["wishes"] = updated;
        }
    }
    if next == *raw {
        return Ok(NoticeSave::Unchanged);
    }
    parts.insert(NOTICES.to_owned(), next);
    Ok(NoticeSave::Saved)
}

pub(super) fn save(
    kept: &Preferences,
    original: &Notices,
    edit: &NoticeEdit,
) -> Result<NoticeSave, NoticeSaveError> {
    kept.edit(|parts| Ok(merge(parts, original, edit)))
        .map_err(|_| WriteFailed)?
}

#[cfg(test)]
mod tests;
