use std::sync::Arc;

use fuyu_base::user_error::UserError;

use super::{
    migrate::{
        migrate_remote_to_encrypted_with, migrate_remote_to_plain, read_remote_meta,
        reset_remote_store_with, rewrap_remote_passphrase_with, KdfStrength,
    },
    unwrap_with_secret, DataKey,
};
use crate::sync::{
    backend::Backend,
    base,
    clock,
    config::{self, SyncBackendKind},
    engine::SyncService,
    status::{EncryptionState, SyncStatus},
};

fn active_backend(service: &SyncService) -> Result<Box<dyn Backend>, UserError> {
    let cfg = config::load(service.home_dir());
    if cfg.active_backend() == SyncBackendKind::Off {
        return Err(UserError::new(
            "sync.needBackendFirst",
            "Choose a sync folder or connect WebDAV before configuring encryption.",
        ));
    }
    service.open_backend(&cfg)
}

fn verified_key_for_remote(
    service: &SyncService,
    backend: &dyn Backend,
    secret: Option<&str>,
) -> Result<DataKey, UserError> {
    let meta = read_remote_meta(backend)?.ok_or_else(|| {
        UserError::new(
            "sync.notEncrypted",
            "End-to-end encryption is not enabled yet.",
        )
    })?;
    let enc = meta.encryption.as_ref().ok_or_else(|| {
        UserError::new(
            "sync.notEncrypted",
            "End-to-end encryption is not enabled yet.",
        )
    })?;
    if let Some(raw) = secret.map(str::trim).filter(|text| !text.is_empty()) {
        return unwrap_with_secret(enc, raw);
    }
    if let Some(saved) = service.platform().read_data_key()? {
        if saved.key_check() == enc.key_check {
            return Ok(saved);
        }
    }
    Err(UserError::new(
        "sync.badPassphrase",
        "Enter the current sync passphrase or recovery key.",
    ))
}

pub fn enable_with_kdf(
    service: &Arc<SyncService>,
    passphrase: String,
    kdf: KdfStrength,
) -> Result<SyncStatus, UserError> {
    let run_guard = service.lock_run();
    let backend = active_backend(service)?;
    let (enc_meta, key) =
        migrate_remote_to_encrypted_with(backend.as_ref(), clock::wall_ms(), &passphrase, kdf)?;
    service.platform().save_data_key(&key)?;
    let key_id = enc_meta.key_id();
    let _ = base::remember_encryption(&service.home_dir().join(base::DIR_NAME), &key_id);
    drop(run_guard);
    service.set_encryption_summary(EncryptionState::Unlocked, true, Some(key_id));
    service.run_round_blocking()
}

pub fn enable(service: &Arc<SyncService>, passphrase: String) -> Result<SyncStatus, UserError> {
    enable_with_kdf(service, passphrase, KdfStrength::default())
}

pub fn unlock(service: &Arc<SyncService>, secret: String) -> Result<SyncStatus, UserError> {
    let run_guard = service.lock_run();
    let backend = active_backend(service)?;
    let meta = read_remote_meta(backend.as_ref())?.ok_or_else(|| {
        UserError::new(
            "sync.notEncrypted",
            "End-to-end encryption is not enabled on the remote store.",
        )
    })?;
    let enc = meta.encryption.as_ref().ok_or_else(|| {
        UserError::new(
            "sync.notEncrypted",
            "End-to-end encryption is not enabled on the remote store.",
        )
    })?;
    let key = unwrap_with_secret(enc, &secret)?;
    service.platform().save_data_key(&key)?;
    let key_id = enc.key_id();
    let _ = base::remember_encryption(&service.home_dir().join(base::DIR_NAME), &key_id);
    drop(run_guard);
    service.set_encryption_summary(EncryptionState::Unlocked, true, Some(key_id));
    service.run_round_blocking()
}

pub fn change_passphrase_with_kdf(
    service: &SyncService,
    current_secret: String,
    new_passphrase: String,
    kdf: KdfStrength,
) -> Result<SyncStatus, UserError> {
    let _run_guard = service.lock_run();
    let backend = active_backend(service)?;
    let key = verified_key_for_remote(service, backend.as_ref(), Some(&current_secret))?;
    let next_enc =
        rewrap_remote_passphrase_with(backend.as_ref(), &key, &new_passphrase, kdf)?;
    service.platform().save_data_key(&key)?;
    Ok(service.set_encryption_summary(EncryptionState::Unlocked, true, Some(next_enc.key_id())))
}

pub fn change_passphrase(
    service: &SyncService,
    current_secret: String,
    new_passphrase: String,
) -> Result<SyncStatus, UserError> {
    change_passphrase_with_kdf(service, current_secret, new_passphrase, KdfStrength::default())
}

pub fn disable(service: &Arc<SyncService>, secret: String) -> Result<SyncStatus, UserError> {
    let run_guard = service.lock_run();
    let backend = active_backend(service)?;
    let key = verified_key_for_remote(service, backend.as_ref(), Some(&secret))?;
    migrate_remote_to_plain(backend.as_ref(), &key)?;
    service.platform().delete_data_key()?;
    base::forget_encryption(&service.home_dir().join(base::DIR_NAME)).map_err(UserError::from)?;
    drop(run_guard);
    service.set_encryption_summary(EncryptionState::Off, false, None);
    service.run_round_blocking()
}

pub fn reset_remote_with_kdf(
    service: &Arc<SyncService>,
    passphrase: Option<String>,
    kdf: KdfStrength,
) -> Result<SyncStatus, UserError> {
    let run_guard = service.lock_run();
    let backend = active_backend(service)?;
    let created = reset_remote_store_with(
        backend.as_ref(),
        clock::wall_ms(),
        passphrase.as_deref(),
        kdf,
    )?;
    match &created {
        Some((_, key)) => service.platform().save_data_key(key)?,
        None => service.platform().delete_data_key()?,
    }
    service.prepare_after_remote_reset();
    if let Some((enc, _)) = &created {
        let _ = base::remember_encryption(&service.home_dir().join(base::DIR_NAME), &enc.key_id());
    }
    drop(run_guard);
    match created {
        Some((enc, _)) => {
            service.set_encryption_summary(EncryptionState::Unlocked, true, Some(enc.key_id()))
        }
        None => service.set_encryption_summary(EncryptionState::Off, false, None),
    };
    service.run_round_blocking()
}

pub fn reset_remote(
    service: &Arc<SyncService>,
    passphrase: Option<String>,
) -> Result<SyncStatus, UserError> {
    reset_remote_with_kdf(service, passphrase, KdfStrength::default())
}

fn require_unlocked_local_key(service: &SyncService) -> Result<DataKey, UserError> {
    service.platform().read_data_key()?.ok_or_else(|| {
        UserError::new(
            "sync.noUnlockedKey",
            "Unlock sync encryption on this computer first before exporting the recovery key.",
        )
    })
}

pub fn copy_recovery_key(service: &SyncService) -> Result<(), UserError> {
    let key = require_unlocked_local_key(service)?;
    service.platform().copy_recovery_key(&key)
}

pub fn save_recovery_key(service: &SyncService) -> Result<String, UserError> {
    let key = require_unlocked_local_key(service)?;
    service.platform().save_recovery_key_file(&key)
}
