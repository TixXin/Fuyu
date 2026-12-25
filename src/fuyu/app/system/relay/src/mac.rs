use std::fs::{self, Permissions};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

pub(crate) fn make_executable(path: &Path) -> io::Result<()> {
    let mode = fs::metadata(path)?.permissions().mode();
    if (mode & 0o111) != 0o111 {
        fs::set_permissions(path, Permissions::from_mode(mode | 0o755))?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "mac/tests.rs"]
mod tests;
