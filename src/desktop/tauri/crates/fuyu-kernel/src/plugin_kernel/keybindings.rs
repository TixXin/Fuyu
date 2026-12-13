use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-rs", ts(rename_all = "camelCase"))]
pub struct PluginHotkeySpec {
    pub plugin_id: String,
    pub command: String,
    pub shortcut: String,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable))]
    pub focus_island: Option<bool>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable))]
    pub capture_selection: Option<bool>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-rs", ts(optional = nullable))]
    pub when_apps: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(transparent)]
pub struct PluginHotkeyBindings(pub Vec<PluginHotkeySpec>);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-rs", ts(rename_all = "camelCase"))]
pub struct PluginHotkeySyncResult {
    pub conflicts: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub plugin_id: String,
    pub command: String,
    pub label: String,
    pub modifiers: u32,
    pub key_code: u32,
    pub focus_island: bool,
    pub capture_selection: bool,
    pub when_apps: Vec<String>,
}

pub fn push_conflict(conflicts: &mut BTreeMap<String, Vec<String>>, plugin_id: &str, label: String) {
    let entries = conflicts.entry(plugin_id.to_owned()).or_default();
    if !entries.contains(&label) {
        entries.push(label);
    }
}

pub fn merge_conflicts(target: &mut BTreeMap<String, Vec<String>>, extra: BTreeMap<String, Vec<String>>) {
    for (plugin_id, items) in extra {
        for item in items {
            push_conflict(target, &plugin_id, item);
        }
    }
}

pub fn normalize_when_apps(raw: Option<&[String]>) -> Vec<String> {
    let mut out = Vec::new();
    let Some(list) = raw else {
        return out;
    };
    for item in list {
        let trimmed = item.trim();
        if trimmed.is_empty() || out.iter().any(|existing: &String| existing.eq_ignore_ascii_case(trimmed)) {
            continue;
        }
        out.push(trimmed.to_owned());
    }
    out
}

pub fn prepare_with(
    bindings: &[PluginHotkeySpec],
    mut parse: impl FnMut(&str) -> Option<(u32, u32, String)>,
) -> (Vec<Binding>, BTreeMap<String, Vec<String>>) {
    let mut wanted = Vec::new();
    let mut conflicts = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for spec in bindings {
        let plugin_id = spec.plugin_id.trim();
        let command = spec.command.trim();
        let shortcut = spec.shortcut.trim();
        if plugin_id.is_empty() || command.is_empty() || shortcut.is_empty() {
            continue;
        }
        let Some((modifiers, key_code, label)) = parse(shortcut) else {
            push_conflict(&mut conflicts, plugin_id, shortcut.to_owned());
            continue;
        };
        if !seen.insert((modifiers, key_code)) {
            push_conflict(&mut conflicts, plugin_id, label);
            continue;
        }
        wanted.push(Binding {
            plugin_id: plugin_id.to_owned(),
            command: command.to_owned(),
            label,
            modifiers,
            key_code,
            focus_island: spec.focus_island.unwrap_or(false),
            capture_selection: spec.capture_selection.unwrap_or(false),
            when_apps: normalize_when_apps(spec.when_apps.as_deref()),
        });
    }
    (wanted, conflicts)
}

pub fn apply_registered(
    wanted: Vec<Binding>,
    mut register: impl FnMut(&Binding, usize) -> bool,
) -> (Vec<Binding>, BTreeMap<String, Vec<String>>) {
    let mut registered = Vec::with_capacity(wanted.len());
    let mut conflicts = BTreeMap::new();
    for binding in wanted {
        let index = registered.len();
        if register(&binding, index) {
            registered.push(binding);
        } else {
            push_conflict(&mut conflicts, &binding.plugin_id, binding.label);
        }
    }
    (registered, conflicts)
}

const FOCUSES_ISLAND: &[(&str, &str)] = &[("search", "open"), ("ask", "open")];
const CAPTURES_SELECTION: &[(&str, &str)] = &[("text-actions", "open")];
const TEXT_ACTION_PREFIX: (&str, &str) = ("actions", "text:");

pub fn selection_capture(plugin_id: &str, command: &str) -> Option<bool> {
    if CAPTURES_SELECTION.contains(&(plugin_id, command)) {
        return Some(true);
    }
    (plugin_id == TEXT_ACTION_PREFIX.0 && command.starts_with(TEXT_ACTION_PREFIX.1)).then_some(false)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FireMode {
    pub focus_island: bool,
    pub capture_selection: bool,
    pub builtin_selection: bool,
}

pub fn resolve_fire_mode(binding: &Binding) -> FireMode {
    let builtin_sel = selection_capture(&binding.plugin_id, &binding.command);
    let builtin_focus = FOCUSES_ISLAND.contains(&(binding.plugin_id.as_str(), binding.command.as_str()));
    FireMode {
        focus_island: binding.focus_island || builtin_focus || builtin_sel == Some(true),
        capture_selection: binding.capture_selection || builtin_sel.is_some(),
        builtin_selection: builtin_sel.is_some(),
    }
}

fn strip_app_suffix(value: &str) -> &str {
    let trimmed = value.trim();
    if trimmed.len() > 4 {
        let tail = &trimmed[trimmed.len() - 4..];
        if tail.eq_ignore_ascii_case(".exe") || tail.eq_ignore_ascii_case(".app") {
            return &trimmed[..trimmed.len() - 4];
        }
    }
    trimmed
}

pub fn matches_when_apps(when_apps: &[String], foreground: Option<(&str, Option<&str>)>) -> bool {
    if when_apps.is_empty() {
        return true;
    }
    let Some((name, id)) = foreground else {
        return false;
    };
    let name_stem = strip_app_suffix(name);
    let id_stem = id.map(strip_app_suffix);
    when_apps.iter().any(|pattern| {
        let pat = pattern.trim();
        if pat.is_empty() {
            return false;
        }
        let pat_stem = strip_app_suffix(pat);
        pat.eq_ignore_ascii_case(name)
            || pat_stem.eq_ignore_ascii_case(name_stem)
            || id.is_some_and(|file| pat.eq_ignore_ascii_case(file))
            || id_stem.is_some_and(|stem| pat_stem.eq_ignore_ascii_case(stem))
    })
}

#[cfg(test)]
mod tests {
    use super::{matches_when_apps, selection_capture};

    #[test]
    fn text_actions_capture_the_selection_without_taking_focus_while_the_selection_bar_takes_it() {
        assert_eq!(selection_capture("text-actions", "open"), Some(true));
        assert_eq!(selection_capture("actions", "text:local/ab12cd34"), Some(false));
        assert_eq!(selection_capture("actions", "run:local/ab12cd34"), None);
        assert_eq!(selection_capture("@someone/actions", "text:x"), None);
        assert_eq!(selection_capture("search", "open"), None);
    }

    #[test]
    fn when_app_matching_is_case_insensitive_and_ignores_platform_suffixes() {
        let apps = vec!["Code".to_owned(), "Safari.app".to_owned(), "Notion.exe".to_owned()];
        assert!(matches_when_apps(&[], None));
        assert!(!matches_when_apps(&apps, None));
        assert!(matches_when_apps(&apps, Some(("code", Some("Code.exe")))));
        assert!(matches_when_apps(&apps, Some(("Safari", Some("Safari")))));
        assert!(matches_when_apps(&apps, Some(("Notion", Some("Notion.app")))));
        assert!(!matches_when_apps(&apps, Some(("Firefox", Some("firefox.exe")))));
    }
}
