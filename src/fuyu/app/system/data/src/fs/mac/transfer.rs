use std::{
    ffi::CString,
    fs::{self, File},
    io::{self, Read, Write},
    os::{
        fd::AsRawFd,
        unix::{
            ffi::OsStrExt,
            fs::{MetadataExt, OpenOptionsExt},
        },
    },
    path::Path,
};

use app_system_base::{replace, reply::Call};

const CHUNK: usize = 1024 * 1024;

pub(in crate::fs) fn copy_file(
    from: &Path,
    to: &Path,
    call: &Call,
    step: &mut dyn FnMut(u64),
) -> io::Result<()> {
    let mut source = File::open(from)?;
    let mut target = File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(to)?;
    let mut buffer = vec![0; CHUNK];
    let mut done = 0;
    loop {
        call.check_io()?;
        let read = match source.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        target.write_all(&buffer[..read])?;
        done += read as u64;
        step(done);
    }
    let copied = unsafe {
        libc::fcopyfile(
            source.as_raw_fd(),
            target.as_raw_fd(),
            std::ptr::null_mut(),
            libc::COPYFILE_METADATA,
        )
    };
    if copied != 0 {
        return Err(io::Error::last_os_error());
    }
    replace::reach_disk(&target)
}

pub(in crate::fs) fn unlock(path: &Path) {
    if let Ok(name) = CString::new(path.as_os_str().as_bytes()) {
        unsafe { libc::chflags(name.as_ptr(), 0) };
    }
}

pub(in crate::fs) fn settle(folder: &Path) -> io::Result<()> {
    replace::reach_disk(&File::open(folder)?)
}

pub(in crate::fs) fn same_volume(one: &Path, two: &Path) -> io::Result<bool> {
    Ok(fs::symlink_metadata(one)?.dev() == fs::symlink_metadata(two)?.dev())
}

pub(in crate::fs) fn commit(staged: &Path, to: &Path, call: &Call) -> io::Result<()> {
    match replace::move_to(staged, to, false, call) {
        Err(error) if error.raw_os_error() == Some(libc::ENOTSUP) => claim(staged, to),
        done => done,
    }
}

fn claim(staged: &Path, to: &Path) -> io::Result<()> {
    let folder = fs::symlink_metadata(staged)?.is_dir();
    if folder {
        fs::create_dir(to)?;
    } else {
        File::options().write(true).create_new(true).open(to)?;
    }
    let moved = fs::rename(staged, to);
    if moved.is_err() {
        let _ = if folder {
            fs::remove_dir(to)
        } else {
            fs::remove_file(to)
        };
    }
    moved
}
