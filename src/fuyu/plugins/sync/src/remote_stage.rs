use std::collections::{BTreeMap, BTreeSet};

use crate::{
    clock::is_valid_device_id,
    config::{
        ConfirmReason, ENCRYPTION_DATA_KEY_SECRET, EncryptionState, ErrorInfo, SyncConfirm,
        SyncDevice, SyncPhase, SyncStatus,
    },
    crypto::{DataKey, ENCRYPTION_VERSION},
    e2ee::remove_secret_val,
    layout::{
        Cipher, DEVICES_DIR, DeviceInfo, META_FILE, Meta, SCHEMA_VERSION, decode, decode_plain,
        device_info_path, encode, encode_plain, is_sealed,
    },
    round::{RoundDeps, RoundOptions},
    services::Pace,
    store::{State, another_location_needs_key, record_encryption, save_state},
    transport::{RemoteBackend, TransportError},
};

pub struct PreparedRemote {
    pub cipher: Cipher,
    pub remote_device_ids: Vec<String>,
    pub remote_device_listings: BTreeMap<String, BTreeSet<String>>,
    pub remote_files_cache: BTreeMap<String, Vec<u8>>,
}

pub enum PrepareStop {
    Done { retry_needed: bool },
}

fn fail_transport(status: &mut SyncStatus, err: TransportError) -> PrepareStop {
    match err {
        TransportError::Unavailable(info) => {
            status.phase = SyncPhase::FolderMissing;
            status.error = Some(info);
            PrepareStop::Done { retry_needed: true }
        }
        TransportError::Failed(info) => {
            status.phase = SyncPhase::Error;
            status.error = Some(info);
            PrepareStop::Done {
                retry_needed: false,
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn prepare_remote_and_devices(
    deps: &RoundDeps,
    remote: &mut RemoteBackend,
    target: &str,
    device_id: &str,
    device_name: &str,
    system: &str,
    now_ms: u64,
    mut local_key: Option<DataKey>,
    key_unreadable: bool,
    secrets_err: Option<String>,
    options: RoundOptions,
    state: &mut State,
    status: &mut SyncStatus,
    pace: &mut Pace,
) -> Result<PreparedRemote, PrepareStop> {
    if let Err(err) = remote.check(pace).await {
        return Err(fail_transport(status, err));
    }

    let remote_meta: Option<Meta> = match remote.read(META_FILE, pace).await {
        Ok(Some(bytes)) => match decode_plain(META_FILE, &bytes)
            .and_then(|v| serde_json::from_value::<Meta>(v).map_err(|e| e.to_string()))
        {
            Ok(meta) => {
                if meta.schema_version > SCHEMA_VERSION {
                    status.phase = SyncPhase::NewerVersion;
                    status.error = None;
                    status.confirm = None;
                    return Err(PrepareStop::Done {
                        retry_needed: false,
                    });
                }
                Some(meta)
            }
            Err(why) => {
                status.phase = SyncPhase::Error;
                status.error = Some(ErrorInfo::IoFailed { why });
                return Err(PrepareStop::Done {
                    retry_needed: false,
                });
            }
        },
        Ok(None) => None,
        Err(err) => return Err(fail_transport(status, err)),
    };

    let listed_devs = match remote.list(DEVICES_DIR, pace).await {
        Ok(list) => list,
        Err(err) => return Err(fail_transport(status, err)),
    };
    let remote_device_ids: Vec<String> = listed_devs
        .into_iter()
        .filter(|e| e.is_dir && is_valid_device_id(&e.name))
        .map(|e| e.name)
        .collect();

    let mut remote_files_cache: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut remote_device_listings: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for dev in &remote_device_ids {
        let dir = format!("{DEVICES_DIR}/{dev}");
        match remote.list(&dir, pace).await {
            Ok(children) => {
                let names: BTreeSet<String> = children
                    .into_iter()
                    .filter(|c| !c.is_dir && c.name.ends_with(".json"))
                    .map(|c| c.name)
                    .collect();
                remote_device_listings.insert(dev.clone(), names);
            }
            Err(TransportError::Unavailable(info)) => {
                status.phase = SyncPhase::FolderMissing;
                status.error = Some(info);
                return Err(PrepareStop::Done { retry_needed: true });
            }
            Err(TransportError::Failed(_)) => {
                status.skipped_files += 1;
            }
        }
    }

    let cipher = if let Some(enc_meta) = remote_meta.as_ref().and_then(|m| m.encryption.as_ref()) {
        if enc_meta.version > ENCRYPTION_VERSION {
            status.phase = SyncPhase::NewerVersion;
            status.error = Some(ErrorInfo::CryptoNewer);
            return Err(PrepareStop::Done {
                retry_needed: false,
            });
        }
        let key_id = enc_meta.key_id();
        state.encrypted_key_id = Some(key_id.clone());
        state.known_plain = false;
        state.plain_agreed = None;
        let _ = save_state(&*deps.fs, state).await;
        let _ = record_encryption(&*deps.fs, target, Some(&key_id), now_ms).await;

        if let Some(key) = local_key.as_ref().filter(|k| k.key_check() == enc_meta.key_check) {
            status.encryption.state = EncryptionState::Unlocked;
            status.encryption.has_local_key = true;
            status.encryption.key_id = Some(key_id);
            Cipher::Encrypted(key.clone())
        } else if key_unreadable {
            status.phase = SyncPhase::Error;
            status.error = Some(ErrorInfo::SecretsFailed {
                why: secrets_err.unwrap_or_else(|| "credential store unavailable".into()),
            });
            return Err(PrepareStop::Done { retry_needed: true });
        } else {
            status.encryption.state = EncryptionState::Locked;
            status.encryption.has_local_key = local_key.is_some();
            status.encryption.key_id = Some(key_id);
            status.phase = SyncPhase::Locked;
            status.error = None;
            status.confirm = None;
            return Err(PrepareStop::Done {
                retry_needed: false,
            });
        }
    } else {
        let mut sealed_paths = BTreeSet::new();
        for (dev, files) in &remote_device_listings {
            for file_name in files {
                let rel_path = format!("{DEVICES_DIR}/{dev}/{file_name}");
                match remote.read(&rel_path, pace).await {
                    Ok(Some(bytes)) => {
                        if is_sealed(&bytes) {
                            sealed_paths.insert(rel_path.clone());
                        } else {
                            state.no_longer_sealed(&rel_path);
                        }
                        remote_files_cache.insert(rel_path, bytes);
                    }
                    Ok(None) => state.no_longer_sealed(&rel_path),
                    Err(TransportError::Unavailable(info)) => {
                        status.phase = SyncPhase::FolderMissing;
                        status.error = Some(info);
                        return Err(PrepareStop::Done { retry_needed: true });
                    }
                    Err(TransportError::Failed(_)) => {
                        status.skipped_files += 1;
                    }
                }
            }
        }
        let unagreed_sealed = sealed_paths.iter().any(|p| {
            state
                .plain_agreed
                .as_ref()
                .is_none_or(|agreed| !agreed.contains(p))
        });
        let was_encrypted = state.encrypted_key_id.is_some();

        if was_encrypted || unagreed_sealed {
            if !options.allow_plain {
                status.phase = SyncPhase::NeedsConfirm;
                status.confirm = Some(SyncConfirm {
                    reason: ConfirmReason::EncryptionRemoved,
                    category: None,
                    removed: 0,
                    total: 0,
                });
                status.error = None;
                return Err(PrepareStop::Done {
                    retry_needed: false,
                });
            }
            let old_key_id = state.encrypted_key_id.take();
            let _ = record_encryption(&*deps.fs, target, None, now_ms).await;
            if !another_location_needs_key(&*deps.fs, old_key_id.as_deref()).await {
                let _ = remove_secret_val(&*deps.secrets, ENCRYPTION_DATA_KEY_SECRET).await;
                local_key = None;
            }
            state.known_plain = true;
            state.plain_agreed = Some(sealed_paths);
            let _ = save_state(&*deps.fs, state).await;
        } else if state.synced_once
            && (remote_meta.is_none() || remote_device_ids.is_empty())
            && !options.allow_reset
        {
            status.phase = SyncPhase::NeedsConfirm;
            status.confirm = Some(SyncConfirm {
                reason: ConfirmReason::RemoteCleared,
                category: None,
                removed: 0,
                total: 0,
            });
            status.error = None;
            return Err(PrepareStop::Done {
                retry_needed: false,
            });
        }

        if remote_meta.is_none() {
            let fresh_meta = Meta::new(now_ms);
            match encode_plain(&fresh_meta) {
                Ok(bytes) => {
                    if let Err(err) = remote.write(META_FILE, &bytes, pace).await {
                        return Err(fail_transport(status, err));
                    }
                }
                Err(why) => {
                    status.phase = SyncPhase::Error;
                    status.error = Some(ErrorInfo::IoFailed { why });
                    return Err(PrepareStop::Done {
                        retry_needed: false,
                    });
                }
            }
        }
        state.known_plain = true;
        status.encryption.state = EncryptionState::Off;
        status.encryption.has_local_key = local_key.is_some();
        status.encryption.key_id = None;
        Cipher::Plain
    };

    let own_info = DeviceInfo {
        device_id: device_id.to_owned(),
        name: device_name.trim().to_owned(),
        platform: system.to_owned(),
        app_version: env!("CARGO_PKG_VERSION").into(),
        last_sync_at: now_ms,
        older_until: None,
    };
    let own_info_path = device_info_path(device_id);
    if let Ok(encoded_info) = encode(&own_info_path, SCHEMA_VERSION, &own_info, &cipher)
        && remote.write(&own_info_path, &encoded_info, pace).await.is_ok()
    {
        state.device_info_at = now_ms;
    }

    let mut devices = vec![SyncDevice {
        device_id: device_id.to_owned(),
        name: own_info.name,
        platform: own_info.platform,
        app_version: own_info.app_version,
        last_sync_at: now_ms,
        this_device: true,
    }];
    for peer_id in &remote_device_ids {
        if peer_id == device_id {
            continue;
        }
        let info_path = device_info_path(peer_id);
        let bytes_opt = match remote_files_cache.remove(&info_path) {
            Some(b) => Some(b),
            None => match remote.read(&info_path, pace).await {
                Ok(opt) => opt,
                Err(_) => {
                    status.skipped_files += 1;
                    None
                }
            },
        };
        if let Some(bytes) = bytes_opt {
            if matches!(cipher, Cipher::Plain) && is_sealed(&bytes) {
                continue;
            }
            if let Ok(val) = decode(&info_path, &bytes, &cipher)
                && let Ok(info) = serde_json::from_value::<DeviceInfo>(val)
            {
                devices.push(SyncDevice {
                    device_id: peer_id.clone(),
                    name: info.name,
                    platform: info.platform,
                    app_version: info.app_version,
                    last_sync_at: info.last_sync_at,
                    this_device: false,
                });
                continue;
            }
        }
        devices.push(SyncDevice {
            device_id: peer_id.clone(),
            name: String::new(),
            platform: String::new(),
            app_version: String::new(),
            last_sync_at: 0,
            this_device: false,
        });
    }
    devices.sort_by(|a, b| {
        b.this_device
            .cmp(&a.this_device)
            .then_with(|| b.last_sync_at.cmp(&a.last_sync_at))
            .then_with(|| a.device_id.cmp(&b.device_id))
    });
    status.devices = devices;

    Ok(PreparedRemote {
        cipher,
        remote_device_ids,
        remote_device_listings,
        remote_files_cache,
    })
}
