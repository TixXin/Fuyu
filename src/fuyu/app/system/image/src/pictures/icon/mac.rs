use app_system_base::{Error, Result};
use image::{ImageFormat, RgbaImage, imageops};
use objc2::{AllocAnyThread, rc::autoreleasepool};
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSWorkspace};
use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString};

pub(crate) fn of(name: &str, side: u32) -> Result<RgbaImage> {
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
