pub mod capture_pause;
pub mod command_text;
pub mod links_order;
pub mod secrets;
pub mod item;
pub mod note_tags;
pub mod settings;
pub mod shortcut;
pub mod edit;
pub mod favorites_sync;
pub mod image_url;
pub mod persist;
pub mod pins;
pub mod privacy;
pub mod snippets;
pub mod store;

pub use item::*;
pub use settings::*;

pub fn current_unix_millis() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};

    SystemTime::now().duration_since(UNIX_EPOCH).map(|duration| duration.as_millis() as i64).unwrap_or_default()
}
