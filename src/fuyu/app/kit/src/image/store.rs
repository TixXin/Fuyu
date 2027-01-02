use std::{collections::{HashMap, HashSet}, rc::{Rc, Weak}, sync::Arc, time::Duration};

use gpui::{App, EntityId, Global, ImageFrame, RenderImage, SharedString, Task};

use crate::words::Word;

const KEEP: Duration = Duration::from_secs(20);
const SMALLEST: u32 = 64;
const LARGEST: u32 = 2048;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    Missing,
    Broken,
    TooBig,
    Blocked,
    NoRoom,
}

impl Trouble {
    pub fn word(self) -> Word {
        match self {
            Self::Missing => Word::PictureGone,
            Self::Broken => Word::PictureBroken,
            Self::TooBig => Word::PictureTooBig,
            Self::Blocked => Word::PictureBlocked,
            Self::NoRoom => Word::PictureNoRoom,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
    pub delay: Duration,
}

#[derive(Clone, Debug)]
pub struct Decoded {
    pub width: u32,
    pub height: u32,
    pub frames: Vec<Frame>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Wanted {
    pub key: SharedString,
    pub longest: Option<u32>,
}

impl Wanted {
    pub(crate) fn within(key: SharedString, longest: f32) -> Self {
        let step = std::iter::successors(Some(SMALLEST), |step| step.checked_mul(2)).find(|step| *step as f32 >= longest).filter(|step| *step <= LARGEST);
        Self { key, longest: step }
    }
}

pub type LoadPicture = Rc<dyn Fn(Wanted, &mut App) -> Task<Result<Decoded, Trouble>>>;

#[derive(Clone, Debug)]
pub struct Shown {
    pub width: u32,
    pub height: u32,
    pub image: Arc<RenderImage>,
}

#[derive(Clone)]
pub(crate) enum Got {
    Coming,
    Here(Shown),
    Failed(Trouble),
}

struct Kept {
    got: Got,
    bytes: usize,
    needed: usize,
    turn: u64,
    held: Vec<Weak<()>>,
    readers: Vec<EntityId>,
    waiting: Vec<EntityId>,
    _work: Option<Task<()>>,
}

impl Kept {
    fn hold(&mut self, token: &Rc<()>) {
        let one = Rc::downgrade(token);
        if !self.held.iter().any(|held| held.ptr_eq(&one)) {
            self.held.retain(|held| held.strong_count() > 0);
            self.held.push(one);
        }
    }

    fn is_held(&self) -> bool {
        self.held.iter().any(|held| held.strong_count() > 0)
    }
}

pub(crate) struct Pictures {
    load: LoadPicture,
    most: usize,
    kept: HashMap<(bool, Wanted), Kept>,
    turn: u64,
    sweep: Option<Task<()>>,
}

impl Global for Pictures {}

pub fn serve_pictures(load: LoadPicture, most_bytes: usize, cx: &mut App) {
    cx.set_global(Pictures { load, most: most_bytes, kept: HashMap::new(), turn: 0, sweep: None });
}

pub(crate) fn drawn(decoded: Decoded) -> Result<(Shown, usize), Trouble> {
    let Decoded { width, height, frames } = decoded;
    let bytes = frames.iter().map(|frame| frame.bgra.len()).sum();
    let frames: Result<Vec<_>, _> = frames.into_iter().map(|frame| ImageFrame::from_bgra(frame.width, frame.height, frame.bgra, frame.delay)).collect();
    let frames = frames.map_err(|_| Trouble::Broken)?;
    if frames.is_empty() || width == 0 || height == 0 {
        return Err(Trouble::Broken);
    }
    Ok((Shown { width, height, image: Arc::new(RenderImage::from_frames(frames)) }, bytes))
}

pub(crate) fn picture(wanted: &Wanted, token: &Rc<()>, reader: EntityId, cx: &mut App) -> Got {
    fetch(wanted, None, token, reader, cx)
}

fn custom_live_count(pictures: &Pictures) -> usize {
    pictures
        .kept
        .iter()
        .filter(|((custom, _), kept)| *custom && (matches!(kept.got, Got::Coming) || (kept.is_held() && !matches!(kept.got, Got::Failed(_)))))
        .count()
}

pub(super) fn fetch(wanted: &Wanted, load: Option<LoadPicture>, token: &Rc<()>, reader: EntityId, cx: &mut App) -> Got {
    let name = (load.is_some(), wanted.clone());
    if !cx.has_global::<Pictures>() {
        return Got::Failed(Trouble::Missing);
    }
    let pictures = cx.global_mut::<Pictures>();
    pictures.turn += 1;
    let custom_live = if load.is_some() { custom_live_count(pictures) } else { 0 };
    let held: usize = pictures.kept.values().filter(|entry| entry.is_held()).map(|entry| entry.bytes).sum();
    let retry = pictures.kept.get(&name).is_some_and(|kept| match kept.got {
        Got::Failed(Trouble::NoRoom) => {
            !kept.is_held()
                || ((load.is_none() || custom_live < 64) && kept.needed > 0 && kept.needed <= pictures.most.saturating_sub(held))
        }
        Got::Failed(_) => !kept.is_held(),
        _ => false,
    });
    if retry {
        pictures.kept.remove(&name);
    }
    if let Some(kept) = pictures.kept.get_mut(&name) {
        kept.turn = pictures.turn;
        kept.hold(token);
        if matches!(kept.got, Got::Coming) && !kept.readers.contains(&reader) {
            kept.readers.push(reader);
        } else if matches!(kept.got, Got::Failed(Trouble::NoRoom)) && kept.needed > 0 && !kept.waiting.contains(&reader) {
            kept.waiting.push(reader);
        }
        return kept.got.clone();
    }
    if load.is_some() && custom_live >= 64 {
        return Got::Failed(Trouble::NoRoom);
    }
    let turn = pictures.turn;
    let coming = load.unwrap_or_else(|| Rc::clone(&pictures.load))(wanted.clone(), cx);
    let entry = name.clone();
    let work = cx.spawn(async move |cx| {
        let decoded = coming.await;
        cx.update(|cx| {
            let pictures = cx.global::<Pictures>();
            let Some(waiting) = pictures.kept.get(&name) else { return };
            if !waiting.is_held() {
                cx.global_mut::<Pictures>().kept.remove(&name);
                return;
            }
            let held: usize = pictures.kept.values().filter(|entry| entry.is_held()).map(|entry| entry.bytes).sum();
            let mut needed = 0;
            let admitted = decoded.and_then(|decoded| {
                let bytes: usize = decoded.frames.iter().map(|frame| frame.bgra.len()).sum();
                if bytes > pictures.most.saturating_sub(held) {
                    needed = bytes;
                    return Err(Trouble::NoRoom);
                }
                drawn(decoded)
            });
            let (got, bytes) = match admitted {
                Ok((shown, bytes)) => (Got::Here(shown), bytes),
                Err(trouble) => (Got::Failed(trouble), 0),
            };
            let readers = cx.global_mut::<Pictures>().kept.get_mut(&name).map(|kept| {
                kept.got = got;
                kept.bytes = bytes;
                kept.needed = needed;
                let readers = std::mem::take(&mut kept.readers);
                if needed > 0 {
                    kept.waiting = readers.clone();
                }
                readers
            });
            for reader in readers.into_iter().flatten() {
                cx.notify(reader);
            }
            sweep(false, cx);
        });
    });
    cx.global_mut::<Pictures>().kept.insert(entry, Kept { got: Got::Coming, bytes: 0, needed: 0, turn, held: vec![Rc::downgrade(token)], readers: vec![reader], waiting: Vec::new(), _work: Some(work) });
    Got::Coming
}

fn wake_no_room(cx: &mut App) {
    let pictures = cx.global_mut::<Pictures>();
    if !pictures.kept.values().any(|kept| !kept.waiting.is_empty()) {
        return;
    }
    let custom_live = custom_live_count(pictures);
    let held: usize = pictures.kept.values().filter(|entry| entry.is_held()).map(|entry| entry.bytes).sum();
    let room = pictures.most.saturating_sub(held);
    let wake: Vec<EntityId> = pictures
        .kept
        .iter_mut()
        .filter(|((custom, _), kept)| {
            (!*custom || custom_live < 64) && matches!(kept.got, Got::Failed(Trouble::NoRoom)) && kept.needed > 0 && kept.needed <= room
        })
        .flat_map(|(_, kept)| std::mem::take(&mut kept.waiting))
        .collect();
    for reader in wake {
        cx.notify(reader);
    }
}

pub fn forget_pictures(keys: &HashSet<SharedString>, cx: &mut App) {
    if keys.is_empty() || !cx.has_global::<Pictures>() {
        return;
    }
    let mut gone = Vec::new();
    cx.global_mut::<Pictures>().kept.retain(|(custom, wanted), kept| {
        if *custom || !keys.contains(&wanted.key) {
            return true;
        }
        if let Got::Here(shown) = &kept.got {
            gone.push(shown.image.clone());
        }
        false
    });
    let freed = !gone.is_empty();
    for image in gone {
        cx.drop_image(image, None);
    }
    if freed {
        wake_no_room(cx);
    }
}

pub(crate) fn any_size(key: &SharedString, max_side: Option<u32>, cx: &App) -> Option<(Wanted, Shown)> {
    cx.try_global::<Pictures>()?
        .kept
        .iter()
        .filter(|((custom, wanted), _)| !custom && wanted.key == *key)
        .filter_map(|((_, wanted), kept)| match &kept.got {
            Got::Here(shown) if max_side.is_none_or(|limit| {
                let size = shown.image.size(0);
                u32::try_from(size.width.0.max(size.height.0)).unwrap_or_default() <= limit
            }) => Some((wanted.clone(), shown.clone())),
            _ => None,
        })
        .max_by_key(|(_, shown)| shown.image.size(0).width.0)
}

pub(crate) fn left(cx: &mut App) {
    if !cx.has_global::<Pictures>() {
        return;
    }
    cx.defer(|cx| sweep(false, cx));
    let later = cx.spawn(async move |cx| {
        cx.background_executor().timer(KEEP).await;
        cx.update(|cx| sweep(true, cx));
    });
    cx.global_mut::<Pictures>().sweep = Some(later);
}

fn sweep(all: bool, cx: &mut App) {
    let pictures = cx.global_mut::<Pictures>();
    let mut total: usize = pictures.kept.values().map(|kept| kept.bytes).sum();
    let mut loose: Vec<_> = pictures.kept.iter().filter(|(_, kept)| !kept.is_held()).map(|(wanted, kept)| (kept.turn, wanted.clone())).collect();
    loose.sort_by_key(|(turn, _)| *turn);
    let mut gone = Vec::new();
    for (_, wanted) in loose {
        if !all && total <= pictures.most && pictures.kept.len() <= 512 {
            break;
        }
        if let Some(kept) = pictures.kept.remove(&wanted) {
            total -= kept.bytes;
            if let Got::Here(shown) = kept.got {
                gone.push(shown.image);
            }
        }
    }
    for image in gone {
        cx.drop_image(image, None);
    }
    wake_no_room(cx);
}

#[cfg(test)]
pub(crate) fn held_bytes(cx: &App) -> usize {
    cx.global::<Pictures>().kept.values().map(|kept| kept.bytes).sum()
}
