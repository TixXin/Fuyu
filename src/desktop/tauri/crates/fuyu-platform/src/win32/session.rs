use windows::{
    core::PWSTR,
    Win32::{
        System::{
            Registry::HKEY_CURRENT_USER,
            RemoteDesktop::{
                WTSFreeMemory, WTSQuerySessionInformationW, WTSSessionInfoEx, WTSINFOEXW, WTS_CURRENT_SERVER_HANDLE,
                WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK,
            },
            SystemInformation::GetTickCount,
        },
        UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
    },
};

use super::registry;

const INPUT_AHEAD_MS: u32 = 60_000;
const NOTIFICATIONS_SETTINGS_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";
const PUSH_NOTIFICATIONS_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\PushNotifications";

pub fn tick() -> u32 {
    unsafe { GetTickCount() }
}

pub fn last_input_tick() -> Option<u32> {
    let mut info = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe { GetLastInputInfo(&mut info) }.as_bool().then_some(info.dwTime)
}

fn seconds_between(last_input: u32, now: u32) -> u32 {
    if last_input.wrapping_sub(now) < INPUT_AHEAD_MS {
        return 0;
    }
    now.wrapping_sub(last_input) / 1000
}

pub fn idle_seconds() -> Option<u32> {
    let last_input = last_input_tick()?;
    Some(seconds_between(last_input, tick()))
}

struct WtsBuffer(PWSTR);

impl Drop for WtsBuffer {
    fn drop(&mut self) {
        unsafe { WTSFreeMemory(self.0 .0.cast()) };
    }
}

pub fn is_locked() -> bool {
    let mut buffer = PWSTR::null();
    let mut bytes = 0u32;
    if unsafe { WTSQuerySessionInformationW(Some(WTS_CURRENT_SERVER_HANDLE), WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut buffer, &mut bytes) }.is_err()
        || buffer.is_null()
    {
        return false;
    }
    let buffer = WtsBuffer(buffer);
    if (bytes as usize) < size_of::<WTSINFOEXW>() {
        return false;
    }
    let info = unsafe { &*buffer.0 .0.cast::<WTSINFOEXW>() };
    if info.Level != 1 {
        return false;
    }
    let flags = unsafe { info.Data.WTSInfoExLevel1.SessionFlags };
    flags == WTS_SESSIONSTATE_LOCK as i32
}

fn lock_screen_content_allowed(
    app_override: Option<u32>,
    global_setting: Option<u32>,
    push_setting: Option<u32>,
) -> bool {
    if app_override == Some(0) {
        return false;
    }
    if global_setting == Some(0) || push_setting == Some(0) {
        return false;
    }
    true
}

pub fn lock_screen_shows_notification_content(app_id: &str) -> bool {
    let trimmed = app_id.trim();
    let app_override = (!trimmed.is_empty()).then(|| {
        let subkey = format!(r"{NOTIFICATIONS_SETTINGS_KEY}\{trimmed}");
        registry::read_u32(HKEY_CURRENT_USER, &subkey, "AllowToastsAboveLock")
    }).flatten();
    let global = registry::read_u32(
        HKEY_CURRENT_USER,
        NOTIFICATIONS_SETTINGS_KEY,
        "NOC_GLOBAL_SETTING_ALLOW_TOASTS_ABOVE_LOCK",
    );
    let push = registry::read_u32(
        HKEY_CURRENT_USER,
        PUSH_NOTIFICATIONS_KEY,
        "LockScreenToastEnabled",
    );
    lock_screen_content_allowed(app_override, global, push)
}

#[cfg(test)]
mod tests {
    use super::{idle_seconds, is_locked, lock_screen_content_allowed, seconds_between};

    #[test]
    fn idle_time_is_known() {
        assert!(idle_seconds().is_some());
    }

    #[test]
    fn input_that_arrives_while_the_clock_is_read_is_not_a_long_absence() {
        assert_eq!(seconds_between(10_000, 9_984), 0);
        assert_eq!(seconds_between(5, u32::MAX), 0, "the tick count starts over after 49 days");
        assert_eq!(seconds_between(u32::MAX - 999, 1_000), 2);
        assert_eq!(seconds_between(1_000, 61_500), 60);
        assert_eq!(seconds_between(0, 40 * 86_400_000), 40 * 86_400, "a machine nobody touched for weeks stays idle");
    }

    #[test]
    fn lock_state_can_be_read() {
        let _ = is_locked();
    }

    #[test]
    fn lock_screen_notification_content_respects_registry_overrides() {
        assert!(lock_screen_content_allowed(None, None, None));
        assert!(lock_screen_content_allowed(Some(1), Some(1), Some(1)));
        assert!(!lock_screen_content_allowed(Some(0), Some(1), Some(1)));
        assert!(!lock_screen_content_allowed(None, Some(0), Some(1)));
        assert!(!lock_screen_content_allowed(None, Some(1), Some(0)));
    }
}
