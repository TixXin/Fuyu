use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, BufRead, BufReader, Seek, SeekFrom},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use app_system_base::{Error, Result, place, trace::Touch};
use fuyu_system_data::scan::{
    Found, Line, MAX_FILES, MAX_LINE, StreamLines, StreamLinesPage, Unread,
};

use super::{
    Scan,
    lines::{MATCHED, PAGE_BYTES, PAGE_FOUND, fits},
    reader::{Piece, keep, keep_unpacked, skip},
    unpack::{Unpacked, is_zstd},
};

const BUDGET: Duration = Duration::from_secs(240);

struct Job<'a> {
    owner: &'a str,
    request: &'a StreamLines,
    cancel: &'a AtomicBool,
    began: Instant,
}

impl Job<'_> {
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn late(&self) -> bool {
        self.began.elapsed() > BUDGET
    }

    fn stopped(&self) -> bool {
        self.cancelled() || self.late()
    }
}

struct Source<'a> {
    file: u32,
    path: &'a Path,
    packed: bool,
}

impl Source<'_> {
    fn failed(&self, error: io::Error) -> Error {
        if error.kind() == io::ErrorKind::InvalidData {
            Error::damaged(format!("{}: {error}", self.path.display()))
        } else {
            place::failed(self.path, &error)
        }
    }
}

struct Mark {
    offset: u64,
    restarted: bool,
    more: bool,
}

enum StreamStop {
    Unread(Error),
    Send(Error),
}

struct Pages<F> {
    page: StreamLinesPage,
    bytes: usize,
    send: F,
}

impl<F: FnMut(StreamLinesPage) -> Result<()>> Pages<F> {
    fn found(&mut self, found: Found) -> Result<()> {
        self.bytes += found.line.text.len();
        self.page.found.push(found);
        if self.page.found.len() >= PAGE_FOUND || self.bytes >= PAGE_BYTES {
            self.bytes = 0;
            (self.send)(std::mem::take(&mut self.page))?;
        }
        Ok(())
    }
}

impl Scan {
    pub(super) fn stream(
        &self,
        owner: &str,
        request: &StreamLines,
        cancel: &AtomicBool,
        send: impl FnMut(StreamLinesPage) -> Result<()>,
    ) -> Result<()> {
        if request.files.len() > MAX_FILES {
            return Err(Error::invalid(format!(
                "one search takes at most {MAX_FILES} files"
            )));
        }
        let job = Job {
            owner,
            request,
            cancel,
            began: Instant::now(),
        };
        let mut pages = Pages {
            page: StreamLinesPage::default(),
            bytes: 0,
            send,
        };
        let mut offsets = BTreeMap::new();
        let mut restarted = Vec::new();
        let (mut moved, mut more) = (false, false);
        for (file, written) in (0u32..).zip(&request.files) {
            let asked = request.offsets.get(written).copied().unwrap_or(0);
            let mut mark = Mark {
                offset: asked,
                restarted: false,
                more: job.late(),
            };
            if !mark.more {
                match self.stream_in(&job, file, written, &mut mark, &mut pages) {
                    Ok(()) => {}
                    Err(StreamStop::Unread(error)) => {
                        pages.page.unread.push(Unread::new(
                            file,
                            error.code.as_str().to_owned(),
                            error.message,
                        ));
                    }
                    Err(StreamStop::Send(error)) => return Err(error),
                }
            }
            if job.cancelled() {
                return Ok(());
            }
            moved |= mark.restarted || mark.offset != asked;
            more |= mark.more;
            if mark.restarted {
                restarted.push(file);
            }
            offsets.insert(written.clone(), mark.offset);
        }
        if more && !moved {
            return Err(Error::timeout("the search takes too long"));
        }
        pages.page.offsets = offsets;
        pages.page.restarted = restarted;
        pages.page.more = more;
        (pages.send)(pages.page)
    }

    fn stream_in<F: FnMut(StreamLinesPage) -> Result<()>>(
        &self,
        job: &Job<'_>,
        file: u32,
        written: &str,
        mark: &mut Mark,
        pages: &mut Pages<F>,
    ) -> std::result::Result<(), StreamStop> {
        let places = &self.inner.places;
        let path = places
            .follow(job.owner, written, Touch::Read)
            .map_err(StreamStop::Unread)?
            .path;
        let failed = |error: io::Error| StreamStop::Unread(place::failed(&path, &error));
        let found = fs::metadata(&path).map_err(failed)?;
        if !found.is_file() {
            return Err(StreamStop::Unread(Error::invalid(format!(
                "{} is not a file",
                path.display()
            ))));
        }
        let mut opened = File::open(&path).map_err(failed)?;
        let packed = job.request.zstd && is_zstd(&mut opened, &path).map_err(failed)?;
        let source = Source {
            file,
            path: &path,
            packed,
        };
        if packed {
            let mut reader = Unpacked::reader(opened);
            match skip(&mut reader, mark.offset, || job.stopped()) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => {
                    mark.offset = 0;
                    mark.restarted = true;
                    reader = Unpacked::reader(File::open(&path).map_err(failed)?);
                }
                Err(error) if error.kind() == io::ErrorKind::TimedOut => {
                    mark.more = true;
                    return Ok(());
                }
                Err(error) => return Err(StreamStop::Unread(source.failed(error))),
            }
            return self.take(job, &source, reader, mark, pages);
        }
        if found.len() < mark.offset {
            mark.offset = 0;
            mark.restarted = true;
        }
        opened.seek(SeekFrom::Start(mark.offset)).map_err(failed)?;
        self.take(job, &source, BufReader::new(opened), mark, pages)
    }

    fn take<F: FnMut(StreamLinesPage) -> Result<()>>(
        &self,
        job: &Job<'_>,
        source: &Source<'_>,
        mut reader: impl BufRead,
        mark: &mut Mark,
        pages: &mut Pages<F>,
    ) -> std::result::Result<(), StreamStop> {
        let limit = job.request.per_file;
        let (mut number, mut given) = (0, 0);
        while limit == 0 || given < limit {
            let mut piece = Piece::default();
            while !piece.ended {
                if job.stopped() {
                    mark.more = true;
                    return Ok(());
                }
                if !piece
                    .advance(&mut reader, MATCHED)
                    .map_err(|error| StreamStop::Unread(source.failed(error)))?
                {
                    break;
                }
            }
            if piece.taken() == 0 || !(piece.ended || job.request.unfinished) {
                break;
            }
            number += 1;
            if let Some(rule) = fits(&job.request.rules, piece.body(mark.offset)) {
                let line = self.whole(job, source, &piece, mark.offset);
                if job.stopped() {
                    if let Some(blob) = line.blob {
                        self.inner.blobs.remove(job.owner, blob);
                    }
                    mark.more = true;
                    return Ok(());
                }
                pages
                    .found(Found::new(source.file, rule, number, mark.offset, line))
                    .map_err(StreamStop::Send)?;
                given += 1;
            }
            mark.offset += piece.taken();
        }
        Ok(())
    }

    fn whole(&self, job: &Job<'_>, source: &Source<'_>, piece: &Piece, offset: u64) -> Line {
        let mut line = piece.line(offset);
        if line.bytes <= MAX_LINE as u64 {
            return line;
        }
        let blobs = &self.inner.blobs;
        let start = piece.start(offset);
        let body = piece.body(offset);
        let stop = || job.stopped();
        line.blob = if !source.packed {
            keep(blobs, job.owner, source.path, start, line.bytes, stop)
        } else if body.len() as u64 == line.bytes {
            blobs.put(job.owner, body.to_vec()).ok()
        } else {
            keep_unpacked(blobs, job.owner, source.path, start, line.bytes, stop)
        };
        line
    }
}
