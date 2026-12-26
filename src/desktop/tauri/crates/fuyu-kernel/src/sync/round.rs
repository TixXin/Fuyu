use serde_json::Value;
use std::{collections::BTreeSet, path::Path};

use super::{
    backend::{Backend, BackendError},
    base::{self, Place, State},
    categories::Category,
    codec::{self, Cipher},
    config::SyncCategory,
    crypto::{migrate::list_all_device_files, DataKey},
    device,
    layout::{self, DeviceInfo, Doc, DocFile, Meta, SCHEMA_VERSION},
    merge::{self, Rules},
    older_versions::{self, Writers},
    read_ahead::ReadAhead,
    stored_file::LoadError,
    Hlc,
};

const DEVICE_INFO_EVERY_MS: u64 = 60 * 60 * 1000;

pub trait Clockwork {
    fn tick(&mut self) -> Hlc;
    fn observe(&mut self, seen: &Hlc);
    fn now_ms(&self) -> u64;
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    pub allow_deletions: bool,
    pub allow_reset: bool,
    pub allow_plain: bool,
    pub key_unreadable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Synced { changed_local: bool, pushed: bool },
    NotReady,
    NewerVersion,
    NeedsConfirm { removed: usize, total: usize },
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoundResult {
    FolderMissing(String),
    RemoteCleared,
    NewerVersion,
    EncryptionLocked { key_id: String },
    EncryptionRemoved,
    Failed(String),
    Done {
        categories: Vec<(SyncCategory, Outcome)>,
        devices: Vec<DeviceInfo>,
        skipped: Vec<String>,
        encrypted_key_id: Option<String>,
    },
}

pub struct Round<'a> {
    pub backend: &'a dyn Backend,
    pub me: &'a DeviceInfo,
    pub state_dir: &'a Path,
    pub place: Option<Place<'a>>,
    pub clock: &'a mut dyn Clockwork,
    pub options: Options,
    pub unlocked_key: Option<&'a DataKey>,
    pub backup: &'a mut dyn FnMut() -> Result<(), String>,
}

enum Remote {
    Docs(Vec<(String, Doc)>),
    Newer,
}

struct Others {
    ids: Vec<String>,
    writers: Writers,
}

enum Contents {
    Plain { own_file: bool },
    Unclear { own_file: bool },
    Sealed,
}

struct Opened {
    cipher: Cipher,
    key_id: Option<String>,
    ids: Vec<String>,
}

enum DecodedFile {
    Missing,
    Newer,
    Value(Value),
}

fn read_plain_meta(backend: &dyn Backend) -> Result<Option<Value>, BackendError> {
    match backend.read(layout::META_FILE)? {
        Some(bytes) => codec::decode_plain(layout::META_FILE, &bytes)
            .map(Some)
            .map_err(BackendError::Failed),
        None => Ok(None),
    }
}

fn failed(error: BackendError) -> RoundResult {
    match error {
        BackendError::Unavailable(message) => RoundResult::FolderMissing(message),
        BackendError::Failed(message) => RoundResult::Failed(message),
    }
}

fn read_json(files: &ReadAhead, path: &str, cipher: &Cipher) -> Result<DecodedFile, BackendError> {
    let Some(bytes) = files.read(path)? else {
        return Ok(DecodedFile::Missing);
    };
    if codec::peek_schema_version(&bytes).is_some_and(|version| version > u64::from(SCHEMA_VERSION)) {
        return Ok(DecodedFile::Newer);
    }
    let value = codec::decode(path, &bytes, cipher).map_err(BackendError::Failed)?;
    if layout::schema_version(&value) > u64::from(SCHEMA_VERSION) {
        return Ok(DecodedFile::Newer);
    }
    Ok(DecodedFile::Value(value))
}

impl Round<'_> {
    fn on_lan(&self) -> bool {
        self.place.is_some_and(|place| place.target == base::LAN_TARGET)
    }

    fn encryption_removed(&self, state: &mut State) -> RoundResult {
        if state.encrypted_key_id.is_none() {
            state.encrypted_key_id = Some(self.unlocked_key.map_or_else(|| base::UNKNOWN_KEY_ID.to_owned(), DataKey::key_id));
        }
        state.known_plain = false;
        state.plain_agreed = None;
        RoundResult::EncryptionRemoved
    }

    fn open(&mut self, state: &mut State, files: &ReadAhead, kinds: &[SyncCategory]) -> Result<Opened, RoundResult> {
        let meta = match read_plain_meta(self.backend).map_err(failed)? {
            Some(value) if layout::schema_version(&value) > u64::from(SCHEMA_VERSION) => {
                return Err(RoundResult::NewerVersion);
            }
            Some(value) => Some(
                serde_json::from_value::<Meta>(value)
                    .map_err(|error| RoundResult::Failed(format!("meta.json is not readable: {error}")))?,
            ),
            None => None,
        };
        let missing = meta.is_none();
        if let Some(enc) = meta.and_then(|meta| meta.encryption) {
            let key_id = enc.key_id();
            if let Some(key) = self.unlocked_key.filter(|key| key.key_check() == enc.key_check) {
                state.encrypted_key_id = Some(key_id.clone());
                state.known_plain = false;
                state.plain_agreed = None;
                return Ok(Opened { cipher: Cipher::Encrypted(key.clone()), key_id: Some(key_id), ids: self.device_ids().map_err(failed)? });
            }
            state.encrypted_key_id = Some(key_id.clone());
            state.known_plain = false;
            state.plain_agreed = None;
            return Err(RoundResult::EncryptionLocked { key_id });
        }
        if self.options.allow_plain && !self.on_lan() {
            state.encrypted_key_id = None;
            state.known_plain = true;
            state.plain_agreed = Some(BTreeSet::new());
        } else if !self.on_lan() {
            self.check_unencrypted(state, missing).map_err(failed)?.map_or(Ok(()), Err)?;
        }
        if missing && state.synced_once && !self.options.allow_reset {
            return Err(RoundResult::RemoteCleared);
        }
        let ids = self.device_ids().map_err(failed)?;
        if !self.on_lan() && self.sealed_files_stop(state, files, &ids, kinds).map_err(failed)? {
            return Err(self.encryption_removed(state));
        }
        if missing {
            let fresh = Meta::new(self.clock.now_ms());
            let raw = codec::encode_plain(layout::META_FILE, &fresh).map_err(RoundResult::Failed)?;
            self.backend.write(layout::META_FILE, &raw).map_err(failed)?;
        }
        Ok(Opened { cipher: Cipher::Plain, key_id: None, ids })
    }

    fn sealed_files_stop(&self, state: &mut State, files: &ReadAhead, ids: &[String], kinds: &[SyncCategory]) -> Result<bool, BackendError> {
        let mut sealed = BTreeSet::new();
        let mut plain = BTreeSet::new();
        let me = &self.me.device_id;
        for id in ids.iter().filter(|id| *id != me).chain([me]) {
            let docs = kinds.iter().filter(|kind| !kind.needs_encryption()).map(|kind| layout::category_path(id, kind.name()));
            for path in docs.chain([layout::device_info_path(id)]) {
                match files.sealed(&path)? {
                    Some(true) => sealed.insert(path),
                    Some(false) => plain.insert(path),
                    None => false,
                };
            }
        }
        let Some(agreed) = &mut state.plain_agreed else { return Ok(!sealed.is_empty()) };
        let stops = !self.options.allow_plain && !sealed.is_subset(agreed);
        agreed.retain(|path| !plain.contains(path));
        agreed.extend(sealed);
        Ok(stops)
    }

    fn device_ids(&self) -> Result<Vec<String>, BackendError> {
        let listed = self.backend.list(layout::DEVICES_DIR)?;
        Ok(listed.into_iter().filter(|listed| listed.is_dir && device::is_valid_id(&listed.name)).map(|listed| listed.name).collect())
    }

    fn check_unencrypted(&self, state: &mut State, meta_missing: bool) -> Result<Option<RoundResult>, BackendError> {
        if state.plain_agreed.is_some() {
            return Ok(None);
        }
        let marked = state.encrypted_key_id.as_deref();
        let in_doubt = marked == Some(base::UNKNOWN_KEY_ID) || (marked.is_none() && state.synced_once && !state.known_plain);
        let was_encrypted = marked.is_some_and(|id| id != base::UNKNOWN_KEY_ID) || (in_doubt && self.unlocked_key.is_some());
        let needs_proof = in_doubt && (marked.is_some() || self.options.key_unreadable);
        if was_encrypted || (needs_proof && meta_missing) {
            return Ok(Some(self.encryption_removed(state)));
        }
        if state.known_plain && !meta_missing {
            return Ok(None);
        }
        Ok(match self.contents(meta_missing)? {
            Contents::Sealed => Some(self.encryption_removed(state)),
            Contents::Plain { own_file } if needs_proof && !own_file => Some(self.encryption_removed(state)),
            Contents::Unclear { own_file } if !state.known_plain && (meta_missing || !own_file) => Some(RoundResult::EncryptionRemoved),
            _ => None,
        })
    }

    fn contents(&self, meta_missing: bool) -> Result<Contents, BackendError> {
        let own_dir = format!("{}/{}/", layout::DEVICES_DIR, self.me.device_id);
        let files = list_all_device_files(self.backend)?;
        let mut own_file = false;
        let mut unclear = files.is_empty() && (!self.device_ids()?.is_empty() || (meta_missing && self.has_devices_dir()?));
        for path in files {
            match self.backend.read(&path) {
                Ok(Some(bytes)) if codec::is_sealed(&bytes) => return Ok(Contents::Sealed),
                Ok(Some(bytes)) if codec::decode_plain(&path, &bytes).is_ok() => own_file |= path.starts_with(&own_dir),
                Ok(_) | Err(BackendError::Failed(_)) => unclear = true,
                Err(error) => return Err(error),
            }
        }
        Ok(if unclear { Contents::Unclear { own_file } } else { Contents::Plain { own_file } })
    }

    fn has_devices_dir(&self) -> Result<bool, BackendError> {
        let Some((root, name)) = layout::DEVICES_DIR.rsplit_once('/') else { return Ok(false) };
        Ok(self.backend.list(root)?.iter().any(|listed| listed.is_dir && listed.name == name))
    }

    fn record_encryption(&self, key_id: Option<&str>) {
        if let Some(Err(error)) = self.place.map(|place| base::record_encryption(place, key_id)) {
            eprintln!("could not update the list of encrypted sync locations: {error}");
        }
    }

    fn devices(&self, ids: &[String], files: &ReadAhead, cipher: &Cipher, skipped: &mut Vec<String>) -> Result<Vec<DeviceInfo>, BackendError> {
        let mut devices = Vec::new();
        for id in ids {
            let path = layout::device_info_path(id);
            match read_json(files, &path, cipher) {
                Ok(DecodedFile::Value(value)) => match serde_json::from_value::<DeviceInfo>(value) {
                    Ok(info) if info.device_id == *id => devices.push(info),
                    _ => skipped.push(path),
                },
                Ok(DecodedFile::Missing) => {}
                Ok(DecodedFile::Newer) | Err(BackendError::Failed(_)) => skipped.push(path),
                Err(error) => return Err(error),
            }
        }
        Ok(devices)
    }

    fn remote_docs(
        &self,
        category: SyncCategory,
        others: &[String],
        files: &ReadAhead,
        cipher: &Cipher,
        state: &mut State,
        skipped: &mut Vec<String>,
    ) -> Result<Remote, BackendError> {
        let mut docs = Vec::new();
        for other in others {
            let path = layout::category_path(other, category.name());
            let value = match read_json(files, &path, cipher) {
                Ok(DecodedFile::Value(value)) => value,
                Ok(DecodedFile::Missing) => continue,
                Ok(DecodedFile::Newer) => return Ok(Remote::Newer),
                Err(BackendError::Failed(_)) => {
                    skipped.push(path);
                    continue;
                }
                Err(error) => return Err(error),
            };
            match serde_json::from_value::<DocFile>(value) {
                Ok(file) if file.category == category.name() && file.device_id == *other => {
                    if state.seen_writes.get(&path).is_some_and(|seen| file.written_at < *seen) {
                        skipped.push(path);
                        continue;
                    }
                    state.seen_writes.insert(path, file.written_at);
                    docs.push((file.device_id, file.doc));
                }
                _ => skipped.push(path),
            }
        }
        Ok(Remote::Docs(docs))
    }

    fn uploaded(&self, category: SyncCategory, files: &ReadAhead, cipher: &Cipher) -> Option<DocFile> {
        match read_json(files, &layout::category_path(&self.me.device_id, category.name()), cipher) {
            Ok(DecodedFile::Value(value)) => serde_json::from_value(value).ok(),
            _ => None,
        }
    }

    fn push(&mut self, category: SyncCategory, doc: &Doc, current: Option<&DocFile>, cipher: &Cipher) -> Result<bool, BackendError> {
        let path = layout::category_path(&self.me.device_id, category.name());
        if current.is_some_and(|file| file.doc == *doc && file.schema_version == SCHEMA_VERSION) {
            return Ok(false);
        }
        let written_at = current.map_or(0, |file| file.written_at.saturating_add(1)).max(self.clock.now_ms());
        let file = DocFile {
            schema_version: SCHEMA_VERSION,
            category: category.name().into(),
            device_id: self.me.device_id.clone(),
            written_at,
            doc: doc.clone(),
        };
        let bytes = codec::encode(&path, SCHEMA_VERSION, &file, cipher).map_err(BackendError::Failed)?;
        self.backend.write(&path, &bytes)?;
        Ok(true)
    }

    fn sync_one(
        &mut self,
        category: &mut dyn Category,
        others: &Others,
        files: &ReadAhead,
        cipher: &Cipher,
        state: &mut State,
        skipped: &mut Vec<String>,
    ) -> Result<Outcome, BackendError> {
        let kind = category.kind();
        let local = match category.load() {
            Ok(Some(local)) => local,
            Ok(None) => return Ok(Outcome::NotReady),
            Err(error) => return Ok(Outcome::Failed(error)),
        };
        let (base, damaged) = match base::load(self.state_dir, kind.name()) {
            Ok(base) => (base, false),
            Err(LoadError::Damaged(error)) => {
                eprintln!("{error}; comparing as if it were the first time");
                state.restarted.insert(kind.name().to_owned());
                (None, true)
            }
            Err(LoadError::Unreadable(error)) => return Ok(Outcome::Failed(error)),
        };
        let mut remotes = match self.remote_docs(kind, &others.ids, files, cipher, state, skipped)? {
            Remote::Docs(docs) => docs,
            Remote::Newer => return Ok(Outcome::NewerVersion),
        };
        for stamp in remotes.iter().flat_map(|(_, doc)| doc.stamps()) {
            self.clock.observe(stamp);
        }
        let first = base.is_none();
        let pinned = |id: &str| category.pinned(id);
        let rules = Rules { first, keeps_pinned: state.restarted.contains(kind.name()), pinned: &pinned };
        let uploaded = self.uploaded(kind, files, cipher);
        let mut merged = local.clone();
        if let Some(base) = &base {
            merge::restamp_edits(&mut merged, base, uploaded.as_ref().map(|file| &file.doc), &self.me.device_id, self.clock.now_ms());
        }
        older_versions::take_later_content(&mut merged, &remotes, &category.put_back_since(), &self.me.device_id);
        older_versions::keep_new_values(&mut merged, &mut remotes, &others.writers, &self.me.device_id);
        {
            let clock = &mut *self.clock;
            let mut tick = || clock.tick();
            for (_, remote) in &remotes {
                merged = merge::merge(&merged, remote, base.as_ref(), &rules, &mut tick);
            }
            category.tidy(&mut merged, &mut tick);
        }
        let now_ms = self.clock.now_ms();
        merge::prune(&mut merged, now_ms);
        let removed = local
            .entries
            .keys()
            .filter(|id| !merged.entries.contains_key(*id) && !super::categories::daily_widgets::is_expired(id, now_ms))
            .count();
        if merge::needs_brake(&local, removed) && !self.options.allow_deletions {
            return Ok(Outcome::NeedsConfirm { removed, total: local.entries.len() });
        }
        let changed_local = merged != local;
        if changed_local {
            if first && !state.backed_up {
                if let Err(error) = (self.backup)() {
                    return Ok(Outcome::Failed(error));
                }
                state.backed_up = true;
            }
            if let Err(error) = category.store(&merged) {
                return Ok(Outcome::Failed(error));
            }
        }
        let pushed = self.push(kind, &merged, uploaded.as_ref(), cipher)?;
        if pushed {
            state.no_longer_sealed(&layout::category_path(&self.me.device_id, kind.name()));
        }
        let kept = if damaged { base::keep_damaged(self.state_dir, kind.name()) } else { Ok(()) };
        if let Err(error) = kept.and_then(|()| base::save(self.state_dir, kind.name(), &category.base(&merged))) {
            return Ok(Outcome::Failed(error));
        }
        state.restarted.remove(kind.name());
        Ok(Outcome::Synced { changed_local, pushed })
    }

    fn write_device_info(&mut self, state: &mut State, devices: &mut Vec<DeviceInfo>, cipher: &Cipher) {
        let now = self.clock.now_ms();
        let mut info = self.me.clone();
        info.last_sync_at = now;
        let known = devices.iter().find(|device| device.device_id == info.device_id);
        info.older_until = state.older_until.clone().or_else(|| older_versions::older_until(known, &info.app_version, || self.clock.tick()));
        state.older_until.clone_from(&info.older_until);
        let stale = known.is_none_or(|known| {
            known.name != info.name || known.platform != info.platform || known.app_version != info.app_version || known.older_until != info.older_until
        });
        if stale || now.saturating_sub(state.device_info_at) >= DEVICE_INFO_EVERY_MS {
            let path = layout::device_info_path(&info.device_id);
            if codec::encode(&path, SCHEMA_VERSION, &info, cipher)
                .ok()
                .is_some_and(|bytes| self.backend.write(&path, &bytes).is_ok())
            {
                state.device_info_at = now;
                state.no_longer_sealed(&path);
                devices.retain(|device| device.device_id != info.device_id);
                devices.push(info);
            }
        }
    }

    pub fn run(
        &mut self,
        categories: &mut [&mut dyn Category],
        disabled: &[SyncCategory],
    ) -> RoundResult {
        if let Err(error) = self.backend.check() {
            return RoundResult::FolderMissing(error.message().to_string());
        }
        let opened = match self.place {
            Some(place) => base::state_at(place, self.unlocked_key.map(DataKey::key_id).as_deref()),
            None => base::read_state(self.state_dir),
        };
        let mut state = match opened {
            Ok(state) => state,
            Err(error) => return RoundResult::Failed(error),
        };
        if self.on_lan() {
            state.encrypted_key_id = None;
            state.known_plain = true;
        }
        let before = state.clone();
        let kinds: Vec<SyncCategory> = categories.iter().map(|category| category.kind()).collect();
        let files = ReadAhead::new(self.backend);
        let opened = self.open(&mut state, &files, &kinds);
        if let Ok(Opened { key_id: Some(key_id), .. }) | Err(RoundResult::EncryptionLocked { key_id }) = &opened {
            self.record_encryption(Some(key_id));
        }
        if state != before || (opened.is_ok() && !state.synced_once) {
            if let Err(error) = base::save_state(self.state_dir, &state) {
                return RoundResult::Failed(error);
            }
        }
        if state.plain_agreed.is_some() && before.plain_agreed.is_none() {
            self.record_encryption(None);
        }
        let Opened { cipher, key_id: encrypted_key_id, ids } = match opened {
            Ok(opened) => opened,
            Err(result) => return result,
        };
        let mut skipped = Vec::new();
        let mut devices = match self.devices(&ids, &files, &cipher, &mut skipped) {
            Ok(found) => found,
            Err(error) => return failed(error),
        };
        let ids: Vec<String> = ids.into_iter().filter(|id| *id != self.me.device_id).collect();
        let others = Others { writers: Writers::new(&ids, &devices), ids };
        let mut outcomes = Vec::new();
        for category in categories.iter_mut() {
            let kind = category.kind();
            if kind.needs_encryption() && matches!(cipher, Cipher::Plain) {
                let _ = self.backend.delete(&layout::category_path(&self.me.device_id, kind.name()));
                outcomes.push((kind, Outcome::NotReady));
                continue;
            }
            let outcome = match self.sync_one(&mut **category, &others, &files, &cipher, &mut state, &mut skipped) {
                Ok(outcome) => outcome,
                Err(BackendError::Unavailable(message)) => return RoundResult::FolderMissing(message),
                Err(BackendError::Failed(message)) => Outcome::Failed(message),
            };
            outcomes.push((kind, outcome));
        }
        for kind in disabled {
            let _ = self.backend.delete(&layout::category_path(&self.me.device_id, kind.name()));
        }
        self.write_device_info(&mut state, &mut devices, &cipher);
        state.known_plain = encrypted_key_id.is_none();
        state.synced_once = true;
        state.encrypted_key_id.clone_from(&encrypted_key_id);
        state.last_sync_at = self.clock.now_ms();
        if let Err(error) = base::save_state(self.state_dir, &state) {
            return RoundResult::Failed(error);
        }
        if encrypted_key_id.is_none() && !before.known_plain {
            self.record_encryption(None);
        }
        devices.sort_by(|left, right| left.device_id.cmp(&right.device_id));
        RoundResult::Done {
            categories: outcomes,
            devices,
            skipped,
            encrypted_key_id,
        }
    }
}
