use std::{
    io::ErrorKind,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle},
    time::Duration,
};

use fuyu_system_base::{Error, Failure};
use fuyu_system_net::ipc::Address;
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};
use windows::Win32::{
    Foundation::{ERROR_PIPE_BUSY, HANDLE},
    Security::{EqualSid, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser},
    System::{
        Pipes::GetNamedPipeServerProcessId,
        Threading::{
            GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
        },
    },
};

pub(super) type Stream = NamedPipeClient;

const RETRY_WAIT: Duration = Duration::from_millis(10);

pub(super) async fn connect(address: &Address, same_user: bool) -> Result<Stream, Failure> {
    let Address::NamedPipe(path) = address else {
        return Err(Error::unsupported("only Windows named pipes are supported on Windows").into());
    };
    loop {
        match ClientOptions::new().open(path) {
            Ok(client) => {
                if same_user && !verify_same_user(client.as_raw_handle())? {
                    return Err(Error::protected("named pipe belongs to another user").into());
                }
                return Ok(client);
            }
            Err(error) if error.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) => {
                tokio::time::sleep(RETRY_WAIT).await;
            }
            Err(error) => {
                return Err(match error.kind() {
                    ErrorKind::NotFound => Error::not_found("named pipe not found").into(),
                    ErrorKind::PermissionDenied => {
                        Error::protected("named pipe access denied").into()
                    }
                    ErrorKind::TimedOut => Error::timeout("named pipe connection timed out").into(),
                    _ => Error::unreachable(format!("cannot open named pipe: {error}")).into(),
                });
            }
        }
    }
}

fn verify_same_user(raw: RawHandle) -> Result<bool, Failure> {
    let handle = HANDLE(raw);
    let mine = token_user_buffer(unsafe { GetCurrentProcess() })
        .map_err(|_| Error::failed("could not query current user"))?;
    let mut pid = 0u32;
    if unsafe { GetNamedPipeServerProcessId(handle, &mut pid) }.is_err() || pid == 0 {
        return Ok(false);
    }
    let Ok(proc_raw) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
    else {
        return Ok(false);
    };
    let process = unsafe { OwnedHandle::from_raw_handle(proc_raw.0) };
    let Ok(theirs) = token_user_buffer(HANDLE(process.as_raw_handle())) else {
        return Ok(false);
    };
    let my_sid = unsafe { (*mine.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    let their_sid = unsafe { (*theirs.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    Ok(unsafe { EqualSid(my_sid, their_sid) }.is_ok())
}

fn token_user_buffer(process: HANDLE) -> windows::core::Result<Vec<usize>> {
    let mut token_raw = HANDLE::default();
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token_raw) }?;
    let token = unsafe { OwnedHandle::from_raw_handle(token_raw.0) };
    let mut needed = 0u32;
    let _ = unsafe {
        GetTokenInformation(HANDLE(token.as_raw_handle()), TokenUser, None, 0, &mut needed)
    };
    if needed == 0 {
        return Err(windows::core::Error::from_thread());
    }
    let words = (needed as usize).div_ceil(size_of::<usize>());
    let mut buffer = vec![0usize; words];
    let size = (buffer.len() * size_of::<usize>()) as u32;
    unsafe {
        GetTokenInformation(
            HANDLE(token.as_raw_handle()),
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            size,
            &mut needed,
        )
    }?;
    Ok(buffer)
}
