use app_system_base::{OsResultExt, Result};
use fuyu_system_integration::appearance::{Look, Theme};
use windows::{
    Win32::{
        System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            WindowsAndMessaging::{
                SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST,
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
            },
        },
    },
    core::{BOOL, HSTRING},
};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetUserDefaultLocaleName(name: *mut u16, count: i32) -> i32;
}

fn number(key: &str, name: &str) -> Option<u32> {
    let (mut data, mut size) = (0u32, size_of::<u32>() as u32);
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(name),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut data).cast()),
            Some(&mut size),
        )
    };
    read.is_ok().then_some(data)
}

pub(super) fn read() -> Result<Look> {
    let light = number(
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "AppsUseLightTheme",
    );
    let accent = number(r"Software\Microsoft\Windows\DWM", "AccentColor").map(|color| {
        let [r, g, b, _] = color.to_le_bytes();
        u32::from_be_bytes([0, r, g, b])
    });
    let mut animated = BOOL(1);
    let size = size_of::<HIGHCONTRASTW>() as u32;
    let mut contrast = HIGHCONTRASTW {
        cbSize: size,
        ..Default::default()
    };
    let flags = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut animated).cast()),
            flags,
        )
        .os()?;
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            size,
            Some((&raw mut contrast).cast()),
            flags,
        )
        .os()?;
    }
    let mut text = [0u16; 85];
    let n = unsafe { GetUserDefaultLocaleName(text.as_mut_ptr(), text.len() as i32) };
    let locale = String::from_utf16_lossy(&text[..(n as usize).saturating_sub(1)]);
    Ok(Look {
        theme: if light == Some(0) {
            Theme::Dark
        } else {
            Theme::Light
        },
        accent,
        reduce_motion: !animated.as_bool(),
        high_contrast: contrast.dwFlags.contains(HCF_HIGHCONTRASTON),
        locale,
    })
}
