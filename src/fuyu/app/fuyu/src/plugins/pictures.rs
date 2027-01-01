use std::{cell::RefCell, collections::{HashMap, HashSet}, fs::File, io::Read, path::Path, rc::Rc, sync::Arc};

use app_kit::{image::{Decoded, Trouble, Wanted, forget_pictures, serve_pictures}, textarea::Pasted};
use app_system_base::blob::Blobs;
use gpui::{App, ImageFormat, SharedString, Task};
use tokio::sync::Semaphore;

use super::{bridge::At, decode::unpack};

const MOST_FILE: u64 = 25 << 20;
const MOST_KEPT: usize = 64 << 20;

const BLOB: &str = "blob\n";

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

#[derive(Default)]
struct Edition {
    number: u64,
    revision: Option<u64>,
    keys: HashSet<SharedString>,
}

#[derive(Default)]
struct Book {
    clock: u64,
    pages: HashMap<At, Edition>,
    paths: HashMap<SharedString, SharedString>,
}

#[derive(Default, Clone)]
pub(super) struct Registry(Rc<RefCell<Book>>);

impl Registry {
    pub fn renew(&self, at: &At, revision: Option<u64>, cx: &mut App) {
        if revision.is_some() && self.0.borrow().pages.get(at).is_some_and(|edition| edition.revision == revision) {
            return;
        }
        self.forget(at, cx);
        let mut book = self.0.borrow_mut();
        book.clock += 1;
        let edition = Edition { number: book.clock, revision, ..Edition::default() };
        book.pages.insert(at.clone(), edition);
    }

    pub fn invalidate(&self, at: &At, cx: &mut App) {
        if let Some(edition) = self.0.borrow().pages.get(at) {
            forget_pictures(&edition.keys, cx);
        }
    }

    pub fn forget(&self, at: &At, cx: &mut App) {
        let mut book = self.0.borrow_mut();
        if let Some(edition) = book.pages.remove(at) {
            for key in &edition.keys {
                book.paths.remove(key);
            }
            drop(book);
            forget_pictures(&edition.keys, cx);
        }
    }

    pub fn stop(&self, plugin: &str, cx: &mut App) {
        let gone: Vec<_> = self.0.borrow().pages.keys().filter(|at| &*at.plugin == plugin).cloned().collect();
        for at in gone {
            self.forget(&at, cx);
        }
    }

    pub fn given<F: Fn(&str) -> Option<SharedString> + 'static>(&self, at: At, find: F) -> impl Fn(&str) -> Option<SharedString> + 'static + use<F> {
        let registry = Rc::downgrade(&self.0);
        move |path| {
            let file = find(path)?;
            let registry = registry.upgrade()?;
            let mut book = registry.borrow_mut();
            let edition = book.pages.get_mut(&at)?;
            let key = SharedString::from(format!("{}:{}:{}", at.plugin, edition.number, file));
            if edition.keys.len() >= 4096 && !edition.keys.contains(&key) {
                return None;
            }
            if edition.keys.insert(key.clone()) {
                book.paths.insert(key.clone(), file);
            }
            Some(key)
        }
    }

    fn gate(&self, key: &str) -> Result<SharedString, Trouble> {
        if key.is_empty() {
            return Err(Trouble::Missing);
        }
        self.0.borrow().paths.get(key).cloned().ok_or(Trouble::Blocked)
    }

    pub fn serve(&self, cx: &mut App) {
        let registry = self.clone();
        let permits = Arc::new(Semaphore::new(2));
        serve_pictures(Rc::new(move |wanted, cx| registry.load(wanted, permits.clone(), cx)), MOST_KEPT, cx);
    }

    fn load(&self, wanted: Wanted, permits: Arc<Semaphore>, cx: &mut App) -> Task<Result<Decoded, Trouble>> {
        let file = self.gate(&wanted.key);
        let blobs = BLOBS.with_borrow(Clone::clone);
        let executor = cx.background_executor().clone();
        cx.spawn(async move |_| {
            let file = file?;
            let permit = permits.acquire_owned().await.map_err(|_| Trouble::NoRoom)?;
            executor.spawn(async move {
                let result = match blob_of(&file) {
                    Some((id, plugin)) => blobs.ok_or(Trouble::Missing).and_then(|blobs| held(&blobs, plugin, id, wanted.longest)),
                    None => decode(Path::new(file.as_ref()), wanted.longest),
                };
                (result, permit)
            }).await.0
        })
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

pub(super) fn smaller(width: u32, height: u32, longest: Option<u32>) -> Option<(u32, u32)> {
    let long = width.max(height);
    let most = longest.filter(|most| long > *most)?;
    let scaled = |side: u32| u32::try_from(u64::from(side) * u64::from(most) / u64::from(long)).unwrap_or(most).max(1);
    Some((scaled(width), scaled(height)))
}

pub(super) fn within(width: u32, height: u32, bgra: Vec<u8>, longest: Option<u32>) -> Option<(u32, u32, Vec<u8>)> {
    let Some((narrow, short)) = smaller(width, height, longest) else { return Some((width, height, bgra)) };
    let whole = image::RgbaImage::from_raw(width, height, bgra)?;
    Some((narrow, short, image::imageops::thumbnail(&whole, narrow, short).into_raw()))
}

fn decode(path: &Path, longest: Option<u32>) -> Result<Decoded, Trouble> {
    let bytes = read(path)?;
    unpack(format(path).ok_or(Trouble::Broken)?, bytes, longest)
}

fn held(blobs: &Blobs, plugin: &str, id: u64, longest: Option<u32>) -> Result<Decoded, Trouble> {
    if blobs.size(plugin, id).map_err(|_| Trouble::Missing)? > MOST_FILE {
        return Err(Trouble::TooBig);
    }
    let bytes = blobs.copy(plugin, id, MOST_FILE).map_err(|_| Trouble::Missing)?;
    let format = sniffed(&bytes).ok_or(Trouble::Broken)?;
    unpack(format, bytes, longest)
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
    if bytes.len() as u64 > MOST_FILE {
        return Err(Trouble::TooBig);
    }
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

#[cfg(test)]
mod tests {
    use app_system_base::place::Places;
    use gpui::TestAppContext;

    use super::*;

    #[gpui::test]
    fn only_current_picture_keys_work_and_a_replacement_at_the_same_path_is_fresh(cx: &mut TestAppContext) {
        let registry = Registry::default();
        let at = At::new("one", fuyu_api::Point::IslandPage, "main");
        let find = registry.given(at.clone(), |path| Some(format!("home/{path}").into()));
        for address in ["//server/share/a.png", "C:/Windows/a.png", "https://a.example/a.png", "assets/a.png"] {
            assert_eq!(registry.gate(address), Err(Trouble::Blocked), "{address}");
        }
        cx.update(|cx| registry.renew(&at, None, cx));
        let old = find("a.png").unwrap();
        assert_eq!(registry.gate(&old).unwrap(), "home/a.png");
        assert_eq!(registry.gate(""), Err(Trouble::Missing));
        cx.update(|cx| registry.renew(&at, None, cx));
        assert_ne!(old, find("a.png").unwrap());
        assert_eq!(registry.gate(&old), Err(Trouble::Blocked));
        cx.update(|cx| registry.stop("one", cx));
        assert!(find("a.png").is_none());
    }

    #[test]
    fn a_preview_is_one_still_png_jpeg_or_webp_no_larger_than_asked() {
        let drawn = |format| {
            let mut bytes = std::io::Cursor::new(Vec::new());
            image::DynamicImage::from(image::RgbImage::new(300, 150)).write_to(&mut bytes, format).expect("drawn");
            crate::plugins::still(bytes.into_inner(), 100)
        };
        for format in [image::ImageFormat::Png, image::ImageFormat::Jpeg, image::ImageFormat::WebP] {
            let made = drawn(format).expect("read");
            assert_eq!((made.frames.len(), made.frames[0].width, made.frames[0].height), (1, 100, 50));
        }
        assert!(drawn(image::ImageFormat::Gif).is_none() && drawn(image::ImageFormat::Bmp).is_none());
        assert!(crate::plugins::still(b"<svg/>".to_vec(), 100).is_none());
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

    #[test]
    fn a_blob_is_drawn_for_the_plugin_that_holds_it_and_the_one_it_is_lent_to() {
        let folder = tempfile::tempdir().expect("a folder");
        let blobs = store_in(folder.path());
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(3, 2).write_to(&mut png, image::ImageFormat::Png).expect("a png");
        let id = blobs.put("@a/one", png.into_inner()).expect("kept");
        let own = held(&blobs, "@a/one", id, None).expect("decoded");
        assert_eq!((own.width, own.height), (3, 2));
        assert_eq!(held(&blobs, "@b/two", id, None).err(), Some(Trouble::Missing));
        blobs.lend("@a/one", id, "@b/two", 60).expect("lent");
        assert!(held(&blobs, "@b/two", id, None).is_ok());
        assert_eq!(held(&blobs, "@c/three", id, None).err(), Some(Trouble::Missing));
    }

    #[test]
    fn a_picture_file_comes_out_as_bgra_no_bigger_than_asked() {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("red.png");
        image::RgbaImage::from_pixel(200, 100, image::Rgba([250, 20, 10, 255])).save(&path).expect("a png");
        let small = decode(&path, Some(64)).expect("decoded");
        assert_eq!((small.width, small.height), (200, 100));
        assert_eq!((small.frames[0].width, small.frames[0].height), (64, 32));
        assert_eq!(small.frames[0].bgra[..4], [10, 20, 250, 255]);
        assert_eq!(decode(&path, None).expect("decoded").frames[0].bgra.len(), 200 * 100 * 4);
        assert_eq!(decode(&folder.path().join("gone.png"), None).err(), Some(Trouble::Missing));
        assert_eq!(decode(Path::new(""), None).err(), Some(Trouble::Missing));
    }
}
