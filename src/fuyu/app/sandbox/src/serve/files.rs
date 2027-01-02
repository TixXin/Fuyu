use std::{
    collections::VecDeque,
    fs::{File, FileTimes, Metadata, OpenOptions},
    hash::{DefaultHasher, Hash, Hasher},
    io::{Error as IoError, ErrorKind, Result as IoResult, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use wasmi::{Caller, Error, Linker, errors::LinkerError};

#[cfg(windows)]
use super::places::resolve;
#[cfg(not(windows))]
use super::places::resolve_own;
use super::{
    fence::{Fence, Wish},
    machine::State,
    os,
    places::{ACCES, below},
    wasi::{BADF, Handle, INVAL, Keep, MODULE, OK, View, Wasi, during, with},
};

pub const EIO: u32 = 29;
const NOTDIR: u32 = 54;
const LOOP: u32 = 32;
const MFILE: u32 = 33;
const CREATE: u32 = 1;
const DIRECTORY: u32 = 2;
const EXCLUSIVE: u32 = 4;
const TRUNCATE: u32 = 8;
const RIGHT_READ: u64 = 1 << 1;
const RIGHT_WRITE: u64 = 1 << 6;

pub fn errno(error: &IoError) -> u32 {
    if cfg!(windows) && error.raw_os_error() == Some(131) {
        return INVAL;
    }
    match error.kind() {
        ErrorKind::NotFound => 44,
        ErrorKind::PermissionDenied => ACCES,
        ErrorKind::AlreadyExists => 20,
        ErrorKind::InvalidInput | ErrorKind::InvalidFilename => INVAL,
        ErrorKind::NotADirectory => NOTDIR,
        ErrorKind::IsADirectory => 31,
        ErrorKind::DirectoryNotEmpty => 55,
        ErrorKind::TimedOut => 73,
        ErrorKind::HostUnreachable => 23,
        ErrorKind::NetworkUnreachable => 40,
        ErrorKind::StorageFull => 51,
        ErrorKind::ReadOnlyFilesystem => 69,
        ErrorKind::CrossesDevices => 75,
        _ => EIO,
    }
}

pub fn at_offset<T>(
    file: &mut File,
    at: u64,
    work: impl FnOnce(&mut File) -> IoResult<T>,
) -> IoResult<T> {
    let before = file.stream_position()?;
    file.seek(SeekFrom::Start(at))?;
    let done = work(file);
    file.seek(SeekFrom::Start(before))?;
    done
}

fn place(wasi: &mut Wasi, dir: u32, path: &str, wish: Wish) -> Result<PathBuf, u32> {
    let place = match wasi.handles.get(&dir) {
        Some(Handle::Root) => {
            #[cfg(windows)]
            {
                resolve(wasi.fence.data(), path)?
            }
            #[cfg(not(windows))]
            {
                resolve_own(wasi.fence.data(), wasi.fence.given(), path)?
            }
        }
        Some(Handle::Dir(folder)) => {
            below(&folder.path, path, wasi.fence.is_own(&folder.path))?
        },
        Some(_) => return Err(NOTDIR),
        None => return Err(BADF),
    };
    wasi.pass(&place, wish)
}

fn change(wasi: &mut Wasi, did: &str, dir: u32, path: &str) -> Result<PathBuf, u32> {
    let place = place(wasi, dir, path, Wish::Change)?;
    wasi.touches(did, &place);
    Ok(place)
}

fn nanos(time: IoResult<SystemTime>) -> u64 {
    time.ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .and_then(|time| u64::try_from(time.as_nanos()).ok())
        .unwrap_or(0)
}

fn kind(meta: &Metadata) -> u8 {
    if meta.is_dir() {
        3
    } else if meta.is_symlink() {
        7
    } else {
        4
    }
}

fn mark(name: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    name.hash(&mut hasher);
    hasher.finish() | 1
}

fn put_stat(view: &mut View<'_>, out: u32, name: &str, meta: Option<&Metadata>) -> Option<u32> {
    view.slice(out, 64, Keep::All)?.fill(0);
    view.put64(out + 8, mark(name))?;
    view.slice(out + 16, 1, Keep::All)?[0] = meta.map_or(2, kind);
    view.put64(out + 24, 1)?;
    if let Some(meta) = meta {
        view.put64(out + 32, meta.len())?;
        view.put64(out + 40, nanos(meta.accessed()))?;
        view.put64(out + 48, nanos(meta.modified()))?;
        view.put64(out + 56, nanos(meta.created()))?;
    }
    Some(OK)
}

struct Opening {
    dir: u32,
    path: String,
    follow: bool,
    flags: u32,
    rights: u64,
    fd_flags: u32,
    out: u32,
}

pub struct Folder {
    path: PathBuf,
    left: Option<std::fs::ReadDir>,
    next: u64,
    back: VecDeque<(u64, u8, String)>,
}

fn code(type_of: std::fs::FileType) -> u8 {
    if type_of.is_dir() {
        3
    } else if type_of.is_symlink() {
        7
    } else {
        4
    }
}

impl Folder {
    fn at(place: &Path) -> IoResult<Handle> {
        let mut folder = Self {
            path: place.to_owned(),
            left: None,
            next: 0,
            back: VecDeque::new(),
        };
        folder.rewind()?;
        Ok(Handle::Dir(Box::new(folder)))
    }

    fn rewind(&mut self) -> IoResult<()> {
        self.left = Some(std::fs::read_dir(&self.path)?);
        self.back = VecDeque::from([(0, 3, ".".to_owned()), (1, 3, "..".to_owned())]);
        self.next = 2;
        Ok(())
    }

    fn one(&mut self) -> IoResult<Option<(u64, u8, String)>> {
        if let Some(entry) = self.back.pop_front() {
            return Ok(Some(entry));
        }
        let Some(entry) = self.left.as_mut().and_then(Iterator::next) else {
            self.left = None;
            return Ok(None);
        };
        let entry = entry?;
        let at = self.next;
        self.next += 1;
        let name = entry.file_name().to_string_lossy().into_owned();
        Ok(Some((at, code(entry.file_type()?), name)))
    }

    fn fill(&mut self, cookie: u64, room: &mut [u8]) -> IoResult<usize> {
        if cookie < self.back.front().map_or(self.next, |(at, ..)| *at) {
            self.rewind()?;
        }
        let mut used = 0;
        while used < room.len() {
            let Some((at, code, name)) = self.one()? else {
                break;
            };
            if at < cookie {
                continue;
            }
            let mut bytes = Vec::with_capacity(24 + name.len());
            bytes.extend_from_slice(&(at + 1).to_le_bytes());
            bytes.extend_from_slice(&mark(&name).to_le_bytes());
            bytes.extend_from_slice(&(name.len() as u32).to_le_bytes());
            bytes.extend_from_slice(&[code, 0, 0, 0]);
            bytes.extend_from_slice(name.as_bytes());
            let part = bytes.len().min(room.len() - used);
            room[used..used + part].copy_from_slice(&bytes[..part]);
            used += part;
            if part < bytes.len() {
                self.back.push_front((at, code, name));
            }
        }
        Ok(used)
    }
}

impl Opening {
    fn writes(&self) -> bool {
        self.rights & RIGHT_WRITE != 0 || self.flags & (CREATE | TRUNCATE) != 0
    }
}

fn file_or_folder(file: File, place: &Path, truncate: bool, append: bool) -> IoResult<Handle> {
    if file.metadata().is_ok_and(|meta| meta.is_dir()) {
        drop(file);
        return Folder::at(place);
    }
    if truncate {
        file.set_len(0)?;
    }
    Ok(Handle::File { file, append })
}

fn open_file(ask: &Opening, place: &Path, fence: &Fence) -> IoResult<Handle> {
    let (create, exclusive, truncate) = (
        ask.flags & CREATE != 0,
        ask.flags & EXCLUSIVE != 0,
        ask.flags & TRUNCATE != 0,
    );
    let write = ask.writes();
    let mut options = OpenOptions::new();
    options
        .read(ask.rights & RIGHT_READ != 0 || !write)
        .write(write)
        .create_new(create && exclusive);
    if create && !exclusive {
        options.create(true).truncate(false);
    }
    let file = options.open(place)?;
    if fence.is_own(place) && !fence.is_own(&os::place_of(&file)?) {
        return Err(ErrorKind::PermissionDenied.into());
    }
    file_or_folder(file, place, truncate, ask.fd_flags & 1 == 1)
}

fn open_either(ask: &Opening, place: &Path, fence: &Fence) -> IoResult<Handle> {
    match open_file(ask, place, fence) {
        Err(error) if error.kind() == ErrorKind::PermissionDenied && place.is_dir() => {
            if ask.writes() {
                return Err(ErrorKind::IsADirectory.into());
            }
            Folder::at(place)
        }
        opened => opened,
    }
}

fn open(view: &mut View<'_>, ask: &Opening) -> Option<u32> {
    let wish = match (ask.follow, ask.flags & DIRECTORY != 0) {
        (true, _) => Wish::Follow,
        (false, true) => Wish::Change,
        (false, false) => Wish::Look,
    };
    let place = match place(view.wasi, ask.dir, &ask.path, wish) {
        Ok(place) => place,
        Err(code) => return Some(code),
    };
    if view.wasi.full() {
        return Some(MFILE);
    }
    let result = view
        .wasi
        .during("path_open", place.display().to_string(), || {
            let link = std::fs::symlink_metadata(&place).is_ok_and(|meta| meta.is_symlink());
            if !ask.follow && link {
                return Ok(None);
            }
            if ask.flags & DIRECTORY != 0 {
                return Folder::at(&place).map(Some);
            }
            open_either(ask, &place, &view.wasi.fence).map(Some)
        });
    match result {
        Ok(Some(handle)) => {
            view.wasi
                .touches(if ask.writes() { "write" } else { "read" }, &place);
            let fd = view.wasi.open(handle);
            view.put32(ask.out, fd)?;
            Some(OK)
        }
        Ok(None) => Some(LOOP),
        Err(error) => Some(errno(&error)),
    }
}

fn read_dir(
    view: &mut View<'_>,
    fd: u32,
    at: u32,
    length: u32,
    cookie: u64,
    used: u32,
) -> Option<u32> {
    view.part(at, length)?;
    view.part(used, 4)?;
    let mut room = vec![0; length as usize];
    let waiting = Arc::clone(&view.wasi.waiting);
    let Some(Handle::Dir(folder)) = view.wasi.handles.get_mut(&fd) else {
        return Some(BADF);
    };
    let filled = during(&waiting, "fd_readdir", String::new(), || {
        folder.fill(cookie, &mut room)
    });
    let size = match filled {
        Ok(size) => size,
        Err(error) => return Some(errno(&error)),
    };
    view.slice(at, size as u32, Keep::Entries)?
        .copy_from_slice(&room[..size]);
    view.put32(used, size as u32)?;
    Some(OK)
}

fn on_path(
    caller: &mut Caller<'_, State>,
    (call, did): (&'static str, &'static str),
    dir: u32,
    at: u32,
    length: u32,
    work: impl FnOnce(&Path) -> IoResult<()>,
) -> Result<u32, Error> {
    with(caller, |view| {
        let path = view.text(at, length)?;
        let place = match change(view.wasi, did, dir, &path) {
            Ok(place) => place,
            Err(code) => return Some(code),
        };
        Some(
            view.wasi
                .during(call, place.display().to_string(), || work(&place))
                .map_or_else(|error| errno(&error), |()| OK),
        )
    })
}

fn times(accessed: u64, modified: u64, flags: u32) -> FileTimes {
    let at = |nanos: u64| UNIX_EPOCH + Duration::from_nanos(nanos);
    let mut times = FileTimes::new();
    if flags & 3 != 0 {
        times = times.set_accessed(if flags & 2 != 0 {
            SystemTime::now()
        } else {
            at(accessed)
        });
    }
    if flags & 12 != 0 {
        times = times.set_modified(if flags & 8 != 0 {
            SystemTime::now()
        } else {
            at(modified)
        });
    }
    times
}

fn link_paths(linker: &mut Linker<State>) -> Result<(), LinkerError> {
    linker.func_wrap(
        MODULE,
        "path_open",
        |mut caller: Caller<'_, State>,
         dir: u32,
         follow: u32,
         at: u32,
         length: u32,
         flags: u32,
         rights: u64,
         _inherit: u64,
         fd_flags: u32,
         out: u32| {
            with(&mut caller, |view| {
                let path = view.text(at, length)?;
                open(
                    view,
                    &Opening {
                        dir,
                        path,
                        follow: follow & 1 == 1,
                        flags,
                        rights,
                        fd_flags,
                        out,
                    },
                )
            })
        },
    )?;
    linker.func_wrap(
        MODULE,
        "path_filestat_get",
        |mut caller: Caller<'_, State>, dir: u32, follow: u32, at: u32, length: u32, out: u32| {
            with(&mut caller, |view| {
                let path = view.text(at, length)?;
                let wish = if follow & 1 == 1 {
                    Wish::Follow
                } else {
                    Wish::Look
                };
                let place = match place(view.wasi, dir, &path, wish) {
                    Ok(place) => place,
                    Err(code) => return Some(code),
                };
                let meta =
                    view.wasi
                        .during("path_filestat_get", place.display().to_string(), || {
                            if follow & 1 == 1 {
                                std::fs::metadata(&place)
                            } else {
                                std::fs::symlink_metadata(&place)
                            }
                        });
                match meta {
                    Ok(meta) => put_stat(view, out, &place.to_string_lossy(), Some(&meta)),
                    Err(error) => Some(errno(&error)),
                }
            })
        },
    )?;
    linker.func_wrap(
        MODULE,
        "path_create_directory",
        |mut caller: Caller<'_, State>, dir: u32, at: u32, length: u32| {
            on_path(
                &mut caller,
                ("path_create_directory", "write"),
                dir,
                at,
                length,
                |place| std::fs::create_dir(place),
            )
        },
    )?;
    linker.func_wrap(
        MODULE,
        "path_remove_directory",
        |mut caller: Caller<'_, State>, dir: u32, at: u32, length: u32| {
            on_path(
                &mut caller,
                ("path_remove_directory", "delete"),
                dir,
                at,
                length,
                |place| std::fs::remove_dir(place),
            )
        },
    )?;
    linker.func_wrap(
        MODULE,
        "path_unlink_file",
        |mut caller: Caller<'_, State>, dir: u32, at: u32, length: u32| {
            on_path(
                &mut caller,
                ("path_unlink_file", "delete"),
                dir,
                at,
                length,
                os::unlink,
            )
        },
    )?;
    linker.func_wrap(
        MODULE,
        "path_rename",
        |mut caller: Caller<'_, State>,
         dir: u32,
         at: u32,
         length: u32,
         to_dir: u32,
         to: u32,
         to_length: u32| {
            with(&mut caller, |view| {
                let from_path = view.text(at, length)?;
                let to_path = view.text(to, to_length)?;
                let from = match place(view.wasi, dir, &from_path, Wish::Change) {
                    Ok(place) => place,
                    Err(code) => return Some(code),
                };
                let target = match place(view.wasi, to_dir, &to_path, Wish::Change) {
                    Ok(place) => place,
                    Err(code) => return Some(code),
                };
                view.wasi.touches("delete", &from);
                view.wasi.touches("write", &target);
                Some(
                    view.wasi
                        .during("path_rename", from.display().to_string(), || {
                            std::fs::rename(&from, &target)
                        })
                        .map_or_else(|error| errno(&error), |()| OK),
                )
            })
        },
    )?;
    Ok(())
}

fn link_handles(linker: &mut Linker<State>) -> Result<(), LinkerError> {
    linker.func_wrap(
        MODULE,
        "fd_filestat_get",
        |mut caller: Caller<'_, State>, fd: u32, out: u32| {
            with(&mut caller, |view| {
                let Some(handle) = view.wasi.handles.get(&fd) else {
                    return Some(BADF);
                };
                let meta = view
                    .wasi
                    .during("fd_filestat_get", String::new(), || match handle {
                        Handle::File { file, .. } => file.metadata().map(Some),
                        Handle::Dir(folder) => std::fs::metadata(&folder.path).map(Some),
                        Handle::Root => std::fs::metadata(view.wasi.fence.data()).map(Some),
                        Handle::Input | Handle::Output(_) => Ok(None),
                    });
                match meta {
                    Ok(meta) => put_stat(view, out, &fd.to_string(), meta.as_ref()),
                    Err(error) => Some(errno(&error)),
                }
            })
        },
    )?;
    linker.func_wrap(
        MODULE,
        "fd_filestat_set_size",
        |mut caller: Caller<'_, State>, fd: u32, size: u64| {
            on_file(&mut caller, "fd_filestat_set_size", fd, |file| {
                file.set_len(size)
            })
        },
    )?;
    linker.func_wrap(
        MODULE,
        "fd_filestat_set_times",
        |mut caller: Caller<'_, State>, fd: u32, accessed: u64, modified: u64, flags: u32| {
            on_file(&mut caller, "fd_filestat_set_times", fd, |file| {
                file.set_times(times(accessed, modified, flags))
            })
        },
    )?;
    linker.func_wrap(
        MODULE,
        "fd_sync",
        |mut caller: Caller<'_, State>, fd: u32| {
            on_file(&mut caller, "fd_sync", fd, app_kernel::reach_disk)
        },
    )?;
    linker.func_wrap(
        MODULE,
        "fd_datasync",
        |mut caller: Caller<'_, State>, fd: u32| {
            on_file(&mut caller, "fd_datasync", fd, app_kernel::reach_disk)
        },
    )?;
    linker.func_wrap(
        MODULE,
        "fd_readdir",
        |mut caller: Caller<'_, State>, fd: u32, at: u32, length: u32, cookie: u64, used: u32| {
            with(&mut caller, |view| {
                read_dir(view, fd, at, length, cookie, used)
            })
        },
    )?;
    Ok(())
}

fn on_file(
    caller: &mut Caller<'_, State>,
    call: &'static str,
    fd: u32,
    work: impl FnOnce(&File) -> IoResult<()>,
) -> Result<u32, Error> {
    with(caller, |view| {
        let Some(Handle::File { file, .. }) = view.wasi.handles.get(&fd) else {
            return Some(BADF);
        };
        Some(
            view.wasi
                .during(call, String::new(), || work(file))
                .map_or_else(|error| errno(&error), |()| OK),
        )
    })
}

pub fn link(linker: &mut Linker<State>) -> Result<(), LinkerError> {
    link_paths(linker)?;
    link_handles(linker)
}

#[cfg(test)]
mod tests;
