use std::sync::{Arc, mpsc};

use app_system_base::contract::Out;
use fuyu_system_input::clipboard::{Change, Content, Data, INLINE_LIMIT};

use super::{
    Shared,
    content::{Held, Picture},
    kept::{Entry, Stamp, State},
    lock, picture,
};

pub struct Fresh {
    pub stamp: Stamp,
    pub private: bool,
    pub version: u64,
    pub held: Held,
}

pub enum Job {
    Entry(Box<Fresh>),
    Join {
        id: u64,
        owner: String,
        after: Option<u64>,
        out: Out<Change>,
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
}

pub fn run(shared: &Arc<Shared>, jobs: mpsc::Receiver<Job>) {
    let mut sinks: Vec<Sink> = Vec::new();
    for job in jobs {
        match job {
            Job::Entry(fresh) => {
                let version = fresh.version;
                let entry = Arc::new(ready(*fresh));
                keep(shared, &entry, version);
                for sink in &sinks {
                    send(shared, sink, &entry);
                }
            }
            Job::Join {
                id,
                owner,
                after,
                out,
            } => {
                let sink = Sink { id, owner, out };
                if let Some(after) = after {
                    let missed = {
                        let mut kept = lock(&shared.kept);
                        kept.purge(shared.clock.wall_ms());
                        let after = if after > kept.state().last { 0 } else { after };
                        kept.after(after)
                    };
                    for entry in missed {
                        send(shared, &sink, &entry);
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

fn ready(fresh: Fresh) -> Entry {
    let Held {
        text,
        html,
        picture,
        files,
    } = fresh.held;
    Entry {
        stamp: fresh.stamp,
        private: fresh.private,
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

fn send(shared: &Shared, sink: &Sink, entry: &Entry) {
    let hand_over = |text: &String| {
        if text.len() <= INLINE_LIMIT {
            return Some(Data::Inline(text.clone()));
        }
        let blob = shared.blobs.put(&sink.owner, text.clone().into_bytes());
        blob.ok().map(Data::Blob)
    };
    let image = entry.png.as_ref().and_then(|png| {
        let blob = shared.blobs.put(&sink.owner, png.clone());
        blob.ok().map(Data::Blob)
    });
    let change = Change {
        seq: entry.stamp.seq,
        at_ms: entry.stamp.at_ms,
        private: entry.private,
        remote: entry.stamp.remote,
        written_by: entry.stamp.written_by.clone(),
        program: entry.stamp.program.clone(),
        kinds: entry.stamp.kinds.clone(),
        content: Content {
            text: entry.text.as_ref().and_then(hand_over),
            html: entry.html.as_ref().and_then(hand_over),
            image,
            files: entry.files.clone(),
        },
    };
    let _ = sink.out.send(&change);
}
