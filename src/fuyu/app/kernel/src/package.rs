use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::Arc,
};

use fuyu_api::{Manifest, PluginRuntime, Point};
use serde_json::Value;

use crate::{InstallError, board::most, files, names, needed};

pub const MANIFEST: &str = "plugin.toml";
pub const CODE: &str = "plugin.wasm";
const NODE_CODE: &str = "plugin.mjs";
const NODE_LIMIT: u64 = 5 << 20;
const MEMORY_MOST: u32 = 512;

#[derive(Debug, Clone)]
pub struct Package {
    pub id: Arc<str>,
    pub manifest: Arc<Manifest>,
    pub folder: PathBuf,
    pub code: Option<PathBuf>,
}

impl Package {
    pub fn read(folder: &Path) -> Result<Self, String> {
        Self::read_for_install(folder).map_err(InstallError::message)
    }

    pub fn read_for_install(folder: &Path) -> Result<Self, InstallError> {
        let path = folder.join(MANIFEST);
        let bytes = files::read(&path)
            .map_err(|error| format!("{}: {error}", path.display()))?
            .ok_or_else(|| InstallError::Refused(format!("{} is missing", path.display())))?;
        Self::parse(folder, &bytes).map_err(InstallError::Refused)
    }

    fn parse(folder: &Path, bytes: &[u8]) -> Result<Self, String> {
        let text = std::str::from_utf8(bytes).map_err(|_| format!("{MANIFEST} is not UTF-8"))?;
        let manifest: Manifest =
            toml::from_str(text).map_err(|error| format!("{MANIFEST}: {error}"))?;
        let found = problems(&manifest);
        if !found.is_empty() {
            return Err(found.join("; "));
        }
        let code = entry(folder, &manifest)?;
        Ok(Self {
            id: Arc::from(manifest.id.as_str()),
            code,
            manifest: Arc::new(manifest),
            folder: folder.to_owned(),
        })
    }

    pub(crate) fn installed(folder: &Path, id: &str, runtime: PluginRuntime) -> Result<Self, String> {
        let package = Self::read(folder)?;
        if *package.id != *id {
            return Err(format!("its folder holds {}", package.id));
        }
        if package.manifest.runtime != runtime {
            return Err(format!(
                "{id}: 已装名单与清单的插件类型不符 / runtime mismatch: {} vs {}",
                runtime.as_str(),
                package.manifest.runtime.as_str()
            ));
        }
        Ok(package)
    }

    pub fn runs_here(&self) -> bool {
        let systems = &self.manifest.systems;
        let here = if cfg!(windows) { "windows" } else { "macos" };
        systems.is_empty() || systems.iter().any(|system| system == here)
    }

    pub fn listens(&self) -> impl Iterator<Item = &str> {
        self.words("listens")
    }

    pub fn hooks(&self) -> impl Iterator<Item = &str> {
        self.words("hooks")
    }

    fn words(&self, key: &str) -> impl Iterator<Item = &str> {
        let words = self.manifest.extra.get(key).and_then(Value::as_array);
        words.into_iter().flatten().filter_map(Value::as_str)
    }

    pub fn is_cache(&self, inner: &Path) -> bool {
        let caches = self.manifest.extra.get("cache").and_then(Value::as_array);
        caches.is_some_and(|caches| {
            caches
                .iter()
                .filter_map(Value::as_str)
                .any(|cache| inner == Path::new(cache.trim_end_matches('/')))
        })
    }

    pub fn settings(&self, set: &BTreeMap<String, Value>) -> BTreeMap<String, Value> {
        let mut all = self.manifest.defaults();
        for (key, value) in &mut all {
            if let Some(chosen) = set.get(key) {
                value.clone_from(chosen);
            }
        }
        all
    }
}

fn entry(folder: &Path, manifest: &Manifest) -> Result<Option<PathBuf>, String> {
    let (name, other) = match manifest.runtime {
        PluginRuntime::Rust => (CODE, NODE_CODE),
        PluginRuntime::Node => (NODE_CODE, CODE),
    };
    let metadata = |file: &str| match folder.join(file).symlink_metadata() {
        Ok(info) => Ok(Some(info)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{file}: {error}")),
    };
    if metadata(other)?.is_some() {
        return Err(format!("入口与类型不符 / runtime {} only accepts {name}, found {other}", manifest.runtime.as_str()));
    }
    let Some(info) = metadata(name)? else {
        let resources = ["themes", "fonts", "sounds", "mascots"]
            .iter()
            .any(|key| manifest.extra.get(*key).and_then(Value::as_array).is_some_and(|items| !items.is_empty()));
        if resources && manifest.provides.is_empty() && manifest.commands.is_empty()
            && manifest.points.is_empty() && !manifest.extra.contains_key("hooks")
            && !manifest.extra.contains_key("listens")
        {
            return Ok(None);
        }
        return Err(format!("缺少入口 / missing {name}"));
    };
    if !info.is_file() {
        return Err(format!("入口必须是普通文件 / {name} must be a regular file"));
    }
    if name == NODE_CODE && info.len() > NODE_LIMIT {
        return Err(format!("{name} 超过 5 MiB / exceeds 5 MiB"));
    }
    Ok(Some(folder.join(name)))
}

fn twice<'a>(names: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let mut seen = BTreeSet::new();
    names.into_iter().find(|name| !seen.insert(*name))
}

pub fn problems(manifest: &Manifest) -> Vec<String> {
    let mut found = Vec::new();
    if !names::is_plugin_id(&manifest.id) {
        found.push(format!("{} is not a plugin id", manifest.id));
    }
    if !names::is_version(&manifest.version) {
        found.push(format!("{} is not a version", manifest.version));
    }
    if manifest.memory_mb == 0 || manifest.memory_mb > MEMORY_MOST {
        found.push(format!("memory_mb has to be 1 to {MEMORY_MOST}"));
    }
    for point in Point::ALL {
        let count = manifest
            .points
            .iter()
            .filter(|entry| entry.kind == *point)
            .count();
        if *point != Point::Banner && count > most(*point) {
            found.push(format!("{} takes {} at most", point.name(), most(*point)));
        }
        let ids = manifest
            .points
            .iter()
            .filter(|entry| entry.kind == *point)
            .map(|entry| entry.id.as_str());
        if let Some(id) = twice(ids) {
            found.push(format!("{} has two entries called {id}", point.name()));
        }
    }
    for entry in manifest.points.iter().filter(|entry| entry.kind == Point::Widget) {
        let sized = |size: &Value| matches!(size.as_str(), Some("s" | "m" | "l" | "w"));
        let sizes = entry.extra.get("sizes");
        if sizes.is_some_and(|sizes| !sizes.as_array().is_some_and(|sizes| sizes.iter().all(sized))) {
            found.push(format!("sizes of {} has to be a list of s, m, l and w", entry.id));
        }
        for key in ["settings", "card_settings"] {
            if entry.extra.get(key).is_some_and(|value| !value.is_boolean()) {
                found.push(format!("{key} of {} has to be true or false", entry.id));
            }
        }
    }
    if let Some(key) = twice(manifest.settings.iter().map(|setting| setting.key.as_str())) {
        found.push(format!("two settings are called {key}"));
    }
    if let Some(id) = twice(manifest.commands.iter().map(|command| command.id.as_str())) {
        found.push(format!("two commands are called {id}"));
    }
    found.extend(manifest.delivery_problems());
    for command in &manifest.commands {
        for link in &command.opens_links {
            if !valid_link(link) {
                found.push(format!("command {} has invalid opens_links entry {link:?}", command.id));
            }
        }
        for file in &command.opens_files {
            if !valid_file(file) {
                found.push(format!("command {} has invalid opens_files entry {file:?}", command.id));
            }
        }
    }
    if let Some(name) = twice(manifest.provides.iter().map(String::as_str)) {
        found.push(format!("{name} is provided twice"));
    }
    found.extend(needed::problems(manifest));
    found.extend(manifest.family_problems());
    found.extend(manifest.wants_problems());
    found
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

#[cfg(test)]
mod tests {
    use super::*;

    fn said(points: &str) -> Vec<String> {
        let text = format!("id = \"@a/b\"\nversion = \"1.0.0\"\nlicense = \"MIT\"\nicon = \"i\"\npoints = [{points}]\n[title]\nzh = \"a\"\nen = \"a\"\n[summary]\nzh = \"a\"\nen = \"a\"\n");
        problems(&toml::from_str(&text).unwrap())
    }

    fn said_commands(commands: &str) -> Vec<String> {
        let text = format!("id = \"@a/b\"\nversion = \"1.0.0\"\nlicense = \"MIT\"\nicon = \"i\"\ncommands = [{commands}]\n[title]\nzh = \"a\"\nen = \"a\"\n[summary]\nzh = \"a\"\nen = \"a\"\n");
        problems(&toml::from_str(&text).unwrap())
    }

    fn widget(id: usize, more: &str) -> String {
        format!("{{ kind = \"widget/v2\", id = \"w{id}\", title = {{ zh = \"a\", en = \"a\" }}{more} }}")
    }

    #[test]
    fn a_widget_names_sizes_the_board_has_and_a_plugin_has_eight_at_most() {
        assert!(said(&widget(0, ", sizes = [\"s\", \"w\"], settings = true")).is_empty());
        assert!(said(&widget(0, ", sizes = []")).is_empty());
        assert_eq!(said(&widget(0, ", sizes = [\"xl\"], settings = 1")).len(), 2);
        assert_eq!(said(&widget(0, ", sizes = \"s\"")).len(), 1);
        let many = |count: usize| (0..count).map(|id| widget(id, "")).collect::<Vec<_>>().join(", ");
        assert!(said(&many(8)).is_empty());
        assert_eq!(said(&many(9)), ["widget/v2 takes 8 at most"]);
    }

    #[test]
    fn command_opens_links_and_opens_files_are_checked_and_report_their_field() {
        let ok = r#"{ id = "imp", title = { zh = "导", en = "Import" }, opens_links = ["action/import", "action/other/"], opens_files = [".fuyuaction", ".fuyu-action.json", ".fuyu"] }"#;
        assert!(said_commands(ok).is_empty());

        let old = r#"{ id = "open", title = { zh = "开", en = "Open" } }"#;
        assert!(said_commands(old).is_empty());

        let bad_links = r#"{ id = "imp", title = { zh = "导", en = "Import" }, opens_links = ["", "/", "action/import?d=1", "action/import#x", "action import", "action\timport", "fuyu://action/import"] }"#;
        let found = said_commands(bad_links);
        assert_eq!(found.len(), 7, "{found:?}");
        assert!(found.iter().all(|line| line.contains("opens_links")), "{found:?}");

        let bad_files = r#"{ id = "imp", title = { zh = "导", en = "Import" }, opens_files = ["", "fuyuaction", ".", "..", ".a.", ".a/b", ".a\\b", ".a b"] }"#;
        let found = said_commands(bad_files);
        assert_eq!(found.len(), 8, "{found:?}");
        assert!(found.iter().all(|line| line.contains("opens_files")), "{found:?}");
    }
}
