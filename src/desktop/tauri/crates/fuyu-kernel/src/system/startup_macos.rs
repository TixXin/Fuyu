use fuyu_platform::macos::login_item::{self, LoginItem};

pub fn repair_in_background() {}

pub fn enabled() -> Result<bool, String> {
    Ok(login_item::status() == LoginItem::On)
}

pub fn set_enabled(enabled: bool) -> Result<(), String> {
    crate::dev_lane::refuse_in_preview("change launch at startup")?;
    match login_item::set(enabled)? {
        LoginItem::NeedsApproval if enabled => {
            login_item::open_login_items_settings();
            Err("macOS needs your approval: turn on Fuyu in System Settings > General > Login Items.".to_string())
        }
        _ => Ok(()),
    }
}
