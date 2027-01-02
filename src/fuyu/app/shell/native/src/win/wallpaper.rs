use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::{Path, PathBuf}};

use windows::{
    Win32::{
        Foundation::GENERIC_READ,
        Graphics::Imaging::{
            CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand, WICRect,
        },
        System::Com::{CLSCTX_ALL, CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree},
        UI::{
            Shell::{DesktopWallpaper, IDesktopWallpaper},
            WindowsAndMessaging::{SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW},
        },
    },
    core::{HSTRING, PCWSTR, PWSTR, Result},
};

use super::taskbar::Apartment;
use crate::wallpaper::{Fit, Picture};

const LONGEST_PATH: usize = 32_768;
const SHORT_PATH_LIMIT: usize = 259;

pub fn wallpaper_frame(_: &Path) -> usize {
    0
}

fn take_pwstr(text: PWSTR) -> Option<PathBuf> {
    if text.is_null() {
        return None;
    }
    let value = unsafe { text.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(text.0.cast())) };
    value.filter(|path| !path.is_empty()).map(PathBuf::from)
}

fn desktop_wallpaper_file() -> Option<PathBuf> {
    let _apartment = Apartment::enter();
    let desktop: IDesktopWallpaper = unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }.ok()?;
    if let Ok(path) = unsafe { desktop.GetWallpaper(PCWSTR::null()) }
        && let Some(file) = take_pwstr(path)
    {
        return Some(file);
    }
    let count = unsafe { desktop.GetMonitorDevicePathCount() }.ok()?;
    let mut fallback = None;
    for index in 0..count {
        let Ok(id) = (unsafe { desktop.GetMonitorDevicePathAt(index) }) else {
            continue;
        };
        let rect = unsafe { desktop.GetMonitorRECT(PCWSTR(id.0)) }.ok();
        let file = unsafe { desktop.GetWallpaper(PCWSTR(id.0)) }.ok().and_then(take_pwstr);
        unsafe { CoTaskMemFree(Some(id.0.cast())) };
        if let Some(file) = file {
            if rect.is_some_and(|rect| rect.left <= 0 && rect.top <= 0 && rect.right > 0 && rect.bottom > 0) {
                return Some(file);
            }
            fallback.get_or_insert(file);
        }
    }
    fallback
}

fn wide_path(units: &[u16]) -> Option<(PathBuf, usize)> {
    let length = units.iter().position(|unit| *unit == 0).unwrap_or(units.len());
    (length > 0).then(|| (PathBuf::from(OsString::from_wide(&units[..length])), length))
}

fn needs_desktop_wallpaper(spi_units: Option<usize>) -> bool {
    spi_units.is_none_or(|length| length >= SHORT_PATH_LIMIT)
}

fn spi_wallpaper_file() -> Option<(PathBuf, usize)> {
    let mut path = vec![0_u16; LONGEST_PATH];
    let asked = unsafe {
        SystemParametersInfoW(SPI_GETDESKWALLPAPER, path.len() as u32, Some(path.as_mut_ptr().cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))
    };
    asked.ok()?;
    wide_path(&path)
}

pub fn wallpaper_file() -> Option<PathBuf> {
    let spi = spi_wallpaper_file();
    if !needs_desktop_wallpaper(spi.as_ref().map(|(_, length)| *length)) {
        return spi.map(|(file, _)| file);
    }
    desktop_wallpaper_file().or_else(|| spi.map(|(file, _)| file))
}

fn smaller((width, height): (u32, u32), longest: u32) -> (u32, u32) {
    let most = width.max(height).max(1);
    if most <= longest {
        return (width, height);
    }
    let share = |side: u32| (u64::from(side) * u64::from(longest) / u64::from(most)).max(1) as u32;
    (share(width), share(height))
}

fn decoded(file: &Path, fit: Fit) -> Result<Picture> {
    unsafe {
        let images: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let decoder = images.CreateDecoderFromFilename(&HSTRING::from(file), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        let frame = decoder.GetFrame(0)?;
        let mut size = (0, 0);
        frame.GetSize(&mut size.0, &mut size.1)?;
        let full = smaller(size, fit.longest(size));
        let (width, height) = fit.kept(full);
        let scaled = images.CreateBitmapScaler()?;
        scaled.Initialize(&frame, full.0, full.1, WICBitmapInterpolationModeFant)?;
        let converted = images.CreateFormatConverter()?;
        converted.Initialize(&scaled, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut bgra = vec![0_u8; width as usize * height as usize * 4];
        let part = WICRect { X: ((full.0 - width) / 2) as i32, Y: ((full.1 - height) / 2) as i32, Width: width as i32, Height: height as i32 };
        converted.CopyPixels(&part, width * 4, &mut bgra)?;
        Ok(Picture { width, height, whole: full.0.max(full.1), bgra })
    }
}

pub fn wallpaper_picture(file: &Path, fit: Fit) -> Option<Picture> {
    let _apartment = Apartment::enter();
    decoded(file, fit).ok().filter(|picture| picture.width > 0 && picture.height > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_picture_is_made_smaller_and_keeps_its_shape() {
        assert_eq!(smaller((3840, 2160), 1920), (1920, 1080));
        assert_eq!(smaller((1000, 4000), 2000), (500, 2000));
        assert_eq!(smaller((800, 600), 2048), (800, 600));
    }

    #[test]
    fn wide_path_keeps_paths_longer_than_260_characters() {
        let long = format!(r"C:\{}\wallpaper.png", "a".repeat(300));
        let expected_len = long.encode_utf16().count();
        let mut units: Vec<u16> = long.encode_utf16().collect();
        units.push(0);
        units.extend([b'x' as u16; 8]);
        assert_eq!(wide_path(&units), Some((PathBuf::from(long), expected_len)));
        assert_eq!(wide_path(&[0, b'a' as u16]), None);
        assert_eq!(wide_path(&[]), None);
        assert!(needs_desktop_wallpaper(None));
        assert!(!needs_desktop_wallpaper(Some(75)));
        assert!(!needs_desktop_wallpaper(Some(SHORT_PATH_LIMIT - 1)));
        assert!(needs_desktop_wallpaper(Some(SHORT_PATH_LIMIT)));
        assert!(needs_desktop_wallpaper(Some(expected_len)));
    }
}
