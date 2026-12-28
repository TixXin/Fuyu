use std::collections::{BTreeMap, BTreeSet};

use super::{Control, Entry, Field, Json, Kind, Lang, Opt, Setting, SharedString, Tone, Value, text};

const RESET: &str = "\u{1f}reset";
const REMOVE: &str = "\u{1f}remove:";

pub(super) fn key(value: &Json) -> String {
    match value {
        Json::String(s) if s.is_empty() || s.starts_with(['"', '\u{1f}'])
            || matches!(s.as_str(), "true" | "false") || s.parse::<f64>().is_ok() => value.to_string(),
        _ => super::id(value),
    }
}

pub(super) fn distinguish(options: &mut [Opt]) {
    let mut seen = BTreeSet::new();
    let mut repeated = BTreeSet::new();
    for opt in options.iter() {
        if !seen.insert(opt.label.clone()) {
            repeated.insert(opt.label.clone());
        }
    }
    for opt in options {
        if opt.label.is_empty() {
            opt.label = opt.id.clone();
        } else if repeated.contains(&opt.label) {
            opt.label = format!("{} · {}", opt.label, opt.id).into();
        }
    }
}

pub(super) fn reset(s: &Setting) -> Value {
    if s.kind == Kind::Multi { Value::Many(vec![RESET.into()]) } else { Value::Text(RESET.into()) }
}

fn offered(s: &Setting) -> BTreeMap<String, &Json> {
    s.options.iter().map(|item| {
        let value = item.get("value").unwrap_or(item);
        (key(value), value)
    }).collect()
}

fn removal(current: &[Json], kept: &[String]) -> SharedString {
    format!("{REMOVE}{}", serde_json::json!([current, kept])).into()
}

pub(super) fn describe(entry: &Entry, s: &Setting, field: &mut Field, lang: Lang) -> Option<Field> {
    let ready = entry.ready(s);
    let now = entry.now(s);
    let current = if now.is_null() { &[][..] }
        else { now.as_array().map_or_else(|| std::slice::from_ref(now), Vec::as_slice) };
    let choices = if ready { offered(s) } else { BTreeMap::new() };
    let (kept, missing): (Vec<_>, Vec<_>) = current.iter().map(key).partition(|id| choices.contains_key(id));
    let mut help = |note: SharedString| {
        field.help = if field.help.is_empty() { note } else { format!("{} · {note}", field.help).into() };
    };
    if ready && choices.is_empty() {
        let empty = text(lang, "目前没有可选项", "No choices available");
        if field.blocked.is_empty() && !entry.has_choice_action(s) && !entry.suggests(&s.key) {
            field.blocked = empty;
        } else {
            help(empty);
        }
    }
    if missing.is_empty() { return None; }
    let mut shown = missing.join(" · ");
    if ready && s.kind == Kind::Multi && field.blocked.is_empty() {
        help(text(lang, "请先移除失效项，其余选择会保留", "Remove unavailable choices first. Other selections will be kept."));
        if !kept.is_empty() {
            let keep = text(lang, "保留", "Keeping");
            shown.push_str(&format!(" · {keep} {}", kept.join(" · ")));
        }
        let label = text(lang, "移除失效项", "Remove unavailable choices");
        field.control = Control::Multi {
            options: vec![Opt::new(removal(current, &kept), label)],
            values: current.iter().map(|item| key(item).into()).collect(),
        };
    } else if ready {
        help(text(lang, "当前选择已失效，原值已保留", "The current choice is unavailable. Its value was kept."));
    }
    let title = if ready { text(lang, "已失效的选择", "Unavailable choices") }
        else { text(lang, "当前选择", "Current selection") };
    let tone = if ready { Tone::Warn } else { Tone::Dim };
    Some(Field::new(super::key(&entry.plugin, &format!("current {}", s.key)), title,
        Control::Status { text: shown.into(), tone }))
}

pub(super) fn allowed(entry: &Entry, s: &Setting, value: &Value) -> bool {
    if s.kind != Kind::Multi || *value == reset(s) { return true; }
    let Value::Many(items) = value else { return false };
    let choices = offered(s);
    let current = entry.now(s).as_array().map_or(&[][..], Vec::as_slice);
    let kept: Vec<_> = current.iter().map(key).filter(|id| choices.contains_key(id)).collect();
    if kept.len() != current.len() {
        return matches!(items.as_slice(), [action] if *action == removal(current, &kept));
    }
    !items.iter().any(|id| id.starts_with(REMOVE))
}

pub(super) fn stored(s: &Setting, value: &Value) -> Option<Json> {
    if !matches!(s.kind, Kind::Choice | Kind::Select | Kind::Multi) || s.extra.contains_key("item_fields") {
        return None;
    }
    if *value == reset(s) { return Some(s.default.clone()); }
    let choices = offered(s);
    match (s.kind, value) {
        (Kind::Choice | Kind::Select, Value::Text(id)) => choices.get(id.as_ref()).copied().cloned(),
        (Kind::Multi, Value::Many(items)) => {
            let ids = if let [action] = items.as_slice()
                && let Some(json) = action.strip_prefix(REMOVE) {
                let (_, kept): (serde::de::IgnoredAny, Vec<String>) = serde_json::from_str(json).ok()?;
                kept
            } else {
                if choices.is_empty() { return None; }
                items.iter().map(ToString::to_string).collect()
            };
            let mut choices = choices;
            ids.iter().map(|id| choices.remove(id).cloned()).collect::<Option<Vec<_>>>().map(Json::Array)
        }
        _ => None,
    }
}
