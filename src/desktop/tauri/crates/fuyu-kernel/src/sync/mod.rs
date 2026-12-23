pub mod backend;
pub mod backend_folder;
pub mod base;
pub mod categories;
pub mod clock;
pub mod codec;
pub mod commands;
pub mod config;
pub mod crypto;
pub mod device;
pub mod engine;
pub mod lan;
pub mod layout;
pub mod merge;
pub(crate) mod older_versions;
pub mod platform;
mod read_ahead;
pub mod record;
pub mod round;
pub mod settings_meta;
pub mod status;
pub mod stored_file;
pub mod target;
pub mod webdav;
pub mod worker;

#[cfg(test)]
pub(crate) mod test_devices;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod two_devices;
#[cfg(test)]
mod two_devices_favorites;

pub use clock::{Clock, Hlc};
pub use config::SyncCategory;
pub use record::Tombstone;
pub use status::SyncStatus;

pub type SyncRecords = (Vec<serde_json::Value>, Vec<Tombstone>);

pub const LOCAL_FILES: [&str; 7] = [
    device::FILE_NAME,
    config::FILE_NAME,
    base::DIR_NAME,
    base::ENCRYPTED_TARGETS_FILE,
    lan::peers::FILE_NAME,
    lan::store::STORE_DIR,
    lan::store::CACHE_DIR,
];
