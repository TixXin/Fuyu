use std::process::{Command, Stdio};

use app_system_base::{Error, Result};
use objc2::rc::autoreleasepool;
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSArray, NSString, NSURL};

use super::{Folder, Target};

pub fn reveal(folders: &[Folder]) -> Result<()> {
    autoreleasepool(|_| {
        let urls: Vec<_> = folders
            .iter()
            .flat_map(Folder::shown)
            .map(|path| NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy())))
            .collect();
        let urls = NSArray::from_retained_slice(&urls);
        NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(&urls);
    });
    Ok(())
}

pub fn launch(target: &Target) -> Result<()> {
    let mut command = Command::new("/usr/bin/open");
    match target {
        Target::Address(address) => command.arg(address),
        Target::File(path) => command.arg(path),
    };
    let status = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|error| Error::failed(error.to_string()))?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::failed("the system could not open this"))
    }
}
