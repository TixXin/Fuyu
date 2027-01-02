use std::{
    fs,
    io::ErrorKind,
    os::{
        fd::AsRawFd,
        unix::fs::{FileTypeExt, MetadataExt},
    },
    path::PathBuf,
};

use fuyu_system_base::{Error, Failure};
use fuyu_system_net::ipc::Address;
use tokio::net::UnixStream;

pub(super) type Stream = UnixStream;

pub(super) async fn connect(address: &Address, same_user: bool) -> Result<Stream, Failure> {
    let Address::UnixSocket(path) = address else {
        return Err(Error::unsupported("only Unix domain sockets are supported on macOS").into());
    };
    let my_uid = current_uid();
    if same_user {
        let check_path = PathBuf::from(path);
        tokio::task::spawn_blocking(move || check_path_owner(&check_path, my_uid))
            .await
            .map_err(|_| Error::failed("could not inspect Unix socket"))??;
    }
    let stream = UnixStream::connect(path).await.map_err(|error| match error.kind() {
        ErrorKind::NotFound => Error::not_found("Unix socket not found").into(),
        ErrorKind::ConnectionRefused => Failure::new("refused", "Unix socket connection refused"),
        ErrorKind::PermissionDenied => Error::protected("Unix socket access denied").into(),
        ErrorKind::TimedOut => Error::timeout("Unix socket connection timed out").into(),
        _ => Error::unreachable(format!("cannot open Unix socket: {error}")).into(),
    })?;
    disable_sigpipe(&stream);
    if same_user && peer_uid(stream.as_raw_fd()) != Some(my_uid) {
        return Err(Error::protected("Unix socket belongs to another user").into());
    }
    Ok(stream)
}

fn check_path_owner(path: &std::path::Path, my_uid: u32) -> Result<(), Failure> {
    match fs::metadata(path) {
        Ok(meta) => {
            if !meta.file_type().is_socket() {
                return Err(Error::invalid("path is not a Unix socket").into());
            }
            if meta.uid() != my_uid {
                return Err(Error::protected("Unix socket belongs to another user").into());
            }
            Ok(())
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            Err(Error::not_found("Unix socket not found").into())
        }
        Err(error) if error.kind() == ErrorKind::PermissionDenied => {
            Err(Error::protected("Unix socket access denied").into())
        }
        Err(_) => Ok(()),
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
