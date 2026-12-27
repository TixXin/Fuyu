use std::{ffi::c_void, os::unix::ffi::OsStrExt, path::{Path, PathBuf}, ptr::null};

use objc2::{MainThreadMarker, runtime::AnyObject};
use objc2_app_kit::{NSScreen, NSWorkspace};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSDictionary, NSNumber, NSString};

use crate::wallpaper::Picture;

const FIRST_ALPHA_LITTLE_ENDIAN: u32 = 2 | (2 << 12);

#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    static kCGImageSourceCreateThumbnailFromImageAlways: &'static NSString;
    static kCGImageSourceCreateThumbnailWithTransform: &'static NSString;
    static kCGImageSourceThumbnailMaxPixelSize: &'static NSString;
    fn CGImageSourceCreateWithURL(url: *const c_void, options: *const c_void) -> *const c_void;
    fn CGImageSourceCreateThumbnailAtIndex(source: *const c_void, index: usize, options: *const c_void) -> *const c_void;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static kCGColorSpaceSRGB: *const c_void;
    fn CGColorSpaceCreateWithName(name: *const c_void) -> *const c_void;
    fn CGImageGetWidth(image: *const c_void) -> usize;
    fn CGImageGetHeight(image: *const c_void) -> usize;
    fn CGBitmapContextCreate(data: *mut c_void, width: usize, height: usize, bits: usize, stride: usize, space: *const c_void, info: u32) -> *const c_void;
    fn CGContextDrawImage(context: *const c_void, rect: CGRect, image: *const c_void);
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFURLCreateFromFileSystemRepresentation(allocator: *const c_void, bytes: *const u8, length: isize, is_directory: bool) -> *const c_void;
    fn CFRelease(cf: *const c_void);
}

struct Held(*const c_void);

impl Held {
    fn new(made: *const c_void) -> Option<Self> {
        (!made.is_null()).then_some(Self(made))
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) }
    }
}

pub fn wallpaper_file() -> Option<PathBuf> {
    let screen = NSScreen::mainScreen(MainThreadMarker::new()?)?;
    let url = NSWorkspace::sharedWorkspace().desktopImageURLForScreen(&screen)?;
    Some(PathBuf::from(url.path()?.to_string()))
}

pub fn wallpaper_picture(file: &Path, longest: u32) -> Option<Picture> {
    let path = file.as_os_str().as_bytes();
    let length = isize::try_from(path.len()).ok()?;
    let (yes, most) = (NSNumber::new_bool(true), NSNumber::new_u32(longest));
    let keys = unsafe { [kCGImageSourceCreateThumbnailFromImageAlways, kCGImageSourceCreateThumbnailWithTransform, kCGImageSourceThumbnailMaxPixelSize] };
    let values: [&AnyObject; 3] = [&yes, &yes, &most];
    let options = NSDictionary::from_slices(&keys, &values);
    let options = std::ptr::from_ref(&*options).cast::<c_void>();
    let (image, space) = unsafe {
        let url = Held::new(CFURLCreateFromFileSystemRepresentation(null(), path.as_ptr(), length, false))?;
        let source = Held::new(CGImageSourceCreateWithURL(url.0, null()))?;
        let image = Held::new(CGImageSourceCreateThumbnailAtIndex(source.0, 0, options))?;
        (image, Held::new(CGColorSpaceCreateWithName(kCGColorSpaceSRGB))?)
    };
    let (width, height) = unsafe { (CGImageGetWidth(image.0), CGImageGetHeight(image.0)) };
    if width == 0 || height == 0 {
        return None;
    }
    let mut bgra = vec![0_u8; width * height * 4];
    let whole = CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: CGSize { width: width as f64, height: height as f64 } };
    unsafe {
        let context = Held::new(CGBitmapContextCreate(bgra.as_mut_ptr().cast(), width, height, 8, width * 4, space.0, FIRST_ALPHA_LITTLE_ENDIAN))?;
        CGContextDrawImage(context.0, whole, image.0);
    }
    Some(Picture { width: u32::try_from(width).ok()?, height: u32::try_from(height).ok()?, bgra })
}
