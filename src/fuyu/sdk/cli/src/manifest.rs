use std::collections::BTreeSet;
use std::path::Path;

use fuyu_api::{Manifest, Point, Setting, SettingKind, SettingsBlock, SettingsGroup};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::Failed;

mod menu;

pub fn manifest_of(package: &Value) -> Result<Manifest, Failed> {
    let name = package["name"].as_str().unwrap_or_default();
    let Some(written) = package["metadata"]["fuyu"].as_object() else {
        return Err(Failed(format!("{name}: Cargo.toml 里没有 [package.metadata.fuyu] / missing [package.metadata.fuyu]")));
    };
    let mut fields: Map<String, Value> = written.clone();
    for key in ["version", "license", "repository"] {
        if let Some(value) = package[key].as_str() {
            fields.insert(key.to_owned(), value.into());
        }
    }
    for (part, parse) in [
        ("settings", check_items::<Setting> as fn(&Value, &str) -> Result<(), String>),
        ("settings_groups", check_items::<SettingsGroup>),
        ("settings_blocks", check_items::<SettingsBlock>),
    ] {
        if let Some(items) = fields.get(part) {
            parse(items, part).map_err(|why| Failed(format!("{name}: Cargo.toml [package.metadata.fuyu].{why}")))?;
        }
    }
    let mut manifest: Manifest = serde_json::from_value(Value::Object(fields))
        .map_err(|error| Failed(format!("{name}: Cargo.toml [package.metadata.fuyu] {error}")))?;
    let extended = !manifest.settings_groups.is_empty() || !manifest.settings_blocks.is_empty()
        || manifest.settings.iter().any(|s| ["item_fields", "multiple", "secret_id", "options_from", "show_any", "disabled_if"]
            .iter().any(|key| s.extra.contains_key(*key)));
    if extended {
        manifest.extra.entry("min_fuyu".into()).or_insert_with(|| env!("CARGO_PKG_VERSION").into());
    }
    Ok(manifest)
}

fn check_items<T: DeserializeOwned>(items: &Value, part: &str) -> Result<(), String> {
    let items = items.as_array().ok_or_else(|| format!("{part} 需要列表 / expected an array"))?;
    for (index, item) in items.iter().enumerate() {
        let at = format!("{part}[{index}]");
        for field in ["title", "help", "fallback", "confirm", "busy_text", "disabled_reason", "unit", "placeholder"] {
            if let Some(text) = item.get(field) {
                for lang in ["zh", "en"] {
                    if text.get(lang).and_then(Value::as_str).is_none() {
                        return Err(format!("{at}.{field}.{lang} 缺翻译 / missing translation"));
                    }
                }
            }
        }
        if let Some(columns) = item.get("item_fields") {
            check_items::<Setting>(columns, &format!("{at}.item_fields"))?;
        }
        serde_json::from_value::<T>(item.clone()).map_err(|error| format!("{at}: {error}"))?;
    }
    Ok(())
}

pub fn problems(manifest: &Manifest, dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let id_ok = manifest.id.strip_prefix('@').and_then(|rest| rest.split_once('/')).is_some_and(|(author, name)| slug(author) && slug(name));
    if !id_ok {
        found.push(format!("id 要写成 @作者/名字（小写字母、数字、连字符） / id must be @author/name: {}", manifest.id));
    }
    for (what, words) in [("title", &manifest.title), ("summary", &manifest.summary)] {
        if words.zh.is_empty() || words.en.is_empty() {
            found.push(format!("{what} 中英都要写 / {what} needs both zh and en"));
        }
    }
    if !dir.join(&manifest.icon).is_file() {
        found.push(format!("找不到图标 / icon not found: {}", manifest.icon));
    }
    if manifest.categories.is_empty() {
        found.push("categories 至少写一个 / categories is empty".to_owned());
    }
    let mut seen = BTreeSet::new();
    let points = manifest.points.iter().map(|point| (point.kind.name(), point.id.as_str()));
    let commands = manifest.commands.iter().map(|command| ("command", command.id.as_str()));
    for (kind, id) in points.chain(commands) {
        if !seen.insert((kind, id)) {
            found.push(format!("重复了 / listed twice: {kind} {id}"));
        }
    }
    for point in &manifest.points {
        if point.kind == Point::Unknown {
            found.push(format!("接入点类型不认识 / unknown point kind: {}", point.id));
        }
    }
    let mut settings = manifest.settings_problems();
    check_settings(&manifest.settings, "settings", dir, &mut settings);
    found.extend(settings.into_iter().map(|why| {
        if let Some((path, condition)) = why.split_once(": ")
            && path.starts_with("settings[") && condition.starts_with("设置 ")
        {
            return format!("{condition} (Cargo.toml [package.metadata.fuyu].{path})");
        }
        format!("Cargo.toml [package.metadata.fuyu].{why}")
    }));
    found.extend(manifest.delivery_problems());
    found.extend(manifest.action_extensions().problems);
    found.extend(manifest.family_problems());
    found.extend(manifest.wants_problems());
    found.extend(manifest.page_problems(dir));
    menu::check(manifest, &mut found);
    for command in &manifest.commands {
        for link in &command.opens_links {
            if !valid_link(link) {
                found.push(format!("命令 {} 的 opens_links 写得不对 / command {} has invalid opens_links: {link:?}", command.id, command.id));
            }
        }
        for file in &command.opens_files {
            if !valid_file(file) {
                found.push(format!("命令 {} 的 opens_files 写得不对 / command {} has invalid opens_files: {file:?}", command.id, command.id));
            }
        }
    }
    found
}

fn check_settings(fields: &[Setting], prefix: &str, dir: &Path, errors: &mut Vec<String>) {
    for (i, field) in fields.iter().enumerate() {
        let at = format!("{prefix}[{i}]");
        if field.kind == SettingKind::Unknown {
            errors.push(format!("{at}.kind 设置类型不认识 / unknown setting kind: {}", field.key));
        }
        for (j, item) in field.options.iter().enumerate() {
            if let Some(path) = item.get("preview").and_then(Value::as_str) {
                let inside = path.starts_with("assets/") && !path.contains(['\\', ':'])
                    && path.split('/').all(|part| !matches!(part, "" | "." | ".."));
                if !inside || !dir.join(path).is_file() {
                    errors.push(format!("{at}.options[{j}].preview 包内找不到图片 / image not in package"));
                }
            }
        }
        if let Ok(d) = field.details() && !d.item_fields.is_empty() {
            check_settings(&d.item_fields, &format!("{at}.item_fields"), dir, errors);
        }
    }
}

fn valid_link(link: &str) -> bool {
    let trimmed = link.trim_end_matches('/');
    !trimmed.is_empty()
        && !trimmed.starts_with('/')
        && !trimmed.contains("://")
        && !link.chars().any(|c| matches!(c, '?' | '#') || c.is_whitespace() || c.is_control())
}

fn valid_file(file: &str) -> bool {
    file.strip_prefix('.').is_some_and(|rest| {
        !rest.is_empty()
            && !rest.ends_with('.')
            && !rest.chars().all(|c| c == '.')
            && !file.chars().any(|c| matches!(c, '/' | '\\' | '?' | '#') || c.is_whitespace() || c.is_control())
    })
}

fn slug(part: &str) -> bool {
    !part.is_empty() && part.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

pub fn to_toml(manifest: &Manifest) -> Result<String, Failed> {
    toml::to_string_pretty(manifest).map_err(|error| Failed(format!("plugin.toml: {error}")))
}
