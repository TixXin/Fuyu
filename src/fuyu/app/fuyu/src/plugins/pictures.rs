use std::{cell::RefCell, collections::HashSet, fs::File, io::Read, path::Path, rc::Rc, sync::Arc};

use app_kit::{image::{Decoded, Frame, Trouble, Wanted, serve_pictures}, textarea::Pasted};
use app_system_base::blob::Blobs;
use gpui::{App, Image, ImageFormat, SharedString, SvgRenderer, Task};

const MOST_FILE: u64 = 25 << 20;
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
    if blobs.size(plugin, id).map_err(|_| Trouble::Missing)? > MOST_FILE {
        return Err(Trouble::TooBig);
    }
    let bytes = blobs.copy(plugin, id, MOST_FILE).map_err(|_| Trouble::Missing)?;
    let format = sniffed(&bytes).ok_or(Trouble::Broken)?;
    unpack(format, bytes, longest, svg)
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

struct Stored {
    blobs: Blobs,
    plugin: Arc<str>,
    id: Option<u64>,
}

impl Stored {
    fn hand_over(mut self) -> Option<u64> {
        self.id.take()
    }
}

impl Drop for Stored {
    fn drop(&mut self) {
        if let Some(id) = self.id {
            self.blobs.remove(&self.plugin, id);
        }
    }
}

fn read(path: &Path) -> Result<Vec<u8>, Trouble> {
    let size = std::fs::metadata(path).ok().filter(std::fs::Metadata::is_file).ok_or(Trouble::Missing)?.len();
    if size > MOST_FILE {
        return Err(Trouble::TooBig);
    }
    let mut bytes = Vec::new();
    File::open(path).and_then(|file| file.take(MOST_FILE + 1).read_to_end(&mut bytes)).map_err(|_| Trouble::Missing)?;
    Ok(bytes)
}

fn store(blobs: Blobs, plugin: Arc<str>, pasted: Pasted) -> Result<Stored, Trouble> {
    let bytes = match pasted {
        Pasted::Bytes { bytes, .. } => bytes,
        Pasted::File(path) => read(&path)?,
    };
    if bytes.len() as u64 > MOST_FILE {
        return Err(Trouble::TooBig);
    }
    sniffed(&bytes).filter(|format| *format != ImageFormat::SVG).ok_or(Trouble::Broken)?;
    let id = blobs.put(&plugin, bytes).map_err(|error| {
        log::warn!("plugins: a picture given to {plugin} was not kept: {error}");
        Trouble::NoRoom
    })?;
    Ok(Stored { blobs, plugin, id: Some(id) })
}

pub fn keeper(plugin: Arc<str>) -> impl Fn(Pasted, &mut App) -> Task<Result<u64, Trouble>> + 'static {
    move |pasted, cx| {
        let Some(blobs) = BLOBS.with_borrow(Clone::clone) else { return Task::ready(Err(Trouble::Blocked)) };
        let plugin = plugin.clone();
        let stored = cx.background_executor().spawn(async move { store(blobs, plugin, pasted) });
        cx.spawn(async move |_| stored.await?.hand_over().ok_or(Trouble::Missing))
    }
}

pub fn serve(cx: &mut App) {
    serve_pictures(Rc::new(load), MOST_KEPT, cx);
}

#[cfg(test)]
mod tests {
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

    fn store_in(folder: &Path) -> Blobs {
        let data = folder.to_path_buf();
        Blobs::new(folder.join("spill"), Places::new(Arc::new(move |plugin: &str| data.join(plugin)), Arc::new(|_| {})))
    }

    #[test]
    fn only_a_real_picture_of_a_fair_size_is_kept_and_only_for_its_plugin() {
        let folder = tempfile::tempdir().expect("a folder");
        let blobs = store_in(folder.path());
        let file = |name: &str| Pasted::File(folder.path().join(name));
        let kept = |pasted| store(blobs.clone(), "@a/one".into(), pasted).map(|stored| stored.hand_over().expect("a number"));
        image::RgbaImage::new(3, 2).save(folder.path().join("a.png")).expect("a png");
        std::fs::copy(folder.path().join("a.png"), folder.path().join("named.txt")).expect("copied");
        std::fs::write(folder.path().join("words.png"), "not a picture").expect("written");
        std::fs::write(folder.path().join("drawing.png"), "<svg/>").expect("written");
        File::create(folder.path().join("huge.png")).and_then(|made| made.set_len(MOST_FILE + 1)).expect("a big file");
        let id = kept(file("a.png")).expect("kept");
        assert!(blobs.bytes("@a/one", id).is_ok() && blobs.bytes("@b/two", id).is_err());
        assert!(kept(file("named.txt")).is_ok(), "the content says what it is, not the name");
        assert_eq!(kept(file("words.png")), Err(Trouble::Broken));
        assert_eq!(kept(file("drawing.png")), Err(Trouble::Broken));
        assert_eq!(kept(file("huge.png")), Err(Trouble::TooBig));
        assert_eq!(kept(file("gone.png")), Err(Trouble::Missing));
        assert_eq!(kept(Pasted::File(folder.path().to_path_buf())), Err(Trouble::Missing));
        assert_eq!(kept(Pasted::Bytes { mime: "image/png".into(), bytes: Vec::new() }), Err(Trouble::Broken));
    }

    #[test]
    fn a_picture_nobody_waits_for_any_more_is_let_go() {
        let folder = tempfile::tempdir().expect("a folder");
        let blobs = store_in(folder.path());
        image::RgbaImage::new(1, 1).save(folder.path().join("a.png")).expect("a png");
        let stored = store(blobs.clone(), "@a/one".into(), Pasted::File(folder.path().join("a.png"))).expect("kept");
        let id = stored.id.expect("a number");
        assert!(blobs.bytes("@a/one", id).is_ok());
        drop(stored);
        assert!(blobs.bytes("@a/one", id).is_err());
    }

    #[gpui::test]
    fn a_blob_is_drawn_for_the_plugin_that_holds_it_and_the_one_it_is_lent_to(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().expect("a folder");
        let blobs = store_in(folder.path());
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(3, 2).write_to(&mut png, image::ImageFormat::Png).expect("a png");
        let id = blobs.put("@a/one", png.into_inner()).expect("kept");
        let svg = cx.update(|cx| cx.svg_renderer());
        let own = held(&blobs, "@a/one", id, None, svg.clone()).expect("decoded");
        assert_eq!((own.width, own.height), (3, 2));
        assert_eq!(held(&blobs, "@b/two", id, None, svg.clone()).err(), Some(Trouble::Missing));
        blobs.lend("@a/one", id, "@b/two", 60).expect("lent");
        assert!(held(&blobs, "@b/two", id, None, svg.clone()).is_ok());
        assert_eq!(held(&blobs, "@c/three", id, None, svg).err(), Some(Trouble::Missing));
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
