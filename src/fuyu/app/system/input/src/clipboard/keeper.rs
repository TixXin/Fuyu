use std::sync::{Arc, Weak, mpsc};

use app_system_base::{Error, contract::Out};
use base64::{Engine, engine::general_purpose::STANDARD};
use fuyu_system_input::clipboard::{Change, Content, Data, INLINE_LIMIT, Kind};

use super::{
    Shared,
    content::{Held, Picture},
    kept::{Entry, Stamp, State},
    lock, pending::Pending, picture,
};

pub struct Fresh {
    pub stamp: Stamp,
    pub private: bool,
    pub version: u64,
    pub held: Pending,
}

pub enum Job {
    Entry(Box<Fresh>),
    Join {
        id: u64,
        owner: String,
        after: Option<u64>,
        out: Out<Change>,
        live: Weak<()>,
    },
    Leave(u64),
    Stop,
    #[cfg(test)]
    Sync(mpsc::Sender<()>),
}

struct Sink {
    id: u64,
    owner: String,
    out: Out<Change>,
    live: Weak<()>,
}

pub fn run(shared: &Arc<Shared>, jobs: mpsc::Receiver<Job>) {
    let mut sinks: Vec<Sink> = Vec::new();
    for job in jobs {
        let _ = lock(&shared.gate).flush();
        sinks.retain(|sink| sink.live.strong_count() > 0);
        match job {
            Job::Entry(mut fresh) => {
                let version = fresh.version;
                let data = fresh.held.take();
                let lost = data.is_err();
                let entry = Arc::new(ready(fresh.stamp, fresh.private, data.unwrap_or_default()));
                if !lost {
                    keep(shared, &entry, version);
                }
                for sink in &sinks {
                    send(shared, sink, &entry, lost);
                }
            }
            Job::Join {
                id,
                owner,
                after,
                out,
                live,
            } => {
                if live.strong_count() == 0 {
                    continue;
                }
                let sink = Sink { id, owner, out, live };
                if let Some(after) = after {
                    let missed = {
                        let mut kept = lock(&shared.kept);
                        kept.purge(shared.clock.wall_ms());
                        let after = if after > kept.state().last { 0 } else { after };
                        kept.after(after)
                    };
                    for slot in missed {
                        let found = slot.entry();
                        let lost = found.is_none();
                        let entry = found.unwrap_or_else(|| Entry {
                            stamp: slot.stamp,
                            ..Entry::default()
                        });
                        send(shared, &sink, &entry, lost);
                    }
                }
                sinks.push(sink);
            }
            Job::Leave(id) => sinks.retain(|sink| sink.id != id),
            Job::Stop => return,
            #[cfg(test)]
            Job::Sync(done) => drop(done.send(())),
        }
    }
}

pub fn png_of(picture: Picture) -> Option<Vec<u8>> {
    match picture {
        Picture::Png(png) => Some(png),
        Picture::Dib(dib) => picture::png_of_dib(&dib),
    }
}

fn ready(stamp: Stamp, private: bool, held: Held) -> Entry {
    let Held {
        text,
        html,
        picture,
        files,
    } = held;
    Entry {
        stamp,
        private,
        text,
        html,
        png: picture.and_then(png_of),
        files,
    }
}

fn keep(shared: &Arc<Shared>, entry: &Arc<Entry>, version: u64) {
    {
        let mut kept = lock(&shared.kept);
        let _ = kept.push(Arc::clone(entry), shared.clock.wall_ms());
        let _ = kept.remember(State {
            last: entry.stamp.seq,
            version,
            listening: true,
        });
    }
    shared.expire_later();
}

pub fn hand_over(shared: &Shared, owner: &str, entry: &Entry) -> (Content, Vec<(Kind, Error)>) {
    let mut missing = Vec::new();
    let mut put = |kind, bytes: Vec<u8>| match shared.blobs.put(owner, bytes) {
        Ok(blob) => Some(Data::Blob(blob)),
        Err(error) => {
            missing.push((kind, error));
            None
        }
    };
    let mut text_data = |kind, text: &String| {
        if entry.private || text.len() <= INLINE_LIMIT {
            return Some(Data::Inline(text.clone()));
        }
        put(kind, text.clone().into_bytes())
    };
    let text = entry
        .text
        .as_ref()
        .and_then(|text| text_data(Kind::Text, text));
    let html = entry
        .html
        .as_ref()
        .and_then(|html| text_data(Kind::Html, html));
    let image = entry.png.as_ref().and_then(|png| {
        if entry.private {
            return Some(Data::Inline(STANDARD.encode(png)));
        }
        put(Kind::Image, png.clone())
    });
    let content = Content::new().with_text(text).with_html(html).with_image(image).with_files(entry.files.clone());
    (content, missing)
}

fn send(shared: &Shared, sink: &Sink, entry: &Entry, lost: bool) {
    if sink.live.strong_count() == 0 {
        return;
    }
    let (content, missing) = hand_over(shared, &sink.owner, entry);
    let change = Change::new()
        .with_seq(entry.stamp.seq)
        .with_at_ms(entry.stamp.at_ms)
        .with_private(entry.private)
        .with_remote(entry.stamp.remote)
        .with_written_by(entry.stamp.written_by.clone())
        .with_program(entry.stamp.program.clone())
        .with_kinds(entry.stamp.kinds.clone())
        .with_missing(if lost {
            entry.stamp.kinds.clone()
        } else {
            missing.into_iter().map(|(kind, _)| kind).collect()
        })
        .with_content(content);
    let _ = sink.out.send(&change);
}
