use std::sync::Arc;

use fuyu_plugin::{Failure, api::Caller};
use fuyu_system_data::fs::{Stat, State as FsState};
use fuyu_system_input::clipboard::{Content as ClipContent, Data as ClipData, Kind as ClipKind, Read as ClipRead, Write as ClipWrite};
use fuyu_system_machine::secrets::{Get as SecretGet, Remove as SecretRemove, Set as SecretSet};

use crate::{
    categories::text_sha256,
    config::{
        ENCRYPTION_DATA_KEY_SECRET, ErrorInfo, SyncBackendKind, SyncConfig, WEBDAV_PASSWORD_SECRET,
        load_config, save_config,
    },
    crypto::{
        CryptoError, DataKey, ENCRYPTION_VERSION, KdfStrength, MIN_PASSPHRASE_CHARS,
        check_passphrase_strength, open_bytes, seal_bytes, unwrap_with_secret,
        wrap_data_key_with_params,
    },
    layout::{
        DEVICES_DIR, META_FILE, Meta, SCHEMA_VERSION, decode_plain, encode_plain, is_sealed,
        peek_schema_version,
    },
    services::{Clipboard, Fs, Net, Pace, Secrets, Timer},
    store::{
        State, another_location_needs_key, clear_state_dir, record_encryption, save_state,
        state_at_target, write_bytes_atomic,
    },
    transport::{FolderTransport, RemoteBackend, TransportError},
    webdav::WebdavTransport,
    webdav_proto::RateBudget,
};

pub struct E2eeDeps {
    pub fs: Arc<dyn Fs>,
    pub net: Arc<dyn Net>,
    pub secrets: Arc<dyn Secrets>,
    pub timer: Arc<dyn Timer>,
}

fn map_crypto_err(err: CryptoError) -> ErrorInfo {
    match err {
        CryptoError::PassphraseTooShort => ErrorInfo::PassphraseShort {
            min: MIN_PASSPHRASE_CHARS,
        },
        CryptoError::BadPassphrase => ErrorInfo::BadPassphrase,
        CryptoError::InvalidMeta => ErrorInfo::CryptoInvalidMeta,
        CryptoError::NewerVersion => ErrorInfo::CryptoNewer,
        CryptoError::RandomFailed => ErrorInfo::IoFailed {
            why: "random generator failed".into(),
        },
    }
}

fn map_transport_err(err: TransportError) -> ErrorInfo {
    match err {
        TransportError::Unavailable(info) | TransportError::Failed(info) => info,
    }
}

pub async fn get_secret_opt(secrets: &dyn Secrets, name: &str) -> Result<Option<String>, ErrorInfo> {
    match secrets
        .get(
            Caller::default(),
            SecretGet {
                name: name.to_owned(),
                plugin: None,
            },
        )
        .await
    {
        Ok(secret) => Ok(Some(secret.value)),
        Err(failure) if failure.code == Failure::NOT_FOUND => Ok(None),
        Err(failure) => Err(ErrorInfo::SecretsFailed {
            why: failure.message,
        }),
    }
}

pub async fn set_secret_val(
    secrets: &dyn Secrets,
    name: &str,
    value: &str,
) -> Result<(), ErrorInfo> {
    secrets
        .set(
            Caller::default(),
            SecretSet {
                name: name.to_owned(),
                value: value.to_owned(),
            },
        )
        .await
        .map_err(|failure| ErrorInfo::SecretsFailed {
            why: failure.message,
        })
}

pub async fn remove_secret_val(secrets: &dyn Secrets, name: &str) -> Result<(), ErrorInfo> {
    secrets
        .remove(
            Caller::default(),
            SecretRemove {
                name: name.to_owned(),
            },
        )
        .await
        .map_err(|failure| ErrorInfo::SecretsFailed {
            why: failure.message,
        })
}

pub async fn open_remote_for_config(
    deps: &E2eeDeps,
    config: &SyncConfig,
    now_ms: u64,
    budget: RateBudget,
) -> Result<(RemoteBackend, String), ErrorInfo> {
    let Some(target) = config.target_key() else {
        return Err(ErrorInfo::NeedBackend);
    };
    match config.active_backend() {
        SyncBackendKind::Folder => {
            let folder = config.folder.as_deref().ok_or(ErrorInfo::NeedBackend)?;
            Ok((
                RemoteBackend::Folder(FolderTransport::new(Arc::clone(&deps.fs), folder)),
                target,
            ))
        }
        SyncBackendKind::Webdav => {
            let webdav = config.webdav.as_ref().ok_or(ErrorInfo::NeedBackend)?;
            let password = get_secret_opt(&*deps.secrets, WEBDAV_PASSWORD_SECRET)
                .await?
                .ok_or(ErrorInfo::WebdavNeedPass)?;
            let transport = WebdavTransport::new(
                Arc::clone(&deps.net),
                Arc::clone(&deps.fs),
                Arc::clone(&deps.timer),
                &webdav.url,
                &webdav.username,
                &password,
                now_ms,
                budget,
            )?;
            Ok((RemoteBackend::Webdav(Box::new(transport)), target))
        }
        SyncBackendKind::Off | SyncBackendKind::Lan => Err(ErrorInfo::NeedBackend),
    }
}

async fn read_remote_meta(
    remote: &mut RemoteBackend,
    pace: &mut Pace,
) -> Result<Option<Meta>, ErrorInfo> {
    let Some(bytes) = remote
        .read(META_FILE, pace)
        .await
        .map_err(map_transport_err)?
    else {
        return Ok(None);
    };
    let val = decode_plain(META_FILE, &bytes).map_err(|why| ErrorInfo::IoFailed { why })?;
    let meta: Meta =
        serde_json::from_value(val).map_err(|_| ErrorInfo::CryptoInvalidMeta)?;
    if meta.schema_version > SCHEMA_VERSION {
        return Err(ErrorInfo::CryptoNewer);
    }
    Ok(Some(meta))
}

async fn list_all_device_files(
    remote: &mut RemoteBackend,
    pace: &mut Pace,
) -> Result<Vec<String>, ErrorInfo> {
    let devs = remote
        .list(DEVICES_DIR, pace)
        .await
        .map_err(map_transport_err)?;
    let mut files = Vec::new();
    for dev in devs {
        if !dev.is_dir {
            continue;
        }
        let dev_dir = format!("{DEVICES_DIR}/{}", dev.name);
        let children = remote
            .list(&dev_dir, pace)
            .await
            .map_err(map_transport_err)?;
        for child in children {
            if !child.is_dir && child.name.ends_with(".json") {
                files.push(format!("{dev_dir}/{}", child.name));
            }
        }
    }
    Ok(files)
}

pub async fn enable_encryption(
    deps: E2eeDeps,
    passphrase: String,
    kdf: KdfStrength,
    now_ms: u64,
    budget: RateBudget,
) -> Result<RateBudget, ErrorInfo> {
    check_passphrase_strength(&passphrase).map_err(map_crypto_err)?;
    let config = load_config(&*deps.fs).await.map_err(|_| ErrorInfo::ConfigUnreadable)?;
    let (mut remote, target) = open_remote_for_config(&deps, &config, now_ms, budget).await?;
    let mut pace = Pace::new(Arc::clone(&deps.timer));
    remote.check(&mut pace).await.map_err(map_transport_err)?;

    let mut meta = read_remote_meta(&mut remote, &mut pace)
        .await?
        .unwrap_or_else(|| Meta::new(now_ms));
    if meta.encryption.is_some() {
        return Err(ErrorInfo::AlreadyEncrypted);
    }

    let data_key = DataKey::generate().map_err(map_crypto_err)?;
    let enc_meta = wrap_data_key_with_params(
        &data_key,
        &passphrase,
        kdf.memory_kib,
        kdf.iterations,
        kdf.parallelism,
    )
    .map_err(map_crypto_err)?;

    set_secret_val(
        &*deps.secrets,
        ENCRYPTION_DATA_KEY_SECRET,
        &data_key.to_hex(),
    )
    .await?;

    for path in list_all_device_files(&mut remote, &mut pace).await? {
        let Some(bytes) = remote.read(&path, &mut pace).await.map_err(map_transport_err)? else {
            continue;
        };
        if is_sealed(&bytes) {
            continue;
        }
        let ver = peek_schema_version(&bytes)
            .and_then(|v| u32::try_from(v).ok())
            .unwrap_or(SCHEMA_VERSION);
        let sealed =
            seal_bytes(&data_key, &path, ver, &bytes).map_err(|why| ErrorInfo::IoFailed { why })?;
        remote
            .write(&path, &sealed, &mut pace)
            .await
            .map_err(map_transport_err)?;
    }

    let key_id = enc_meta.key_id();
    meta.encryption = Some(enc_meta);
    let meta_bytes = encode_plain(&meta).map_err(|why| ErrorInfo::IoFailed { why })?;
    remote
        .write(META_FILE, &meta_bytes, &mut pace)
        .await
        .map_err(map_transport_err)?;

    let mut state = state_at_target(&*deps.fs, &target, Some(&key_id), now_ms)
        .await
        .map_err(|why| ErrorInfo::IoFailed { why })?;
    state.encrypted_key_id = Some(key_id.clone());
    state.known_plain = false;
    state.plain_agreed = None;
    save_state(&*deps.fs, &state)
        .await
        .map_err(|why| ErrorInfo::IoFailed { why })?;
    record_encryption(&*deps.fs, &target, Some(&key_id), now_ms)
        .await
        .map_err(|why| ErrorInfo::IoFailed { why })?;

    Ok(remote.take_budget().unwrap_or_default())
}

pub async fn unlock_encryption(
    deps: E2eeDeps,
    secret: String,
    now_ms: u64,
    budget: RateBudget,
) -> Result<RateBudget, ErrorInfo> {
    let config = load_config(&*deps.fs).await.map_err(|_| ErrorInfo::ConfigUnreadable)?;
    let (mut remote, target) = open_remote_for_config(&deps, &config, now_ms, budget).await?;
    let mut pace = Pace::new(Arc::clone(&deps.timer));
    remote.check(&mut pace).await.map_err(map_transport_err)?;

    let meta = read_remote_meta(&mut remote, &mut pace)
        .await?
        .ok_or(ErrorInfo::NotEncrypted)?;
    let enc_meta = meta.encryption.ok_or(ErrorInfo::NotEncrypted)?;
    if enc_meta.version > ENCRYPTION_VERSION {
        return Err(ErrorInfo::CryptoNewer);
    }
    let data_key = unwrap_with_secret(&enc_meta, &secret).map_err(map_crypto_err)?;
    set_secret_val(
        &*deps.secrets,
        ENCRYPTION_DATA_KEY_SECRET,
        &data_key.to_hex(),
    )
    .await?;

    let key_id = data_key.key_id();
    let mut state = state_at_target(&*deps.fs, &target, Some(&key_id), now_ms)
        .await
        .map_err(|why| ErrorInfo::IoFailed { why })?;
    state.encrypted_key_id = Some(key_id.clone());
    state.known_plain = false;
    state.plain_agreed = None;
    save_state(&*deps.fs, &state)
        .await
        .map_err(|why| ErrorInfo::IoFailed { why })?;
    record_encryption(&*deps.fs, &target, Some(&key_id), now_ms)
        .await
        .map_err(|why| ErrorInfo::IoFailed { why })?;

    Ok(remote.take_budget().unwrap_or_default())
}

pub async fn change_passphrase(
    deps: E2eeDeps,
    current_secret: String,
    new_passphrase: String,
    kdf: KdfStrength,
    now_ms: u64,
    budget: RateBudget,
) -> Result<RateBudget, ErrorInfo> {
    check_passphrase_strength(&new_passphrase).map_err(map_crypto_err)?;
    let config = load_config(&*deps.fs).await.map_err(|_| ErrorInfo::ConfigUnreadable)?;
    let (mut remote, target) = open_remote_for_config(&deps, &config, now_ms, budget).await?;
    let mut pace = Pace::new(Arc::clone(&deps.timer));
    remote.check(&mut pace).await.map_err(map_transport_err)?;

    let mut meta = read_remote_meta(&mut remote, &mut pace)
        .await?
        .ok_or(ErrorInfo::NotEncrypted)?;
    let enc_meta = meta.encryption.as_ref().ok_or(ErrorInfo::NotEncrypted)?;
    let data_key = unwrap_with_secret(enc_meta, &current_secret).map_err(map_crypto_err)?;
    let next_enc = wrap_data_key_with_params(
        &data_key,
        &new_passphrase,
        kdf.memory_kib,
        kdf.iterations,
        kdf.parallelism,
    )
    .map_err(map_crypto_err)?;

    meta.encryption = Some(next_enc);
    let meta_bytes = encode_plain(&meta).map_err(|why| ErrorInfo::IoFailed { why })?;
    remote
        .write(META_FILE, &meta_bytes, &mut pace)
        .await
        .map_err(map_transport_err)?;
    set_secret_val(
        &*deps.secrets,
        ENCRYPTION_DATA_KEY_SECRET,
        &data_key.to_hex(),
    )
    .await?;
    record_encryption(&*deps.fs, &target, Some(&data_key.key_id()), now_ms)
        .await
        .map_err(|why| ErrorInfo::IoFailed { why })?;

    Ok(remote.take_budget().unwrap_or_default())
}

pub async fn disable_encryption(
    deps: E2eeDeps,
    current_secret: String,
    now_ms: u64,
    budget: RateBudget,
) -> Result<RateBudget, ErrorInfo> {
    let mut config = load_config(&*deps.fs).await.map_err(|_| ErrorInfo::ConfigUnreadable)?;
    let (mut remote, target) = open_remote_for_config(&deps, &config, now_ms, budget).await?;
    let mut pace = Pace::new(Arc::clone(&deps.timer));
    remote.check(&mut pace).await.map_err(map_transport_err)?;

    let mut meta = read_remote_meta(&mut remote, &mut pace)
        .await?
        .ok_or(ErrorInfo::NotEncrypted)?;
    let enc_meta = meta.encryption.as_ref().ok_or(ErrorInfo::NotEncrypted)?;
    let data_key = unwrap_with_secret(enc_meta, &current_secret).map_err(map_crypto_err)?;

    for path in list_all_device_files(&mut remote, &mut pace).await? {
        if path.ends_with("/plugin-secrets.json") || path.ends_with("/v4-plugin-secrets.json") {
            let _ = remote.delete(&path, &mut pace).await;
            continue;
        }
        let Some(bytes) = remote.read(&path, &mut pace).await.map_err(map_transport_err)? else {
            continue;
        };
        if is_sealed(&bytes) {
            let plain =
                open_bytes(&data_key, &path, &bytes).map_err(|why| ErrorInfo::IoFailed { why })?;
            remote
                .write(&path, &plain, &mut pace)
                .await
                .map_err(map_transport_err)?;
        }
    }

    meta.encryption = None;
    let meta_bytes = encode_plain(&meta).map_err(|why| ErrorInfo::IoFailed { why })?;
    remote
        .write(META_FILE, &meta_bytes, &mut pace)
        .await
        .map_err(map_transport_err)?;

    if config.plugin_secrets {
        config.plugin_secrets = false;
        save_config(&*deps.fs, &config)
            .await
            .map_err(|why| ErrorInfo::IoFailed { why })?;
    }

    let key_id = data_key.key_id();
    record_encryption(&*deps.fs, &target, None, now_ms)
        .await
        .map_err(|why| ErrorInfo::IoFailed { why })?;
    if !another_location_needs_key(&*deps.fs, Some(&key_id)).await {
        let _ = remove_secret_val(&*deps.secrets, ENCRYPTION_DATA_KEY_SECRET).await;
    }

    let mut state = state_at_target(&*deps.fs, &target, None, now_ms)
        .await
        .map_err(|why| ErrorInfo::IoFailed { why })?;
    state.encrypted_key_id = None;
    state.known_plain = true;
    state.plain_agreed = None;
    save_state(&*deps.fs, &state)
        .await
        .map_err(|why| ErrorInfo::IoFailed { why })?;

    Ok(remote.take_budget().unwrap_or_default())
}

pub async fn reset_remote(
    deps: E2eeDeps,
    new_passphrase: Option<String>,
    kdf: KdfStrength,
    now_ms: u64,
    budget: RateBudget,
) -> Result<RateBudget, ErrorInfo> {
    let clean_pass = new_passphrase
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let new_enc = if let Some(pass) = clean_pass {
        check_passphrase_strength(pass).map_err(map_crypto_err)?;
        let key = DataKey::generate().map_err(map_crypto_err)?;
        let meta = wrap_data_key_with_params(
            &key,
            pass,
            kdf.memory_kib,
            kdf.iterations,
            kdf.parallelism,
        )
        .map_err(map_crypto_err)?;
        Some((key, meta))
    } else {
        None
    };

    let mut config = load_config(&*deps.fs).await.map_err(|_| ErrorInfo::ConfigUnreadable)?;
    let (mut remote, target) = open_remote_for_config(&deps, &config, now_ms, budget).await?;
    let mut pace = Pace::new(Arc::clone(&deps.timer));
    remote.check(&mut pace).await.map_err(map_transport_err)?;

    for path in list_all_device_files(&mut remote, &mut pace).await? {
        let _ = remote.delete(&path, &mut pace).await;
    }

    let mut meta = Meta::new(now_ms);
    let prev_key_hex = get_secret_opt(&*deps.secrets, ENCRYPTION_DATA_KEY_SECRET).await?;
    let prev_key_id = prev_key_hex
        .as_deref()
        .and_then(DataKey::from_hex)
        .map(|k| k.key_id());

    let next_key_id = if let Some((key, enc_meta)) = new_enc {
        set_secret_val(&*deps.secrets, ENCRYPTION_DATA_KEY_SECRET, &key.to_hex()).await?;
        let id = enc_meta.key_id();
        meta.encryption = Some(enc_meta);
        Some(id)
    } else {
        if config.plugin_secrets {
            config.plugin_secrets = false;
            save_config(&*deps.fs, &config)
                .await
                .map_err(|why| ErrorInfo::IoFailed { why })?;
        }
        None
    };

    let meta_bytes = encode_plain(&meta).map_err(|why| ErrorInfo::IoFailed { why })?;
    remote
        .write(META_FILE, &meta_bytes, &mut pace)
        .await
        .map_err(map_transport_err)?;

    clear_state_dir(&*deps.fs)
        .await
        .map_err(|why| ErrorInfo::IoFailed { why })?;
    record_encryption(&*deps.fs, &target, next_key_id.as_deref(), now_ms)
        .await
        .map_err(|why| ErrorInfo::IoFailed { why })?;

    if next_key_id.is_none() && !another_location_needs_key(&*deps.fs, prev_key_id.as_deref()).await
    {
        let _ = remove_secret_val(&*deps.secrets, ENCRYPTION_DATA_KEY_SECRET).await;
    }

    let state = State {
        target: Some(target),
        known_plain: next_key_id.is_none(),
        encrypted_key_id: next_key_id,
        ..State::default()
    };
    save_state(&*deps.fs, &state)
        .await
        .map_err(|why| ErrorInfo::IoFailed { why })?;

    Ok(remote.take_budget().unwrap_or_default())
}

pub async fn copy_recovery_key(
    secrets: Arc<dyn Secrets>,
    clipboard: Arc<dyn Clipboard>,
) -> Result<String, ErrorInfo> {
    let hex = get_secret_opt(&*secrets, ENCRYPTION_DATA_KEY_SECRET)
        .await?
        .ok_or(ErrorInfo::NoUnlockedKey)?;
    let key = DataKey::from_hex(&hex).ok_or(ErrorInfo::NoUnlockedKey)?;
    let recovery = key.to_recovery_key();
    let digest = text_sha256(&recovery);
    clipboard
        .write(
            Caller::default(),
            ClipWrite {
                content: ClipContent::text(recovery),
                unrecorded: true,
            },
        )
        .await
        .map_err(|failure| ErrorInfo::IoFailed {
            why: failure.message,
        })?;
    Ok(digest)
}

pub async fn clear_recovery_clipboard(clipboard: Arc<dyn Clipboard>, expected_digest: String) {
    let Ok(current) = clipboard
        .read(
            Caller::default(),
            ClipRead {
                kinds: vec![ClipKind::Text],
                include_private: true,
                seq: None,
            },
        )
        .await
    else {
        return;
    };
    if let Some(ClipData::Inline(text)) = current.content.text
        && text_sha256(&text) == expected_digest
    {
        let _ = clipboard
            .write(
                Caller::default(),
                ClipWrite {
                    content: ClipContent::text(" "),
                    unrecorded: true,
                },
            )
            .await;
    }
}

fn format_utc_date(now_ms: u64) -> String {
    let days = (now_ms / 86_400_000) as i64;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}")
}

pub async fn save_recovery_key_file(
    fs: Arc<dyn Fs>,
    secrets: Arc<dyn Secrets>,
    now_ms: u64,
) -> Result<String, ErrorInfo> {
    let hex = get_secret_opt(&*secrets, ENCRYPTION_DATA_KEY_SECRET)
        .await?
        .ok_or(ErrorInfo::NoUnlockedKey)?;
    let key = DataKey::from_hex(&hex).ok_or(ErrorInfo::NoUnlockedKey)?;
    let recovery = key.to_recovery_key();
    let key_id = key.key_id();

    let known = fs
        .known_dirs(Caller::default(), ())
        .await
        .map_err(|e| ErrorInfo::IoFailed { why: e.message })?;
    let downloads = known
        .downloads
        .map(|d| d.trim().replace('\\', "/"))
        .filter(|d| !d.is_empty())
        .ok_or(ErrorInfo::NoDownloads)?;
    let base_dir = downloads.trim_end_matches('/');
    let date = format_utc_date(now_ms);

    let mut chosen = format!("{base_dir}/fuyu-sync-recovery-key-{date}.txt");
    for suffix in 2..=100u32 {
        let Ok(st) = fs
            .stat(
                Caller::default(),
                Stat {
                    paths: vec![chosen.clone()],
                },
            )
            .await
        else {
            break;
        };
        if st.first().is_none_or(|s| s.state != FsState::Present) {
            break;
        }
        chosen = format!("{base_dir}/fuyu-sync-recovery-key-{date} ({suffix}).txt");
    }

    let body = format!(
        "Fuyu Cross-Device Sync Recovery Key\nDate: {date}\nKey ID: {key_id}\n\nRecovery Key:\n{recovery}\n\nKeep this file in a safe place. Anyone with this recovery key can decrypt your synced Fuyu data.\n"
    );
    write_bytes_atomic(&*fs, &chosen, body.as_bytes(), None)
        .await
        .map_err(|e| ErrorInfo::IoFailed { why: e.message })?;
    Ok(chosen)
}
