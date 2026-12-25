use std::fs::{self, Permissions};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

const RUNS: u32 = 0o755;

pub(crate) fn make_executable(path: &Path) -> io::Result<()> {
    if (fs::metadata(path)?.permissions().mode() & 0o777) != RUNS {
        fs::set_permissions(path, Permissions::from_mode(RUNS))?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "mac/tests.rs"]
mod tests;
