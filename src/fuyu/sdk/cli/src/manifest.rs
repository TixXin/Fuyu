use std::collections::BTreeSet;
use std::path::Path;

use fuyu_api::Manifest;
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
    for scheme in &manifest.open_schemes {
        if !scheme.starts_with(|c: char| c.is_ascii_lowercase()) || !scheme.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "+-.".contains(c)) {
            found.push(format!("open_schemes 只写协议名，小写、不带冒号 / open_schemes takes bare lowercase names: {scheme}"));
        }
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
    found
}

fn slug(part: &str) -> bool {
    !part.is_empty() && part.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

pub fn to_toml(manifest: &Manifest) -> Result<String, Failed> {
    toml::to_string_pretty(manifest).map_err(|error| Failed(format!("plugin.toml: {error}")))
}
