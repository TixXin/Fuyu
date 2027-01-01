use app_shell_core::{
    motion::preset::{MAX_SPEED, MIN_SPEED},
    open::scenes::Scene,
    pages::layout::{Dock, PageLayout, arrange},
};
use serde::Deserialize;
use serde_json::json;

use super::{
    BehaviorSnapshot, Conflict, Facts, Input, Invalid, IslandError, IslandSettings, PREFIX, Value,
    behavior_error,
};

pub(super) fn at<'a>(
    raw: &'a Value,
    path: &[impl AsRef<str>],
) -> Result<Option<&'a Value>, IslandError> {
    let mut value = raw;
    for name in path {
        let Some(next) = value.as_object().ok_or(Invalid)?.get(name.as_ref()) else {
            return Ok(None);
        };
        value = next;
    }
    Ok(Some(value))
}

pub(super) fn put(
    raw: &mut Value,
    path: &[impl AsRef<str>],
    next: Option<&Value>,
) -> Result<(), IslandError> {
    let (leaf, parents) = path.split_last().ok_or(Invalid)?;
    let mut value = raw;
    for name in parents {
        let map = value.as_object_mut().ok_or(Invalid)?;
        value = map.entry(name.as_ref()).or_insert_with(|| json!({}));
    }
    let map = value.as_object_mut().ok_or(Invalid)?;
    match next {
        Some(next) => { map.insert(leaf.as_ref().into(), next.clone()); }
        None => { map.remove(leaf.as_ref()); }
    }
    Ok(())
}

struct Field {
    path: Vec<String>,
    before: Option<Value>,
    after: Option<Value>,
}

impl Field {
    fn check_dock(&self, raw: &Value) -> Result<(), IslandError> {
        let [layout, docks, page] = self.path.as_slice() else { return Ok(()) };
        if layout != "layout" || docks != "docks" {
            return Ok(());
        }
        let mut merged = PageLayout::default();
        if let Some(saved) = at(raw, &[layout, docks])? {
            merged.docks = Deserialize::deserialize(saved).map_err(|_| Invalid)?;
        }
        let target = self.after.as_ref().map(Dock::deserialize).transpose()
            .map_err(|_| Invalid)?.unwrap_or(Dock::Top);
        let mut expected = merged.clone().cleaned();
        expected.set_dock(page, target);
        merged.set_dock(page, target);
        let shown = merged.cleaned();
        if expected.docks.iter().any(|(key, side)| shown.docks.get(key) != Some(side)) {
            return Err(Conflict);
        }
        Ok(())
    }
}

pub(super) struct Patch {
    fields: Vec<Field>,
    pub(super) behavior: Option<(String, Input)>,
}

fn dependencies(path: &str) -> &'static [&'static str] {
    match path {
        "open_delay_ms" | "peek_auto_expand_ms" | "peek.layout" | "peek.rotates"
        | "peek.follows_item" | "peek.empty" | "peek.rows" => &["trigger"],
        "close_delay_ms" => &["collapse"],
        "fixed_page" => &["start"],
        "hover_switch_delay_ms" => &["hover_switch"],
        "shows_name" | "text_align" => &["shows_text"],
        "bar_width_extra" | "bar_fixed_width" | "bar_strip_percent" => &["bar_mode"],
        "motion.preset" => &["motion.reduced"],
        "motion.bounce" | "motion.speed" | "motion.close_speed" | "motion.open_pace" | "motion.close_pace" | "motion.open_bend" | "motion.close_bend" => &["motion.reduced", "motion.preset"],
        "tuck.idle_seconds" | "tuck.waits" => &["scenes.when_idle"],
        "tuck.lip_height" | "tuck.narrow" | "tuck.lip_width" => &["tuck.style"],
        "tuck.retract_delay_ms" => &["tuck.retracts"],
        _ => &[],
    }
}

fn represents(path: &[&str], saved: &Value, shown: &Value) -> bool {
    if (path == ["motion", "speed"] || path == ["motion", "close_speed"]) && !saved.as_f64().is_some_and(|s| (MIN_SPEED..=MAX_SPEED).contains(&s)) {
        return false;
    }
    if matches!(path, ["scenes", "kept" | "tucks_in"])
        && let (Some(before), Some(now)) = (saved.as_array(), shown.as_array())
    {
        return before.len() == now.len() && now.iter().all(|entry| before.contains(entry));
    }
    saved == shown || saved.is_number() && saved.as_f64() == shown.as_f64()
}

struct Draft<'a> {
    raw: &'a Value,
    before: Value,
    after: Value,
    fields: Vec<Field>,
}

impl Draft<'_> {
    fn field(&mut self, path: &[&str], change: bool, clear: bool) -> Result<(), IslandError> {
        let before = at(self.raw, path)?;
        let shown = at(&self.before, path)?;
        if let Some(saved) = before
            && !shown.is_some_and(|value| represents(path, saved, value))
        {
            return Err(Invalid);
        }
        let proposed = at(&self.after, path)?;
        let after = if !change || shown == proposed {
            before
        } else if clear {
            None
        } else {
            proposed
        };
        self.fields.push(Field {
            path: path.iter().map(|s| (*s).to_owned()).collect(),
            before: before.cloned(),
            after: after.cloned(),
        });
        Ok(())
    }

    fn named(&mut self, name: &str, change: bool) -> Result<(), IslandError> {
        self.field(&name.split('.').collect::<Vec<_>>(), change, false)
    }
}

impl Patch {
    pub(super) fn preview_change(raw: &Value, now: &IslandSettings, from: &IslandSettings, to: &IslandSettings) -> Result<Self, IslandError> {
        let current = json!(now);
        let mut draft = Draft { raw, before: json!(from), after: json!(to), fields: Vec::new() };
        let mut include = |path: &[&str], guard: bool| -> Result<(), IslandError> {
            let expected = at(&draft.before, path)?;
            if guard || expected != at(&draft.after, path)? {
                if expected != at(&current, path)? {
                    return Err(Conflict);
                }
                draft.field(path, !guard, false)?;
            }
            Ok(())
        };
        if from.trigger != to.trigger || from.collapse != to.collapse {
            include(&["trigger"], from.trigger == to.trigger)?;
            include(&["collapse"], from.collapse == to.collapse)?;
        }
        if from.motion != to.motion {
            for key in ["preset", "reduced", "speed", "open_pace", "open_bend"] {
                include(&["motion", key], true)?;
            }
            for key in ["close_speed", "close_pace", "close_bend"] {
                include(&["motion", key], false)?;
            }
        }
        if from.bar_width_extra != to.bar_width_extra || from.bar_fixed_width != to.bar_fixed_width || from.bar_strip_percent != to.bar_strip_percent {
            include(&["bar_mode"], true)?;
        }
        for key in ["bar_width_extra", "bar_fixed_width", "bar_strip_percent", "bar_height"] {
            include(&[key], false)?;
        }
        if from.peek.wider != to.peek.wider || from.peek.taller != to.peek.taller {
            include(&["trigger"], true)?;
            include(&["peek", "wider"], false)?;
            include(&["peek", "taller"], false)?;
        }
        let new_panel = from.panel != to.panel && raw.get("panel").is_none();
        if from.panel != to.panel || from.page_sizes != to.page_sizes {
            include(&["same_size_everywhere"], true)?;
        }
        if new_panel {
            include(&["panel"], false)?;
        }
        for axis in ["width", "height"] {
            if !new_panel {
                include(&["panel", axis], false)?;
            }
            for (id, size) in &from.page_sizes {
                if to.page_sizes.get(id) != Some(size) {
                    include(&["page_sizes", id, axis], false)?;
                }
            }
        }
        if draft.fields.is_empty() {
            return Err(Invalid);
        }
        Ok(Self { fields: draft.fields, behavior: None })
    }

    pub(super) fn turn(name: &str, before: Option<bool>, after: Option<bool>) -> Self {
        let field = Field {
            path: vec![name.into()],
            before: before.map(Value::Bool),
            after: after.map(Value::Bool),
        };
        Self { fields: vec![field], behavior: None }
    }

    pub(super) fn gesture(name: &str, before: Option<&str>, after: Option<&str>) -> Self {
        let field = Field {
            path: vec!["gestures".into(), name.into()],
            before: before.map(Value::from),
            after: after.map(Value::from),
        };
        Self { fields: vec![field], behavior: None }
    }

    pub(super) fn new(
        raw: &Value,
        shown: &IslandSettings,
        proposed: &mut IslandSettings,
        facts: &Facts,
        key: &str,
        value: &Input,
    ) -> Result<Self, IslandError> {
        let path = key.strip_prefix(PREFIX).ok_or(Invalid)?;
        let behavior = BehaviorSnapshot::keys().any(|known| known == key)
            .then(|| (key.to_owned(), value.clone()));
        if path == "layout.pages" {
            let listed: Vec<_> = facts.pages.iter().map(|page| &page.key).collect();
            if arrange(&listed, &shown.layout.order) == arrange(&listed, &proposed.layout.order) {
                proposed.layout.order.clone_from(&shown.layout.order);
            }
            let mut hidden = shown.layout.hidden.clone();
            for id in listed {
                if shown.layout.is_hidden(id) != proposed.layout.is_hidden(id) {
                    hidden.retain(|known| known != id);
                    if proposed.layout.is_hidden(id) {
                        hidden.push(id.clone());
                    }
                }
            }
            proposed.layout.hidden = hidden;
        }
        let mut draft = Draft { raw, before: json!(shown), after: json!(proposed), fields: Vec::new() };
        for name in dependencies(path) {
            draft.named(name, false)?;
        }
        if let Some(page) = path.strip_prefix("collapse_by_page.") {
            draft.field(&["collapse_by_page", page], true, false)?;
        } else if let Some(page) = path.strip_prefix("wing_page/") {
            draft.field(&["layout", "docks", page], true, false)?;
            if proposed.layout.clone().cleaned().docks != proposed.layout.docks {
                return Err(Invalid);
            }
        } else if let Some((face @ ("panel_corners" | "bar_corners" | "peek_corners"), leaf)) = path.split_once('.') {
            draft.field(&[face], true, false)?;
            if leaf == "split" {
                match face {
                    "panel_corners" => draft.named("corner_radius", true)?,
                    "bar_corners" => draft.named("bar_corner_radius", true)?,
                    _ => {}
                }
            }
        } else {
            match path {
                "layout.pages" => {
                    draft.named("layout.order", true)?;
                    draft.named("layout.hidden", true)?;
                }
                "scenes.when" => {
                    draft.named("scenes.when_idle", true)?;
                    if !proposed.scenes.when_idle {
                        draft.named("scenes.tucks_in", true)?;
                        draft.named("scenes.kept", true)?;
                        let scenes = &shown.scenes;
                        if scenes.tucks_in.iter().copied().eq([Scene::Apps])
                            || scenes.kept.iter().copied().eq([Scene::Apps])
                        {
                            let apps = at(raw, &["scenes", "apps"])?;
                            if let Some(apps) = apps {
                                super::apps::validate_rules(apps, &scenes.apps)?;
                            }
                            draft.fields.push(Field {
                                path: vec!["scenes".into(), "apps".into()],
                                before: apps.cloned(),
                                after: apps.cloned(),
                            });
                        }
                    }
                }
                "tuck.narrow" => draft.named("tuck.lip_width", true)?,
                _ => {
                    let clear = behavior.is_some() && BehaviorSnapshot::default_value(key).as_ref() == Ok(value)
                        || path == "fixed_page" && proposed.fixed_page.is_none();
                    draft.field(&path.split('.').collect::<Vec<_>>(), true, clear)?;
                }
            }
        }
        Ok(Self { fields: draft.fields, behavior })
    }

    fn check(&self, raw: &Value) -> Result<(), IslandError> {
        for field in &self.fields {
            if at(raw, &field.path)? != field.before.as_ref() {
                return Err(Conflict);
            }
            field.check_dock(raw)?;
        }
        Ok(())
    }

    pub(super) fn check_behavior(
        &self,
        snapshot: &BehaviorSnapshot,
        raw: &Value,
    ) -> Result<(), IslandError> {
        self.check(raw)?;
        for field in &self.fields {
            let key = format!("{PREFIX}{}", field.path.join("."));
            let expected = match &field.before {
                None => BehaviorSnapshot::default_value(&key).map_err(behavior_error)?,
                Some(Value::String(name)) => Input::Text(name.clone().into()),
                Some(Value::Bool(on)) => Input::Flag(*on),
                Some(number) => Input::Number(number.as_f64().ok_or(Invalid)?),
            };
            if snapshot.is_explicit(&key).map_err(behavior_error)? != field.before.is_some()
                || snapshot.value(&key).map_err(behavior_error)? != expected
            {
                return Err(Conflict);
            }
        }
        Ok(())
    }

    pub(super) fn apply(&self, raw: &mut Value) -> Result<(), IslandError> {
        self.check(raw)?;
        for field in &self.fields {
            if field.before != field.after {
                put(raw, &field.path, field.after.as_ref())?;
            }
        }
        Ok(())
    }

    pub(super) fn current(&self, raw: &Value) -> bool {
        self.fields.iter().all(|field| {
            at(raw, &field.path) == Ok(field.after.as_ref()) && field.check_dock(raw).is_ok()
        })
    }
}
