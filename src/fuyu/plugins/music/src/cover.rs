use std::sync::Arc;

use fuyu_plugin::Cx;
use fuyu_plugin::api::Caller;
use fuyu_system_base::blob::Id;
use fuyu_system_base::timer::Wait;
use fuyu_system_sound::media_session::Target;

use crate::Act;
use crate::uses::{Blob, BlobCalls, MediaSession, SessionCalls, Timer, TimerCalls};

const AGAIN_MS: u64 = 1_500;
pub const DRAWN_MS: u64 = 2_000;

#[derive(Debug, Default)]
pub struct Covers {
    held: Option<(String, u64)>,
    asked: Option<String>,
    lent: Vec<(String, u64)>,
}

pub async fn fetch(sessions: Arc<dyn MediaSession>, timer: Arc<dyn Timer>, id: String) -> Option<u64> {
    let ask = || sessions.artwork(Caller::default(), Target { id: id.clone() });
    if let Ok(Some(found)) = ask().await {
        return Some(found.blob);
    }
    timer.wait(Caller::default(), Wait { millis: AGAIN_MS }).await.ok()?;
    ask().await.ok().flatten().map(|found| found.blob)
}

pub fn release(blob: u64, after_ms: u64, cx: &mut Cx<Act>) {
    let (blobs, timer): (Arc<dyn Blob>, Arc<dyn Timer>) = (cx.service::<BlobCalls>(), cx.service::<TimerCalls>());
    cx.send(async move {
        if after_ms > 0 {
            let _ = timer.wait(Caller::default(), Wait { millis: after_ms }).await;
        }
        blobs.release(Caller::default(), Id { id: blob }).await.map(drop)
    });
}

impl Covers {
    pub fn shown(&self) -> Option<u64> {
        self.held.as_ref().map(|(_, blob)| *blob)
    }

    pub fn current(&self) -> Option<u64> {
        self.held.as_ref().filter(|(key, _)| self.asked.as_ref() == Some(key)).map(|(_, blob)| *blob)
    }

    pub fn held(&self) -> Option<(String, u64)> {
        self.held.clone()
    }

    pub fn follow(&mut self, wanted: Option<(String, String)>, shown: bool, cx: &mut Cx<Act>) {
        let key = wanted.as_ref().map(|(_, key)| key.as_str());
        let (keep, gone): (Vec<_>, Vec<_>) = std::mem::take(&mut self.lent).into_iter().partition(|(of, _)| Some(of.as_str()) == key);
        self.lent = keep;
        for (_, blob) in gone {
            release(blob, DRAWN_MS, cx);
        }
        let fits = self.held.as_ref().is_some_and(|(of, _)| Some(of.as_str()) == key);
        let asks = shown && !fits && wanted.is_some();
        if !fits && !asks {
            self.put(None, cx);
        }
        let Some((id, key)) = wanted.filter(|_| asks) else {
            if !fits {
                self.asked = None;
            }
            return;
        };
        if self.asked.as_ref() == Some(&key) {
            return;
        }
        self.asked = Some(key.clone());
        let found = fetch(cx.service::<SessionCalls>(), cx.service::<TimerCalls>(), id);
        cx.run(found, move |blob| Act::Cover(key, blob));
    }

    pub fn found(&mut self, key: &str, blob: Option<u64>, cx: &mut Cx<Act>) {
        if self.asked.as_deref() != Some(key) {
            if let Some(blob) = blob {
                release(blob, 0, cx);
            }
            return;
        }
        if self.held.as_ref().is_some_and(|(held, _)| held == key) {
            self.lent.extend(blob.map(|blob| (key.to_owned(), blob)));
            return;
        }
        self.put(blob.map(|blob| (key.to_owned(), blob)), cx);
    }

    pub fn lent(&mut self, key: String, blob: u64, cx: &mut Cx<Act>) {
        if self.held.as_ref().is_some_and(|(held, _)| *held == key) {
            self.lent.push((key, blob));
        } else {
            self.asked = Some(key.clone());
            self.put(Some((key, blob)), cx);
        }
    }

    fn put(&mut self, held: Option<(String, u64)>, cx: &mut Cx<Act>) {
        if let Some((_, old)) = std::mem::replace(&mut self.held, held) {
            release(old, DRAWN_MS, cx);
        }
    }
}
