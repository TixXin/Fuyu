use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[path = "mobile_new_session_log.rs"]
mod log;
#[path = "mobile_new_session_paths.rs"]
mod paths;

pub use log::{
    clip_display_name, format_new_session_reminder_title, sanitize_reminder_label, text_sha256_prefix,
    IdempotencyRecord, NewSessionLogEntry, PhoneNewSessionLogEntry, RateLimitHit, BUSY_RETRY_AFTER_MS,
    DENIED_LOG_COOLDOWN_MS, DENIED_WINDOW_MS, IDEMPOTENCY_WINDOW_MS, LOG_FILE_NAME, MAX_DENIED_PER_MINUTE,
    MAX_IDEMPOTENCY_ENTRIES, MAX_LOG_ENTRIES, MAX_PHONE_SESSIONS, MAX_REJECTED_LOG_ENTRIES, MAX_RUNNING,
    MIN_INTERVAL_MS, ONE_DAY_MS, PER_DAY, PER_TEN_MINUTES, PhoneSessionRecord, TEN_MINUTES_MS,
};
pub use paths::{
    claude_dir_trusted, display_path_for_phone, is_other_user_home_key, validate_allowed_dir_path,
    verify_allowed_dir_for_launch, DirValidationError,
};
pub(crate) use paths::strip_verbatim_prefix;
use log::MobileNewSessionLedger;
use paths::path_compare_key;

pub const GRANTS_FILE_NAME: &str = "mobile-new-session-grants.json";
pub const GRANTS_CHANGED_EVENT: &str = "mobile-new-session-grants-changed";
pub const SUPPORTED_AGENTS: &[&str] = &["claudeCode"];
pub const MAX_DIRS: usize = 20;
pub const MAX_DEVICES: usize = 32;

const GRANTS_VERSION: u32 = 1;
const MAX_ID_CHARS: usize = 64;
const MAX_DEVICE_ID_CHARS: usize = 128;
const MAX_LABEL_CHARS: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum NewSessionPermissionCap {
    #[default]
    Default,
    AcceptEdits,
}

impl NewSessionPermissionCap {
    pub fn allowed_modes(self) -> &'static [&'static str] {
        match self {
            Self::Default => &["default", "plan"],
            Self::AcceptEdits => &["default", "plan", "acceptEdits"],
        }
    }

    pub fn allows(self, mode: &str) -> bool {
        self.allowed_modes().contains(&mode)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AllowedNewSessionDir {
    pub id: String,
    pub path: String,
    pub label: String,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub added_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct NewSessionGrant {
    pub enabled: bool,
    pub allowed_devices: Vec<String>,
    pub dirs: Vec<AllowedNewSessionDir>,
    pub agents: Vec<String>,
    pub max_permission_mode: NewSessionPermissionCap,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewSessionDirInput {
    pub id: Option<String>,
    pub path: String,
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetNewSessionGrantInput {
    pub enabled: bool,
    pub allowed_devices: Vec<String>,
    pub dirs: Vec<NewSessionDirInput>,
    pub agents: Vec<String>,
    pub max_permission_mode: NewSessionPermissionCap,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairedDeviceRecord {
    pub id: String,
    pub display_name: String,
    pub fingerprint: String,
    pub paired_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceIdentityBinding {
    pub fingerprint: String,
    pub paired_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairedBookError {
    Corrupt,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredBridgeBook {
    #[serde(default)]
    devices: Vec<StoredBridgeDevice>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredBridgeDevice {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    paired_name: Option<String>,
    #[serde(default)]
    public_key: String,
    #[serde(default)]
    paired_at: i64,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredGrantsFile {
    version: u32,
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    allowed_devices: Vec<String>,
    #[serde(default)]
    device_bindings: BTreeMap<String, DeviceIdentityBinding>,
    #[serde(default)]
    dirs: Vec<AllowedNewSessionDir>,
    #[serde(default)]
    agents: Vec<String>,
    #[serde(default)]
    max_permission_mode: NewSessionPermissionCap,
    #[serde(default)]
    updated_at: i64,
}

#[derive(Debug, Clone)]
struct InFlightLaunch {
    device_id: String,
    client_id: String,
}

pub struct MobileNewSessionStore {
    grants_path: Option<PathBuf>,
    grant: NewSessionGrant,
    device_bindings: BTreeMap<String, DeviceIdentityBinding>,
    ledger: MobileNewSessionLedger,
    in_flight: BTreeMap<u64, InFlightLaunch>,
    next_in_flight_id: u64,
}

impl MobileNewSessionStore {
    pub fn disabled_in_memory() -> Self {
        Self {
            grants_path: None,
            grant: NewSessionGrant::default(),
            device_bindings: BTreeMap::new(),
            ledger: MobileNewSessionLedger::disabled(),
            in_flight: BTreeMap::new(),
            next_in_flight_id: 1,
        }
    }

    pub fn load(grants_path: PathBuf, logs_path: PathBuf) -> Self {
        Self::load_at(grants_path, logs_path, 0)
    }

    pub fn load_at(grants_path: PathBuf, logs_path: PathBuf, now_ms: i64) -> Self {
        let (grant, device_bindings) = read_grants_file(&grants_path);
        let ledger = MobileNewSessionLedger::load(logs_path, now_ms);
        Self {
            grants_path: Some(grants_path),
            grant,
            device_bindings,
            ledger,
            in_flight: BTreeMap::new(),
            next_in_flight_id: 1,
        }
    }

    pub fn load_optional(paths: Option<(PathBuf, PathBuf)>, now_ms: i64) -> Self {
        match paths {
            Some((grants_path, logs_path)) => Self::load_at(grants_path, logs_path, now_ms),
            None => Self::disabled_in_memory(),
        }
    }

    pub fn grant(&self) -> &NewSessionGrant {
        &self.grant
    }

    pub fn device_binding(&self, device_id: &str) -> Option<&DeviceIdentityBinding> {
        self.device_bindings.get(device_id.trim())
    }

    pub fn logs(&self) -> Vec<NewSessionLogEntry> {
        self.ledger.combined_logs(MAX_LOG_ENTRIES)
    }

    pub fn accepted_logs(&self) -> Vec<NewSessionLogEntry> {
        self.ledger.accepted_logs()
    }

    pub fn rejected_logs(&self) -> Vec<NewSessionLogEntry> {
        self.ledger.rejected_logs()
    }

    pub fn phone_logs_for_device(
        &self,
        device_id: &str,
        home_dir: &Path,
        paired_book: Option<&[PairedDeviceRecord]>,
        limit: usize,
    ) -> Vec<PhoneNewSessionLogEntry> {
        if !self.grant.enabled || self.is_device_authorized(device_id, paired_book).is_none() {
            return Vec::new();
        }
        self.ledger.phone_logs_for_device(device_id, home_dir, limit)
    }

    pub fn has_device_grant(&self, device_id: &str) -> bool {
        let trimmed = device_id.trim();
        !trimmed.is_empty()
            && self.grant.allowed_devices.iter().any(|item| item == trimmed)
            && self.device_bindings.contains_key(trimmed)
    }

    pub fn is_device_authorized<'a>(
        &self,
        device_id: &str,
        paired_book: Option<&'a [PairedDeviceRecord]>,
    ) -> Option<&'a PairedDeviceRecord> {
        let trimmed = device_id.trim();
        if trimmed.is_empty() || !self.grant.allowed_devices.iter().any(|item| item == trimmed) {
            return None;
        }
        let binding = self.device_bindings.get(trimmed)?;
        if binding.fingerprint.is_empty() || binding.paired_at <= 0 {
            return None;
        }
        let devices = paired_book?;
        devices.iter().find(|record| {
            record.id == trimmed
                && !record.fingerprint.is_empty()
                && record.paired_at > 0
                && record.fingerprint == binding.fingerprint
                && record.paired_at == binding.paired_at
        })
    }

    pub fn phone_session(&self, provider: &str, session_id: &str) -> Option<&PhoneSessionRecord> {
        self.ledger.find_phone_session(provider, session_id)
    }

    pub fn register_phone_session_alias(&mut self, provider: &str, source_session_id: &str, alias_session_id: &str) -> bool {
        self.ledger.register_phone_session_alias(provider, source_session_id, alias_session_id)
    }

    fn binding_of(&self, device_id: &str) -> Option<(String, i64)> {
        self.device_bindings.get(device_id).map(|item| (item.fingerprint.clone(), item.paired_at))
    }

    pub fn find_dir(&self, dir_id: &str) -> Option<&AllowedNewSessionDir> {
        self.grant.dirs.iter().find(|dir| dir.id == dir_id)
    }

    pub fn prune_unpaired_devices(
        &mut self,
        paired_book: &[PairedDeviceRecord],
        now_ms: i64,
    ) -> Result<Vec<String>, String> {
        let mut removed = Vec::new();
        let mut next_allowed = Vec::new();
        let mut next_bindings = BTreeMap::new();
        for id in &self.grant.allowed_devices {
            if self.is_device_authorized(id, Some(paired_book)).is_some() {
                if let Some(binding) = self.device_bindings.get(id) {
                    next_allowed.push(id.clone());
                    next_bindings.insert(id.clone(), binding.clone());
                    continue;
                }
            }
            removed.push(id.clone());
        }
        for id in &removed {
            self.ledger.forget_device(id);
        }
        let bindings_changed = next_bindings != self.device_bindings;
        if removed.is_empty() && !bindings_changed {
            return Ok(Vec::new());
        }
        self.grant.allowed_devices = next_allowed;
        self.device_bindings = next_bindings;
        self.grant.updated_at = now_ms;
        if let Some(path) = self.grants_path.as_deref() {
            save_grants_file(path, &self.grant, &self.device_bindings)?;
        }
        Ok(removed)
    }

    pub fn apply_authorized_update(
        &mut self,
        window_label: &str,
        input: SetNewSessionGrantInput,
        paired_book: &[PairedDeviceRecord],
        home_dir: &Path,
        app_dir: &Path,
        now_ms: i64,
    ) -> Result<(NewSessionGrant, Vec<String>), String> {
        let escalating = is_grant_escalation(&self.grant, &input);
        authorize_grant_window(window_label, escalating)?;
        self.apply_update_with_paired(input, paired_book, home_dir, app_dir, now_ms)
    }

    pub fn apply_update_with_paired(
        &mut self,
        input: SetNewSessionGrantInput,
        paired_book: &[PairedDeviceRecord],
        home_dir: &Path,
        app_dir: &Path,
        now_ms: i64,
    ) -> Result<(NewSessionGrant, Vec<String>), String> {
        let Some(grants_path) = self.grants_path.clone() else {
            return Err("Fuyu data directory is unavailable.".to_owned());
        };
        if input.dirs.len() > MAX_DIRS {
            return Err(format!("At most {MAX_DIRS} folders may be allowed."));
        }
        let previous_devices: BTreeSet<String> = self.grant.allowed_devices.iter().cloned().collect();
        let paired_by_id: BTreeMap<&str, &PairedDeviceRecord> = paired_book
            .iter()
            .filter(|record| !record.fingerprint.is_empty() && record.paired_at > 0)
            .map(|record| (record.id.as_str(), record))
            .collect();

        let mut allowed_devices = Vec::new();
        let mut device_bindings = BTreeMap::new();
        let mut seen_devices = BTreeSet::new();
        for raw in input.allowed_devices {
            let cleaned = clean_device_id(&raw).ok_or_else(|| "Invalid device id.".to_owned())?;
            if !seen_devices.insert(cleaned.clone()) || allowed_devices.len() >= MAX_DEVICES {
                continue;
            }
            let Some(paired) = paired_by_id.get(cleaned.as_str()) else {
                if previous_devices.contains(&cleaned) {
                    continue;
                }
                return Err("Selected phone is not currently paired.".to_owned());
            };
            if let Some(existing) = self.device_bindings.get(&cleaned) {
                if existing.fingerprint != paired.fingerprint || existing.paired_at != paired.paired_at {
                    self.ledger.forget_device(&cleaned);
                    continue;
                }
            }
            allowed_devices.push(cleaned.clone());
            device_bindings.insert(
                cleaned,
                DeviceIdentityBinding {
                    fingerprint: paired.fingerprint.clone(),
                    paired_at: paired.paired_at,
                },
            );
        }

        let mut agents = Vec::new();
        let mut seen_agents = BTreeSet::new();
        for raw in input.agents {
            let trimmed = raw.trim();
            if SUPPORTED_AGENTS.contains(&trimmed) && seen_agents.insert(trimmed.to_owned()) {
                agents.push(trimmed.to_owned());
            }
        }

        let mut dirs = Vec::new();
        let mut seen_paths = BTreeSet::new();
        for item in input.dirs {
            let canonical = validate_allowed_dir_path(&item.path, home_dir, app_dir)
                .map_err(|err| err.message().to_owned())?;
            if !claude_dir_trusted(home_dir, &canonical) {
                return Err(DirValidationError::NotTrustedByClaude.message().to_owned());
            }
            let normalized = canonical.to_string_lossy().to_string();
            let dedup_key = path_compare_key(&canonical);
            if !seen_paths.insert(dedup_key) {
                continue;
            }
            let existing = item
                .id
                .as_deref()
                .and_then(|id| {
                    self.grant
                        .dirs
                        .iter()
                        .find(|dir| dir.id == id && path_compare_key(Path::new(&dir.path)) == path_compare_key(&canonical))
                })
                .or_else(|| {
                    self.grant
                        .dirs
                        .iter()
                        .find(|dir| path_compare_key(Path::new(&dir.path)) == path_compare_key(&canonical))
                });
            let (id, added_at) = match existing {
                Some(old) => (old.id.clone(), old.added_at),
                None => (generate_random_dir_id()?, now_ms),
            };
            let label = clean_dir_label(item.label.as_deref(), &canonical);
            dirs.push(AllowedNewSessionDir {
                id,
                path: normalized,
                label,
                added_at,
            });
        }

        let next = NewSessionGrant {
            enabled: input.enabled,
            allowed_devices,
            dirs,
            agents,
            max_permission_mode: input.max_permission_mode,
            updated_at: now_ms,
        };
        save_grants_file(&grants_path, &next, &device_bindings)?;
        let next_set: BTreeSet<&str> = next.allowed_devices.iter().map(String::as_str).collect();
        let removed_devices: Vec<String> = previous_devices
            .into_iter()
            .filter(|id| !next_set.contains(id.as_str()))
            .collect();
        self.grant = next.clone();
        self.device_bindings = device_bindings;
        Ok((next, removed_devices))
    }

    pub fn forget_device(&mut self, device_id: &str, now_ms: i64) -> Result<bool, String> {
        let trimmed = device_id.trim();
        self.ledger.forget_device(trimmed);
        let before = self.grant.allowed_devices.len();
        self.grant.allowed_devices.retain(|item| item != trimmed);
        let removed_binding = self.device_bindings.remove(trimmed).is_some();
        if self.grant.allowed_devices.len() == before && !removed_binding {
            return Ok(false);
        }
        self.grant.updated_at = now_ms;
        let Some(path) = self.grants_path.as_deref() else {
            return Err("Fuyu data directory is unavailable.".to_owned());
        };
        save_grants_file(path, &self.grant, &self.device_bindings)?;
        Ok(true)
    }

    pub fn clear_logs(&mut self) -> Result<(), String> {
        self.ledger.clear_display_logs()
    }

    pub fn find_idempotent(&self, device_id: &str, client_id: &str, now_ms: i64) -> Option<&IdempotencyRecord> {
        self.ledger.find_idempotent(device_id, client_id, now_ms)
    }

    pub fn check_denied_rate_limit(&mut self, device_id: &str, now_ms: i64) -> Result<(), RateLimitHit> {
        self.ledger.check_denied_rate_limit(device_id, now_ms)
    }

    pub fn check_rate_limit(
        &mut self,
        device_id: &str,
        running_count: usize,
        now_ms: i64,
    ) -> Result<(), RateLimitHit> {
        self.ledger
            .check_launch_rate_limit(device_id, running_count.saturating_add(self.in_flight.len()), now_ms)
    }

    pub fn in_flight_count(&self) -> usize {
        self.in_flight.len()
    }

    pub fn has_in_flight_client(&self, device_id: &str, client_id: &str) -> bool {
        self.in_flight
            .values()
            .any(|item| item.device_id == device_id && item.client_id == client_id)
    }

    pub fn reserve_in_flight(&mut self, device_id: &str, client_id: &str) -> u64 {
        let token = self.next_in_flight_id;
        self.next_in_flight_id = self.next_in_flight_id.saturating_add(1);
        self.in_flight.insert(token, InFlightLaunch { device_id: device_id.to_owned(), client_id: client_id.to_owned() });
        token
    }

    pub fn reserve_launch(&mut self, device_id: &str, client_id: &str, now_ms: i64) -> u64 {
        let token = self.reserve_in_flight(device_id, client_id);
        self.ledger.reserve_launch_time(device_id, now_ms);
        token
    }

    pub fn release_in_flight(&mut self, token: u64) {
        self.in_flight.remove(&token);
    }

    pub fn record_accepted(&mut self, entry: NewSessionLogEntry, already_reserved: bool) {
        let binding = self.binding_of(&entry.device_id);
        self.ledger.record_accepted(entry, already_reserved, binding);
    }

    pub fn record_denied(
        &mut self,
        entry: NewSessionLogEntry,
        unauthorized: bool,
        counts_as_launch: bool,
        already_reserved: bool,
    ) -> bool {
        let binding = self.binding_of(&entry.device_id);
        self.ledger
            .record_denied(entry, unauthorized, counts_as_launch, already_reserved, binding)
    }
}

pub fn public_key_fingerprint(public_key: &str) -> String {
    let trimmed = public_key.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let digest = Sha256::digest(trimmed.as_bytes());
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

pub fn paired_device_book_path(app_dir: &Path) -> PathBuf {
    app_dir
        .join("plugins-v3")
        .join("data")
        .join("@fuyu")
        .join("mobile-bridge")
        .join("devices.json")
}

pub fn read_paired_device_book(app_dir: &Path) -> Result<Vec<PairedDeviceRecord>, PairedBookError> {
    let book_path = paired_device_book_path(app_dir);
    let raw = match fs::read_to_string(&book_path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err(PairedBookError::Corrupt),
    };
    let book = serde_json::from_str::<StoredBridgeBook>(&raw).map_err(|_| PairedBookError::Corrupt)?;
    let mut out = Vec::new();
    for device in book.devices {
        let Some(id) = clean_device_id(&device.id) else {
            continue;
        };
        let fingerprint = public_key_fingerprint(&device.public_key);
        if fingerprint.is_empty() || device.paired_at <= 0 {
            continue;
        }
        let raw_name = device
            .paired_name
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or(device.name.trim());
        out.push(PairedDeviceRecord {
            id,
            display_name: clip_display_name(raw_name),
            fingerprint,
            paired_at: device.paired_at,
        });
    }
    Ok(out)
}

pub fn generate_random_dir_id() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|error| format!("Could not generate folder id: {error}"))?;
    let mut id = String::with_capacity(36);
    id.push_str("dir-");
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(&mut id, "{byte:02x}");
    }
    Ok(id)
}

pub fn generate_uuid_v4() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|error| format!("Could not generate session id: {error}"))?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Ok(format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3],
        bytes[4], bytes[5],
        bytes[6], bytes[7],
        bytes[8], bytes[9],
        bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    ))
}

pub fn authorize_grant_window(label: &str, granting: bool) -> Result<(), String> {
    if label == "settings" {
        return Ok(());
    }
    if !granting && label == "main" {
        return Ok(());
    }
    Err("This window is not allowed to change mobile new-session grants.".to_owned())
}

pub fn authorize_read_window(label: &str) -> Result<(), String> {
    if label == "settings" || label == "main" {
        return Ok(());
    }
    Err("This window is not allowed to read mobile new-session grants.".to_owned())
}

pub fn is_grant_escalation(current: &NewSessionGrant, next: &SetNewSessionGrantInput) -> bool {
    if next.enabled && !current.enabled {
        return true;
    }
    if next.max_permission_mode == NewSessionPermissionCap::AcceptEdits
        && current.max_permission_mode != NewSessionPermissionCap::AcceptEdits
    {
        return true;
    }
    if next.allowed_devices.iter().any(|dev| !current.allowed_devices.contains(dev)) {
        return true;
    }
    if next.agents.iter().any(|agent| !current.agents.contains(agent)) {
        return true;
    }
    next.dirs.iter().any(|dir| {
        !current
            .dirs
            .iter()
            .any(|existing| path_compare_key(Path::new(&existing.path)) == path_compare_key(Path::new(&dir.path)))
    })
}

pub fn clean_device_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_DEVICE_ID_CHARS || trimmed.chars().any(|ch| ch.is_control()) {
        return None;
    }
    Some(trimmed.to_owned())
}

fn clean_dir_label(raw: Option<&str>, path: &Path) -> String {
    let candidate = raw
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.chars().filter(|ch| !ch.is_control()).take(MAX_LABEL_CHARS).collect::<String>())
        .filter(|value| !value.is_empty());
    if let Some(label) = candidate {
        return label;
    }
    path.file_name()
        .and_then(|name| name.to_str())
        .map(|name| name.chars().filter(|ch| !ch.is_control()).take(MAX_LABEL_CHARS).collect::<String>())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| path.to_string_lossy().chars().take(MAX_LABEL_CHARS).collect())
}

fn valid_dir_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_CHARS
        && id.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

fn read_grants_file(path: &Path) -> (NewSessionGrant, BTreeMap<String, DeviceIdentityBinding>) {
    let Ok(raw) = fs::read_to_string(path) else {
        return (NewSessionGrant::default(), BTreeMap::new());
    };
    let Ok(parsed) = serde_json::from_str::<StoredGrantsFile>(&raw) else {
        return (NewSessionGrant::default(), BTreeMap::new());
    };
    if parsed.version != GRANTS_VERSION {
        return (NewSessionGrant::default(), BTreeMap::new());
    }
    let allowed_devices: Vec<String> = parsed
        .allowed_devices
        .into_iter()
        .filter_map(|id| clean_device_id(&id))
        .take(MAX_DEVICES)
        .collect();
    let allowed_set: BTreeSet<&str> = allowed_devices.iter().map(String::as_str).collect();
    let device_bindings: BTreeMap<String, DeviceIdentityBinding> = parsed
        .device_bindings
        .into_iter()
        .filter_map(|(id, binding)| {
            let cleaned = clean_device_id(&id)?;
            if !allowed_set.contains(cleaned.as_str()) {
                return None;
            }
            let fp = binding.fingerprint.trim().to_ascii_lowercase();
            if fp.len() != 64 || !fp.chars().all(|c| c.is_ascii_hexdigit()) || binding.paired_at <= 0 {
                return None;
            }
            Some((
                cleaned,
                DeviceIdentityBinding {
                    fingerprint: fp,
                    paired_at: binding.paired_at,
                },
            ))
        })
        .collect();
    let agents = parsed
        .agents
        .into_iter()
        .filter(|agent| SUPPORTED_AGENTS.contains(&agent.as_str()))
        .collect();
    let dirs = parsed
        .dirs
        .into_iter()
        .filter(|dir| valid_dir_id(&dir.id) && !dir.path.trim().is_empty() && !dir.path.contains('\0'))
        .take(MAX_DIRS)
        .collect();
    (
        NewSessionGrant {
            enabled: parsed.enabled,
            allowed_devices,
            dirs,
            agents,
            max_permission_mode: parsed.max_permission_mode,
            updated_at: parsed.updated_at,
        },
        device_bindings,
    )
}

fn save_grants_file(
    path: &Path,
    grant: &NewSessionGrant,
    device_bindings: &BTreeMap<String, DeviceIdentityBinding>,
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("Could not create grants directory: {error}"))?;
    }
    let stored = StoredGrantsFile {
        version: GRANTS_VERSION,
        enabled: grant.enabled,
        allowed_devices: grant.allowed_devices.clone(),
        device_bindings: device_bindings.clone(),
        dirs: grant.dirs.clone(),
        agents: grant.agents.clone(),
        max_permission_mode: grant.max_permission_mode,
        updated_at: grant.updated_at,
    };
    let body = serde_json::to_vec_pretty(&stored)
        .map_err(|error| format!("Could not encode mobile new-session grants: {error}"))?;
    fuyu_base::fs_write::replace_file(path, &body)
        .map_err(|error| format!("Could not write mobile new-session grants: {error}"))
}

#[cfg(test)]
#[path = "mobile_new_session_grants_tests.rs"]
mod tests;
