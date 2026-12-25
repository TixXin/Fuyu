use std::{
    ffi::{CStr, CString, c_char, c_int, c_void},
    io,
    os::unix::ffi::OsStrExt,
    path::Path,
    process::{Command, Stdio},
    ptr,
};

use app_system_base::{Error, Result};
use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSArray, NSString, NSURL};

use super::{Folder, Target};

const DATA: [&str; 85] = [
    "arw", "avif", "bmp", "cr2", "cr3", "dng", "gif", "heic", "heif", "ico", "jpeg", "jpg", "nef",
    "orf", "png", "psd", "raf", "rw2", "svg", "tif", "tiff", "webp", "pdf", "csv", "doc", "docx",
    "key", "numbers", "odp", "ods", "odt", "pages", "ppt", "pptx", "rtf", "xls", "xlsx", "ass",
    "ini", "json", "log", "lrc", "markdown", "md", "srt", "tsv", "txt", "vtt", "xml", "yaml",
    "yml", "aac", "aif", "aiff", "amr", "ape", "flac", "m4a", "mid", "midi", "mp3", "ogg", "opus",
    "wav", "wma", "3gp", "avi", "flv", "m2ts", "m4v", "mkv", "mov", "mp4", "mpeg", "mpg", "mts",
    "webm", "wmv", "7z", "bz2", "gz", "rar", "tar", "tgz", "zip",
];
const OWN_OPENER: &CStr = c"com.apple.LaunchServices.OpenWith";
const OF_THE_LINK_ITSELF: c_int = 1;
const NO_SUCH_ATTRIBUTE: i32 = 93;
const NO_ATTRIBUTES_HERE: i32 = 45;

unsafe extern "C" {
    fn getxattr(
        path: *const c_char,
        name: *const c_char,
        value: *mut c_void,
        size: usize,
        position: u32,
        options: c_int,
    ) -> isize;
}

fn may_name_its_opener(path: &Path) -> bool {
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
        return true;
    };
    [0, OF_THE_LINK_ITSELF].into_iter().any(|options| {
        let size = unsafe {
            getxattr(
                path.as_ptr(),
                OWN_OPENER.as_ptr(),
                ptr::null_mut(),
                0,
                0,
                options,
            )
        };
        size >= 0
            || !matches!(
                io::Error::last_os_error().raw_os_error(),
                Some(NO_SUCH_ATTRIBUTE | NO_ATTRIBUTES_HERE)
            )
    })
}

pub(super) fn opens_as_data(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        let extension = extension.to_string_lossy().to_ascii_lowercase();
        DATA.contains(&extension.as_str())
    }) && !may_name_its_opener(path)
}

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
    use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

    use app_system_base::{Code, path::to_slash, test_dir::TestDir};

    use super::{super::parse, *};

    fn marked(dir: &TestDir, name: &str) -> String {
        let path = dir.join(name);
        fs::write(&path, "x").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        to_slash(&path)
    }

    #[test]
    fn data_files_still_open_when_their_volume_marks_every_file_executable() {
        let dir = TestDir::new("shell-marked");
        for name in [
            "photo.jpg",
            "IMG_0001.PNG",
            "raw.cr3",
            "读书笔记.pdf",
            "report.docx",
            "table.xlsx",
            "notes.txt",
            "readme.md",
            "song.mp3",
            "voice.m4a",
            "clip.MOV",
            "film.mkv",
            "back.zip",
            "back.tar.gz",
        ] {
            let path = marked(&dir, name);
            assert!(parse(&path).is_ok(), "{name}");
        }
    }

    #[test]
    fn whatever_else_is_marked_executable_stays_shut() {
        let dir = TestDir::new("shell-marked-shut");
        for name in [
            "tool",
            "run.sh",
            "run.command",
            "setup.pkg",
            "disk.dmg",
            "page.html",
            "thing.unheard-of",
            "photo.jpg.",
            ".jpg",
        ] {
            let path = marked(&dir, name);
            assert_eq!(parse(&path).unwrap_err().code, Code::Invalid, "{name}");
        }
        let link = dir.join("holiday.jpg");
        std::os::unix::fs::symlink(dir.join("tool"), &link).unwrap();
        assert_eq!(parse(&to_slash(&link)).unwrap_err().code, Code::Invalid);
    }

    #[test]
    fn a_marked_file_that_names_its_own_opener_stays_shut() {
        let dir = TestDir::new("shell-marked-opener");
        let path = marked(&dir, "photo.jpg");
        let set = Command::new("/usr/bin/xattr")
            .args(["-w", "com.apple.LaunchServices.OpenWith", "x", &path])
            .status()
            .unwrap();
        assert!(set.success());
        assert_eq!(parse(&path).unwrap_err().code, Code::Invalid);
        let link = dir.join("link.jpg");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        assert_eq!(parse(&to_slash(&link)).unwrap_err().code, Code::Invalid);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(parse(&path).is_ok());
    }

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
