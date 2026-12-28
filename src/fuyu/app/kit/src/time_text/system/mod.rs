use std::time::Duration;

use jiff::tz::TimeZone;

#[cfg(windows)]
mod win;
#[cfg(windows)]
use win as os;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
use mac as os;

#[cfg(not(any(windows, target_os = "macos")))]
mod os {
    pub(super) fn zone_name() -> Option<String> {
        None
    }

    pub(super) fn time_pattern() -> Option<String> {
        None
    }
}

pub(crate) const RECHECK: Duration = Duration::from_secs(10);

pub(crate) fn zone() -> TimeZone {
    if std::env::var_os("TZ").is_some() {
        return TimeZone::system();
    }
    os::zone_name().and_then(|name| TimeZone::get(&name).ok()).unwrap_or_else(TimeZone::system)
}

pub(crate) fn hour12() -> bool {
    !cfg!(test) && os::time_pattern().is_some_and(|pattern| twelve(&pattern))
}

fn twelve(pattern: &str) -> bool {
    pattern.split('\'').step_by(2).any(|part| part.contains(['h', 'K']))
}

#[cfg(test)]
mod tests;
