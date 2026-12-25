use std::process::{Command, Stdio};

use app_system_base::{Error, Result};
use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSArray, NSString, NSURL};

use super::{Folder, Target};

fn file_urls(folders: &[Folder]) -> Retained<NSArray<NSURL>> {
    let urls: Vec<_> = folders
        .iter()
        .flat_map(Folder::shown)
        .map(|path| NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy())))
        .collect();
    NSArray::from_retained_slice(&urls)
}

pub fn reveal(folders: &[Folder]) -> Result<()> {
    autoreleasepool(|_| {
        let urls = file_urls(folders);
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
    let done = command
        .stdin(Stdio::null())
        .output()
        .map_err(|error| Error::failed(error.to_string()))?;
    if done.status.success() {
        return Ok(());
    }
    let message = String::from_utf8_lossy(&done.stderr).trim().to_owned();
    Err(Error::failed(if message.is_empty() {
        "the system could not open this".to_owned()
    } else {
        message
    }))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn folders_and_items_become_file_urls_preserving_spaces_and_unicode() {
        let folders = vec![
            Folder {
                path: PathBuf::from("/tmp/a b, 甲"),
                items: vec![
                    PathBuf::from("/tmp/a b, 甲/读书, 笔记 (1).txt"),
                    PathBuf::from("/tmp/a b, 甲/c.txt"),
                ],
            },
            Folder {
                path: PathBuf::from("/"),
                items: Vec::new(),
            },
        ];
        let paths: Vec<String> = autoreleasepool(|_| {
            file_urls(&folders)
                .iter()
                .filter_map(|url| Some(url.path()?.to_string()))
                .collect()
        });
        assert_eq!(
            paths,
            [
                "/tmp/a b, 甲/读书, 笔记 (1).txt",
                "/tmp/a b, 甲/c.txt",
                "/",
            ]
        );
    }
}
