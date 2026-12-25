use std::{
    io::{self, Read},
    sync::Arc,
};

use app_system_base::blob::Blobs;
use fuyu_system_base::Failure;
use fuyu_system_base::Error;
use fuyu_system_net::tls::{Decoder, Keep, Kept, MAX_KEEP};
use tokio::{sync::mpsc, time::timeout};

use super::{LONGEST_SILENCE, Result, SILENCE, Tls, halves, silent, span};

const AHEAD: usize = 8;

enum Piece {
    Some(Vec<u8>),
    Last,
}

struct Pieces {
    from: mpsc::Receiver<Piece>,
    now: io::Cursor<Vec<u8>>,
    done: bool,
}

impl Read for Pieces {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        loop {
            let read = self.now.read(into)?;
            if read > 0 || self.done || into.is_empty() {
                return Ok(read);
            }
            match self.from.blocking_recv() {
                Some(Piece::Some(data)) => self.now = io::Cursor::new(data),
                Some(Piece::Last) => self.done = true,
                None => return Err(io::ErrorKind::UnexpectedEof.into()),
            }
        }
    }
}

struct Fresh {
    blobs: Blobs,
    owner: String,
    id: u64,
    wanted: bool,
}

impl Drop for Fresh {
    fn drop(&mut self) {
        if !self.wanted {
            self.blobs.remove(&self.owner, self.id);
        }
    }
}

impl Tls {
    pub async fn keep(&self, owner: &str, request: Keep) -> Result<Kept> {
        if request.length > MAX_KEEP {
            let most = format!("at most {MAX_KEEP} bytes can be kept at once");
            return Err(Error::invalid(most).into());
        }
        let blobs = self.inner.blobs.clone();
        let blobs = blobs.ok_or_else(|| Error::unsupported("there are no blobs"))?;
        let line = self.find(owner, request.id)?;
        let _turn = line.turn()?;
        let mut place = self.at_risk(request.id, &line);
        let incoming = Arc::clone(&halves(&line)?.incoming);
        let limit = span(request.timeout_ms, SILENCE, LONGEST_SILENCE);
        let owner = owner.to_owned();
        let work = async move {
            let (to, from) = mpsc::channel(AHEAD);
            let storing = tokio::task::spawn_blocking(move || {
                let mut pieces = Pieces {
                    from,
                    now: io::Cursor::default(),
                    done: false,
                };
                let id = blobs.put_from(&owner, &mut pieces)?;
                let fresh = Fresh {
                    blobs,
                    owner,
                    id,
                    wanted: false,
                };
                let size = fresh.blobs.size(&fresh.owner, id)?;
                Ok::<_, Error>((fresh, size))
            });
            let mut incoming = incoming.lock_owned().await;
            let mut decoder = Decoder::new(request.decode);
            let mut left = request.length;
            while left > 0 {
                let piece = timeout(limit, incoming.piece(left))
                    .await
                    .unwrap_or_else(|_| Err(silent()))?;
                left -= piece.len() as u64;
                let mut out = Vec::with_capacity(piece.len());
                decoder.push(&piece, &mut out);
                if to.send(Piece::Some(out)).await.is_err() {
                    break;
                }
            }
            let mut out = Vec::new();
            decoder.finish(&mut out);
            let _ = to.send(Piece::Some(out)).await;
            let _ = to.send(Piece::Last).await;
            let stored = storing.await;
            let stored = stored.map_err(|error| Error::failed(error.to_string()))?;
            Ok::<_, Failure>(stored?)
        };
        let (mut fresh, size) = self.run(&line, work).await?;
        fresh.wanted = true;
        place.stays = true;
        Ok(Kept {
            blob: fresh.id,
            size,
        })
    }
}
