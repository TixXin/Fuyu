use std::{cell::RefCell, collections::HashSet, path::Path, rc::Rc};

use app_kit::image::{Decoded, Frame, Trouble, Wanted, serve_pictures};
use app_system_base::blob::Blobs;
use gpui::{App, Image, ImageFormat, SharedString, SvgRenderer, Task};

const MOST_FILE: u64 = 16 << 20;
const MOST_KEPT: usize = 64 << 20;

const BLOB: &str = "blob\n";

thread_local!(static GIVEN: RefCell<HashSet<SharedString>> = RefCell::default());
thread_local!(static BLOBS: RefCell<Option<Blobs>> = RefCell::default());

pub fn lend(blobs: Blobs) {
    BLOBS.set(Some(blobs));
}

pub fn of_blob(plugin: &str, id: u64) -> SharedString {
    format!("{BLOB}{id}\n{plugin}").into()
}

fn blob_of(key: &str) -> Option<(u64, &str)> {
    let (id, plugin) = key.strip_prefix(BLOB)?.split_once('\n')?;
    Some((id.parse().ok()?, plugin))
}

pub fn given(find: impl Fn(&str) -> Option<SharedString> + 'static) -> impl Fn(&str) -> Option<SharedString> + 'static {
    move |path| find(path).inspect(|key| GIVEN.with_borrow_mut(|given| { given.insert(key.clone()); }))
}

fn gate(key: &str) -> Result<(), Trouble> {
    if key.is_empty() {
        Err(Trouble::Missing)
    } else if GIVEN.with_borrow(|given| given.contains(key)) {
        Ok(())
    } else {
        Err(Trouble::Blocked)
    }
}

fn format(path: &Path) -> Option<ImageFormat> {
    Some(match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => ImageFormat::PNG,
        "jpg" | "jpeg" => ImageFormat::JPEG,
        "webp" => ImageFormat::WEBP,
        "gif" => ImageFormat::GIF,
        "svg" => ImageFormat::SVG,
        "bmp" => ImageFormat::BMP,
        _ => return None,
    })
}

fn sniffed(bytes: &[u8]) -> Option<ImageFormat> {
    Some(match image::guess_format(bytes) {
        Ok(image::ImageFormat::Png) => ImageFormat::PNG,
        Ok(image::ImageFormat::Jpeg) => ImageFormat::JPEG,
        Ok(image::ImageFormat::WebP) => ImageFormat::WEBP,
        Ok(image::ImageFormat::Gif) => ImageFormat::GIF,
        Ok(image::ImageFormat::Bmp) => ImageFormat::BMP,
        _ if bytes.trim_ascii_start().starts_with(b"<") => ImageFormat::SVG,
        _ => return None,
    })
}

fn within(width: u32, height: u32, bgra: Vec<u8>, longest: Option<u32>) -> Option<(u32, u32, Vec<u8>)> {
    let long = width.max(height);
    let Some(most) = longest.filter(|most| long > *most) else { return Some((width, height, bgra)) };
    let scaled = |side: u32| u32::try_from(u64::from(side) * u64::from(most) / u64::from(long)).unwrap_or(most).max(1);
    let (narrow, short) = (scaled(width), scaled(height));
    let whole = image::RgbaImage::from_raw(width, height, bgra)?;
    Some((narrow, short, image::imageops::thumbnail(&whole, narrow, short).into_raw()))
}

fn decode(path: &Path, longest: Option<u32>, svg: SvgRenderer) -> Result<Decoded, Trouble> {
    let size = std::fs::metadata(path).ok().filter(std::fs::Metadata::is_file).ok_or(Trouble::Missing)?.len();
    if size > MOST_FILE {
        return Err(Trouble::TooBig);
    }
    let format = format(path).ok_or(Trouble::Broken)?;
    let bytes = std::fs::read(path).map_err(|_| Trouble::Missing)?;
    unpack(format, bytes, longest, svg)
}

fn held(blobs: &Blobs, plugin: &str, id: u64, longest: Option<u32>, svg: SvgRenderer) -> Result<Decoded, Trouble> {
    let bytes = blobs.bytes(plugin, id).map_err(|_| Trouble::Missing)?;
    if bytes.len() as u64 > MOST_FILE {
        return Err(Trouble::TooBig);
    }
    let format = sniffed(&bytes).ok_or(Trouble::Broken)?;
    unpack(format, bytes.to_vec(), longest, svg)
}

fn unpack(format: ImageFormat, bytes: Vec<u8>, longest: Option<u32>, svg: SvgRenderer) -> Result<Decoded, Trouble> {
    let picture = Image::from_bytes(format, bytes).to_image_data(svg).map_err(|_| Trouble::Broken)?;
    let natural = picture.size(0);
    let side = |value: i32| u32::try_from(value).map_err(|_| Trouble::Broken);
    let (width, height) = (side(natural.width.0)?, side(natural.height.0)?);
    let frames = (0..picture.frame_count())
        .map(|at| {
            let size = picture.size(at);
            let bgra = picture.as_bytes(at)?.to_vec();
            let (width, height, bgra) = within(side(size.width.0).ok()?, side(size.height.0).ok()?, bgra, longest)?;
            Some(Frame { width, height, bgra, delay: picture.frame_duration(at) })
        })
        .collect::<Option<Vec<_>>>()
        .ok_or(Trouble::Broken)?;
    Ok(Decoded { width, height, frames })
}

fn load(wanted: Wanted, cx: &mut App) -> Task<Result<Decoded, Trouble>> {
    if let Err(trouble) = gate(&wanted.key) {
        return Task::ready(Err(trouble));
    }
    let svg = cx.svg_renderer();
    let blobs = BLOBS.with_borrow(Clone::clone);
    cx.background_executor().spawn(async move {
        match blob_of(&wanted.key) {
            Some((id, plugin)) => held(&blobs.ok_or(Trouble::Missing)?, plugin, id, wanted.longest, svg),
            None => decode(Path::new(wanted.key.as_ref()), wanted.longest, svg),
        }
    })
}

pub fn serve(cx: &mut App) {
    serve_pictures(Rc::new(load), MOST_KEPT, cx);
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use app_system_base::place::Places;
    use gpui::TestAppContext;

    use super::*;

    #[test]
    fn only_a_path_the_host_gave_out_is_opened() {
        for address in ["//server/share/a.png", "C:/Windows/a.png", "https://a.example/a.png", "assets/a.png"] {
            assert_eq!(gate(address), Err(Trouble::Blocked), "{address}");
        }
        let find = given(|path| Some(format!("home/{path}").into()));
        assert_eq!(find("a.png").as_deref(), Some("home/a.png"));
        assert_eq!(gate("home/a.png"), Ok(()));
        assert_eq!(gate(""), Err(Trouble::Missing));
    }

    #[test]
    fn a_blob_key_names_its_owner_and_the_bytes_say_what_they_are() {
        assert_eq!(blob_of(&of_blob("@a/one", 7)), Some((7, "@a/one")));
        assert_eq!(blob_of("home/blob/7"), None);
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(1, 1).write_to(&mut png, image::ImageFormat::Png).expect("a png");
        assert_eq!(sniffed(png.get_ref()), Some(ImageFormat::PNG));
        assert_eq!(sniffed(b"  <svg/>"), Some(ImageFormat::SVG));
        assert_eq!(sniffed(b"text"), None);
    }

    #[gpui::test]
    fn a_blob_is_drawn_only_for_the_plugin_that_holds_it(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().expect("a folder");
        let data = folder.path().to_path_buf();
        let places = Places::new(Arc::new(move |plugin: &str| data.join(plugin)), Arc::new(|_| {}));
        let blobs = Blobs::new(folder.path().join("spill"), places);
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(3, 2).write_to(&mut png, image::ImageFormat::Png).expect("a png");
        let id = blobs.put("@a/one", png.into_inner()).expect("kept");
        let svg = cx.update(|cx| cx.svg_renderer());
        let own = held(&blobs, "@a/one", id, None, svg.clone()).expect("decoded");
        assert_eq!((own.width, own.height), (3, 2));
        assert_eq!(held(&blobs, "@b/two", id, None, svg).err(), Some(Trouble::Missing));
    }

    #[gpui::test]
    fn a_picture_file_comes_out_as_bgra_no_bigger_than_asked(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("red.png");
        image::RgbaImage::from_pixel(200, 100, image::Rgba([250, 20, 10, 255])).save(&path).expect("a png");
        let svg = cx.update(|cx| cx.svg_renderer());
        let small = decode(&path, Some(64), svg.clone()).expect("decoded");
        assert_eq!((small.width, small.height), (200, 100));
        assert_eq!((small.frames[0].width, small.frames[0].height), (64, 32));
        assert_eq!(small.frames[0].bgra[..4], [10, 20, 250, 255]);
        assert_eq!(decode(&path, None, svg.clone()).expect("decoded").frames[0].bgra.len(), 200 * 100 * 4);
        assert_eq!(decode(&folder.path().join("gone.png"), None, svg.clone()).err(), Some(Trouble::Missing));
        assert_eq!(decode(Path::new(""), None, svg).err(), Some(Trouble::Missing));
    }
}
