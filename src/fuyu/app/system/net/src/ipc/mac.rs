use std::{
    fs,
    io::{self, ErrorKind},
    os::{
        fd::AsRawFd,
        unix::fs::{FileTypeExt, MetadataExt},
    },
    path::{Path, PathBuf},
};

use fuyu_system_base::{Error, Failure};
use fuyu_system_net::ipc::Address;
use tokio::net::UnixStream;

pub(super) type Stream = UnixStream;

pub(super) async fn connect(address: &Address, same_user: bool) -> Result<Stream, Failure> {
    connect_for_uid(address, same_user.then(current_uid)).await
}

pub(super) async fn connect_for_uid(
    address: &Address,
    expected_uid: Option<u32>,
) -> Result<Stream, Failure> {
    let Address::UnixSocket(path) = address else {
        return Err(Error::unsupported("only Unix domain sockets are supported on macOS").into());
    };
    let check_path = PathBuf::from(path);
    tokio::task::spawn_blocking(move || inspect_path(&check_path, expected_uid))
        .await
        .map_err(|_| Error::failed("could not inspect Unix socket"))??;
    let stream = UnixStream::connect(path).await.map_err(map_io_error)?;
    disable_sigpipe(&stream);
    if let Some(uid) = expected_uid
        && peer_uid(stream.as_raw_fd()) != Some(uid)
    {
        return Err(Error::protected("Unix socket belongs to another user").into());
    }
    Ok(stream)
}

fn inspect_path(path: &Path, expected_uid: Option<u32>) -> Result<(), Failure> {
    let link_meta = fs::symlink_metadata(path).map_err(map_io_error)?;
    if let Some(uid) = expected_uid
        && link_meta.uid() != uid
        && !(link_meta.file_type().is_symlink() && link_meta.uid() == 0)
    {
        return Err(Error::protected("Unix socket belongs to another user").into());
    }
    let meta = if link_meta.file_type().is_symlink() {
        fs::metadata(path).map_err(map_io_error)?
    } else {
        link_meta
    };
    if !meta.file_type().is_socket() {
        return Err(Error::invalid("path is not a Unix socket").into());
    }
    if let Some(uid) = expected_uid
        && meta.uid() != uid
    {
        return Err(Error::protected("Unix socket belongs to another user").into());
    }
    Ok(())
}

fn map_io_error(error: io::Error) -> Failure {
    match error.kind() {
        ErrorKind::NotFound => Error::not_found("Unix socket not found").into(),
        ErrorKind::ConnectionRefused => Failure::new("refused", "Unix socket connection refused"),
        ErrorKind::PermissionDenied => Error::protected("Unix socket access denied").into(),
        ErrorKind::TimedOut => Error::timeout("Unix socket connection timed out").into(),
        _ if error.raw_os_error() == Some(libc::ENOTSOCK) => {
            Error::invalid("path is not a Unix socket").into()
        }
        _ => Error::unreachable(format!("cannot open Unix socket: {error}")).into(),
    }
}

fn current_uid() -> u32 {
    unsafe { libc::geteuid() }
}

fn peer_uid(fd: libc::c_int) -> Option<u32> {
    let mut euid: libc::uid_t = 0;
    let mut egid: libc::gid_t = 0;
    let status = unsafe { libc::getpeereid(fd, &mut euid, &mut egid) };
    (status == 0).then_some(euid)
}

fn disable_sigpipe(stream: &UnixStream) {
    let one: libc::c_int = 1;
    let len = size_of::<libc::c_int>() as libc::socklen_t;
    unsafe {
        libc::setsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_NOSIGPIPE,
            (&raw const one).cast::<libc::c_void>(),
            len,
        );
    }
}
