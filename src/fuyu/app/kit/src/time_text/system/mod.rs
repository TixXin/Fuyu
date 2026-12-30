use std::time::Duration;

use gpui::{App, Global};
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

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SystemTimeZone {
    pub(crate) zone: TimeZone,
    pub(crate) hour12: bool,
}

impl Global for SystemTimeZone {}

fn read_zone() -> TimeZone {
    if std::env::var_os("TZ").is_some() {
        return TimeZone::system();
    }
    os::zone_name().and_then(|name| TimeZone::get(&name).ok()).unwrap_or_else(TimeZone::system)
}

fn read_hour12() -> bool {
    !cfg!(test) && os::time_pattern().is_some_and(|pattern| twelve(&pattern))
}

fn read() -> SystemTimeZone {
    SystemTimeZone { zone: read_zone(), hour12: read_hour12() }
}

pub(crate) fn cached(cx: &mut App) -> SystemTimeZone {
    if let Some(kept) = cx.try_global::<SystemTimeZone>() {
        return kept.clone();
    }
    let fresh = read();
    cx.set_global(fresh.clone());
    fresh
}

pub(crate) fn refresh(cx: &mut App) -> bool {
    let fresh = read();
    let changed = cx.try_global::<SystemTimeZone>() != Some(&fresh);
    cx.set_global(fresh);
    changed
}

fn twelve(pattern: &str) -> bool {
    pattern.split('\'').step_by(2).any(|part| part.contains(['h', 'K']))
}

#[cfg(test)]
mod tests;
