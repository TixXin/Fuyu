use std::collections::{BTreeMap, BTreeSet};

use app_shell_core::arbiter::{
    desk::Switches,
    notices::{Mode, NOTICES, Notices, Route},
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::{
    Conflict, Fields, ISLAND, InvalidData, NoticeEdit, NoticeSave, NoticeSaveError, SourceKey,
    fields::put,
};

fn valid_plugin(plugin: &str) -> bool {
    !plugin.trim().is_empty() && !plugin.contains('#')
}

fn valid_order(ids: &[String]) -> bool {
    let mut seen = BTreeSet::new();
    ids.iter().all(|id| valid_plugin(id) && seen.insert(id))
}

pub(super) fn validate(edit: &NoticeEdit) -> Result<(), NoticeSaveError> {
    if edit.panel_seconds.is_some_and(|s| !(3..=10).contains(&s))
        || edit.sources.keys().any(|(plugin, id)| !valid_plugin(plugin) || id.trim().is_empty())
        || edit.switches.keys().any(|plugin| !valid_plugin(plugin))
        || edit.order.as_deref().is_some_and(|ids| !valid_order(ids))
    {
        return Err(InvalidData);
    }
    Ok(())
}

fn list<T: for<'de> Deserialize<'de>>(fields: &Fields, name: &str) -> Result<Vec<T>, NoticeSaveError> {
    match fields.get(&["wishes", name])? {
        Some(value) => Vec::<T>::deserialize(value).map_err(|_| InvalidData),
        None => Ok(Vec::new()),
    }
}

#[derive(Default, PartialEq, Eq)]
struct Counts {
    on: usize,
    off: usize,
}

impl Counts {
    fn enabled(&self) -> Result<Option<bool>, NoticeSaveError> {
        match (self.on, self.off) {
            (0, 0) => Ok(None),
            (1, 0) => Ok(Some(true)),
            (0, 1) => Ok(Some(false)),
            _ => Err(InvalidData),
        }
    }
}

fn counts(on: &[SourceKey], off: &[SourceKey]) -> BTreeMap<SourceKey, Counts> {
    let mut counts = BTreeMap::<SourceKey, Counts>::new();
    for key in on {
        counts.entry(key.clone()).or_default().on += 1;
    }
    for key in off {
        counts.entry(key.clone()).or_default().off += 1;
    }
    counts
}

pub(super) struct Patch<'a> {
    original: &'a Fields,
    now: &'a Fields,
    updates: Vec<(Vec<String>, Value)>,
}

impl<'a> Patch<'a> {
    fn write(&mut self, path: &[&str], value: Value) {
        self.updates.push((path.iter().map(|key| (*key).to_owned()).collect(), value));
    }

    fn set<T: Serialize>(
        &mut self,
        path: &[&str],
        default: T,
        proposed: Option<T>,
    ) -> Result<(), NoticeSaveError> {
        let Some(value) = proposed else { return Ok(()) };
        let default = json!(default);
        let value = json!(value);
        let current = self.now.get(path)?;
        if current.unwrap_or(&default) == &value {
            return Ok(());
        }
        let before = self.original.get(path)?;
        let same = if self.original.exact() {
            before == current && (path[0] != "wishes" || self.original.same_origin(self.now))
        } else {
            before.unwrap_or(&default) == current.unwrap_or(&default)
        };
        if !same {
            return Err(Conflict);
        }
        if path == ["panel_seconds"]
            && current.and_then(Value::as_u64).is_some_and(|s| !(3..=10).contains(&s))
        {
            return Err(InvalidData);
        }
        self.write(path, value);
        Ok(())
    }

    fn globals(&mut self, edit: &NoticeEdit) -> Result<(), NoticeSaveError> {
        let usual = Notices::default();
        let split = edit.mode.map(Mode::split);
        self.set(&["mode"], usual.mode, split.map(|(mode, _)| mode))?;
        self.set(&["form"], usual.form, split.map(|(_, form)| form))?;
        if edit.panel_seconds.is_some() && edit.mode.is_none() {
            let before = self.original.get(&["mode"])?;
            let current = self.now.get(&["mode"])?;
            if before == Some(&json!(Mode::Panel)) && current != before {
                return Err(Conflict);
            }
        }
        self.set(&["panel_seconds"], usual.panel_seconds, edit.panel_seconds)?;
        self.set(&["paused"], usual.paused, edit.paused)?;
        self.set(&["quiet_button"], usual.quiet_button, edit.quiet_button)?;
        self.set(&["pulse"], usual.pulse, edit.pulse)?;
        self.set(&["waits"], usual.waits, edit.waits)?;
        self.set(&["missed"], usual.missed, edit.missed)?;
        self.set(&["merges"], usual.merges, edit.merges)?;
        self.set(&["brief"], usual.brief, edit.brief)?;
        self.set(&["tide"], usual.tide, edit.tide)?;
        self.set(&["edge"], usual.edge, edit.edge)
    }

    fn routes(&mut self, edit: &NoticeEdit) -> Result<(), NoticeSaveError> {
        let usual = Route::default();
        for ((plugin, id), source) in &edit.sources {
            let key = format!("{plugin}#{id}");
            let split = source.mode.map(|mode| mode.map(Mode::split));
            self.set(&["routes", &key, "mode"], usual.mode, split.map(|split| split.map(|(mode, _)| mode)))?;
            self.set(&["routes", &key, "form"], usual.form, split.map(|split| split.and_then(|(_, form)| form)))?;
            self.set(&["routes", &key, "glow"], usual.glow, source.glow)?;
            self.set(&["routes", &key, "tint"], usual.tint, source.tint)?;
            self.set(&["routes", &key, "flash"], usual.flash, source.flash)?;
        }
        Ok(())
    }

    fn switches(&mut self, edit: &NoticeEdit) -> Result<(), NoticeSaveError> {
        let usual = Switches::default();
        for (plugin, switches) in &edit.switches {
            for (key, default, change) in [
                ("interrupts", usual.interrupts, switches.interrupts),
                ("lights", usual.lights, switches.lights),
                ("busy", usual.busy, switches.busy),
                ("holds", usual.holds, switches.holds),
            ] {
                self.set(&["wishes", "switches", plugin, key], default, change)?;
            }
        }
        Ok(())
    }

    fn sources(&mut self, edit: &NoticeEdit) -> Result<(), NoticeSaveError> {
        if !edit.sources.values().any(|source| source.enabled.is_some()) {
            return Ok(());
        }
        let old = counts(&list(self.original, "sources_on")?, &list(self.original, "sources_off")?);
        let on = list(self.now, "sources_on")?;
        let off = list(self.now, "sources_off")?;
        let now = counts(&on, &off);
        let absent = Counts::default();
        let mut changes = BTreeMap::new();
        for (key, source) in &edit.sources {
            let Some(target) = source.enabled else { continue };
            let current = now.get(key).unwrap_or(&absent);
            let enabled = current.enabled();
            if enabled == Ok(target) {
                continue;
            }
            let before = old.get(key).unwrap_or(&absent);
            if before != current || !self.original.same_origin(self.now) {
                return Err(Conflict);
            }
            let _ = enabled?;
            changes.insert(key, target);
        }
        for (name, enabled, mut pairs) in [("sources_on", true, on), ("sources_off", false, off)] {
            let len = pairs.len();
            pairs.retain(|key| !changes.contains_key(key));
            let removed = pairs.len() != len;
            pairs.extend(changes.iter().filter_map(|(&key, &target)| {
                (target == Some(enabled)).then_some(key)
            }).cloned());
            if removed || pairs.len() != len {
                self.write(&["wishes", name], json!(pairs));
            }
        }
        Ok(())
    }

    fn order(&mut self, proposed: &[String]) -> Result<(), NoticeSaveError> {
        if proposed.is_empty() {
            return Ok(());
        }
        let old = list::<String>(self.original, "order")?;
        if !valid_order(&old) {
            let current = list::<String>(self.now, "order")?;
            if current != old || !self.original.same_origin(self.now) {
                return Err(Conflict);
            }
            return Err(InvalidData);
        }
        let scope: BTreeSet<_> = proposed.iter().collect();
        let mut requested = proposed.iter();
        let mut ordered = Vec::new();
        for id in &old {
            if scope.contains(id) {
                ordered.push(requested.next().ok_or(InvalidData)?.clone());
            } else {
                ordered.push(id.clone());
            }
        }
        ordered.extend(requested.cloned());
        self.set(&["wishes", "order"], Vec::new(), Some(ordered))
    }

    pub(super) fn plan(
        original: &'a Fields,
        now: &'a Fields,
        edit: &NoticeEdit,
    ) -> Result<Self, NoticeSaveError> {
        if edit.order.as_ref().is_some_and(|ids| !ids.is_empty()) {
            list::<String>(now, "order")?;
        }
        let mut patch = Self { original, now, updates: Vec::new() };
        patch.globals(edit)?;
        patch.routes(edit)?;
        patch.switches(edit)?;
        patch.sources(edit)?;
        if let Some(ids) = &edit.order {
            patch.order(ids)?;
        }
        Ok(patch)
    }

    pub(super) fn verify(
        original: &'a Fields,
        latest: &'a Fields,
        edit: &NoticeEdit,
    ) -> Result<(), NoticeSaveError> {
        if !Self::plan(original, latest, edit)?.updates.is_empty() {
            return Err(Conflict);
        }
        for (path, value) in Self::plan(original, original, edit)?.updates {
            if path[0] == "wishes" {
                if !latest.owns_wishes() {
                    return Err(Conflict);
                }
                if matches!(path[1].as_str(), "sources_on" | "sources_off") {
                    continue;
                }
            }
            if latest.get(&path)? != Some(&value) {
                return Err(Conflict);
            }
        }
        Ok(())
    }

    pub(super) fn apply(self, parts: &mut Map<String, Value>) -> NoticeSave {
        if self.updates.is_empty() {
            return NoticeSave::Unchanged;
        }
        let mut next = parts.get(NOTICES).cloned().unwrap_or_else(|| json!({}));
        for (path, value) in self.updates {
            if path[0] == "wishes" && next.get("wishes").is_none()
                && let Some(inherited) = parts.get(ISLAND).and_then(|island| island.get("wishes"))
            {
                next["wishes"] = inherited.clone();
            }
            put(&mut next, &path, value);
        }
        parts.insert(NOTICES.to_owned(), next);
        NoticeSave::Saved
    }
}
