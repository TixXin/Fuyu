use std::{
    fs::{self, File},
    io::{self, BufReader, Read, Seek, SeekFrom},
    path::PathBuf,
    sync::{Arc, PoisonError},
    task::{Context, Poll, Waker},
    thread,
    time::{Duration, Instant, SystemTime},
};

use app_system_base::{
    Error, Result, blob::Blobs, flow::Flow, oneshot, place, reply::Calls,
    subscription::Subscription, trace::Touch,
};
use fuyu_system_base::{BoxFuture, Failure, Out};
use fuyu_system_data::scan::{Grown, Line, MAX_BACK, MAX_LINE, MAX_TAILS, Restart, Tail};

use super::{
    Held, Scan,
    reader::{Piece, keep},
};

const BUSY: Duration = Duration::from_millis(200);
const IDLE: Duration = Duration::from_secs(1);
const COOLS: Duration = Duration::from_secs(30);
const HEAD: u64 = 256;
const MARKED: u64 = 64;
const SEEK_BACK: u64 = 8 * 1024 * 1024;
const BATCH_LINES: usize = 500;
const BATCH_BYTES: usize = 256 * 1024;
const PER_LOOK: u64 = 8 * 1024 * 1024;
const CHUNK: u64 = 64 * 1024;
const SLICE: Duration = Duration::from_millis(20);
const COPYING: Duration = Duration::from_millis(10);

struct Saved {
    blobs: Blobs,
    owner: String,
    id: Option<u64>,
}

impl Drop for Saved {
    fn drop(&mut self) {
        if let Some(id) = self.id {
            self.blobs.remove(&self.owner, id);
        }
    }
}

type Copying = BoxFuture<'static, std::result::Result<Saved, Failure>>;

#[derive(Default, PartialEq, Eq)]
struct Seen {
    head: Vec<u8>,
    mark: Vec<u8>,
    #[cfg(unix)]
    file: (u64, u64),
}

pub(super) struct Follower {
    owner: String,
    asked: String,
    path: PathBuf,
    offset: u64,
    partial: Piece,
    copies: Arc<Calls>,
    copying: Option<Copying>,
    skipping: bool,
    seen: Seen,
    size: Option<(u64, Option<SystemTime>)>,
    restarted: Option<Restart>,
    gone: bool,
    moved: Instant,
    blobs: Blobs,
    out: Out<Grown>,
}

fn read_at(file: &mut File, start: u64, length: u64) -> io::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(length).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn after_last_line(file: &mut File, length: u64) -> io::Result<Option<u64>> {
    let floor = length.saturating_sub(SEEK_BACK);
    let mut end = length;
    while end > floor {
        let start = end.saturating_sub(CHUNK).max(floor);
        let bytes = read_at(file, start, end - start)?;
        if let Some(at) = bytes.iter().rposition(|byte| *byte == b'\n') {
            return Ok(Some(start + at as u64 + 1));
        }
        end = start;
    }
    Ok((floor == 0).then_some(0))
}

#[cfg(unix)]
fn identity(file: &File) -> io::Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let found = file.metadata()?;
    Ok((found.dev(), found.ino()))
}

fn start_of(file: &mut File, length: u64, back: u64) -> io::Result<(u64, bool)> {
    if back == 0 {
        return Ok(match after_last_line(file, length)? {
            Some(at) => (at, false),
            None => (length, true),
        });
    }
    let start = length.saturating_sub(back);
    let cut = start > 0 && read_at(file, start - 1, 1)? != b"\n";
    Ok((start, cut))
}

impl Follower {
    fn open(scan: &Scan, owner: &str, request: &Tail, out: Out<Grown>) -> Result<Self> {
        let places = &scan.inner.places;
        let path = places.follow(owner, &request.path, Touch::Read)?.path;
        let failed = |error: io::Error| place::failed(&path, &error);
        let found = fs::metadata(&path).map_err(failed)?;
        if !found.is_file() {
            return Err(Error::invalid(format!("{} is not a file", path.display())));
        }
        let back = request.back.min(MAX_BACK);
        let mut file = File::open(&path).map_err(failed)?;
        let (offset, skipping) = start_of(&mut file, found.len(), back).map_err(failed)?;
        let mut follower = Follower {
            owner: owner.to_owned(),
            asked: request.path.clone(),
            offset,
            partial: Piece::default(),
            copies: scan.inner.copies.clone(),
            copying: None,
            skipping,
            seen: Seen::default(),
            size: None,
            restarted: None,
            gone: false,
            moved: Instant::now(),
            blobs: scan.inner.blobs.clone(),
            out,
            path: path.clone(),
        };
        follower.remember(&mut file).map_err(failed)?;
        Ok(follower)
    }

    fn cursor(&self) -> u64 {
        self.offset + self.partial.taken()
    }

    fn remember(&mut self, file: &mut File) -> io::Result<()> {
        let marked = self.cursor().min(MARKED);
        self.seen = Seen {
            head: read_at(file, 0, self.cursor().min(HEAD))?,
            mark: read_at(file, self.cursor() - marked, marked)?,
            #[cfg(unix)]
            file: identity(file)?,
        };
        Ok(())
    }

    fn changed_under(&self, file: &mut File, length: u64) -> io::Result<Option<Restart>> {
        if length < self.cursor() {
            return Ok(Some(Restart::Truncated));
        }
        #[cfg(unix)]
        if identity(file)? != self.seen.file {
            return Ok(Some(Restart::Replaced));
        }
        let head = read_at(file, 0, self.seen.head.len() as u64)?;
        let marked = self.seen.mark.len() as u64;
        let mark = read_at(file, self.cursor() - marked, marked)?;
        let same = head == self.seen.head && mark == self.seen.mark;
        Ok((!same).then_some(Restart::Replaced))
    }

    fn start_over(&mut self, why: Restart) {
        self.offset = 0;
        self.partial = Piece::default();
        self.copying = None;
        self.skipping = false;
        self.seen = Seen::default();
        self.restarted = Some(why);
    }

    fn tell(&mut self, lines: Vec<Line>) {
        let _ = self.out.send(&Grown::new()
            .with_path(self.asked.clone())
            .with_lines(lines)
            .with_offset(self.offset)
            .with_restarted(self.restarted.take())
            .with_gone(self.gone));
    }

    fn long_line(&mut self, line: &mut Line) -> bool {
        if self.copying.is_none() {
            let (blobs, owner) = (self.blobs.clone(), self.owner.clone());
            let path = self.path.clone();
            let (start, bytes) = (self.partial.start(self.offset), line.bytes);
            self.copying = Some(self.copies.run(
                &self.owner,
                Duration::from_secs(60),
                move |call| {
                    let id = keep(&blobs, &owner, &path, start, bytes, || {
                        call.check().is_err()
                    });
                    Ok(Saved { blobs, owner, id })
                },
            ));
        }
        let Some(copy) = &mut self.copying else {
            return false;
        };
        let mut context = Context::from_waker(Waker::noop());
        let Poll::Ready(result) = copy.as_mut().poll(&mut context) else {
            return false;
        };
        self.copying = None;
        match result {
            Ok(mut saved) => line.blob = saved.id.take(),
            Err(failure) if failure.code == "busy" => return false,
            Err(_) => {}
        }
        true
    }

    fn read_new(&mut self, file: &mut File, length: u64) -> io::Result<bool> {
        let began = Instant::now();
        let start = self.cursor();
        file.seek(SeekFrom::Start(start))?;
        let until = length.saturating_sub(start).min(PER_LOOK);
        let mut reader = BufReader::new(file.take(until));
        let (mut lines, mut bytes) = (Vec::new(), 0);
        loop {
            if !self.partial.ended {
                if self.cursor() >= start + until
                    || (self.cursor() > start && began.elapsed() >= SLICE)
                {
                    break;
                }
                if !self.partial.advance(&mut reader, MAX_LINE + 4)? {
                    break;
                }
                if !self.partial.ended {
                    continue;
                }
            }
            if !self.skipping {
                let mut line = self.partial.line(self.offset);
                if line.bytes > MAX_LINE as u64 && !self.long_line(&mut line) {
                    break;
                }
                bytes += line.text.len();
                lines.push(line);
            }
            self.skipping = false;
            self.offset += self.partial.taken();
            self.partial = Piece::default();
            if lines.len() >= BATCH_LINES || bytes >= BATCH_BYTES {
                self.tell(std::mem::take(&mut lines));
                bytes = 0;
            }
        }
        if !lines.is_empty() || self.restarted.is_some() {
            self.tell(lines);
        }
        Ok(self.partial.ended || self.cursor() < length)
    }

    fn look(&mut self) -> io::Result<bool> {
        let found = match fs::metadata(&self.path) {
            Ok(found) if found.is_file() => found,
            Ok(_) => return Ok(false),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if !self.gone {
                    self.gone = true;
                    self.copying = None;
                    self.size = None;
                    self.tell(Vec::new());
                }
                return Ok(false);
            }
            Err(error) => return Err(error),
        };
        let size = (found.len(), found.modified().ok());
        if !self.gone && self.size == Some(size) {
            return Ok(false);
        }
        let mut file = File::open(&self.path)?;
        if self.gone {
            self.gone = false;
            self.start_over(Restart::Replaced);
        } else if let Some(why) = self.changed_under(&mut file, found.len())? {
            self.start_over(why);
        }
        self.moved = Instant::now();
        let more = self.read_new(&mut file, found.len())?;
        self.remember(&mut file)?;
        self.size = (!more).then_some(size);
        Ok(more)
    }

    fn next(&mut self) -> Duration {
        match self.look() {
            Ok(true) if self.partial.ended => COPYING,
            Ok(true) => Duration::ZERO,
            Ok(false) if self.moved.elapsed() < COOLS => BUSY,
            _ => IDLE,
        }
    }
}

impl Scan {
    pub(super) fn tail(&self, owner: &str, request: Tail, out: Out<Grown>) -> Flow {
        let (scan, owner) = (self.clone(), owner.to_owned());
        Box::pin(async move {
            let id = scan.number();
            let held = Held::default();
            {
                let mut tails = scan.tails();
                let count = tails.values().filter(|(by, _)| *by == owner).count();
                if count >= MAX_TAILS {
                    return Err(
                        Error::busy(format!("a plugin can follow {MAX_TAILS} files")).into(),
                    );
                }
                tails.insert(id, (owner.clone(), Arc::clone(&held)));
            }
            let _ended = {
                let scan = scan.clone();
                Subscription::new(move || {
                    let held = scan.tails().remove(&id);
                    if let Some((_, held)) = held {
                        drop(held.lock().unwrap_or_else(PoisonError::into_inner).take());
                    }
                })
            };
            let (give, take) = oneshot::channel();
            let opening = scan.clone();
            thread::Builder::new()
                .name("fuyu-tail".into())
                .spawn(move || give.send(Follower::open(&opening, &owner, &request, out)))
                .map_err(|error| Error::failed(error.to_string()))?;
            let mut follower = take
                .await
                .unwrap_or_else(|| Err(Error::failed("the file was not opened")))?;
            {
                let mut slot = held.lock().unwrap_or_else(PoisonError::into_inner);
                if scan.tails().contains_key(&id) {
                    let task = move || Some(follower.next());
                    *slot = Some(scan.inner.poller.add(Duration::ZERO, task));
                }
            }
            std::future::pending::<()>().await;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_system_base::{flow::Heard, place::Places, test_dir::TestDir, trace::silent};

    #[test]
    fn a_huge_unfinished_line_advances_by_slices_and_is_delivered_once() {
        let dir = TestDir::new("tail-slices");
        let root = dir.path().to_owned();
        let places = Places::new(Arc::new(move |_| root.clone()), silent());
        let blobs = Blobs::new(dir.join("spill"), places.clone());
        let scan = Scan::new(places, blobs.clone());
        let path = dir.join("log");
        fs::write(&path, b"").unwrap();
        let heard = Heard::default();
        let request = Tail::new().with_path("log".into()).with_back(0);
        let mut follower = Follower::open(&scan, "a", &request, heard.out()).unwrap();
        let length = PER_LOOK + 17;
        fs::write(&path, vec![b'x'; length as usize]).unwrap();
        assert!(follower.look().unwrap());
        assert!((1..=PER_LOOK).contains(&follower.cursor()));
        let end = Instant::now() + Duration::from_secs(10);
        while follower.look().unwrap() {
            assert!(Instant::now() < end);
        }
        assert_eq!(follower.cursor(), length);
        assert!(heard.take().is_empty());
        use std::io::Write;
        File::options()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(b"\r\n")
            .unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        while follower.look().unwrap() {
            assert!(Instant::now() < until);
            thread::yield_now();
        }
        let events = heard.take();
        assert_eq!(events.len(), 1);
        let event: Grown = serde_json::from_value(events.into_iter().next().unwrap()).unwrap();
        assert_eq!(event.offset, length + 2);
        assert_eq!(event.lines.len(), 1);
        let line = &event.lines[0];
        assert_eq!(line.bytes, length);
        assert_eq!(blobs.size("a", line.blob.unwrap()).unwrap(), length);
    }
}
