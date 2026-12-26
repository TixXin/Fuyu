use std::{path::{Path, PathBuf}, rc::Rc};

use gpui::{App, ClipboardEntry, ClipboardItem, ExternalPaths, Global, SharedString, Task};

use crate::image::Trouble;

const KINDS: [&str; 6] = ["png", "jpg", "jpeg", "gif", "webp", "bmp"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pasted {
    Bytes { mime: SharedString, bytes: Vec<u8> },
    File(PathBuf),
}

pub type KeepPicture = Rc<dyn Fn(Pasted, &mut App) -> Task<Result<SharedString, Trouble>>>;

struct Keeper(KeepPicture);

impl Global for Keeper {}

pub fn keep_pictures(keep: KeepPicture, cx: &mut App) {
    cx.set_global(Keeper(keep));
}

pub(super) fn keep(own: Option<&KeepPicture>, pasted: Pasted, cx: &mut App) -> Task<Result<SharedString, Trouble>> {
    let Some(keep) = own.or_else(|| cx.try_global::<Keeper>().map(|Keeper(keep)| keep)).cloned() else {
        return Task::ready(Err(Trouble::Blocked));
    };
    keep(pasted, cx)
}

fn is_picture(path: &Path) -> bool {
    path.extension().and_then(|kind| kind.to_str()).is_some_and(|kind| KINDS.iter().any(|known| known.eq_ignore_ascii_case(kind)))
}

pub(super) fn files(paths: &ExternalPaths) -> Vec<Pasted> {
    paths.paths().iter().filter(|path| is_picture(path)).cloned().map(Pasted::File).collect()
}

pub(super) fn pictures(item: &ClipboardItem) -> Vec<Pasted> {
    if item.text().is_some_and(|text| !text.is_empty()) {
        return Vec::new();
    }
    let named: Vec<_> = item.entries().iter().filter_map(|entry| if let ClipboardEntry::ExternalPaths(paths) = entry { Some(files(paths)) } else { None }).flatten().collect();
    if !named.is_empty() {
        return named;
    }
    item.entries().iter().filter_map(|entry| if let ClipboardEntry::Image(image) = entry { Some(Pasted::Bytes { mime: image.format.mime_type().to_owned().into(), bytes: image.bytes.clone() }) } else { None }).collect()
}
