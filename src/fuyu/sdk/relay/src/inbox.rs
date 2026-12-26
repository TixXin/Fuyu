use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::desk::now_ms;
use crate::frame;
use crate::message::Request;

const FOLDER: &str = "relay-inbox";
const MOST: usize = 200;

/// Keeps a report while the app is closed; only the newest ones stay.
pub fn store(home: &Path, request: &Request) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    if crate::Endpoint::new(home).is_of_another_account() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let folder = home.join(FOLDER);
    fs::create_dir_all(&folder)?;
    let name = format!("{:020}-{}", now_ms(), request.id);
    let temporary = folder.join(format!("{name}.tmp"));
    let mut bytes = Vec::new();
    frame::write_request(&mut bytes, request)?;
    fs::write(&temporary, bytes)?;
    fs::rename(temporary, folder.join(format!("{name}.msg")))?;
    let kept = waiting(&folder);
    for old in kept.iter().take(kept.len().saturating_sub(MOST)) {
        fs::remove_file(old).ok();
    }
    Ok(())
}

/// Takes every report kept while the app was closed, oldest first.
pub fn drain(home: &Path) -> Vec<Request> {
    let mut requests = Vec::new();
    for file in waiting(&home.join(FOLDER)) {
        if let Ok(bytes) = fs::read(&file) {
            requests.extend(frame::read_request(&mut bytes.as_slice()).ok());
        }
        fs::remove_file(file).ok();
    }
    requests
}

fn waiting(folder: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "msg"))
        .collect();
    files.sort();
    files
}
