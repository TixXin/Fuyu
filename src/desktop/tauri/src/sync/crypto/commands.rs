use crate::{
    sync::{engine, status::SyncStatus},
    user_error::UserError,
};

pub(crate) fn enable(passphrase: String) -> Result<SyncStatus, UserError> {
    fuyu_kernel::sync::crypto::commands::enable(engine::instance()?, passphrase)
}

pub(crate) fn unlock(secret: String) -> Result<SyncStatus, UserError> {
    fuyu_kernel::sync::crypto::commands::unlock(engine::instance()?, secret)
}

pub(crate) fn change_passphrase(
    current_secret: String,
    new_passphrase: String,
) -> Result<SyncStatus, UserError> {
    fuyu_kernel::sync::crypto::commands::change_passphrase(
        engine::instance()?,
        current_secret,
        new_passphrase,
    )
}

pub(crate) fn disable(secret: String) -> Result<SyncStatus, UserError> {
    fuyu_kernel::sync::crypto::commands::disable(engine::instance()?, secret)
}

pub(crate) fn reset_remote(passphrase: Option<String>) -> Result<SyncStatus, UserError> {
    fuyu_kernel::sync::crypto::commands::reset_remote(engine::instance()?, passphrase)
}

pub(crate) fn copy_recovery_key() -> Result<(), UserError> {
    fuyu_kernel::sync::crypto::commands::copy_recovery_key(engine::instance()?)
}

pub(crate) fn save_recovery_key() -> Result<String, UserError> {
    fuyu_kernel::sync::crypto::commands::save_recovery_key(engine::instance()?)
}
