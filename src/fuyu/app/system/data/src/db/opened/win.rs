use std::{os::windows::io::RawHandle, ptr};

use app_system_base::{Error, Result};
use rusqlite::{Connection, ffi};

pub fn handle(connection: &Connection) -> Result<RawHandle> {
    let mut handle: RawHandle = ptr::null_mut();
    let code = unsafe {
        ffi::sqlite3_file_control(
            connection.handle(),
            c"main".as_ptr(),
            ffi::SQLITE_FCNTL_WIN32_GET_HANDLE,
            (&raw mut handle).cast(),
        )
    };
    if code != ffi::SQLITE_OK || handle.is_null() {
        return Err(Error::failed("the database file cannot be identified"));
    }
    Ok(handle)
}
