use std::os::windows::io::{AsRawHandle, BorrowedHandle};

use windows::Win32::{Foundation::HANDLE, System::Pipes::GetNamedPipeServerProcessId};

use super::memory_trim;

pub fn server_is_current_user(pipe: BorrowedHandle<'_>) -> bool {
    let mut process_id = 0u32;
    if unsafe { GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &mut process_id) }.is_err() {
        return false;
    }
    process_id != 0 && memory_trim::belongs_to_current_user(process_id)
}

#[cfg(test)]
mod tests {
    use std::{fs::OpenOptions, os::windows::io::AsHandle};

    use super::*;

    #[test]
    fn a_service_pipe_does_not_belong_to_the_current_user() {
        let pipe = OpenOptions::new().read(true).write(true).open(r"\\.\pipe\wkssvc").unwrap();
        assert!(!server_is_current_user(pipe.as_handle()));
    }

    #[test]
    fn something_that_is_not_a_pipe_is_never_trusted() {
        let file = OpenOptions::new().read(true).open(std::env::current_exe().unwrap()).unwrap();
        assert!(!server_is_current_user(file.as_handle()));
    }
}
