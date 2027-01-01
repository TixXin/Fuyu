use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    path::Path,
    sync::{Arc, Weak},
    time::SystemTime,
};

use fuyu_api::{BoxFuture, Manifest, Setting, SettingDetails, SettingKind};
use serde_json::Value;

use super::{Kernel, SETTINGS_LIMIT, WIN_V_SETTING};
use crate::{
    Package, Status, files, lock,
    paper::{self, Loaded, Paper},
    shared::UnitHandle,
    unit::Msg,
};

type Values = BTreeMap<String, Value>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingIssue {
    Overlap,
    Undeclared,
    Protected,
    InvalidDeclaration,
    InvalidValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsError {
    NotInstalled,
    Busy,
    Conflict,
    Invalid { key: String, reason: SettingIssue },
    ReadFailed,
    TooLarge { bytes: usize, limit: usize },
    SaveFailed,
    Unavailable,
}

#[derive(Clone)]
pub struct SettingsSnapshot(Arc<Snapshot>);

struct Snapshot {
    owner: Weak<Package>,
    values: Values,
    written: BTreeSet<String>,
    file: FileVersion,
}

#[derive(PartialEq)]
enum FileVersion {
    Missing,
    Present(Option<SystemTime>),
}

impl FileVersion {
    fn present(path: &Path) -> Self {
        Self::Present(path.metadata().and_then(|info| info.modified()).ok())
    }

    fn missing(path: &Path) -> Result<Self, SettingsError> {
        match paper::last(path).try_exists() {
            Ok(false) => Ok(Self::Missing),
            _ => Err(SettingsError::ReadFailed),
        }
    }
}

impl fmt::Debug for SettingsSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SettingsSnapshot").finish_non_exhaustive()
    }
}

impl SettingsSnapshot {
    pub fn values(&self) -> &BTreeMap<String, Value> {
        &self.0.values
    }

    pub fn is_set(&self, key: &str) -> bool {
        self.0.written.contains(key)
    }

    pub fn matches_manifest(&self, manifest: &Arc<Manifest>) -> bool {
        self.0
            .owner
            .upgrade()
            .is_some_and(|p| Arc::ptr_eq(&p.manifest, manifest))
    }

    fn check_owner(&self, package: &Arc<Package>) -> Result<(), SettingsError> {
        if self.0.owner.ptr_eq(&Arc::downgrade(package)) {
            Ok(())
        } else {
            Err(SettingsError::Conflict)
        }
    }

    fn check_values(&self, raw: &Values, file: FileVersion) -> Result<(), SettingsError> {
        if self.0.file != file
            || self
                .values()
                .iter()
                .any(|(key, value)| raw.get(key) != self.is_set(key).then_some(value))
        {
            return Err(SettingsError::Conflict);
        }
        Ok(())
    }
}

fn field_details(field: &Setting) -> Result<SettingDetails, SettingIssue> {
    if field.kind == SettingKind::Password || field.extra.contains_key("secret_id") {
        return Err(SettingIssue::Protected);
    }
    if field.kind == SettingKind::Unknown
        || field.key.is_empty()
        || field
            .key
            .contains(|c: char| c.is_control() || c.is_whitespace())
    {
        return Err(SettingIssue::InvalidDeclaration);
    }
    field
        .details()
        .map_err(|_| SettingIssue::InvalidDeclaration)
}

fn ordinary(field: &Setting) -> Result<SettingDetails, SettingIssue> {
    let details = field_details(field)?;
    if details.item_fields.is_empty() {
        if field.extra.contains_key("item_fields")
            || !details.id_key.is_empty()
            || !details.unique_by.is_empty()
        {
            return Err(SettingIssue::InvalidDeclaration);
        }
        return Ok(details);
    }
    let mut columns = BTreeMap::new();
    for column in &details.item_fields {
        let nested = field_details(column)?;
        if matches!(
            column.kind,
            SettingKind::List | SettingKind::File | SettingKind::Folder
        ) || column.extra.contains_key("item_fields")
            || !nested.options_from.is_empty()
            || columns.insert(&column.key, column.kind).is_some()
        {
            return Err(SettingIssue::InvalidDeclaration);
        }
    }
    if field.kind != SettingKind::List
        || columns.get(&details.id_key) != Some(&SettingKind::Text)
        || !details.unique_by.is_empty() && !columns.contains_key(&details.unique_by)
    {
        return Err(SettingIssue::InvalidDeclaration);
    }
    Ok(details)
}

fn snapshot(package: &Arc<Package>, raw: &Values, file: FileVersion) -> SettingsSnapshot {
    let mut values = Values::new();
    let mut written = BTreeSet::new();
    for field in &package.manifest.settings {
        if ordinary(field).is_err() {
            continue;
        }
        let value = raw.get(&field.key);
        if value.is_some() {
            written.insert(field.key.clone());
        }
        values.insert(field.key.clone(), value.unwrap_or(&field.default).clone());
    }
    SettingsSnapshot(Arc::new(Snapshot {
        owner: Arc::downgrade(package),
        values,
        written,
        file,
    }))
}

fn merge_records(
    details: &SettingDetails,
    value: &mut Value,
    stored: Option<&Value>,
) -> Result<(), SettingIssue> {
    let rows = value.as_array_mut().ok_or(SettingIssue::InvalidValue)?;
    if rows.is_empty() {
        return Ok(());
    }
    let declared: BTreeSet<_> = details.item_fields.iter().map(|s| s.key.as_str()).collect();
    let unknown = |key: &String| !declared.contains(key.as_str());
    let mut originals = BTreeMap::new();
    for row in stored.and_then(Value::as_array).into_iter().flatten() {
        let Some(row) = row.as_object() else { continue };
        let id = row.get(&details.id_key).and_then(Value::as_str);
        let Some(id) = id.filter(|id| !id.trim().is_empty()) else {
            if row.keys().any(unknown) {
                return Err(SettingIssue::InvalidValue);
            }
            continue;
        };
        if let Some(other) = originals.insert(id, row)
            && (row.keys().any(unknown) || other.keys().any(unknown))
        {
            return Err(SettingIssue::InvalidValue);
        }
    }
    for row in rows {
        let row = row.as_object_mut().ok_or(SettingIssue::InvalidValue)?;
        let id = row
            .get(&details.id_key)
            .and_then(Value::as_str)
            .ok_or(SettingIssue::InvalidValue)?;
        let original = originals.get(id).copied();
        for (key, cell) in row.iter() {
            if unknown(key) && original.and_then(|old| old.get(key)) != Some(cell) {
                return Err(SettingIssue::Undeclared);
            }
        }
        let Some(original) = original else { continue };
        for (key, cell) in original {
            if unknown(key) {
                row.insert(key.clone(), cell.clone());
            }
        }
    }
    Ok(())
}

fn same_value(one: &Value, other: &Value) -> bool {
    match (one, other) {
        (Value::Number(a), Value::Number(b)) => a == b || ((a.is_f64() || b.is_f64()) && a.as_f64() == b.as_f64()),
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_value(a, b)),
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(key, a)| b.get(key).is_some_and(|b| same_value(a, b)))
        }
        _ => one == other,
    }
}

pub fn paths_fit(field: &Setting, value: &Value) -> bool {
    if !matches!(field.kind, SettingKind::File | SettingKind::Folder) {
        return true;
    }
    let Ok(details) = field.details() else { return false };
    let fits = |item: &Value| {
        let Some(text) = item.as_str() else { return false };
        if text.is_empty() {
            return true;
        }
        let path = Path::new(text);
        match path.metadata() {
            Ok(meta) => {
                let bundle = cfg!(target_os = "macos")
                    && path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("app"));
                if field.kind == SettingKind::Folder {
                    meta.is_dir() && !bundle
                } else {
                    meta.is_file() || bundle
                }
            }
            Err(why) => !details.must_exist && why.kind() == std::io::ErrorKind::NotFound,
        }
    };
    if details.multiple {
        value.as_array().is_some_and(|paths| paths.iter().all(fits))
    } else {
        fits(value)
    }
}

fn check_paths(package: &Package, values: Values) -> Result<Values, SettingsError> {
    for (key, value) in &values {
        let field = package.manifest.settings.iter().find(|s| s.key == *key);
        if field.is_some_and(|field| field.accepts(value) && !paths_fit(field, value)) {
            return Err(SettingsError::Invalid {
                key: key.clone(),
                reason: SettingIssue::InvalidValue,
            });
        }
    }
    Ok(values)
}

fn validate(
    package: &Package,
    values: &mut Values,
    clear: &BTreeSet<String>,
    stored: Option<&Values>,
) -> Result<(), SettingsError> {
    let edits = values.iter_mut().map(|(key, value)| (key, Some(value)));
    for (key, value) in edits.chain(clear.iter().map(|key| (key, None))) {
        let invalid = |reason| SettingsError::Invalid {
            key: key.clone(),
            reason,
        };
        if value.is_some() && clear.contains(key) {
            return Err(invalid(SettingIssue::Overlap));
        }
        let field = package
            .manifest
            .settings
            .iter()
            .find(|s| s.key == *key)
            .ok_or_else(|| invalid(SettingIssue::Undeclared))?;
        let details = ordinary(field).map_err(invalid)?;
        let Some(value) = value else { continue };
        if !field.accepts(value) {
            return Err(invalid(SettingIssue::InvalidValue));
        }
        if !details.item_fields.is_empty() {
            merge_records(&details, value, stored.and_then(|raw| raw.get(key))).map_err(invalid)?;
        }
    }
    Ok(())
}

impl UnitHandle {
    pub(super) fn settings_changed(&self, values: Values) {
        let _ = self.tx.send(Msg::Settings(values));
    }
}

impl Kernel {
    pub fn settings_snapshot(
        &self,
        plugin: impl Into<String>,
    ) -> BoxFuture<'static, Result<SettingsSnapshot, SettingsError>> {
        let kernel = Kernel(Arc::clone(&self.0));
        let plugin = plugin.into();
        Box::pin(async move {
            let runtime = kernel.0.runtime.clone();
            runtime
                .spawn_blocking(move || kernel.read_snapshot(&plugin))
                .await
                .map_err(|_| SettingsError::Unavailable)?
        })
    }

    pub fn patch_settings(
        &self,
        plugin: impl Into<String>,
        expected: &SettingsSnapshot,
        values: BTreeMap<String, Value>,
        clear: BTreeSet<String>,
    ) -> BoxFuture<'static, Result<SettingsSnapshot, SettingsError>> {
        let kernel = Kernel(Arc::clone(&self.0));
        let plugin = plugin.into();
        let expected = expected.clone();
        Box::pin(async move {
            let runtime = kernel.0.runtime.clone();
            runtime
                .spawn(kernel.commit_settings(plugin, expected, values, clear))
                .await
                .map_err(|_| SettingsError::Unavailable)?
        })
    }

    pub fn patch_own_settings(
        &self,
        plugin: impl Into<String>,
        seen: BTreeMap<String, Value>,
        values: BTreeMap<String, Value>,
        clear: BTreeSet<String>,
    ) -> BoxFuture<'static, Result<(), SettingsError>> {
        let kernel = Kernel(Arc::clone(&self.0));
        let plugin = plugin.into();
        Box::pin(async move {
            let expected = kernel.settings_snapshot(plugin.clone()).await?;
            let stale = |key: &String| {
                expected.values().get(key).is_some_and(|now| {
                    seen.get(key).is_none_or(|old| !same_value(old, now))
                })
            };
            if values.keys().chain(&clear).any(stale) {
                return Err(SettingsError::Conflict);
            }
            let (package, _) = kernel.settings_target(&plugin)?;
            expected.check_owner(&package)?;
            let runtime = kernel.0.runtime.clone();
            let values = runtime
                .spawn_blocking(move || check_paths(&package, values))
                .await
                .map_err(|_| SettingsError::Unavailable)??;
            kernel.patch_settings(plugin, &expected, values, clear).await.map(drop)
        })
    }

    async fn commit_settings(
        self,
        plugin: String,
        expected: SettingsSnapshot,
        values: Values,
        clear: BTreeSet<String>,
    ) -> Result<SettingsSnapshot, SettingsError> {
        let changing = Arc::clone(&self.0.changes)
            .try_read_owned()
            .map_err(|_| SettingsError::Busy)?;
        let (package, unit) = self.settings_target(&plugin)?;
        expected.check_owner(&package)?;
        let gate = unit.gate.lock_owned().await;
        tokio::task::spawn_blocking(move || {
            let (current, recipient) = self.settings_target(&plugin)?;
            expected.check_owner(&current)?;
            if !unit.tx.same_channel(&recipient.tx) || !Arc::ptr_eq(&unit.gate, &recipient.gate) {
                return Err(SettingsError::Conflict);
            }
            let (saved, changed) =
                self.apply_settings(&current, &recipient, &expected, values, clear)?;
            drop((gate, changing));
            if !changed.is_empty() {
                self.settings_saved(&current, |key| changed.contains(key));
            }
            Ok(saved)
        })
        .await
        .map_err(|_| SettingsError::Unavailable)?
    }

    fn settings_target(&self, plugin: &str) -> Result<(Arc<Package>, UnitHandle), SettingsError> {
        let book = lock(&self.0.book);
        let entry = book
            .roster
            .plugins
            .get(plugin)
            .ok_or(SettingsError::NotInstalled)?;
        if entry.updating.is_some() {
            return Err(SettingsError::Busy);
        }
        let unit = book
            .units
            .get(plugin)
            .filter(|unit| !unit.tx.is_closed())
            .ok_or(SettingsError::Unavailable)?;
        if matches!(*lock(&unit.status), Status::Updating) {
            return Err(SettingsError::Busy);
        }
        let package = book.packages.get(plugin).ok_or(SettingsError::ReadFailed)?;
        if package.manifest.id != plugin
            || package.manifest.version != entry.version
            || package.manifest.runtime != entry.runtime
            || package.folder != self.0.packages().join(&entry.folder)
        {
            return Err(SettingsError::ReadFailed);
        }
        Ok((Arc::clone(package), unit.clone()))
    }

    fn read_snapshot(&self, plugin: &str) -> Result<SettingsSnapshot, SettingsError> {
        let (package, _) = self.settings_target(plugin)?;
        let path = self.0.kept(plugin, "settings.json");
        let (raw, file) = {
            let _writing = lock(&self.0.setting);
            match files::read(&path).map_err(|_| SettingsError::ReadFailed)? {
                Some(bytes) => (
                    serde_json::from_slice(&bytes).map_err(|_| SettingsError::ReadFailed)?,
                    FileVersion::present(&path),
                ),
                None => (Values::new(), FileVersion::missing(&path)?),
            }
        };
        let result = snapshot(&package, &raw, file);
        result.check_owner(&self.settings_target(plugin)?.0)?;
        Ok(result)
    }

    fn apply_settings(
        &self,
        package: &Arc<Package>,
        recipient: &UnitHandle,
        expected: &SettingsSnapshot,
        mut values: Values,
        clear: BTreeSet<String>,
    ) -> Result<(SettingsSnapshot, BTreeSet<String>), SettingsError> {
        let path = self.0.kept(&package.id, "settings.json");
        let _writing = lock(&self.0.setting);
        let (paper, mut raw, loaded) = Paper::open::<Values>(path.clone());
        let file = match loaded {
            Loaded::Whole => FileVersion::present(&path),
            Loaded::Fresh => FileVersion::missing(&path)?,
            _ => return Err(SettingsError::ReadFailed),
        };
        expected.check_values(&raw, file)?;
        validate(package, &mut values, &clear, Some(&raw))?;
        let mut changed = BTreeSet::new();
        for (key, value) in values {
            if raw.get(&key) != Some(&value) {
                raw.insert(key.clone(), value);
                changed.insert(key);
            }
        }
        for key in clear {
            if raw.remove(&key).is_some() {
                changed.insert(key);
            }
        }
        if changed.is_empty() {
            return Ok((expected.clone(), changed));
        }
        let bytes = serde_json::to_vec_pretty(&raw).map_err(|_| SettingsError::SaveFailed)?;
        if bytes.len() > SETTINGS_LIMIT {
            return Err(SettingsError::TooLarge {
                bytes: bytes.len(),
                limit: SETTINGS_LIMIT,
            });
        }
        recipient.save_settings(package, &raw, || paper.save(&bytes)).map_err(|_| SettingsError::SaveFailed)?;
        let saved = snapshot(package, &raw, FileVersion::present(&path));
        recipient.settings_changed(saved.values().clone());
        Ok((saved, changed))
    }

    pub(super) fn change(
        &self,
        plugin: &str,
        key: &str,
        value: Option<Value>,
        adopting: bool,
    ) -> Result<bool, String> {
        let changing = self
            .0
            .changes
            .try_read()
            .map_err(|_| "a backup is in progress".to_owned())?;
        let target_error = |error: SettingsError| match error {
            SettingsError::NotInstalled => format!("{plugin} is not installed"),
            SettingsError::Busy => format!("{plugin} is busy"),
            _ => format!("{plugin} is not available"),
        };
        let (package, unit) = self.settings_target(plugin).map_err(target_error)?;
        let gate = unit
            .gate
            .serial
            .try_lock()
            .map_err(|_| format!("{plugin} is busy"))?;
        let (current, recipient) = self.settings_target(plugin).map_err(target_error)?;
        if !Arc::ptr_eq(&package, &current) || !unit.tx.same_channel(&recipient.tx)
            || !Arc::ptr_eq(&unit.gate, &recipient.gate)
        {
            return Err(format!("{plugin} changed"));
        }
        if !current.manifest.settings.iter().any(|s| s.key == key) {
            return if adopting {
                Ok(false)
            } else {
                Err(format!("{plugin} has no setting {key}"))
            };
        }
        let (mut values, mut clear) = (Values::new(), BTreeSet::new());
        match &value {
            Some(v) => drop(values.insert(key.to_owned(), v.clone())),
            None => drop(clear.insert(key.to_owned())),
        }
        if let Err(error) = validate(&current, &mut values, &clear, None) {
            return if adopting {
                Ok(false)
            } else {
                Err(format!("invalid setting {key} for {plugin}: {error:?}"))
            };
        }
        {
            let _one_at_a_time = lock(&self.0.setting);
            let (paper, mut set) = self.0.settings_paper(plugin).map_err(|error| {
                format!("its settings cannot be read, so they are not overwritten: {error}")
            })?;
            if adopting && set.contains_key(key) {
                return Ok(false);
            }
            match value {
                Some(value) => drop(set.insert(key.to_owned(), value)),
                None => drop(set.remove(key)),
            }
            let bytes = serde_json::to_vec_pretty(&set).map_err(|error| error.to_string())?;
            if bytes.len() > SETTINGS_LIMIT {
                return Err(format!(
                    "its settings would be {} bytes, the limit is {SETTINGS_LIMIT}",
                    bytes.len()
                ));
            }
            recipient.save_settings(&current, &set, || paper.save(&bytes)).map_err(|error| error.to_string())?;
            recipient.settings_changed(current.settings(&set));
        }
        drop((gate, changing));
        self.settings_saved(&current, |name| name == key);
        Ok(true)
    }

    pub(super) fn settings_saved(&self, package: &Package, changed: impl Fn(&str) -> bool) {
        if matches!(self.status(&package.id), Some(Status::NotNeeded)) {
            self.look_for_needed();
        }
        if package.manifest.commands.iter().any(|command| {
            command
                .extra
                .get(WIN_V_SETTING)
                .and_then(Value::as_str)
                .is_some_and(&changed)
        }) {
            self.0.commands_changed();
        }
    }
}
