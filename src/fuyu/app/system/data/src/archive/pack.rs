use std::{
    fs::{self, File, Metadata},
    io::{ErrorKind, Read, Seek, Write},
    path::Path,
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

use app_system_base::{Error, Result, place, replace};
use fuyu_system_data::archive::Progress;
use jiff::{Timestamp, ZonedDateTime, tz::TimeZone};
use tempfile::NamedTempFile;
use zip::{CompressionMethod, DateTime, ZipWriter, result::ZipError, write::SimpleFileOptions};

use super::{
    LeftOut,
    gather::{Item, Plan, too_big},
    go_on,
};

const CHUNK: usize = 64 * 1024;
const TELL_EVERY: Duration = Duration::from_millis(200);

struct Telling<S> {
    send: S,
    now: Progress,
    left_out: LeftOut,
    told: Instant,
}

impl<S: FnMut(Progress) -> Result<()>> Telling<S> {
    fn tell(&mut self) -> Result<()> {
        self.told = Instant::now();
        self.now.left_out.clone_from(&self.left_out.names);
        self.now.of_left_out = self.left_out.count;
        (self.send)(self.now.clone())
    }

    fn sometimes(&mut self) -> Result<()> {
        if self.told.elapsed() < TELL_EVERY {
            return Ok(());
        }
        self.tell()
    }

    fn leave_out(&mut self, item: &Item, written: u64) {
        self.now.bytes -= written;
        self.now.of_files -= 1;
        self.now.of_bytes = self.now.of_bytes.saturating_sub(item.found.len());
        self.left_out.add(item.name.clone());
    }
}

pub(super) fn free(to: &Path) -> Result<()> {
    if fs::symlink_metadata(to).is_ok() {
        return Err(taken(to));
    }
    Ok(())
}

fn taken(to: &Path) -> Error {
    Error::invalid(format!("{} already exists", to.display()))
}

pub(super) fn pack(
    to: &Path,
    plan: Plan,
    limit: u64,
    cancel: &AtomicBool,
    send: impl FnMut(Progress) -> Result<()>,
) -> Result<()> {
    let folder = to
        .parent()
        .ok_or_else(|| Error::invalid(format!("{} is not a file", to.display())))?;
    let unfinished = beside(folder).map_err(|error| place::failed(folder, &error))?;
    let mut telling = Telling {
        send,
        now: Progress {
            of_files: plan.files,
            of_bytes: plan.bytes,
            ..Progress::default()
        },
        left_out: plan.left_out,
        told: Instant::now(),
    };
    telling.tell()?;
    let mut zip = Zip {
        writer: ZipWriter::new(unfinished.as_file()),
        file: unfinished.as_file(),
        to,
    };
    let mut held = 0;
    for item in &plan.items {
        go_on(cancel)?;
        if item.found.is_dir() {
            let named = format!("{}/", item.name);
            let added = zip.writer.add_directory(named, options(&item.found));
            added.map_err(|error| zip.failed(error))?;
            held += 1;
            continue;
        }
        let Ok(input) = File::open(&item.path) else {
            telling.leave_out(item, 0);
            continue;
        };
        if zip.add(input, item, limit, cancel, &mut telling)? {
            held += 1;
            telling.now.files += 1;
        }
        telling.sometimes()?;
    }
    if held == 0 {
        return Err(Error::not_found("none of these can be read"));
    }
    zip.finish()?;
    let synced = unfinished.as_file().sync_all();
    synced.map_err(|error| place::failed(to, &error))?;
    go_on(cancel)?;
    settle(unfinished, to)?;
    telling.now.of_bytes = telling.now.bytes;
    telling.tell()
}

struct Zip<'a> {
    writer: ZipWriter<&'a File>,
    file: &'a File,
    to: &'a Path,
}

impl Zip<'_> {
    fn add<S: FnMut(Progress) -> Result<()>>(
        &mut self,
        mut input: impl Read,
        item: &Item,
        limit: u64,
        cancel: &AtomicBool,
        telling: &mut Telling<S>,
    ) -> Result<bool> {
        let started = self
            .writer
            .start_file(item.name.as_str(), options(&item.found));
        started.map_err(|error| self.failed(error))?;
        let mut chunk = vec![0; CHUNK];
        let mut written = 0;
        loop {
            go_on(cancel)?;
            match input.read(&mut chunk) {
                Ok(0) => return Ok(true),
                Ok(read) => {
                    written += read as u64;
                    telling.now.bytes += read as u64;
                    if telling.now.bytes > limit {
                        return Err(too_big(limit));
                    }
                    let put = self.writer.write_all(&chunk[..read]);
                    put.map_err(|error| place::failed(self.to, &error))?;
                    telling.sometimes()?;
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(_) => {
                    let undone = self.writer.abort_file();
                    undone.map_err(|error| self.failed(error))?;
                    let end = self.file.stream_position();
                    let cut = end.and_then(|end| self.file.set_len(end));
                    cut.map_err(|error| place::failed(self.to, &error))?;
                    telling.leave_out(item, written);
                    return Ok(false);
                }
            }
        }
    }

    fn finish(self) -> Result<()> {
        let to = self.to;
        let finished = self.writer.finish();
        finished.map(drop).map_err(|error| broken(to, error))
    }

    fn failed(&self, error: ZipError) -> Error {
        broken(self.to, error)
    }
}

fn broken(to: &Path, error: ZipError) -> Error {
    match error {
        ZipError::Io(error) => place::failed(to, &error),
        error => Error::failed(format!("{}: {error}", to.display())),
    }
}

fn beside(folder: &Path) -> std::io::Result<NamedTempFile> {
    let mut named = tempfile::Builder::new();
    named.prefix(".fuyu-").suffix(".tmp");
    #[cfg(unix)]
    named.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o666));
    named.tempfile_in(folder)
}

fn settle(unfinished: NamedTempFile, to: &Path) -> Result<()> {
    let mut left = Some(unfinished);
    let settled = replace::retrying(|| {
        let Some(file) = left.take() else {
            return Err(ErrorKind::NotFound.into());
        };
        file.persist_noclobber(to).map(drop).map_err(|refused| {
            left = Some(refused.file);
            refused.error
        })
    });
    settled.map_err(|error| match error.kind() {
        ErrorKind::AlreadyExists => taken(to),
        _ => place::failed(to, &error),
    })
}

fn options(found: &Metadata) -> SimpleFileOptions {
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    #[cfg(unix)]
    let options = {
        use std::os::unix::fs::PermissionsExt;
        options.unix_permissions(found.permissions().mode())
    };
    let changed = found.modified().ok();
    let changed = changed.and_then(|at| Timestamp::try_from(at).ok());
    let changed = changed.and_then(|at| written_at(&at.to_zoned_datetime(TimeZone::system())));
    match changed {
        Some(at) => options.last_modified_time(at),
        None => options,
    }
}

fn written_at(at: &ZonedDateTime) -> Option<DateTime> {
    let part = |value: i8| u8::try_from(value).ok();
    DateTime::from_date_and_time(
        u16::try_from(at.year()).ok()?,
        part(at.month())?,
        part(at.day())?,
        part(at.hour())?,
        part(at.minute())?,
        part(at.second())?,
    )
    .ok()
}
