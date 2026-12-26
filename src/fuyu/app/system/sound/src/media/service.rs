use std::{sync::Arc, time::Duration};

use app_system_base::{
    blob::Blobs,
    contract::{BoxFuture, Caller, Failure},
    reply::{in_background, owner, within_time},
};
use fuyu_system_sound::media_session::{
    Artwork, MediaSession as Contract, Press, Seek, Sessions, SetRepeat, SetShuffle, Sounding,
    Target,
};

use super::{Act, Media};

const LOOK: Duration = Duration::from_secs(6);

pub struct MediaService {
    media: Arc<Media>,
    blobs: Blobs,
}

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

impl MediaService {
    pub fn new(media: Arc<Media>, blobs: Blobs) -> Self {
        Self { media, blobs }
    }

    fn act(&self, id: String, act: Act) -> Answer<'_, ()> {
        let media = Arc::clone(&self.media);
        in_background(move || media.act(&id, act))
    }
}

impl Contract for MediaService {
    fn sessions(&self, _: Caller, _: ()) -> Answer<'_, Sessions> {
        let media = Arc::clone(&self.media);
        in_background(move || media.sessions())
    }

    fn sounding(&self, _: Caller, _: ()) -> Answer<'_, Vec<Sounding>> {
        let media = Arc::clone(&self.media);
        within_time(LOOK, move || media.sounding())
    }

    fn artwork(&self, caller: Caller, request: Target) -> Answer<'_, Option<Artwork>> {
        let (media, blobs) = (Arc::clone(&self.media), self.blobs.clone());
        let owner = owner(&caller).to_owned();
        in_background(move || {
            let Some(bytes) = media.picture(&request.id)? else {
                return Ok(None);
            };
            let size = bytes.len() as u64;
            let blob = blobs.put(&owner, bytes)?;
            Ok(Some(Artwork::new().with_blob(blob).with_size(size)))
        })
    }

    fn play_pause(&self, _: Caller, request: Target) -> Answer<'_, ()> {
        self.act(request.id, Act::PlayPause)
    }

    fn next(&self, _: Caller, request: Target) -> Answer<'_, ()> {
        self.act(request.id, Act::Next)
    }

    fn previous(&self, _: Caller, request: Target) -> Answer<'_, ()> {
        self.act(request.id, Act::Previous)
    }

    fn seek(&self, _: Caller, request: Seek) -> Answer<'_, ()> {
        self.act(request.id, Act::Seek(request.position_ms))
    }

    fn shuffle(&self, _: Caller, request: SetShuffle) -> Answer<'_, ()> {
        self.act(request.id, Act::Shuffle(request.on))
    }

    fn repeat(&self, _: Caller, request: SetRepeat) -> Answer<'_, ()> {
        self.act(request.id, Act::Repeat(request.repeat))
    }

    fn press(&self, _: Caller, request: Press) -> Answer<'_, ()> {
        let media = Arc::clone(&self.media);
        in_background(move || media.press(request.key))
    }
}
