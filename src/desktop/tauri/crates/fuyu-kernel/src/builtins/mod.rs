pub mod builtins_file;
pub mod recovery;
mod soundness;

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, OnceLock, PoisonError},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use fuyu_base::user_error::UserError;
use crate::plugin_kernel::builtin_migration::{self, MigrationSnapshot, STAGE_ENV_VAR};
use recovery::{Reading, Resolved, Switch, Switches, SWITCHES_FILE};

pub const CHANGED_EVENT: &str = "builtin-plugins-changed";
const CATALOG: &str = include_str!("../../../../../ui/features/builtins.json");
const CATALOG_FORMAT: u32 = 1;
pub const DIR: &str = "plugins-v3";
pub const FILE: &str = "plugins.yml";
const READY_WAIT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Essential,
    #[default]
    Builtin,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Builtin {
    pub id: String,
    #[serde(default)]
    pub kind: Kind,
    #[serde(default)]
    pub background: Option<Vec<String>>,
    #[serde(default, rename = "defaultOff")]
    pub default_off: bool,
    #[serde(default)]
    pub guarded: bool,
    #[serde(default, rename = "offWhenUnread")]
    pub off_when_unread: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct CatalogFile {
    format: u32,
    plugins: Vec<Builtin>,
}

pub fn parse_catalog(text: &str) -> Result<Vec<Builtin>, String> {
    let file: CatalogFile = serde_json::from_str(text).map_err(|error| format!("the built-in plugin list is not valid: {error}"))?;
    if file.format != CATALOG_FORMAT {
        return Err(format!("the built-in plugin list has format {}, Fuyu reads {CATALOG_FORMAT}", file.format));
    }
    let mut seen = BTreeSet::new();
    for plugin in &file.plugins {
        if !seen.insert(plugin.id.as_str()) {
            return Err(format!("the built-in plugin list names {} twice", plugin.id));
        }
    }
    Ok(file.plugins)
}

pub fn catalog() -> Vec<Builtin> {
    parse_catalog(CATALOG).unwrap_or_else(|error| {
        eprintln!("[plugins-v3] {error}");
        Vec::new()
    })
}

pub trait Background: Send + Sync {
    fn start(&self) -> Result<(), String>;
    fn stop(&self);
    fn running(&self) -> bool;
    fn configure(&self, _config: &Map<String, Value>) {}
}

struct Registered {
    plugin: String,
    name: String,
    background: Arc<dyn Background>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Start,
    Stop,
}

pub struct Action {
    step: Step,
    plugin: String,
    name: String,
    background: Arc<dyn Background>,
}

impl std::fmt::Debug for Action {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{:?} {} of {}", self.step, self.name, self.plugin)
    }
}

impl Action {
    pub fn run(self) {
        match self.step {
            Step::Start => {
                if let Err(error) = self.background.start() {
                    eprintln!("[plugins-v3] could not start {} of the built-in plugin {}: {error}", self.name, self.plugin);
                }
            }
            Step::Stop => self.background.stop(),
        }
    }
}

pub fn run_all(actions: Vec<Action>) {
    for action in actions {
        action.run();
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundStatus {
    pub name: String,
    pub registered: bool,
    pub running: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltinPlugin {
    pub id: String,
    pub kind: Kind,
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub superseded_by: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub retired: bool,
    pub background: Vec<BackgroundStatus>,
    pub config: Map<String, Value>,
}

pub struct Reconfigure {
    config: Map<String, Value>,
    backgrounds: Vec<Arc<dyn Background>>,
}

impl std::fmt::Debug for Reconfigure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "configure {} background with {:?}", self.backgrounds.len(), self.config)
    }
}

impl Reconfigure {
    pub fn run(self) {
        for background in self.backgrounds {
            background.configure(&self.config);
        }
    }
}

#[derive(Debug, Default)]
pub struct Changes {
    switched: bool,
    actions: Vec<Action>,
    reconfigured: Vec<Reconfigure>,
}

impl Changes {
    fn any(&self) -> bool {
        self.switched || !self.reconfigured.is_empty()
    }

    fn run(self) {
        run_all(self.actions);
        for reconfigure in self.reconfigured {
            reconfigure.run();
        }
    }
}

fn same_config(one: &Map<String, Value>, two: &Map<String, Value>) -> bool {
    one.len() == two.len() && one.iter().all(|(key, value)| two.get(key).is_some_and(|other| value == other || (value.is_number() && value.as_f64() == other.as_f64())))
}

pub struct Table {
    catalog: Vec<Builtin>,
    disabled: BTreeSet<String>,
    config: BTreeMap<String, Map<String, Value>>,
    migration: MigrationSnapshot,
    registered: Vec<Registered>,
}

impl Table {
    pub fn new(catalog: Vec<Builtin>, disabled: BTreeSet<String>) -> Self {
        let disabled = disabled.into_iter().filter(|id| catalog.iter().any(|plugin| &plugin.id == id && plugin.kind != Kind::Essential)).collect();
        Self { catalog, disabled, config: BTreeMap::new(), migration: MigrationSnapshot::default(), registered: Vec::new() }
    }

    pub fn with_migration(mut self, migration: MigrationSnapshot) -> Self {
        self.migration = migration;
        self
    }

    pub fn with_config(mut self, config: BTreeMap<String, Map<String, Value>>) -> Self {
        self.config = config.into_iter().filter(|(id, values)| !values.is_empty() && self.catalog.iter().any(|plugin| &plugin.id == id)).collect();
        self
    }

    pub fn config(&self, id: &str) -> Map<String, Value> {
        self.config.get(id).cloned().unwrap_or_default()
    }

    pub fn set_config(&mut self, id: &str, key: &str, value: Option<Value>) -> Result<Option<Reconfigure>, UserError> {
        self.find(id)?;
        if !builtins_file::valid_key(key) {
            return Err(UserError::new("pluginsV3.builtinConfigKey", format!("{key} cannot be a config key of {id}.")).arg("id", id).arg("key", key));
        }
        if let Some(value) = &value {
            builtins_file::format_scalar(value).map_err(|detail| UserError::new("pluginsV3.builtinConfigValue", format!("The config value for {key} of {id} must be true, false, a number or a string.")).arg("id", id).arg("key", key).detail(detail))?;
        }
        let values = self.config.entry(id.to_owned()).or_default();
        let changed = match value {
            Some(value) => values.insert(key.to_owned(), value.clone()).as_ref() != Some(&value),
            None => values.remove(key).is_some(),
        };
        if values.is_empty() {
            self.config.remove(id);
        }
        if !changed {
            return Ok(None);
        }
        let backgrounds = self.registered.iter().filter(|item| item.plugin == id).map(|item| item.background.clone()).collect();
        Ok(Some(Reconfigure { config: self.config(id), backgrounds }))
    }

    fn find(&self, id: &str) -> Result<&Builtin, UserError> {
        self.catalog.iter().find(|plugin| plugin.id == id).ok_or_else(|| UserError::new("pluginsV3.builtinUnknown", format!("There is no built-in plugin {id}.")).arg("id", id))
    }

    pub fn own_enabled(&self, id: &str) -> bool {
        self.catalog.iter().any(|plugin| plugin.id == id) && !self.disabled.contains(id)
    }

    pub fn enabled(&self, id: &str) -> bool {
        !self.migration.superseded.contains_key(id) && self.own_enabled(id)
    }

    pub fn feature_enabled(&self, id: &str) -> bool {
        if let Some(target) = self.migration.superseded.get(id) {
            return !self.migration.external_disabled.contains(target);
        }
        self.own_enabled(id)
    }

    pub fn sync_migration(&mut self, next: MigrationSnapshot) -> (bool, Vec<Action>) {
        if self.migration == next {
            return (false, Vec::new());
        }
        let before: BTreeMap<String, bool> = self.catalog.iter().map(|p| (p.id.clone(), self.feature_enabled(&p.id))).collect();
        self.migration = next;
        let mut actions = Vec::new();
        for plugin in &self.catalog {
            let now = self.feature_enabled(&plugin.id);
            if before.get(&plugin.id).copied().unwrap_or(now) != now {
                let step = if now { Step::Start } else { Step::Stop };
                actions.extend(self.registered.iter().filter(|item| item.plugin == plugin.id).map(|item| Action {
                    step,
                    plugin: item.plugin.clone(),
                    name: item.name.clone(),
                    background: item.background.clone(),
                }));
            }
        }
        (true, actions)
    }

    pub fn register(&mut self, plugin: &str, name: &str, background: Arc<dyn Background>) -> Result<Option<Action>, String> {
        let builtin = self.find(plugin).map_err(|_| format!("{name} names the built-in plugin {plugin}, which is not in builtins.json"))?;
        if let Some(declared) = &builtin.background {
            if !declared.iter().any(|item| item == name) {
                return Err(format!("{name} is not in the background list of {plugin} in builtins.json"));
            }
        }
        if self.registered.iter().any(|item| item.plugin == plugin && item.name == name) {
            return Err(format!("{name} of {plugin} is registered twice"));
        }
        self.registered.push(Registered { plugin: plugin.to_owned(), name: name.to_owned(), background: background.clone() });
        Ok(self.feature_enabled(plugin).then(|| Action { step: Step::Start, plugin: plugin.to_owned(), name: name.to_owned(), background }))
    }

    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> Result<Vec<Action>, UserError> {
        let builtin = self.find(id)?;
        if builtin.kind == Kind::Essential && !enabled {
            return Err(UserError::new("pluginsV3.builtinEssential", format!("{id} is essential to Fuyu and cannot be switched off.")).arg("id", id));
        }
        let changed = if enabled { self.disabled.remove(id) } else { self.disabled.insert(id.to_owned()) };
        if !changed || self.migration.superseded.contains_key(id) {
            return Ok(Vec::new());
        }
        let step = if enabled { Step::Start } else { Step::Stop };
        Ok(self
            .registered
            .iter()
            .filter(|item| item.plugin == id)
            .map(|item| Action { step, plugin: item.plugin.clone(), name: item.name.clone(), background: item.background.clone() })
            .collect())
    }

    pub fn adopt(&mut self, next: &Switches) -> Changes {
        let mut changes = Changes::default();
        for (id, switch) in next {
            if !self.catalog.iter().any(|plugin| &plugin.id == id) {
                continue;
            }
            if !same_config(&self.config(id), &switch.config) {
                if switch.config.is_empty() {
                    self.config.remove(id);
                } else {
                    self.config.insert(id.clone(), switch.config.clone());
                }
                let backgrounds = self.registered.iter().filter(|item| &item.plugin == id).map(|item| item.background.clone()).collect();
                changes.reconfigured.push(Reconfigure { config: switch.config.clone(), backgrounds });
            }
            if self.own_enabled(id) != switch.enabled {
                changes.switched = true;
                changes.actions.extend(self.set_enabled(id, switch.enabled).unwrap_or_default());
            }
        }
        changes
    }

    pub fn switches(&self) -> Switches {
        self.catalog.iter().map(|plugin| (plugin.id.clone(), Switch { enabled: self.own_enabled(&plugin.id), config: self.config(&plugin.id) })).collect()
    }

    pub fn disabled(&self) -> &BTreeSet<String> {
        &self.disabled
    }

    pub fn list(&self) -> Vec<BuiltinPlugin> {
        self.catalog
            .iter()
            .map(|plugin| {
                let mine: Vec<&Registered> = self.registered.iter().filter(|item| item.plugin == plugin.id).collect();
                let mut background: Vec<BackgroundStatus> = mine.iter().map(|item| BackgroundStatus { name: item.name.clone(), registered: true, running: item.background.running() }).collect();
                for name in plugin.background.iter().flatten() {
                    if !mine.iter().any(|item| &item.name == name) {
                        background.push(BackgroundStatus { name: name.clone(), registered: false, running: false });
                    }
                }
                BuiltinPlugin {
                    id: plugin.id.clone(),
                    kind: plugin.kind,
                    enabled: self.enabled(&plugin.id),
                    superseded_by: self.migration.superseded.get(&plugin.id).cloned(),
                    retired: self.migration.retired.contains(&plugin.id),
                    background,
                    config: self.config(&plugin.id),
                }
            })
            .collect()
    }
}

fn read_text(file: &Path) -> String {
    match recovery::read_lossy(file) {
        Ok(text) => text,
        Err(error) => {
            if error.kind() != std::io::ErrorKind::NotFound {
                eprintln!("[plugins-v3] could not read {}: {error}", file.display());
            }
            String::new()
        }
    }
}

fn read_switches(file: &Path) -> (Reading, String) {
    let (reading, text) = match recovery::read_lossy(file) {
        Ok(text) => (recovery::read(&text), text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (recovery::read(""), String::new()),
        Err(error) => {
            eprintln!("[plugins-v3] could not read {}: {error}", file.display());
            (Reading::default(), String::new())
        }
    };
    if !reading.intact {
        eprintln!("[plugins-v3] {} has broken entries; built-in plugins it does not settle keep their last known switch", file.display());
    }
    (reading, text)
}

pub fn read_disabled(file: &Path) -> BTreeSet<String> {
    let text = read_text(file);
    if builtins_file::shape(&text) != builtins_file::Shape::Other {
        return builtins_file::disabled_ids(&text);
    }
    recovery::read(&text).found.into_iter().filter(|(_, found)| found.enabled == Some(false)).map(|(id, _)| id).collect()
}

pub fn read_config(file: &Path) -> BTreeMap<String, Map<String, Value>> {
    builtins_file::configs(&read_text(file))
}

pub fn rewrite(file: &Path, failed: impl Fn(String) -> UserError, edit: impl FnOnce(&str) -> Result<String, String>) -> Result<(), UserError> {
    let text = match std::fs::read_to_string(file) {
        Ok(text) => recovery::without_mark(&text).to_owned(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(failed(format!("{}: {error}", file.display()))),
    };
    let next = edit(&text).map_err(&failed)?;
    if next == text {
        return Ok(());
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|error| failed(format!("{}: {error}", dir.display())))?;
    }
    fuyu_base::fs_write::replace_file_durably(file, next.as_bytes()).map_err(|error| failed(format!("{}: {error}", file.display())))
}

pub fn write_switch(file: &Path, id: &str, enabled: bool) -> Result<(), UserError> {
    let failed = |detail: String| UserError::new("pluginsV3.builtinSave", format!("Could not save the switch for {id}.")).arg("id", id).detail(detail);
    rewrite(file, failed, |text| builtins_file::set_disabled(text, id, !enabled))
}

fn write_stated(file: &Path, id: &str, enabled: bool) -> Result<(), UserError> {
    if !enabled {
        return write_switch(file, id, false);
    }
    let failed = |detail: String| UserError::new("pluginsV3.builtinSave", format!("Could not save the switch for {id}.")).arg("id", id).detail(detail);
    rewrite(file, failed, |text| builtins_file::state_enabled(text, id))
}

pub fn write_config(file: &Path, id: &str, key: &str, value: Option<&Value>) -> Result<(), UserError> {
    let failed = |detail: String| UserError::new("pluginsV3.builtinConfigSave", format!("Could not save the config of {id}.")).arg("id", id).detail(detail);
    rewrite(file, failed, |text| builtins_file::set_config(text, id, key, value))
}

pub type BuiltinsChangedHook = Arc<dyn Fn(&[BuiltinPlugin]) + Send + Sync>;

struct RegistrySlot {
    table: Table,
    file: Option<PathBuf>,
    ready: bool,
    on_changed: Option<BuiltinsChangedHook>,
    known: Switches,
    broken: bool,
    guessed: bool,
}

impl RegistrySlot {
    fn remember(&self) {
        let Some(file) = self.file.as_deref() else { return };
        if let Err(error) = recovery::save(&file.with_file_name(SWITCHES_FILE), &self.known) {
            eprintln!("[plugins-v3] could not save the last known built-in plugin switches: {error}");
        }
    }

    fn settled(&mut self, id: &str) {
        let settled = Switch { enabled: self.table.own_enabled(id), config: self.table.config(id) };
        self.known.insert(id.to_owned(), settled);
        self.remember();
    }

    fn fallback(&self) -> Switches {
        let mut known = self.known.clone();
        for (id, switch) in &mut known {
            let mut config = self.table.config(id);
            config.append(&mut switch.config);
            switch.config = config;
        }
        known
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Followed {
    pub stale: bool,
    pub switches: Switches,
}

pub struct BuiltinRegistry {
    slot: Mutex<RegistrySlot>,
    ready_bell: Condvar,
}

impl Default for BuiltinRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl BuiltinRegistry {
    pub fn new() -> Self {
        Self::with_catalog(catalog(), true)
    }

    pub fn uninitialized() -> Self {
        Self::with_catalog(catalog(), false)
    }

    pub fn with_catalog(catalog: Vec<Builtin>, ready: bool) -> Self {
        Self {
            slot: Mutex::new(RegistrySlot {
                table: Table::new(catalog, BTreeSet::new()),
                file: None,
                ready,
                on_changed: None,
                known: Switches::new(),
                broken: false,
                guessed: false,
            }),
            ready_bell: Condvar::new(),
        }
    }

    pub fn init_from_file(&self, file: Option<PathBuf>, on_changed: Option<BuiltinsChangedHook>) {
        let catalog = catalog();
        let migration = file
            .as_deref()
            .and_then(Path::parent)
            .map(|dir| builtin_migration::prepare_before_host(dir, std::env::var(STAGE_ENV_VAR).ok().as_deref(), builtin_migration::now_unix_ms()))
            .unwrap_or_default();
        let (reading, text) = file.as_deref().map_or_else(|| (recovery::read(""), String::new()), read_switches);
        let mut known = file.as_deref().map(|file| recovery::load(&file.with_file_name(SWITCHES_FILE))).unwrap_or_default();
        let Resolved { mut switches, guessed } = recovery::resolve(&catalog, &reading, &known);
        recovery::keep_off(&catalog, &mut switches, &known, &text);
        if reading.intact && !guessed {
            for (id, switch) in &switches {
                known.entry(id.clone()).or_insert_with(|| switch.clone());
            }
        }
        let actions = {
            let mut slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
            let mut table = Table::new(catalog, recovery::disabled(&switches))
                .with_config(recovery::configs(&switches))
                .with_migration(migration);
            let mut actions = Vec::new();
            for item in std::mem::take(&mut slot.table.registered) {
                if let Ok(Some(action)) = table.register(&item.plugin, &item.name, item.background) {
                    actions.push(action);
                }
            }
            *slot = RegistrySlot { table, file, ready: true, on_changed, known, broken: !reading.intact, guessed };
            slot.remember();
            self.ready_bell.notify_all();
            actions
        };
        run_all(actions);
    }

    pub fn register(&self, plugin: &str, name: &str, background: Arc<dyn Background>) -> Result<(), String> {
        let action = {
            let mut slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
            let action = slot.table.register(plugin, name, background)?;
            action.filter(|_| slot.ready)
        };
        if let Some(action) = action {
            action.run();
        }
        Ok(())
    }

    pub fn is_enabled(&self, id: &str) -> bool {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner).table.enabled(id)
    }

    pub fn is_feature_enabled(&self, id: &str) -> bool {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner).table.feature_enabled(id)
    }

    pub fn sync_migration(&self) -> bool {
        self.wait_until_ready();
        let (changed, actions) = {
            let mut slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(dir) = slot.file.as_deref().and_then(Path::parent).map(Path::to_path_buf) else {
                return false;
            };
            let next = builtin_migration::snapshot_in(&dir, std::env::var(STAGE_ENV_VAR).ok().as_deref());
            slot.table.sync_migration(next)
        };
        run_all(actions);
        if changed {
            self.listed_after(true);
        }
        changed
    }

    pub fn config(&self, id: &str) -> Map<String, Value> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner).table.config(id)
    }

    pub fn settled_config(&self, id: &str) -> Option<Map<String, Value>> {
        let slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        (slot.ready && !slot.guessed).then(|| slot.table.config(id))
    }

    fn wait_until_ready(&self) {
        let guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        if !guard.ready {
            let _ = self.ready_bell.wait_timeout_while(guard, READY_WAIT, |slot| !slot.ready);
        }
    }

    pub fn list(&self) -> Vec<BuiltinPlugin> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner).table.list()
    }

    fn listed_after(&self, changed: bool) -> Vec<BuiltinPlugin> {
        let (plugins, hook) = {
            let slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
            (slot.table.list(), slot.on_changed.clone().filter(|_| changed))
        };
        if let Some(hook) = hook {
            hook(&plugins);
        }
        plugins
    }

    pub fn snapshot_switches(&self) -> Option<(BTreeMap<String, bool>, BTreeMap<String, bool>)> {
        let slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        (slot.ready && !slot.guessed).then(|| {
            let plugins = slot.table.catalog.iter().map(|plugin| (plugin.id.clone(), slot.table.enabled(&plugin.id))).collect();
            let messages = slot.table.config("messages").into_iter().filter_map(|(source, on)| Some((source, on.as_bool()?))).collect();
            (plugins, messages)
        })
    }

    pub fn follow(&self, content: &str, seen: Reading) -> Followed {
        self.wait_until_ready();
        let (changes, settled, switches) = {
            let mut slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(file) = slot.file.clone() else {
                return Followed { stale: true, switches: slot.table.switches() };
            };
            let (own, text) = read_switches(&file);
            if text != recovery::without_mark(content) {
                return Followed { stale: true, switches: slot.table.switches() };
            }
            let intact = seen.intact;
            let reading = if intact && own.intact { own } else { seen };
            let Resolved { mut switches, guessed } = recovery::resolve(&slot.table.catalog, &reading, &slot.fallback());
            recovery::keep_off(&slot.table.catalog, &mut switches, &slot.known, &text);
            let mut changes = slot.table.adopt(&switches);
            if let Some(dir) = file.parent() {
                let snap = builtin_migration::snapshot_in(dir, std::env::var(STAGE_ENV_VAR).ok().as_deref());
                let (mig_changed, mig_actions) = slot.table.sync_migration(snap);
                changes.switched |= mig_changed;
                changes.actions.extend(mig_actions);
            }
            let settled = slot.guessed && !guessed;
            slot.broken = !intact;
            slot.guessed = guessed;
            if intact && !guessed {
                slot.known = switches;
                slot.remember();
            }
            (changes, settled, slot.table.switches())
        };
        let changed = changes.any();
        changes.run();
        if changed || settled {
            self.listed_after(true);
        }
        Followed { stale: false, switches }
    }

    pub fn switch(&self, id: &str, enabled: bool) -> Result<Vec<BuiltinPlugin>, UserError> {
        self.wait_until_ready();
        let (changed, actions) = {
            let mut slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
            let was = slot.table.disabled().clone();
            let actions = slot.table.set_enabled(id, enabled)?;
            let changed = slot.table.disabled() != &was;
            if changed {
                if let Some(file) = slot.file.clone() {
                    let written = if slot.broken { write_stated(&file, id, enabled) } else { write_switch(&file, id, enabled) };
                    if let Err(error) = written {
                        let _ = slot.table.set_enabled(id, !enabled);
                        return Err(error);
                    }
                }
                slot.settled(id);
            }
            (changed, actions)
        };
        run_all(actions);
        Ok(self.listed_after(changed))
    }

    pub fn configure(&self, id: &str, key: &str, value: Option<Value>) -> Result<Vec<BuiltinPlugin>, UserError> {
        self.wait_until_ready();
        let reconfigure = {
            let mut slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
            let before = slot.table.config(id).get(key).cloned();
            let reconfigure = slot.table.set_config(id, key, value.clone())?;
            if reconfigure.is_some() {
                if let Some(file) = slot.file.clone() {
                    if let Err(error) = write_config(&file, id, key, value.as_ref()) {
                        let _ = slot.table.set_config(id, key, before);
                        return Err(error);
                    }
                }
                slot.settled(id);
            }
            reconfigure
        };
        let changed = reconfigure.is_some();
        if let Some(reconfigure) = reconfigure {
            reconfigure.run();
        }
        Ok(self.listed_after(changed))
    }
}

pub fn global() -> &'static Arc<BuiltinRegistry> {
    static GLOBAL: OnceLock<Arc<BuiltinRegistry>> = OnceLock::new();
    GLOBAL.get_or_init(|| Arc::new(BuiltinRegistry::uninitialized()))
}

pub fn init_from_file(file: Option<PathBuf>, on_changed: Option<BuiltinsChangedHook>) {
    global().init_from_file(file, on_changed);
}

pub fn register(plugin: &str, name: &str, background: Arc<dyn Background>) -> Result<(), String> {
    global().register(plugin, name, background)
}

pub fn follow(content: &str, seen: Reading) -> Followed {
    global().follow(content, seen)
}

pub fn is_enabled(id: &str) -> bool {
    global().is_enabled(id)
}

pub fn is_feature_enabled(id: &str) -> bool {
    global().is_feature_enabled(id)
}

pub fn sync_migration() -> bool {
    global().sync_migration()
}

pub fn config(id: &str) -> Map<String, Value> {
    global().config(id)
}

pub fn settled_config(id: &str) -> Option<Map<String, Value>> {
    global().settled_config(id)
}

pub fn list() -> Vec<BuiltinPlugin> {
    global().list()
}

pub fn switch(id: &str, enabled: bool) -> Result<Vec<BuiltinPlugin>, UserError> {
    global().switch(id, enabled)
}

pub fn configure(id: &str, key: &str, value: Option<Value>) -> Result<Vec<BuiltinPlugin>, UserError> {
    global().configure(id, key, value)
}

#[cfg(test)]
#[path = "builtins_tests.rs"]
mod tests;
