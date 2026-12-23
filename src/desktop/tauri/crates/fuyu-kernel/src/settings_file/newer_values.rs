use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use chrono::DateTime;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::{
    engine_plugins,
    plugin_engines::PluginEngines,
    store::{self, Copy, Stored},
    tuck_choices::{self, TuckChoices},
};
use crate::{
    settings::TRANSLATION_SETTINGS_KEY,
    sync::{
        clock,
        config::{self, SyncBackendKind},
        older_versions::{cut_off, has_old_limits, PRESETS_KEPT},
        settings_meta::{self, SettingsMeta, PRESETS_KEY},
        stored_file::LoadError,
        Hlc,
    },
    system::update_backup::{store::updates_since, SYNC},
};

pub use super::put_back::PutBack;

pub const FIELD: &str = "newerValues";

const SCREENSHOT_KEY: &str = "fuyu-screenshot-settings";
const HISTORY_DAYS: &str = "historyDays";
const DAYS_INSTEAD_OF_NONE: u64 = 7;
const PUSH_KEY: &str = "fuyu-agent-push";
const TITLE_ONLY: &str = "titleOnly";
const WIDGETS_KEY: &str = "fuyu-desktop-widgets";
pub(super) const SETTINGS_KEY: &str = "fuyu-settings";
const NOT_FULLSCREEN: &str = "notFullscreenApps";
const LOOK: [&str; 3] = ["material", "opacity", "blur"];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NewerValues {
    exported_at: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    no_screenshot_history: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    title_only: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    title_only_since: Option<Hlc>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    preset_order: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    presets: Vec<Value>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    preset_times: BTreeMap<String, Hlc>,
    #[serde(skip_serializing_if = "Map::is_empty")]
    widget_presets: Map<String, Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    not_fullscreen_apps: Vec<Value>,
    #[serde(skip_serializing_if = "PluginEngines::is_empty")]
    plugin_engines: PluginEngines,
    #[serde(skip_serializing_if = "PutBack::is_empty")]
    put_back: PutBack,
}

fn parsed(keys: &Map<String, Value>, key: &str) -> Option<Value> {
    serde_json::from_str(keys.get(key)?.as_str()?).ok()
}

pub(super) fn object(keys: &Map<String, Value>, key: &str) -> Option<Map<String, Value>> {
    if !keys.contains_key(key) {
        return Some(Map::new());
    }
    match parsed(keys, key)? {
        Value::Object(fields) => Some(fields),
        _ => None,
    }
}

pub(super) fn wrote_after(kept_at: &str, file: &Map<String, Value>) -> bool {
    let written = file.get("exportedAt").and_then(Value::as_str).and_then(|at| DateTime::parse_from_rfc3339(at).ok());
    written.zip(DateTime::parse_from_rfc3339(kept_at).ok()).is_some_and(|(written, kept)| written > kept)
}

fn id_of(item: &Value) -> Option<&str> {
    item.get("id").and_then(Value::as_str).filter(|id| !id.is_empty())
}

fn ids(items: &[Value]) -> Vec<&str> {
    items.iter().filter_map(id_of).collect()
}

fn processes(apps: &[Value]) -> Vec<String> {
    apps.iter().filter_map(|app| Some(app.get("process")?.as_str()?.to_lowercase())).collect()
}

fn list(value: Option<Value>) -> Vec<Value> {
    match value {
        Some(Value::Array(items)) => items,
        _ => Vec::new(),
    }
}

fn look(appearance: &Value) -> Map<String, Value> {
    LOOK.iter().filter_map(|name| Some(((*name).to_owned(), appearance.get(name)?.clone()))).collect()
}

fn styled_widgets(keys: &Map<String, Value>) -> Map<String, Value> {
    let widgets = parsed(keys, WIDGETS_KEY).and_then(|mut settings| settings.get_mut("widgets").map(Value::take));
    let styled = list(widgets).into_iter().filter_map(|widget| {
        let appearance = widget.get("appearance")?;
        let mut kept = look(appearance);
        kept.insert("preset".into(), Value::String(appearance.get("preset")?.as_str()?.to_owned()));
        Some((id_of(&widget)?.to_owned(), Value::Object(kept)))
    });
    styled.collect()
}

impl NewerValues {
    pub fn of(keys: &Map<String, Value>, meta: &SettingsMeta, exported_at: &str) -> Option<Self> {
        let field = |key: &str, name: &str| object(keys, key).and_then(|fields| fields.get(name).cloned());
        let presets = list(parsed(keys, PRESETS_KEY));
        let full = presets.len() >= PRESETS_KEPT;
        let hidden = presets.get(PRESETS_KEPT - 1..).unwrap_or_default();
        let times = meta.records.get(PRESETS_KEY).map(|stamps| ids(hidden).into_iter().filter_map(|id| Some((id.to_owned(), stamps.items.get(id)?.clone()))));
        let title_only = field(PUSH_KEY, TITLE_ONLY) == Some(Value::Bool(true));
        let kept = Self {
            exported_at: exported_at.to_owned(),
            no_screenshot_history: field(SCREENSHOT_KEY, HISTORY_DAYS) == Some(json!(0)),
            title_only,
            title_only_since: meta.fields.get(PUSH_KEY).and_then(|fields| fields.get(TITLE_ONLY)).filter(|_| title_only).cloned(),
            preset_order: if full { ids(&presets).into_iter().map(str::to_owned).collect() } else { Vec::new() },
            preset_times: times.into_iter().flatten().collect(),
            presets: hidden.to_vec(),
            widget_presets: styled_widgets(keys),
            not_fullscreen_apps: list(field(SETTINGS_KEY, NOT_FULLSCREEN)),
            plugin_engines: PluginEngines::of(keys),
            put_back: PutBack::default(),
        };
        (kept != Self { exported_at: exported_at.to_owned(), ..Self::default() }).then_some(kept)
    }

    pub fn in_file(file: &Map<String, Value>) -> Option<Self> {
        serde_json::from_value(file.get(FIELD)?.clone()).ok()
    }

    pub fn older_wrote_since(&self, file: &Map<String, Value>) -> bool {
        wrote_after(&self.exported_at, file)
    }

    pub(super) fn waits(&self, file: &Map<String, Value>) -> bool {
        !self.put_back.is_empty() || self.older_wrote_since(file)
    }

    fn still_in(&self, keys: &Map<String, Value>) -> PutBack {
        let field = |key: &str, name: &str| object(keys, key).and_then(|fields| fields.get(name).cloned());
        let presets = list(parsed(keys, PRESETS_KEY));
        let (left, styled) = (ids(&presets), styled_widgets(keys));
        let listed = processes(&list(field(SETTINGS_KEY, NOT_FULLSCREEN)));
        PutBack {
            no_screenshot_history: self.no_screenshot_history && field(SCREENSHOT_KEY, HISTORY_DAYS) == Some(json!(0)),
            title_only: self.title_only && field(PUSH_KEY, TITLE_ONLY) == Some(Value::Bool(true)),
            presets: ids(&self.presets).into_iter().filter(|id| left.contains(id)).map(str::to_owned).collect(),
            widgets: self.widget_presets.keys().filter(|id| styled.contains_key(*id)).cloned().collect(),
            not_fullscreen_apps: processes(&self.not_fullscreen_apps).into_iter().filter(|app| listed.contains(app)).collect(),
            plugin_engines: self.plugin_engines.still_in(keys),
            tuck_choices: false,
        }
    }

    fn let_go(&mut self, gone: &PutBack) {
        self.no_screenshot_history &= !gone.no_screenshot_history;
        self.title_only &= !gone.title_only;
        self.presets.retain(|preset| !id_of(preset).is_some_and(|id| gone.presets.iter().any(|gone| gone == id)));
        self.widget_presets.retain(|id, _| !gone.widgets.contains(id));
        self.not_fullscreen_apps.retain(|app| !processes(std::slice::from_ref(app)).iter().any(|process| gone.not_fullscreen_apps.contains(process)));
        self.plugin_engines.let_go(&gone.plugin_engines);
        self.put_back = self.put_back.not_in(gone);
    }

    fn newer_versions_wrote_since(&self, home: &Path, running: &str) -> bool {
        let Ok(kept) = DateTime::parse_from_rfc3339(&self.exported_at) else { return false };
        let updates = updates_since(home, kept.timestamp_millis());
        let newer = |from: &str, to: &str| !has_old_limits(from) && (to == SYNC || !has_old_limits(to));
        updates.iter().any(|(_, to)| to == running) && updates.iter().all(|(from, to)| newer(from, to))
    }

    fn put_into(&self, keys: &mut Map<String, Value>, changed_here: &dyn Fn(Option<&Hlc>, bool) -> bool, meta: &SettingsMeta) -> PutBack {
        let history_changed = meta.fields.get(SCREENSHOT_KEY).and_then(|fields| fields.get(HISTORY_DAYS));
        let deleted = |id: &str| meta.records.get(PRESETS_KEY).and_then(|stamps| stamps.tombstones.iter().find(|tombstone| tombstone.id == id)).map(|tombstone| &tombstone.deleted_at);
        PutBack {
            no_screenshot_history: self.no_screenshot_history && changed_here(history_changed, true) && put_no_history(keys),
            title_only: self.title_only && put_title_only(keys, self.put_back.title_only),
            presets: self.put_presets(keys, &|id| changed_here(deleted(id), false)),
            widgets: self.put_widgets(keys),
            ..PutBack::default()
        }
    }

    fn put_presets(&self, keys: &mut Map<String, Value>, dropped_here: &dyn Fn(&str) -> bool) -> Vec<String> {
        let Some(Value::Array(mut items)) = parsed(keys, PRESETS_KEY) else { return Vec::new() };
        if items.len() > PRESETS_KEPT {
            return Vec::new();
        }
        let order: Vec<&str> = self.preset_order.iter().map(String::as_str).collect();
        let missing: Vec<Value> = {
            let left: BTreeSet<&str> = ids(&items).into_iter().collect();
            let lost = |item: &&Value| id_of(item).is_some_and(|id| !left.contains(id) && cut_off(id, &order, &left) && dropped_here(id));
            self.presets.iter().filter(lost).cloned().collect()
        };
        let put_back: Vec<String> = ids(&missing).into_iter().map(str::to_owned).collect();
        if !put_back.is_empty() {
            items.extend(missing);
            keys.insert(PRESETS_KEY.into(), Value::String(Value::Array(items).to_string()));
        }
        put_back
    }

    fn put_not_fullscreen(&self, keys: &mut Map<String, Value>) -> Vec<String> {
        if self.not_fullscreen_apps.is_empty() || !keys.contains_key(SETTINGS_KEY) {
            return Vec::new();
        }
        let again = !self.put_back.not_fullscreen_apps.is_empty();
        let dropped = |list: Option<&Value>| list.is_none_or(|list| again && list.as_array().is_some_and(Vec::is_empty));
        let Some(mut fields) = object(keys, SETTINGS_KEY).filter(|fields| dropped(fields.get(NOT_FULLSCREEN))) else { return Vec::new() };
        fields.insert(NOT_FULLSCREEN.into(), json!(self.not_fullscreen_apps));
        keys.insert(SETTINGS_KEY.into(), Value::String(Value::Object(fields).to_string()));
        processes(&self.not_fullscreen_apps)
    }

    fn put_widgets(&self, keys: &mut Map<String, Value>) -> Vec<String> {
        let Some(mut settings) = parsed(keys, WIDGETS_KEY) else { return Vec::new() };
        let mut put_back = Vec::new();
        for widget in settings.get_mut("widgets").and_then(Value::as_array_mut).into_iter().flatten() {
            let Some((id, kept)) = id_of(widget).and_then(|id| self.widget_presets.get_key_value(id)) else { continue };
            let Some(appearance) = widget.get("appearance").filter(|appearance| appearance.get("preset").is_none()) else { continue };
            if look(appearance) != look(kept) {
                continue;
            }
            let style = kept.get("preset").cloned();
            if let Some((appearance, style)) = widget.get_mut("appearance").and_then(Value::as_object_mut).zip(style) {
                appearance.insert("preset".into(), style);
                put_back.push(id.clone());
            }
        }
        if !put_back.is_empty() {
            keys.insert(WIDGETS_KEY.into(), Value::String(settings.to_string()));
        }
        put_back
    }
}

fn put_no_history(keys: &mut Map<String, Value>) -> bool {
    let Some(mut fields) = object(keys, SCREENSHOT_KEY) else { return false };
    if fields.get(HISTORY_DAYS).is_some_and(|days| *days != json!(DAYS_INSTEAD_OF_NONE)) {
        return false;
    }
    fields.insert(HISTORY_DAYS.into(), json!(0));
    keys.insert(SCREENSHOT_KEY.into(), Value::String(Value::Object(fields).to_string()));
    true
}

fn put_title_only(keys: &mut Map<String, Value>, again: bool) -> bool {
    let dropped = |chosen: Option<&Value>| chosen.is_none_or(|chosen| again && *chosen == Value::Bool(false));
    let Some(mut fields) = object(keys, PUSH_KEY).filter(|fields| dropped(fields.get(TITLE_ONLY))) else { return false };
    fields.insert(TITLE_ONLY.into(), Value::Bool(true));
    keys.insert(PUSH_KEY.into(), Value::String(Value::Object(fields).to_string()));
    true
}

fn date_right_after(kept: &NewerValues, done: &PutBack, me: &str, before: &SettingsMeta, after: &mut SettingsMeta) {
    let next = |stamp: Option<&Hlc>| stamp.map(|stamp| stamp.just_after(me));
    let mut field = |key: &str, name: &str, stamp: Option<Hlc>| {
        if let Some((slot, stamp)) = after.fields.get_mut(key).and_then(|fields| fields.get_mut(name)).zip(stamp) {
            *slot = stamp;
        }
    };
    if done.no_screenshot_history {
        field(SCREENSHOT_KEY, HISTORY_DAYS, next(before.fields.get(SCREENSHOT_KEY).and_then(|fields| fields.get(HISTORY_DAYS))));
    }
    if done.title_only {
        field(PUSH_KEY, TITLE_ONLY, kept.title_only_since.clone());
    }
    for name in &done.plugin_engines {
        field(TRANSLATION_SETTINGS_KEY, name, next(before.fields.get(TRANSLATION_SETTINGS_KEY).and_then(|fields| fields.get(name))));
    }
    let Some((old, new)) = before.records.get(PRESETS_KEY).zip(after.records.get_mut(PRESETS_KEY)) else { return };
    for id in &done.presets {
        let deleted_at = old.tombstones.iter().find(|tombstone| tombstone.id == *id).map(|tombstone| &tombstone.deleted_at);
        if let Some(stamp) = next(deleted_at) {
            new.items.insert(id.clone(), stamp);
            new.put_back.extend(kept.preset_times.get_key_value(id).map(|(id, since)| (id.clone(), since.clone())));
        }
    }
    if let Some(stamp) = next(old.order.as_ref()).filter(|_| !done.presets.is_empty()) {
        new.order = Some(stamp);
    }
}

pub(super) fn let_go(file: &mut Map<String, Value>, seen: &Map<String, Value>, now: &Map<String, Value>) {
    tuck_choices::let_go(file, seen, now);
    let Some(mut kept) = NewerValues::in_file(file).filter(|kept| !kept.put_back.is_empty()) else { return };
    let gone = kept.still_in(seen).not_in(&kept.still_in(now));
    if gone.is_empty() {
        return;
    }
    kept.let_go(&gone);
    if kept.put_back.is_empty() {
        file.remove(FIELD);
    } else {
        file.insert(FIELD.into(), json!(kept));
    }
}

pub fn confirm(home: &Path) -> Result<PutBack, String> {
    let _writing = super::lock();
    let Stored::Good { file, keys } = store::load(home)? else { return Ok(PutBack::default()) };
    let kept = NewerValues::in_file(&file).unwrap_or_default();
    let tuck = TuckChoices::in_file(&file).unwrap_or_default();
    let stayed = kept.put_back.also_in(&kept.still_in(&keys));
    let lost = kept.put_back.not_in(&stayed);
    let (tuck_stayed, tuck_lost) = tuck.settled(&keys);
    if stayed.is_empty() && tuck_stayed.is_empty() {
        return Ok(stayed);
    }
    let meta = settings_meta::load(&home.join(settings_meta::FILE_NAME))?;
    let copy = if stayed.is_empty() { Copy::AsItIs } else { Copy::until_confirmed(lost.is_empty(), NewerValues { put_back: lost, ..kept }) };
    let tuck_copy = if tuck_stayed.is_empty() { Copy::AsItIs } else { Copy::until_confirmed(tuck_lost.is_empty(), tuck.waiting_for(tuck_lost)) };
    store::rewrite(home, file, keys, &meta, copy, tuck_copy)?;
    Ok(PutBack { tuck_choices: tuck_choices::worth_telling(&tuck_stayed), ..stayed })
}

pub fn put_back(home: &Path, app_data: &Path) -> Result<PutBack, String> {
    put_back_as(home, app_data, &clock::with(|clock, _| clock.device().to_owned()), crate::APP_VERSION)
}

pub(crate) fn put_back_as(home: &Path, app_data: &Path, me: &str, running: &str) -> Result<PutBack, String> {
    let _writing = super::lock();
    let Stored::Good { file, keys } = store::load(home)? else { return Ok(PutBack::default()) };
    let (kept, tuck) = (NewerValues::in_file(&file), TuckChoices::in_file(&file));
    let meta = settings_meta::load(&home.join(settings_meta::FILE_NAME))?;
    let waits = kept.as_ref().is_some_and(|kept| kept.waits(&file));
    let tuck_waits = tuck.as_ref().is_some_and(|tuck| tuck.waits(&file));
    if !waits && !tuck_waits {
        let now = NewerValues::of(&keys, &meta, kept.as_ref().map_or("", |kept| &kept.exported_at));
        let tuck_now = TuckChoices::of(&keys, tuck.as_ref().map_or("", |tuck| tuck.exported_at()));
        if (now.is_some() && now != kept) || (tuck_now.is_some() && tuck_now != tuck) {
            store::rewrite(home, file, keys, &meta, Copy::AsItIs, Copy::AsItIs)?;
        }
        return Ok(PutBack::default());
    }
    let kept = kept.filter(|_| waits).unwrap_or_default();
    let tuck = tuck.filter(|_| tuck_waits).unwrap_or_default();
    let mut repaired = keys.clone();
    let tuck_done = tuck.put_into(&mut repaired);
    let syncing = match config::load(app_data) {
        Ok(config) => config.active_backend() != SyncBackendKind::Off,
        Err(LoadError::Unreadable(error)) => return Err(error),
        Err(LoadError::Damaged(_)) => false,
    };
    let changed_here = |stamp: Option<&Hlc>, unknown: bool| !syncing || stamp.map_or(unknown, |stamp| stamp.device == me);
    let mut done = if kept.newer_versions_wrote_since(home, running) { PutBack::default() } else { kept.put_into(&mut repaired, &changed_here, &meta) };
    done.not_fullscreen_apps = kept.put_not_fullscreen(&mut repaired);
    let engine_stamp = |name: &str| meta.fields.get(TRANSLATION_SETTINGS_KEY).and_then(|fields| fields.get(name));
    if !kept.plugin_engines.is_empty() && engine_plugins::may_be_running(home) {
        done.plugin_engines = kept.plugin_engines.put_into(&mut repaired, &|name| changed_here(engine_stamp(name), true));
    }
    let awaiting = kept.put_back.and(&done).also_in(&kept.still_in(&repaired));
    let tuck_awaiting = tuck.awaiting(&tuck_done, &repaired);
    let told = PutBack { tuck_choices: tuck_choices::worth_telling(&tuck_awaiting), ..awaiting.clone() };
    let held = !waits || (!awaiting.is_empty() && awaiting == kept.put_back);
    let tuck_held = !tuck_waits || (!tuck_awaiting.is_empty() && tuck_awaiting == tuck.put_back);
    if repaired == keys && held && tuck_held {
        return Ok(told);
    }
    clock::observe(settings_meta::all(&meta));
    let mut dated = clock::with(|clock, wall| settings_meta::restamp(settings_meta::whitelist(), Some(&keys), &repaired, &meta, clock, wall));
    date_right_after(&kept, &done, me, &meta, &mut dated);
    let copy = if waits { Copy::until_confirmed(awaiting.is_empty(), NewerValues { put_back: awaiting, ..kept }) } else { Copy::AsItIs };
    let tuck_copy = if tuck_waits { Copy::until_confirmed(tuck_awaiting.is_empty(), tuck.waiting_for(tuck_awaiting)) } else { Copy::AsItIs };
    store::rewrite(home, file, repaired, &dated, copy, tuck_copy)?;
    Ok(told)
}

#[cfg(test)]
#[path = "newer_values_tests.rs"]
mod tests;
