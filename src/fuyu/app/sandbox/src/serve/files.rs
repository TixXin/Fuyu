use std::{
    fs::{File, FileTimes, Metadata, OpenOptions},
    hash::{DefaultHasher, Hash, Hasher},
    io::{Error as IoError, ErrorKind, Result as IoResult, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use wasmi::{Caller, Error, Linker, errors::LinkerError};

use super::{
    machine::State,
    os,
    places::{ACCES, inside, may_change, resolve},
    wasi::{BADF, Handle, INVAL, MODULE, OK, View, Wasi, with},
};

pub const EIO: u32 = 29;
const NOTDIR: u32 = 54;
const LOOP: u32 = 32;
const CREATE: u32 = 1;
const DIRECTORY: u32 = 2;
const EXCLUSIVE: u32 = 4;
const TRUNCATE: u32 = 8;
const RIGHT_READ: u64 = 1 << 1;
const RIGHT_WRITE: u64 = 1 << 6;

pub fn errno(error: &IoError) -> u32 {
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

fn place(wasi: &Wasi, dir: u32, path: &str) -> Result<PathBuf, u32> {
    match wasi.handles.get(&dir) {
        Some(Handle::Root) => resolve(&wasi.data, path),
        Some(Handle::Dir { path: base, .. }) => inside(base, path),
        Some(_) => Err(NOTDIR),
        None => Err(BADF),
    }
}

fn change(wasi: &Wasi, dir: u32, path: &str) -> Result<PathBuf, u32> {
    let place = place(wasi, dir, path)?;
    let allowed = wasi.during("look at", place.display().to_string(), || {
        may_change(&wasi.data, &place)
    });
    if allowed {
        wasi.opens(&place);
        Ok(place)
    } else {
        Err(ACCES)
    }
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
    view.slice(out, 64)?.fill(0);
    view.put64(out + 8, mark(name))?;
    view.slice(out + 16, 1)?[0] = meta.map_or(2, kind);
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

fn list(place: &Path) -> IoResult<Handle> {
    let mut entries = vec![(3, ".".to_owned()), (3, "..".to_owned())];
    for entry in std::fs::read_dir(place)? {
        let entry = entry?;
        let type_of = entry.file_type()?;
        let code = if type_of.is_dir() {
            3
        } else if type_of.is_symlink() {
            7
        } else {
            4
        };
        entries.push((code, entry.file_name().to_string_lossy().into_owned()));
    }
    Ok(Handle::Dir {
        path: place.to_path_buf(),
        entries,
    })
}

fn open(view: &mut View<'_>, ask: &Opening) -> Option<u32> {
    let sweeping = !ask.follow && ask.flags & DIRECTORY != 0;
    let found = if sweeping {
        change(view.wasi, ask.dir, &ask.path)
    } else {
        place(view.wasi, ask.dir, &ask.path)
    };
    let place = match found {
        Ok(place) => place,
        Err(code) => return Some(code),
    };
    if !ask.follow
        && view
            .wasi
            .during("path_open", place.display().to_string(), || {
                std::fs::symlink_metadata(&place).is_ok_and(|meta| meta.is_symlink())
            })
    {
        return Some(LOOP);
    }
    let result = view
        .wasi
        .during("path_open", place.display().to_string(), || {
            if ask.flags & DIRECTORY != 0 {
                return list(&place);
            }
            let (create, exclusive, truncate) = (
                ask.flags & CREATE != 0,
                ask.flags & EXCLUSIVE != 0,
                ask.flags & TRUNCATE != 0,
            );
            let write = ask.rights & RIGHT_WRITE != 0 || create || truncate;
            let opened = OpenOptions::new()
                .read(ask.rights & RIGHT_READ != 0 || !write)
                .write(write)
                .create(create && !exclusive)
                .create_new(create && exclusive)
                .truncate(truncate)
                .open(&place);
            match opened {
                Ok(file) => Ok(Handle::File {
                    file,
                    append: ask.fd_flags & 1 == 1,
                }),
                Err(error) if error.kind() == ErrorKind::PermissionDenied && place.is_dir() => {
                    list(&place)
                }
                Err(error) => Err(error),
            }
        });
    match result {
        Ok(handle) => {
            view.wasi.opens(&place);
            let fd = view.wasi.open(handle);
            view.put32(ask.out, fd)?;
            Some(OK)
        }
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
    view.slice(at, length)?;
    let Some(Handle::Dir { entries, .. }) = view.wasi.handles.get(&fd) else {
        return Some(BADF);
    };
    let mut out = Vec::new();
    for (index, (code, name)) in entries
        .iter()
        .enumerate()
        .skip(usize::try_from(cookie).unwrap_or(usize::MAX))
    {
        if out.len() >= length as usize {
            break;
        }
        out.extend_from_slice(&(index as u64 + 1).to_le_bytes());
        out.extend_from_slice(&mark(name).to_le_bytes());
        out.extend_from_slice(&(name.len() as u32).to_le_bytes());
        out.extend_from_slice(&[*code, 0, 0, 0]);
        out.extend_from_slice(name.as_bytes());
    }
    out.truncate(length as usize);
    view.slice(at, out.len() as u32)?.copy_from_slice(&out);
    view.put32(used, out.len() as u32)?;
    Some(OK)
}

fn on_path(
    caller: &mut Caller<'_, State>,
    call: &'static str,
    dir: u32,
    at: u32,
    length: u32,
    work: impl FnOnce(&Path) -> IoResult<()>,
) -> Result<u32, Error> {
    with(caller, |view| {
        let path = view.text(at, length)?;
        let place = match change(view.wasi, dir, &path) {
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
                let place = match place(view.wasi, dir, &path) {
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
                "path_create_directory",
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
                "path_remove_directory",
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
            on_path(&mut caller, "path_unlink_file", dir, at, length, os::unlink)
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
            let target = std::cell::RefCell::new(None);
            let code = with(&mut caller, |view| {
                let path = view.text(to, to_length)?;
                match change(view.wasi, to_dir, &path) {
                    Ok(place) => {
                        target.replace(Some(place));
                        Some(OK)
                    }
                    Err(code) => Some(code),
                }
            })?;
            let Some(target) = target.into_inner() else {
                return Ok(code);
            };
            on_path(&mut caller, "path_rename", dir, at, length, |place| {
                std::fs::rename(place, target)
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
                        Handle::Dir { path, .. } => std::fs::metadata(path).map(Some),
                        Handle::Root => std::fs::metadata(&view.wasi.data).map(Some),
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
            on_file(&mut caller, "fd_sync", fd, |file| file.sync_all())
        },
    )?;
    linker.func_wrap(
        MODULE,
        "fd_datasync",
        |mut caller: Caller<'_, State>, fd: u32| {
            on_file(&mut caller, "fd_datasync", fd, |file| file.sync_data())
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
