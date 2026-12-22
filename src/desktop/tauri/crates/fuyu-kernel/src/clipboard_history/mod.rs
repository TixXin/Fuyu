pub mod capture;
pub mod capture_pause;
pub mod command_text;
pub mod commands;
pub mod concealed;
pub mod links_order;
pub mod secrets;
pub mod item;
pub mod note_tags;
pub mod settings;
pub mod shortcut;
pub mod deletion;
pub mod edit;
pub mod edit_image;
pub mod favorites_sync;
pub mod file_image;
pub mod history;
pub mod image_url;
pub mod link_store;
pub mod links;
pub mod links_transfer;
pub mod persist;
pub mod pins;
pub mod plugin_view;
pub mod plugin_write;
pub mod privacy;
pub mod snippets;
pub mod store;
pub mod transfer;

pub use item::*;
pub use settings::*;

pub fn current_unix_millis() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};

    SystemTime::now().duration_since(UNIX_EPOCH).map(|duration| duration.as_millis() as i64).unwrap_or_default()
}
