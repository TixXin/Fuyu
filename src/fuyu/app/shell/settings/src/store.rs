use std::{
    collections::{BTreeMap, BTreeSet},
    hash::{DefaultHasher, Hash, Hasher},
    ops::{Deref, DerefMut},
    path::Path,
    sync::Arc,
};

use app_kernel::{Kernel, Status};
use fuyu_api::{
    BlockKind, Manifest, Point, Setting, SettingKind, SettingsBlock, SettingsGroup, SettingsOptions,
    SettingsQuery, Words, conditions_hold, is_wanted,
};
use serde_json::Value;

use crate::{Deputy, Hook};

const ANSWERS_THROUGH: &str = "relay/v1";

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub plugin: String,
    pub title: Words,
    pub settings: Vec<Setting>,
    pub values: FormValues,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FormValues {
    current: BTreeMap<String, Value>,
    pub(crate) groups: Vec<SettingsGroup>,
    pub(crate) blocks: Vec<SettingsBlock>,
    pub(crate) running: bool,
    pub(crate) failed: bool,
    pub(crate) kept: BTreeMap<String, bool>,
    pub(crate) drafts: BTreeMap<String, Value>,
    pub(crate) read_at: Option<std::time::Instant>,
    pub(crate) queried: BTreeMap<String, SettingsQuery>,
    pub(crate) previews: BTreeMap<String, Arc<[u8]>>,
    pub(crate) version: String,
    pub(crate) results: BTreeMap<String, bool>,
    pub(crate) busy: BTreeMap<String, bool>,
}

impl FromIterator<(String, Value)> for FormValues {
    fn from_iter<T: IntoIterator<Item = (String, Value)>>(iter: T) -> Self {
        Self { current: iter.into_iter().collect(), ..Self::default() }
    }
}

impl Deref for FormValues {
    type Target = BTreeMap<String, Value>;
    fn deref(&self) -> &Self::Target { &self.current }
}

impl DerefMut for FormValues {
    fn deref_mut(&mut self) -> &mut Self::Target { &mut self.current }
}

fn previews(folder: &Path, manifest: &Manifest) -> BTreeMap<String, Arc<[u8]>> {
    let mut images = BTreeMap::new();
    let paths = manifest.settings.iter().flat_map(|s| &s.options)
        .filter_map(|opt| opt.get("preview").and_then(Value::as_str));
    for path in paths.take(64) {
        if !path.starts_with("assets/") || !path.ends_with(".svg") || path.contains(['\\', ':'])
            || path.split('/').any(|s| matches!(s, "" | "." | "..")) {
            continue;
        }
        let Ok(file) = folder.join(path).canonicalize() else { continue };
        if folder.canonicalize().is_ok_and(|root| file.starts_with(root.join("assets")))
            && file.metadata().is_ok_and(|meta| meta.is_file() && meta.len() <= 256 * 1024)
            && let Ok(svg) = std::fs::read(file) {
            images.insert(path.to_owned(), Arc::from(svg));
        }
    }
    images
}

fn blocks(manifest: &Manifest) -> Vec<SettingsBlock> {
    let mut blocks = manifest.settings_blocks.clone();
    for point in manifest.points.iter().filter(|p| p.kind == Point::Settings) {
        let section = point.extra.get("section").and_then(Value::as_str).unwrap_or_default();
        let order = point.extra.get("order").and_then(Value::as_i64).and_then(|n| i32::try_from(n).ok()).unwrap_or_default();
        if let Some(block) = blocks.iter_mut().find(|b| b.view_id == point.id) {
            block.title.get_or_insert_with(|| point.title.clone());
            if block.section.is_empty() { block.section = section.into(); }
            if let Some(target) = point.extra.get("target") {
                block.extra.insert("target".into(), target.clone());
            }
            continue;
        }
        blocks.push(SettingsBlock {
            id: point.id.clone(), kind: BlockKind::View, title: Some(point.title.clone()), help: None,
            section: section.into(), order, tone: String::new(), command: String::new(),
            confirm: None, busy_text: None, result_from: String::new(), view_id: point.id.clone(),
            watch: Vec::new(), height: point.extra.get("height").and_then(Value::as_u64).and_then(|h| u32::try_from(h).ok()),
            fallback: None, extra: point.extra.clone(),
        });
    }
    blocks
}

impl Entry {
    pub fn from_manifest(manifest: &Manifest, values: Result<BTreeMap<String, Value>, String>, running: bool) -> Self {
        let failed = values.is_err();
        let mut settings = if failed { Vec::new() } else { manifest.settings.clone() };
        let mut current = values.unwrap_or_default();
        for field in &mut settings {
            if field.kind == SettingKind::Password {
                current.remove(&field.key);
                field.default = Value::Null;
            }
        }
        Self {
            plugin: manifest.id.clone(), title: manifest.title.clone(), settings,
            values: FormValues {
                current, read_at: Some(std::time::Instant::now()), groups: manifest.settings_groups.clone(), blocks: blocks(manifest), running, failed,
                version: manifest.version.clone(), ..FormValues::default()
            },
        }
    }

    pub(crate) fn now<'a>(&'a self, setting: &'a Setting) -> &'a Value {
        self.values.get(&setting.key).unwrap_or(&setting.default)
    }

    pub(crate) fn draft<'a>(&'a self, s: &'a Setting) -> &'a Value {
        self.values.drafts.get(&s.key).unwrap_or_else(|| self.now(s))
    }

    pub(crate) fn editable(&self, s: &Setting) -> bool {
        if self.values.failed || s.kind == SettingKind::Unknown || !crate::spec::shown(s)
            || s.details().is_err() || !s.condition_problems(&self.settings).is_empty() { return false; }
        let now = |field: &Setting| self.now(field).clone();
        is_wanted(&self.settings, &s.key, &now)
            && s.disabled_if().is_ok_and(|tests| tests.is_empty() || !conditions_hold(&self.settings, &tests, &now))
            && (!s.extra.contains_key("options_from") || self.values.running && self.ready(s))
    }

    pub(crate) fn watching(&self, names: &[String]) -> Option<BTreeMap<String, Value>> {
        names.iter().map(|key| {
            let field = self.settings.iter().find(|s| s.key == *key && s.kind != SettingKind::Password)?;
            Some((key.clone(), self.now(field).clone()))
        }).collect()
    }

    pub(crate) fn revision(&self, names: &[String]) -> u64 {
        let mut hash = DefaultHasher::new();
        self.values.read_at.hash(&mut hash);
        self.values.version.hash(&mut hash);
        self.values.running.hash(&mut hash);
        for name in names {
            if let Some(field) = self.settings.iter().find(|s| s.key == *name && s.kind != SettingKind::Password) {
                field.key.hash(&mut hash);
                self.draft(field).to_string().hash(&mut hash);
            }
        }
        hash.finish()
    }

    pub fn query(&self, key: &str) -> Option<SettingsQuery> {
        let s = self.settings.iter().find(|s| s.key == key)?;
        let details = s.details().ok()?;
        if !self.values.running || self.values.failed || details.options_from.is_empty()
            || !matches!(s.kind, SettingKind::Choice | SettingKind::Select | SettingKind::Multi) { return None; }
        Some(SettingsQuery { key: key.into(), options_from: details.options_from, values: self.watching(&details.depends_on)? })
    }

    pub(crate) fn ready(&self, s: &Setting) -> bool {
        self.values.queried.get(&s.key).is_some_and(|asked| self.query(&s.key).as_ref() == Some(asked))
    }

    pub fn receive_options(&mut self, query: SettingsQuery, answer: SettingsOptions) -> bool {
        if answer.key != query.key || self.query(&query.key).as_ref() != Some(&query)
            || Setting::check_options(&answer.items).is_err() { return false; }
        let Some(s) = self.settings.iter_mut().find(|s| s.key == answer.key) else { return false };
        let mut items = answer.items;
        let selected = self.values.current.get(&s.key).unwrap_or(&s.default);
        let old: &[Value] = selected.as_array().map_or_else(|| std::slice::from_ref(selected), Vec::as_slice);
        if !selected.is_null() {
            for value in old.iter().chain(std::iter::once(&s.default).filter(|v| !v.is_array() && !v.is_null()))
                .chain(s.default.as_array().into_iter().flatten()) {
                let same = |option: &Value| crate::spec::same(option.get("value").unwrap_or(option), value);
                if !items.iter().any(same) {
                    items.push(s.options.iter().find(|option| same(option)).unwrap_or(value).clone());
                }
            }
        }
        if Setting::check_options(&items).is_err() { return false; }
        s.options = items;
        self.values.queried.insert(answer.key, query);
        true
    }
}

pub trait Store: Send + Sync + 'static {
    fn read(&self) -> Vec<Entry>;

    fn write(&self, plugin: &str, key: &str, value: Option<Value>) -> Result<(), String>;

    fn deputy(&self) -> Deputy;

    fn choose_deputy(&self, plugin: Option<&str>) -> Result<(), String>;

    fn hooks(&self) -> Vec<Hook>;

    fn choose_hooks(&self, agent: &str, plugin: &str) -> Result<(), String>;
}

impl Store for Kernel {
    fn read(&self) -> Vec<Entry> {
        let plugins = self.plugins();
        let targets: BTreeSet<_> = plugins.iter().filter_map(|p| p.manifest.as_ref())
            .flat_map(|manifest| &manifest.points)
            .filter(|point| point.kind == Point::Settings)
            .filter_map(|p| p.extra.get("target").and_then(Value::as_str).map(str::to_owned))
            .collect();
        plugins.into_iter()
            .filter_map(|plugin| {
                let running = crate::desk::available(&plugin)
                    && matches!(plugin.status, Status::Running | Status::Idle | Status::Starting);
                let manifest = plugin.manifest?;
                if !targets.contains(&manifest.id) && manifest.settings.is_empty() && manifest.settings_blocks.is_empty()
                    && !manifest.points.iter().any(|p| p.kind == Point::Settings) { return None; }
                let mut entry = Entry::from_manifest(&manifest, self.settings(&plugin.id), running);
                entry.values.previews = previews(&plugin.folder, &manifest);
                Some(entry)
            })
            .collect()
    }

    fn write(&self, plugin: &str, key: &str, value: Option<Value>) -> Result<(), String> {
        let manifest = self.plugins().into_iter().find(|p| p.id.as_ref() == plugin)
            .and_then(|p| p.manifest).ok_or("插件未安装 / plugin not installed")?;
        let field = manifest.settings.iter().find(|s| s.key == key).ok_or("未知设置 / unknown setting")?;
        if matches!(field.kind, SettingKind::Password | SettingKind::Unknown)
            || value.as_ref().is_some_and(|v| !field.accepts(v)) {
            return Err("设置值不对 / invalid setting value".into());
        }
        self.set(plugin, key, value)
    }

    fn deputy(&self) -> Deputy {
        Deputy {
            chosen: Kernel::deputy(self).map(|id| id.to_string()),
            lapsed: self.lapsed_deputy().map(|id| {
                let mut all = self.plugins().into_iter().filter(|plugin| plugin.id == id);
                let manifest = all.next().and_then(|plugin| plugin.manifest);
                let title = manifest.map(|manifest| manifest.title.clone());
                title.unwrap_or_else(|| Words { zh: id.to_string(), en: id.to_string() })
            }),
            able: self
                .plugins()
                .into_iter()
                .filter(crate::desk::available)
                .filter_map(|plugin| {
                    let manifest = plugin.manifest?;
                    manifest
                        .uses
                        .iter()
                        .any(|used| used == ANSWERS_THROUGH)
                        .then(|| (plugin.id.to_string(), manifest.title.clone()))
                })
                .collect(),
        }
    }

    fn choose_deputy(&self, plugin: Option<&str>) -> Result<(), String> {
        Kernel::choose_deputy(self, plugin)
    }

    fn hooks(&self) -> Vec<Hook> {
        let titles: BTreeMap<String, Words> = self
            .plugins()
            .into_iter()
            .filter_map(|plugin| Some((plugin.id.to_string(), plugin.manifest?.title.clone())))
            .collect();
        Kernel::hooks(self)
            .into_iter()
            .map(|hooked| Hook {
                agent: hooked.agent,
                taker: hooked.taker.map(|id| id.to_string()),
                able: hooked
                    .able
                    .iter()
                    .filter_map(|id| {
                        let id = id.to_string();
                        titles.get(&id).map(|title| (id.clone(), title.clone()))
                    })
                    .collect(),
            })
            .collect()
    }

    fn choose_hooks(&self, agent: &str, plugin: &str) -> Result<(), String> {
        Kernel::choose_hooks(self, agent, plugin)
    }
}
