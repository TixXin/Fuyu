use super::{Owned, Ref, compose, kCGColorSpaceSRGB};
use crate::screen::Rgba;

const ALPHA_MASK: u32 = 0x1f;
const PREMULTIPLIED_FIRST: u32 = 2;
const SKIP_FIRST: u32 = 6;
const LITTLE_32: u32 = 2 << 12;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGImageGetBitsPerComponent(image: Ref) -> usize;
    fn CGImageGetBitsPerPixel(image: Ref) -> usize;
    fn CGImageGetBytesPerRow(image: Ref) -> usize;
    fn CGImageGetBitmapInfo(image: Ref) -> u32;
    fn CGImageGetColorSpace(image: Ref) -> Ref;
    fn CGColorSpaceCopyName(space: Ref) -> Ref;
    fn CGImageGetDataProvider(image: Ref) -> Ref;
    fn CGDataProviderCopyData(provider: Ref) -> Ref;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFEqual(first: Ref, second: Ref) -> u8;
    fn CFDataGetBytePtr(data: Ref) -> *const u8;
    fn CFDataGetLength(data: Ref) -> isize;
}

fn is_srgb(image: Ref) -> bool {
    let space = unsafe { CGImageGetColorSpace(image) };
    if space.is_null() {
        return false;
    }
    let name = Owned(unsafe { CGColorSpaceCopyName(space) });
    !name.0.is_null() && unsafe { CFEqual(name.0, kCGColorSpaceSRGB) } != 0
}

pub(super) fn copy(image: Ref, width: usize, height: usize, opaque: bool) -> Option<Rgba> {
    let (depth, bits, row, info) = unsafe {
        (
            CGImageGetBitsPerComponent(image),
            CGImageGetBitsPerPixel(image),
            CGImageGetBytesPerRow(image),
            CGImageGetBitmapInfo(image),
        )
    };
    let alpha = info & ALPHA_MASK;
    let line = width.checked_mul(4)?;
    if (depth, bits, info & !ALPHA_MASK) != (8, 32, LITTLE_32)
        || !matches!(alpha, PREMULTIPLIED_FIRST | SKIP_FIRST)
        || width == 0
        || height == 0
        || row < line
        || !is_srgb(image)
    {
        return None;
    }
    let provider = unsafe { CGImageGetDataProvider(image) };
    if provider.is_null() {
        return None;
    }
    let data = Owned(unsafe { CGDataProviderCopyData(provider) });
    if data.0.is_null() {
        return None;
    }
    let (start, length) = unsafe { (CFDataGetBytePtr(data.0), CFDataGetLength(data.0)) };
    let needed = row.checked_mul(height - 1)?.checked_add(line)?;
    if start.is_null() || usize::try_from(length).ok()? < needed {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(start, needed) };
    let solid = opaque || alpha == SKIP_FIRST;
    let mut rgba = Rgba::blank(line.checked_mul(height)?);
    for (out, from) in rgba.chunks_exact_mut(line).zip(bytes.chunks(row)) {
        for (dot, &[blue, green, red, alpha]) in
            out.as_chunks_mut::<4>().0.iter_mut().zip(from.as_chunks::<4>().0)
        {
            *dot = [red, green, blue, if solid { 255 } else { alpha }];
        }
    }
    if !solid {
        compose::unpremultiply_rgba(&mut rgba);
    }
    Some(rgba)
}
