use std::{
    fs::File,
    io::{self, BufReader, BufWriter, Read, Seek, Write},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use app_system_base::{Error, Result};

use super::content::{Held, Picture};

pub struct Budget {
    used: Arc<AtomicUsize>,
    limit: usize,
}

impl Budget {
    pub fn new(limit: usize) -> Self {
        Self { used: Arc::default(), limit }
    }

    pub fn pack(&self, held: Held, private: bool) -> Result<Pending> {
        let held = if private { Held::default() } else { held };
        let bytes = footprint(&held);
        let room = self.used.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |used| {
            used.checked_add(bytes).filter(|total| *total <= self.limit)
        });
        if room.is_ok() {
            return Ok(Pending {
                held,
                _charge: Some(Charge { used: self.used.clone(), bytes }),
                spill: None,
            });
        }
        let spill = Spill::write(held).map_err(|error| Error::failed(error.to_string()))?;
        Ok(Pending { held: Held::default(), _charge: None, spill: Some(spill) })
    }
}

fn footprint(held: &Held) -> usize {
    let picture = match &held.picture {
        Some(Picture::Png(bytes) | Picture::Dib(bytes)) => bytes.capacity(),
        None => 0,
    };
    picture
        + held.text.as_ref().map_or(0, String::capacity)
        + held.html.as_ref().map_or(0, String::capacity)
        + held.files.capacity() * size_of::<String>()
        + held.files.iter().map(String::capacity).sum::<usize>()
}

struct Charge {
    used: Arc<AtomicUsize>,
    bytes: usize,
}

impl Drop for Charge {
    fn drop(&mut self) {
        self.used.fetch_sub(self.bytes, Ordering::Relaxed);
    }
}

pub struct Pending {
    held: Held,
    _charge: Option<Charge>,
    spill: Option<Spill>,
}

impl Pending {
    pub fn take(&mut self) -> io::Result<Held> {
        match self.spill.take() {
            Some(spill) => spill.read(),
            None => Ok(std::mem::take(&mut self.held)),
        }
    }
}

struct Spill {
    file: File,
    text: Option<usize>,
    html: Option<usize>,
    picture: Option<usize>,
    dib: bool,
}

impl Spill {
    fn write(held: Held) -> io::Result<Self> {
        let mut file = tempfile::tempfile()?;
        let (picture, dib) = match held.picture {
            Some(Picture::Png(bytes)) => (Some(bytes), false),
            Some(Picture::Dib(bytes)) => (Some(bytes), true),
            None => (None, false),
        };
        let mut out = BufWriter::new(&mut file);
        for bytes in [
            held.text.as_deref().map(str::as_bytes),
            held.html.as_deref().map(str::as_bytes),
            picture.as_deref(),
        ].into_iter().flatten() {
            out.write_all(bytes)?;
        }
        serde_json::to_writer(&mut out, &held.files).map_err(io::Error::other)?;
        out.flush()?;
        drop(out);
        file.rewind()?;
        Ok(Self {
            file,
            text: held.text.as_ref().map(String::len),
            html: held.html.as_ref().map(String::len),
            picture: picture.as_ref().map(Vec::len),
            dib,
        })
    }

    fn read(mut self) -> io::Result<Held> {
        let mut bytes = |length: usize| -> io::Result<Vec<u8>> {
            let mut bytes = vec![0; length];
            self.file.read_exact(&mut bytes)?;
            Ok(bytes)
        };
        let mut string = |length| String::from_utf8(bytes(length)?).map_err(io::Error::other);
        let text = self.text.map(&mut string).transpose()?;
        let html = self.html.map(string).transpose()?;
        let picture = self.picture.map(bytes).transpose()?.map(|data| {
            if self.dib { Picture::Dib(data) } else { Picture::Png(data) }
        });
        let files = serde_json::from_reader(BufReader::new(self.file)).map_err(io::Error::other)?;
        Ok(Held { text, html, picture, files })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::{Gate, keeper::{Fresh, Job}, kept::Stamp};

    #[test]
    fn a_full_queue_keeps_the_captured_version_until_a_slot_opens() {
        let budget = Budget::new(0);
        let entry = |version| {
            let held = Held { text: Some(format!("copy {version}")), ..Held::default() };
            Job::Entry(Box::new(Fresh {
                stamp: Stamp::default(),
                private: false,
                version,
                held: budget.pack(held, false).unwrap(),
            }))
        };
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        assert!(send.try_send(entry(1)).is_ok());
        let mut gate = Gate {
            last: 2,
            last_seen: 2,
            last_write: None,
            loan: None,
            loans: 0,
            keeper: Some(send),
            waiting: Some(entry(2)),
            closed: false,
        };
        assert!(!gate.flush().unwrap());
        let Ok(Job::Entry(first)) = receive.try_recv() else { panic!("first copy") };
        assert_eq!(first.version, 1);
        assert!(gate.flush().unwrap());
        let Ok(Job::Entry(mut second)) = receive.try_recv() else { panic!("second copy") };
        assert_eq!(second.held.take().unwrap().text.as_deref(), Some("copy 2"));
        assert!(gate.flush().unwrap());
        assert!(receive.try_recv().is_err());
    }

    #[test]
    fn a_backlog_spills_raw_data_in_order_and_returns_room_even_when_dropped() {
        let budget = Budget::new(8);
        let first = Held { text: Some("12345678".into()), ..Held::default() };
        let pending = budget.pack(first.clone(), false).unwrap();
        assert!(pending.spill.is_none());
        let mut second = budget.pack(first.clone(), false).unwrap();
        assert!(second.spill.is_some());
        assert_eq!(second.take().unwrap(), first);
        let mut private = budget.pack(first.clone(), true).unwrap();
        assert!(private.spill.is_none());
        assert_eq!(private.take().unwrap(), Held::default());
        drop(pending);
        assert!(budget.pack(first, false).unwrap().spill.is_none());
        for picture in [Picture::Png(vec![1; 10]), Picture::Dib(vec![2; 10])] {
            let large = Held {
                text: Some(String::new()),
                html: Some("内容".into()),
                picture: Some(picture),
                files: vec!["/a".into(), "/b".into()],
            };
            let mut pending = budget.pack(large.clone(), false).unwrap();
            assert!(pending.spill.is_some());
            assert_eq!(pending.take().unwrap(), large);
        }
    }
}
