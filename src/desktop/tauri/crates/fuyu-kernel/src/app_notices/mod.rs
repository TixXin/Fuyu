pub mod state;

#[cfg(test)]
mod tests;

pub use state::{
    is_selected, notice_apps, notice_from, selected_apps, valid_app_id, AppNotice,
    AppNoticesState, AppNoticesStatus, Arrivals, NoticeApp, SelectedApp, APPS_KEY, MAX_SELECTED,
};

pub const PLUGIN_ID: &str = "app-notices";
pub const LISTENER: &str = "listener";
pub const ARRIVED_EVENT: &str = "app-notices-arrived";
pub const CHANGED_EVENT: &str = "app-notices-changed";
