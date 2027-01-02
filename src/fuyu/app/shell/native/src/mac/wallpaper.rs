use std::{ffi::c_void, os::unix::ffi::OsStrExt, path::{Path, PathBuf}, ptr::null};

use objc2::{AnyThread, MainThreadMarker, rc::{Retained, autoreleasepool}, runtime::AnyObject};
use objc2_app_kit::{NSScreen, NSWorkspace};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{
    NSArray, NSData, NSDataBase64DecodingOptions, NSDictionary, NSNumber, NSPropertyListMutabilityOptions, NSPropertyListSerialization,
    NSString, NSUserDefaults, ns_string,
};

use crate::{rules::sky::{Sun, latest, nearest}, wallpaper::{Fit, Picture}};

const FIRST_ALPHA_LITTLE_ENDIAN: u32 = 2 | (2 << 12);
const FIRST_TURNED: f64 = 5.0;
const IMAGE_EXTENSIONS: [&str; 9] = ["heic", "heif", "jpg", "jpeg", "png", "webp", "tif", "tiff", "bmp"];

#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    static kCGImageSourceCreateThumbnailFromImageAlways: &'static NSString;
    static kCGImageSourceCreateThumbnailWithTransform: &'static NSString;
    static kCGImageSourceThumbnailMaxPixelSize: &'static NSString;
    static kCGImageSourceShouldCache: &'static NSString;
    static kCGImagePropertyPixelWidth: &'static NSString;
    static kCGImagePropertyPixelHeight: &'static NSString;
    static kCGImagePropertyOrientation: &'static NSString;
    fn CGImageSourceCreateWithURL(url: *const c_void, options: *const c_void) -> *const c_void;
    fn CGImageSourceCopyPropertiesAtIndex(source: *const c_void, index: usize, options: *const c_void) -> *const c_void;
    fn CGImageSourceCopyMetadataAtIndex(source: *const c_void, index: usize, options: *const c_void) -> *const c_void;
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

#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    fn CGImageMetadataCopyStringValueWithPath(metadata: *const c_void, parent: *const c_void, path: *const c_void) -> *const c_void;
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

fn has_wallpaper_extension(path: &Path) -> bool {
    !path.file_name().and_then(std::ffi::OsStr::to_str).is_some_and(|name| name.starts_with('.'))
        && path
            .extension()
            .and_then(std::ffi::OsStr::to_str)
            .is_some_and(|ext| IMAGE_EXTENSIONS.iter().any(|known| ext.eq_ignore_ascii_case(known)))
}

fn resolve_wallpaper_path(path: &Path) -> Option<PathBuf> {
    if path.is_file() {
        return Some(path.to_path_buf());
    }
    if !path.is_dir() {
        return None;
    }
    let mut images: Vec<PathBuf> = std::fs::read_dir(path)
        .ok()?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|entry| has_wallpaper_extension(entry))
        .collect();
    images.sort();
    images.into_iter().find(|entry| entry.is_file())
}

pub fn wallpaper_file() -> Option<PathBuf> {
    let screen = NSScreen::screens(MainThreadMarker::new()?).firstObject()?;
    let url = NSWorkspace::sharedWorkspace().desktopImageURLForScreen(&screen)?;
    Some(PathBuf::from(url.path()?.to_string()))
}

fn opened(file: &Path) -> Option<Held> {
    let resolved = resolve_wallpaper_path(file)?;
    let path = resolved.as_os_str().as_bytes();
    let length = isize::try_from(path.len()).ok()?;
    let no = NSNumber::new_bool(false);
    let values: [&AnyObject; 1] = [&no];
    unsafe {
        let url = Held::new(CFURLCreateFromFileSystemRepresentation(null(), path.as_ptr(), length, false))?;
        let options = NSDictionary::from_slices(&[kCGImageSourceShouldCache], &values);
        Held::new(CGImageSourceCreateWithURL(url.0, std::ptr::from_ref(&*options).cast()))
    }
}

type Told = NSDictionary<NSString, AnyObject>;

fn told(source: &Held, name: &str) -> Option<Retained<Told>> {
    let path = NSString::from_str(&format!("apple_desktop:{name}"));
    let text = unsafe {
        let metadata = Held::new(CGImageSourceCopyMetadataAtIndex(source.0, 0, null()))?;
        Held::new(CGImageMetadataCopyStringValueWithPath(metadata.0, null(), std::ptr::from_ref(&*path).cast()))?
    };
    let text = unsafe { &*text.0.cast::<NSString>() };
    let data = NSData::initWithBase64EncodedString_options(NSData::alloc(), text, NSDataBase64DecodingOptions::empty())?;
    let read = unsafe {
        NSPropertyListSerialization::propertyListWithData_options_format_error(&data, NSPropertyListMutabilityOptions::empty(), std::ptr::null_mut())
    };
    let read = read.ok()?.downcast::<NSDictionary>().ok()?;
    Some(unsafe { Retained::cast_unchecked(read) })
}

fn number(from: &Told, name: &str) -> Option<f64> {
    let value = from.objectForKey(&NSString::from_str(name))?;
    value.downcast_ref::<NSNumber>().map(NSNumber::doubleValue)
        .or_else(|| value.downcast_ref::<NSString>().map(NSString::doubleValue))
}

fn each<T>(from: &Told, name: &str, read: impl Fn(&Told) -> Option<T>) -> Vec<T> {
    let Some(list) = from.objectForKey(&NSString::from_str(name)).and_then(|list| list.downcast::<NSArray>().ok()) else { return Vec::new() };
    list.iter().filter_map(|entry| {
        let entry = entry.downcast::<NSDictionary>().ok()?;
        read(unsafe { &*std::ptr::from_ref(&*entry).cast::<Told>() })
    }).collect()
}

fn now() -> Option<(f64, f64)> {
    let mut local = unsafe { std::mem::zeroed::<libc::tm>() };
    let now = unsafe { libc::time(std::ptr::null_mut()) };
    if unsafe { libc::localtime_r(&now, &mut local) }.is_null() {
        return None;
    }
    Some((f64::from(local.tm_yday) + 1.0, f64::from(local.tm_hour) + f64::from(local.tm_min) / 60.0))
}

fn frame_of(source: &Held) -> Option<usize> {
    let (day, hour) = now()?;
    let index = |entry: &Told| number(entry, "i").map(|at| at as usize);
    if let Some(solar) = told(source, "solar") {
        let frames = each(&solar, "si", |entry| Some((index(entry)?, Sun { high: number(entry, "a")?, around: number(entry, "z")? })));
        if let Some(frame) = nearest(Sun::at(day, hour), &frames) {
            return Some(frame);
        }
    }
    if let Some(clock) = told(source, "h24") {
        let frames = each(&clock, "ti", |entry| Some((index(entry)?, number(entry, "t")?)));
        if let Some(frame) = latest(hour / 24.0, &frames) {
            return Some(frame);
        }
    }
    let looks = told(source, "apr")?;
    let style = NSUserDefaults::standardUserDefaults().stringForKey(ns_string!("AppleInterfaceStyle"));
    number(&looks, if style.is_some() { "d" } else { "l" }).map(|at| at as usize)
}

fn size_of(source: &Held, frame: usize) -> Option<(u32, u32)> {
    let read = unsafe { Held::new(CGImageSourceCopyPropertiesAtIndex(source.0, frame, null()))? };
    let read = unsafe { &*read.0.cast::<Told>() };
    let (wide, tall, turn) = unsafe { (kCGImagePropertyPixelWidth, kCGImagePropertyPixelHeight, kCGImagePropertyOrientation) };
    let side = |name: &NSString| number(read, &name.to_string()).map(|side| side as u32).filter(|side| *side > 0);
    let (width, height) = (side(wide)?, side(tall)?);
    let is_turned = number(read, &turn.to_string()).is_some_and(|turn| turn >= FIRST_TURNED);
    Some(if is_turned { (height, width) } else { (width, height) })
}

fn thumbnail(source: &Held, frame: usize, longest: u32) -> Option<Held> {
    let (yes, no, most) = (NSNumber::new_bool(true), NSNumber::new_bool(false), NSNumber::new_u32(longest));
    let keys = unsafe {
        [kCGImageSourceCreateThumbnailFromImageAlways, kCGImageSourceCreateThumbnailWithTransform, kCGImageSourceThumbnailMaxPixelSize, kCGImageSourceShouldCache]
    };
    let values: [&AnyObject; 4] = [&yes, &yes, &most, &no];
    let options = NSDictionary::from_slices(&keys, &values);
    let options = std::ptr::from_ref(&*options).cast::<c_void>();
    unsafe {
        Held::new(CGImageSourceCreateThumbnailAtIndex(source.0, frame, options))
            .or_else(|| Held::new(CGImageSourceCreateThumbnailAtIndex(source.0, 0, options)))
    }
}

fn drawn(file: &Path, fit: Fit) -> Option<Picture> {
    let source = opened(file)?;
    let frame = frame_of(&source).unwrap_or(0);
    let longest = fit.longest(size_of(&source, frame).unwrap_or((u32::MAX, u32::MAX)));
    let image = thumbnail(&source, frame, longest)?;
    let space = unsafe { Held::new(CGColorSpaceCreateWithName(kCGColorSpaceSRGB))? };
    let (full_width, full_height) = unsafe { (CGImageGetWidth(image.0), CGImageGetHeight(image.0)) };
    if full_width == 0 || full_height == 0 {
        return None;
    }
    let full = (u32::try_from(full_width).ok()?, u32::try_from(full_height).ok()?);
    let (width, height) = fit.kept(full);
    let (wide, tall) = (width as usize, height as usize);
    let mut bgra = vec![0_u8; wide * tall * 4];
    let origin = CGPoint { x: -f64::from((full.0 - width) / 2), y: -f64::from((full.1 - height) / 2) };
    let whole = CGRect { origin, size: CGSize { width: f64::from(full.0), height: f64::from(full.1) } };
    unsafe {
        let context = Held::new(CGBitmapContextCreate(bgra.as_mut_ptr().cast(), wide, tall, 8, wide * 4, space.0, FIRST_ALPHA_LITTLE_ENDIAN))?;
        CGContextDrawImage(context.0, whole, image.0);
    }
    Some(Picture { width, height, whole: full.0.max(full.1), bgra })
}

pub fn wallpaper_frame(file: &Path) -> usize {
    autoreleasepool(|_| opened(file).and_then(|source| frame_of(&source)).unwrap_or(0))
}

pub fn wallpaper_picture(file: &Path, fit: Fit) -> Option<Picture> {
    autoreleasepool(|_| drawn(file, fit))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directory_wallpaper_picks_first_supported_image_and_skips_hidden_files() {
        let dir = std::env::temp_dir().join(format!("fuyu-wallpaper-dir-test-{}", std::process::id()));
        drop(std::fs::remove_dir_all(&dir));
        std::fs::create_dir_all(&dir).unwrap();
        let hidden = dir.join(".a.png");
        let subfolder = dir.join("00-folder.png");
        let text = dir.join("00-readme.txt");
        let second = dir.join("b.JPG");
        let first = dir.join("a.heic");
        std::fs::create_dir_all(&subfolder).unwrap();
        for file in [&hidden, &text, &second, &first] {
            std::fs::write(file, b"x").unwrap();
        }
        assert_eq!(resolve_wallpaper_path(&dir), Some(first.clone()));
        assert_eq!(resolve_wallpaper_path(&first), Some(first));
        assert_eq!(resolve_wallpaper_path(&dir.join("missing.png")), None);
        drop(std::fs::remove_dir_all(&dir));
    }
}
