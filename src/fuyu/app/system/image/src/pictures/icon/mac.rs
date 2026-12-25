use std::path::Path;

use app_system_base::{Error, Result};
use image::{ImageFormat, RgbaImage, imageops};
use objc2::{AllocAnyThread, rc::autoreleasepool};
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSWorkspace};
use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString};

pub(crate) fn of(name: &str, side: u32) -> Result<RgbaImage> {
    if name.starts_with("shell:") {
        return Err(Error::unsupported("shell: paths are Windows only"));
    }
    if !Path::new(name).exists() {
        return Err(Error::not_found(format!("{name} does not exist")));
    }
    let png = autoreleasepool(|_| {
        let icon = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(name));
        let points = f64::from(side);
        let mut rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(points, points));
        let image = unsafe { icon.CGImageForProposedRect_context_hints(&mut rect, None, None) }?;
        let bitmap = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &image);
        let png = unsafe {
            bitmap.representationUsingType_properties(
                NSBitmapImageFileType::PNG,
                &NSDictionary::new(),
            )
        }?;
        Some(png.to_vec())
    })
    .ok_or_else(|| Error::failed(format!("{name} has no icon")))?;
    let picture = image::load_from_memory_with_format(&png, ImageFormat::Png)
        .map_err(|error| Error::failed(format!("the icon of {name} could not be read: {error}")))?
        .into_rgba8();
    Ok(if picture.dimensions() == (side, side) {
        picture
    } else {
        imageops::resize(&picture, side, side, imageops::FilterType::Lanczos3)
    })
}

#[cfg(test)]
mod tests {
    use app_system_base::Code;

    use super::*;

    #[test]
    fn windows_shell_paths_and_missing_files_are_refused() {
        assert_eq!(
            of(r"shell:AppsFolder\Calc_1!App", 48).unwrap_err().code,
            Code::Unsupported
        );
        assert_eq!(
            of("/nonexistent/fuyu-missing-app.app", 48)
                .unwrap_err()
                .code,
            Code::NotFound
        );
    }

    #[test]
    fn real_file_and_app_icons_read_off_main_thread_at_requested_size() {
        let dir = app_system_base::test_dir::TestDir::new("mac-icon");
        let file = dir.join("note.txt");
        std::fs::write(&file, "x").unwrap();
        let file_path = file.to_string_lossy().into_owned();
        let (app_icon, file_icon) = std::thread::spawn(move || {
            (
                of("/System/Applications/Calculator.app", 32).unwrap(),
                of(&file_path, 48).unwrap(),
            )
        })
        .join()
        .unwrap();
        assert_eq!(app_icon.dimensions(), (32, 32));
        assert!(app_icon.pixels().any(|pixel| pixel[3] == 255));
        assert!(app_icon.pixels().any(|pixel| pixel[3] == 0));
        assert_eq!(file_icon.dimensions(), (48, 48));
        assert!(file_icon.pixels().any(|pixel| pixel[3] == 255));
    }

    #[test]
    #[ignore = "reads a real macOS system application icon via AppKit"]
    fn a_mac_app_has_a_square_icon_of_the_asked_size() {
        let icon = of("/System/Applications/Calculator.app", 48).unwrap();
        assert_eq!(icon.dimensions(), (48, 48));
        assert!(icon.pixels().any(|pixel| pixel[3] == 255));
    }
}
