use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    hash::{DefaultHasher, Hash, Hasher},
    ops::{Deref, DerefMut},
    path::Path,
    sync::Arc,
};

use app_kernel::{Kernel, Plugin, SettingIssue, Status, paths_fit};
use fuyu_api::{
    BlockKind, Manifest, Point, Setting, SettingKind, SettingsBlock, SettingsGroup, SettingsOptions,
    SettingsQuery, Words, conditions_hold, is_wanted,
};
use serde_json::Value;

use crate::{Deputy, Hook, PluginPatchError};

mod read_owner;
#[cfg(test)]
mod tests;

pub(crate) use read_owner::ReadOwner;
use read_owner::ManifestSource;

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
    pub(crate) read_owner: ReadOwner,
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
    pub fn from_manifest<'a>(
        manifest: impl Into<ManifestSource<'a>>, values: Result<BTreeMap<String, Value>, String>, running: bool,
    ) -> Self {
        let source = manifest.into();
        let blocks = blocks(source.manifest);
        Self::with_blocks(source, values.ok(), running, blocks)
    }

    fn with_blocks(
        source: ManifestSource<'_>,
        values: Option<BTreeMap<String, Value>>,
        running: bool,
        blocks: Vec<SettingsBlock>,
    ) -> Self {
        let ManifestSource { manifest, owner } = source;
        let failed = values.is_none();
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
                current, read_at: Some(std::time::Instant::now()), groups: manifest.settings_groups.clone(), blocks, running, failed,
                read_owner: owner, version: manifest.version.clone(), ..FormValues::default()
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
            && (!s.extra.contains_key("options_from") || self.ready(s) && self.has_choice_action(s))
    }

    pub(crate) fn has_choice_action(&self, s: &Setting) -> bool {
        let current = self.now(s);
        !s.options.is_empty()
            || !s.default.is_null() && !crate::spec::same(current, &s.default)
            || s.kind == SettingKind::Multi && current.as_array().is_some_and(|items| !items.is_empty())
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
        Some(SettingsQuery {
            key: key.into(), options_from: details.options_from,
            values: self.watching(&details.depends_on)?, query: String::new(),
        })
    }

    pub(crate) fn ready(&self, s: &Setting) -> bool {
        self.values.queried.get(&s.key).is_some_and(|asked| self.query(&s.key).as_ref() == Some(asked))
    }

    pub(crate) fn set_current(&mut self, key: &str, value: Value) {
        for field in &mut self.settings {
            if self.values.queried.is_empty() { break; }
            let dependency = self.values.queried.get(&field.key).and_then(|query| query.values.get(key));
            if dependency.is_some_and(|old| old != &value) {
                self.values.queried.remove(&field.key);
                self.values.results.remove(&field.key);
                field.options.clear();
            }
        }
        self.values.insert(key.to_owned(), value);
    }

    pub(crate) fn suggests(&self, key: &str) -> bool {
        self.settings.iter().find(|s| s.key == key)
            .is_some_and(|s| s.details().is_ok_and(|d| d.searchable && !d.options_from.is_empty()))
    }

    pub(crate) fn add_options(&mut self, key: &str, items: &[Value]) {
        const KEPT: usize = 500;
        let Some(s) = self.settings.iter_mut().find(|s| s.key == key) else { return };
        if s.options.len() + items.len() > KEPT {
            let now = self.values.get(key).unwrap_or(&s.default);
            let held = now.as_array().map_or_else(|| std::slice::from_ref(now), Vec::as_slice);
            s.options.retain(|item| held.contains(item.get("value").unwrap_or(item)));
        }
        for item in items {
            let value = item.get("value").unwrap_or(item);
            match s.options.iter_mut().find(|old| old.get("value").unwrap_or(old) == value) {
                Some(old) => old.clone_from(item),
                None => s.options.push(item.clone()),
            }
        }
    }

    pub fn receive_options(&mut self, query: SettingsQuery, answer: SettingsOptions) -> bool {
        if answer.key != query.key || self.query(&query.key).as_ref() != Some(&query)
            || Setting::check_options(&answer.items).is_err() { return false; }
        let Some(s) = self.settings.iter_mut().find(|s| s.key == answer.key) else { return false };
        s.options = answer.items;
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

fn target(block: &SettingsBlock) -> Option<&str> {
    block.extra.get("target").and_then(Value::as_str).filter(|id| *id != "self")
}

pub(crate) struct Declaration<'a> {
    pub plugin: &'a Plugin,
    pub manifest: &'a Arc<Manifest>,
    blocks: Vec<SettingsBlock>,
}

impl Declaration<'_> {
    pub fn entry(self, values: Option<BTreeMap<String, Value>>) -> Entry {
        let running = crate::desk::available(self.plugin)
            && matches!(self.plugin.status, Status::Running | Status::Idle | Status::Starting);
        let mut entry = Entry::with_blocks(self.manifest.into(), values, running, self.blocks);
        entry.values.previews = previews(&self.plugin.folder, self.manifest);
        entry
    }
}

pub(crate) fn declarations(plugins: &[Plugin]) -> Vec<Declaration<'_>> {
    let mut targets = BTreeSet::new();
    let mut declared: Vec<_> = plugins.iter().filter_map(|plugin| {
        let manifest = plugin.manifest.as_ref()?;
        let blocks = blocks(manifest);
        targets.extend(blocks.iter().filter_map(target).map(str::to_owned));
        Some(Declaration { plugin, manifest, blocks })
    }).collect();
    declared.retain(|item| {
        !item.manifest.settings.is_empty() || !item.blocks.is_empty() || targets.contains(&item.manifest.id)
    });
    declared
}

pub(crate) fn read_entries(
    plugins: &[Plugin],
    mut read: impl FnMut(&str) -> Result<BTreeMap<String, Value>, String>,
) -> Vec<Entry> {
    declarations(plugins).into_iter().map(|item| {
        let values = read(&item.plugin.id).ok();
        item.entry(values)
    }).collect()
}

fn lists_field(entry: &Entry) -> bool {
    let mut visible = Cow::Borrowed(entry.settings.as_slice());
    for (index, field) in entry.settings.iter().enumerate() {
        if !field.systems.is_empty() && !crate::spec::shown(field) {
            visible.to_mut()[index].extra.insert("hidden".into(), Value::Bool(true));
        }
    }
    entry.settings.iter().any(|field| {
        crate::spec::shown(field) && (!field.condition_problems(&entry.settings).is_empty()
            || is_wanted(&visible, &field.key, &|s| entry.now(s).clone()))
    })
}

fn lists_block(owner: &Entry, block: &SettingsBlock) -> bool {
    let Ok(tests) = block.show_if() else { return true };
    tests.iter().any(|test| {
        !owner.settings.iter().any(|s| s.key == test.key && s.kind != SettingKind::Password)
    }) || conditions_hold(&owner.settings, &tests, &|s| owner.now(s).clone())
}

pub(crate) fn settings_pages(entries: &[Entry]) -> BTreeSet<String> {
    let readable: BTreeSet<_> = entries.iter().filter(|e| !e.values.failed)
        .map(|e| e.plugin.as_str()).collect();
    let mut pages = BTreeSet::new();
    for owner in entries {
        if owner.values.failed || lists_field(owner) {
            pages.insert(owner.plugin.clone());
        }
        if owner.values.failed { continue; }
        for block in &owner.values.blocks {
            if !lists_block(owner, block) { continue; }
            let page = target(block).filter(|id| readable.contains(*id)).unwrap_or(&owner.plugin);
            pages.insert(page.to_owned());
        }
    }
    pages
}

fn check_write(plugins: &[Plugin], plugin: &str, key: &str, value: Option<&Value>) -> Result<(), &'static str> {
    let installed = plugins.iter().find(|p| p.id.as_ref() == plugin)
        .ok_or("插件未安装 / Plugin not installed")?;
    let manifest = installed.manifest.as_deref().ok_or("读不到插件清单 / Plugin manifest unavailable")?;
    if matches!(installed.status, Status::Updating) || manifest.id != plugin || manifest.version != installed.version {
        return Err("插件正在变更，请刷新后重试 / Plugin changed. Refresh and retry.");
    }
    let field = manifest.settings.iter().find(|s| s.key == key).ok_or("未知设置 / Unknown setting")?;
    check_write_value(field, value).map_err(|error| match error {
        PluginPatchError::InvalidPath => "路径不符合要求 / Invalid path",
        _ => "设置值不符合当前清单 / Invalid value for the current setting",
    })
}

pub(crate) fn check_write_value(field: &Setting, value: Option<&Value>) -> Result<(), PluginPatchError> {
    if field.kind == SettingKind::Password {
        return Err(PluginPatchError::Invalid(SettingIssue::Protected));
    }
    if field.kind == SettingKind::Unknown {
        return Err(PluginPatchError::Invalid(SettingIssue::InvalidDeclaration));
    }
    if value.is_some_and(|v| !field.accepts(v)) {
        return Err(PluginPatchError::Invalid(SettingIssue::InvalidValue));
    }
    if value.is_some_and(|v| !paths_fit(field, v)) {
        return Err(PluginPatchError::InvalidPath);
    }
    Ok(())
}

impl Store for Kernel {
    fn read(&self) -> Vec<Entry> {
        read_entries(&self.plugins(), |id| self.settings(id))
    }

    fn write(&self, plugin: &str, key: &str, value: Option<Value>) -> Result<(), String> {
        check_write(&self.plugins(), plugin, key, value.as_ref())?;
        Kernel::set(self, plugin, key, value)
            .map_err(|_| "插件设置保存失败，请刷新后重试 / Could not save plugin settings. Refresh and retry.".to_owned())
    }

    fn deputy(&self) -> Deputy {
        deputy(self, &self.plugins())
    }

    fn choose_deputy(&self, plugin: Option<&str>) -> Result<(), String> {
        Kernel::choose_deputy(self, plugin)
    }

    fn hooks(&self) -> Vec<Hook> {
        hooks(self, &self.plugins())
    }

    fn choose_hooks(&self, agent: &str, plugin: &str) -> Result<(), String> {
        Kernel::choose_hooks(self, agent, plugin)
    }
}

pub(crate) fn deputy(kernel: &Kernel, plugins: &[Plugin]) -> Deputy {
    Deputy {
        chosen: kernel.deputy().map(|id| id.to_string()),
        lapsed: kernel.lapsed_deputy().map(|id| {
            plugins.iter().find(|plugin| plugin.id == id)
                .and_then(|plugin| plugin.manifest.as_ref())
                .map(|manifest| manifest.title.clone())
                .unwrap_or_else(|| Words::new(id.to_string(), id.to_string()))
        }),
        able: plugins.iter().filter(|plugin| crate::desk::available(plugin))
            .filter_map(|plugin| {
                let manifest = plugin.manifest.as_ref()?;
                manifest.uses.iter().any(|used| used == ANSWERS_THROUGH)
                    .then(|| (plugin.id.to_string(), manifest.title.clone()))
            })
            .collect(),
    }
}

pub(crate) fn hooks(kernel: &Kernel, plugins: &[Plugin]) -> Vec<Hook> {
    let titles: BTreeMap<_, _> = plugins.iter()
        .filter_map(|plugin| Some((plugin.id.as_ref(), &plugin.manifest.as_ref()?.title)))
        .collect();
    kernel.hooks().into_iter().map(|hooked| Hook {
        agent: hooked.agent,
        taker: hooked.taker.map(|id| id.to_string()),
        able: hooked.able.iter().filter_map(|id| {
            titles.get(id.as_ref()).map(|&title| (id.to_string(), title.clone()))
        }).collect(),
    }).collect()
}
