use windows::Win32::Foundation::{
    E_NOTIMPL, ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_TIMEOUT, WAIT_TIMEOUT,
};
use windows::core::HRESULT;

use crate::{Code, Error};

pub fn os_error(error: windows::core::Error) -> Error {
    let code = error.code();
    let kind = if code == E_NOTIMPL {
        Code::Unsupported
    } else if code == HRESULT::from_win32(ERROR_FILE_NOT_FOUND.0)
        || code == HRESULT::from_win32(ERROR_PATH_NOT_FOUND.0)
    {
        Code::NotFound
    } else if code == HRESULT::from_win32(ERROR_TIMEOUT.0)
        || code == HRESULT::from_win32(WAIT_TIMEOUT.0)
    {
        Code::Timeout
    } else {
        Code::Failed
    };
    Error::new(kind, format!("{} ({:#010x})", error.message(), code.0))
}

pub trait OsResultExt<T> {
    fn os(self) -> crate::Result<T>;
}

impl<T> OsResultExt<T> for windows::core::Result<T> {
    fn os(self) -> crate::Result<T> {
        self.map_err(os_error)
    }
}
