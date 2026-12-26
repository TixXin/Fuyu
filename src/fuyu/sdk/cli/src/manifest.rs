use std::collections::BTreeSet;
use std::path::Path;

use fuyu_api::{Manifest, Point, Setting, SettingKind, ShowIf, goes_round};
use serde_json::{Map, Value};

use crate::Failed;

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
    serde_json::from_value(Value::Object(fields)).map_err(|error| Failed(format!("{name}: [package.metadata.fuyu] {error}")))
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
    let settings = manifest.settings.iter().map(|setting| ("setting", setting.key.as_str()));
    for (kind, id) in points.chain(commands).chain(settings) {
        if !seen.insert((kind, id)) {
            found.push(format!("重复了 / listed twice: {kind} {id}"));
        }
    }
    for point in &manifest.points {
        if point.kind == Point::Unknown {
            found.push(format!("接入点类型不认识 / unknown point kind: {}", point.id));
        }
    }
    for setting in &manifest.settings {
        if setting.kind == SettingKind::Unknown {
            found.push(format!("设置类型不认识 / unknown setting kind: {}", setting.key));
        }
        found.extend(condition_problems(&manifest.settings, setting));
    }
    found.extend(manifest.delivery_problems());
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

fn condition_problems(settings: &[Setting], setting: &Setting) -> Vec<String> {
    let key = &setting.key;
    let asked = match setting.show_if() {
        Ok(asked) => asked,
        Err(why) => return vec![format!("设置 {key} 的 show_if 读不懂 / show_if of setting {key}: {why}")],
    };
    let mut found = Vec::new();
    for one in &asked {
        if one.key == *key {
            found.push(format!("设置 {key} 的 show_if 指着自己 / show_if of setting {key} asks for itself"));
        } else if let Some(on) = settings.iter().find(|on| on.key == one.key) {
            found.extend(one.is.iter().filter_map(|is| value_problem(key, on, is)));
        } else {
            found.push(format!("设置 {key} 的 show_if 里没有这个键 / show_if of setting {key} asks for an unknown key: {}", one.key));
        }
    }
    if found.is_empty() && goes_round(settings, key) {
        found.push(format!("设置 {key} 的 show_if 绕成了圈 / show_if of setting {key} goes round in a circle"));
    }
    found
}

fn value_problem(key: &str, on: &Setting, is: &Value) -> Option<String> {
    let other = &on.key;
    let fits = match on.kind {
        SettingKind::Choice | SettingKind::Select | SettingKind::Multi => {
            let offers = |option: &Value| ShowIf { key: String::new(), is: vec![is.clone()] }.holds(option.get("value").unwrap_or(option));
            if !on.options.iter().any(offers) {
                return Some(format!("设置 {key} 的 show_if：{other} 没有这个选项 / show_if of setting {key}: {other} has no such option: {is}"));
            }
            true
        }
        SettingKind::Toggle => is.is_boolean(),
        SettingKind::Number | SettingKind::Slider => is.is_number(),
        SettingKind::Weekday => is.as_f64().is_some_and(|day| (1.0..=7.0).contains(&day) && day.fract() == 0.0),
        _ => is.is_string(),
    };
    (!fits).then(|| format!("设置 {key} 的 show_if：{other} 不会是这个值 / show_if of setting {key}: {other} can never be {is}"))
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
