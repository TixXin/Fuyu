use std::{io, path::PathBuf};

pub(super) fn agents_dir() -> io::Result<PathBuf> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME directory is not set"))?;
    Ok(home.join("Library").join("LaunchAgents"))
}
