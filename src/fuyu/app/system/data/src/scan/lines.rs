use std::{
    borrow::Cow,
    fs::{self, File},
    io::{self, BufReader},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use app_system_base::{Error, Result, place, trace::Touch};
use fuyu_system_data::scan::{
    Found, HEAD_BYTES, Lines, LinesPage, MAX_FILES, MAX_HEAD_BYTES, MAX_PER_FILE, Rule, Unread,
};

use super::{
    Scan,
    reader::{Piece, keep},
};

pub(super) const MATCHED: usize = 1024 * 1024;
pub(super) const PAGE_FOUND: usize = 100;
pub(super) const PAGE_BYTES: usize = 256 * 1024;
const BUDGET: Duration = Duration::from_secs(60);

fn prefix(line: &[u8], within: usize) -> &[u8] {
    let mut end = within.min(line.len());
    let limit = line.len().min(end.saturating_add(3));
    while end < limit && line[end] & 0b1100_0000 == 0b1000_0000 {
        end += 1;
    }
    &line[..end]
}

pub(super) fn fits(rules: &[Rule], line: &[u8]) -> Option<u32> {
    if rules.is_empty() {
        return Some(0);
    }
    let mut whole: Option<Cow<'_, str>> = None;
    let at = rules.iter().position(|rule| {
        let within = rule.within as usize;
        let text = if within > 0 && within < line.len() {
            String::from_utf8_lossy(prefix(line, within))
        } else {
            whole
                .get_or_insert_with(|| String::from_utf8_lossy(line))
                .clone()
        };
        rule.contains
            .iter()
            .all(|part| text.contains(part.as_str()))
    });
    at.map(|at| at as u32)
}

struct Pages<F> {
    page: LinesPage,
    began: Instant,
    budget: Duration,
    bytes: usize,
    send: F,
}

enum Stop {
    Unread(Error),
    Cancelled,
    Fatal(Error),
}

impl<F: FnMut(LinesPage) -> Result<()>> Pages<F> {
    fn found(&mut self, found: Found) -> Result<()> {
        self.bytes += found.line.text.len();
        self.page.found.push(found);
        if self.page.found.len() >= PAGE_FOUND || self.bytes >= PAGE_BYTES {
            self.bytes = 0;
            (self.send)(std::mem::take(&mut self.page))?;
        }
        Ok(())
    }

    fn expired(&self) -> bool {
        self.began.elapsed() > self.budget
    }
}

impl Scan {
    pub(super) fn find(
        &self,
        owner: &str,
        request: &Lines,
        cancel: &AtomicBool,
        send: impl FnMut(LinesPage) -> Result<()>,
    ) -> Result<()> {
        self.find_within(owner, request, cancel, BUDGET, send)
    }

    pub(super) fn find_within(
        &self,
        owner: &str,
        request: &Lines,
        cancel: &AtomicBool,
        budget: Duration,
        send: impl FnMut(LinesPage) -> Result<()>,
    ) -> Result<()> {
        if request.files.len() > MAX_FILES {
            return Err(Error::invalid(format!(
                "one search takes at most {MAX_FILES} files"
            )));
        }
        let began = Instant::now();
        let mut pages = Pages {
            page: LinesPage::default(),
            began,
            budget,
            bytes: 0,
            send,
        };
        for (file, path) in request.files.iter().enumerate() {
            if pages.expired() {
                return Err(Error::timeout("the search takes too long"));
            }
            if cancel.load(Ordering::Relaxed) {
                return Ok(());
            }
            let file = file as u32;
            match self.find_in(owner, file, path, request, cancel, &mut pages) {
                Ok(()) => {}
                Err(Stop::Unread(error)) => {
                    pages.page.unread.push(Unread::new(
                        file,
                        error.code.as_str().to_owned(),
                        error.message,
                    ));
                }
                Err(Stop::Cancelled) => return Ok(()),
                Err(Stop::Fatal(error)) => return Err(error),
            }
        }
        if cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        (pages.send)(pages.page)
    }

    fn find_in<F: FnMut(LinesPage) -> Result<()>>(
        &self,
        owner: &str,
        file: u32,
        written: &str,
        request: &Lines,
        cancel: &AtomicBool,
        pages: &mut Pages<F>,
    ) -> std::result::Result<(), Stop> {
        let places = &self.inner.places;
        let path = places
            .follow(owner, written, Touch::Read)
            .map_err(Stop::Unread)?
            .path;
        let failed = |error: io::Error| Stop::Unread(place::failed(&path, &error));
        if !fs::metadata(&path).map_err(failed)?.is_file() {
            return Err(Stop::Unread(Error::invalid(format!(
                "{} is not a file",
                path.display()
            ))));
        }
        let head = match request.head_bytes {
            0 => HEAD_BYTES,
            asked => asked.min(MAX_HEAD_BYTES),
        };
        let limit = match request.per_file {
            0 => MAX_PER_FILE,
            asked => asked.min(MAX_PER_FILE),
        };
        let opened = File::open(&path).map_err(failed)?;
        let mut reader = BufReader::new(opened);
        let (mut offset, mut number, mut given) = (0, 0, 0);
        while offset < head && given < limit && !cancel.load(Ordering::Relaxed) {
            let mut piece = Piece::default();
            while !piece.ended {
                if cancel.load(Ordering::Relaxed) {
                    return Err(Stop::Cancelled);
                }
                if pages.expired() {
                    return Err(Stop::Fatal(Error::timeout("the search takes too long")));
                }
                if !piece.advance(&mut reader, MATCHED).map_err(failed)? {
                    break;
                }
            }
            if piece.taken() == 0 {
                break;
            }
            number += 1;
            if let Some(rule) = fits(&request.rules, piece.body(offset)) {
                let mut line = piece.line(offset);
                if line.bytes > fuyu_system_data::scan::MAX_LINE as u64 {
                    line.blob = keep(
                        &self.inner.blobs,
                        owner,
                        &path,
                        piece.start(offset),
                        line.bytes,
                        || cancel.load(Ordering::Relaxed) || pages.expired(),
                    );
                }
                if cancel.load(Ordering::Relaxed) {
                    if let Some(blob) = line.blob {
                        self.inner.blobs.remove(owner, blob);
                    }
                    return Err(Stop::Cancelled);
                }
                if pages.expired() {
                    if let Some(blob) = line.blob {
                        self.inner.blobs.remove(owner, blob);
                    }
                    return Err(Stop::Fatal(Error::timeout("the search takes too long")));
                }
                pages
                    .found(Found::new(file, rule, number, offset, line))
                    .map_err(Stop::Fatal)?;
                given += 1;
            }
            offset += piece.taken();
        }
        Ok(())
    }
}
