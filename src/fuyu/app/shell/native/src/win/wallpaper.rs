use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::{Path, PathBuf}};

use windows::{
    Win32::{
        Foundation::GENERIC_READ,
        Graphics::Imaging::{
            CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand, WICRect,
        },
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        UI::WindowsAndMessaging::{SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW},
    },
    core::{HSTRING, Result},
};

use super::taskbar::Apartment;
use crate::wallpaper::{Fit, Picture};

const LONGEST_PATH: usize = 260;

pub fn wallpaper_frame(_: &Path) -> usize {
    0
}

pub fn wallpaper_file() -> Option<PathBuf> {
    let mut path = [0_u16; LONGEST_PATH];
    let asked = unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, LONGEST_PATH as u32, Some(path.as_mut_ptr().cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    asked.ok()?;
    let length = path.iter().position(|unit| *unit == 0).unwrap_or(LONGEST_PATH);
    (length > 0).then(|| PathBuf::from(OsString::from_wide(&path[..length])))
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
}
