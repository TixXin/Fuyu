use windows::{
    Win32::{
        Globalization::{GetLocaleInfoEx, LOCALE_SSHORTTIME, U_ZERO_ERROR, ucal_getTimeZoneIDForWindowsID},
        System::Time::{DYNAMIC_TIME_ZONE_INFORMATION, GetDynamicTimeZoneInformation},
    },
    core::{PCSTR, PCWSTR},
};

const UNKNOWN: u32 = u32::MAX;

pub(super) fn zone_name() -> Option<String> {
    let mut system = DYNAMIC_TIME_ZONE_INFORMATION::default();
    if unsafe { GetDynamicTimeZoneInformation(&mut system) } == UNKNOWN {
        return None;
    }
    let mut name = [0_u16; 128];
    let mut status = U_ZERO_ERROR;
    let length = unsafe { ucal_getTimeZoneIDForWindowsID(system.TimeZoneKeyName.as_ptr(), -1, PCSTR::null(), name.as_mut_ptr(), name.len() as i32, &mut status) };
    let length = usize::try_from(length).ok().filter(|length| *length > 0 && status.0 <= 0)?;
    name.get(..length).map(String::from_utf16_lossy)
}

pub(super) fn time_pattern() -> Option<String> {
    let mut pattern = [0_u16; 80];
    let length = unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_SSHORTTIME, Some(&mut pattern)) };
    let length = usize::try_from(length).ok()?.checked_sub(1)?;
    pattern.get(..length).map(String::from_utf16_lossy)
}
