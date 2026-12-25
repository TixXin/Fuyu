use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_plugin::Failure;
use fuyu_system_data::fs::{At, Fs};
use fuyu_system_image::Source;
use fuyu_system_image::image::{Image as Pictures, Output, Probe, Thumbnail};

use crate::book::Book;
use crate::intake::IMAGE_FOLDER;
use crate::item::{Image, Item};
use crate::missing::is_remote_path;

const ENDINGS: [&str; 6] = ["png", "jpg", "jpeg", "gif", "webp", "bmp"];
const LATEST: usize = 60;
const SIDE: u32 = 480;
const MAX_FILE_BYTES: u64 = 40 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub id: String,
    pub copied_at: i64,
    path: String,
    into: String,
}

fn picture_file(item: &Item) -> Option<&str> {
    let [path] = item.files.as_deref()? else {
        return None;
    };
    let (_, ending) = path.rsplit_once('.')?;
    let known = ENDINGS.iter().any(|known| ending.eq_ignore_ascii_case(known));
    let hidden = item.masked || item.private || item.missing || item.image.is_some();
    (known && !hidden && !is_remote_path(path)).then_some(path)
}

pub fn next(book: &Book, tried: &[(String, i64)]) -> Option<Wanted> {
    book.items.iter().take(LATEST).find_map(|item| {
        let path = picture_file(item)?.to_owned();
        let known = tried.iter().any(|(id, copied_at)| *id == item.id && *copied_at == item.copied_at);
        let into = format!("{IMAGE_FOLDER}/{}-{}.png", item.hash, item.copied_at);
        (!known).then(|| Wanted { id: item.id.clone(), copied_at: item.copied_at, path, into })
    })
}

pub async fn make(pictures: Arc<dyn Pictures>, fs: Arc<dyn Fs>, wanted: Wanted) -> Result<Option<Image>, Failure> {
    let source = Source::Path(wanted.path);
    let info = pictures.info(Caller::default(), Probe { source: source.clone() }).await?;
    if info.size > MAX_FILE_BYTES {
        return Ok(None);
    }
    fs.create_dir(Caller::default(), At { path: IMAGE_FOLDER.to_owned() }).await?;
    let output = Output::File(wanted.into.clone());
    pictures.thumbnail(Caller::default(), Thumbnail { source, side: SIDE, output }).await?;
    Ok(Some(Image {
        width: info.width,
        height: info.height,
        byte_size: info.size,
        original_path: String::new(),
        thumbnail_path: wanted.into,
    }))
}
