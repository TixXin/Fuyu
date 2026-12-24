use windows::{
    Win32::{
        System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW},
        },
    },
    core::{BOOL, HSTRING},
};

use crate::comfort::Comfort;

const LOOKS: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

pub(super) fn picked(value: &str) -> Option<bool> {
    let (mut data, mut size) = (0u32, size_of::<u32>() as u32);
    let read = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(LOOKS), &HSTRING::from(value), RRF_RT_REG_DWORD, None, Some((&raw mut data).cast()), Some(&mut size)) };
    read.is_ok().then_some(data != 0)
}

fn moves() -> bool {
    let mut on = BOOL(1);
    let asked = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    asked.is_err() || on.as_bool()
}

fn contrasts() -> bool {
    let size = size_of::<HIGHCONTRASTW>() as u32;
    let mut found = HIGHCONTRASTW { cbSize: size, ..Default::default() };
    let asked = unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, size, Some((&raw mut found).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    asked.is_ok() && found.dwFlags.contains(HCF_HIGHCONTRASTON)
}

#[must_use]
pub fn comfort() -> Comfort {
    Comfort { less_motion: !moves(), less_see_through: picked("EnableTransparency") == Some(false), more_contrast: contrasts() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_nobody_set_is_not_taken_for_off() {
        assert_eq!(picked("NoSuchFuyuValue"), None);
    }
}
