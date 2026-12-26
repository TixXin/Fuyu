use std::{ffi::c_void, fs, path::Path};

use app_system_base::{Error, Result, place, reply::Call};
use objc2_foundation::{NSFileManager, NSString, NSURL};

const COCOA_DOMAIN: &str = "NSCocoaErrorDomain";
const POSIX_DOMAIN: &str = "NSPOSIXErrorDomain";
const FEATURE_UNSUPPORTED: isize = 3328;
const FILE_NO_SUCH_FILE: isize = 4;
const POSIX_EPERM: isize = 1;
const POSIX_ENOENT: isize = 2;
const POSIX_ENOTSUP: isize = 45;

#[link(name = "objc", kind = "dylib")]
unsafe extern "C" {
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
}

struct Pool(*mut c_void);

impl Pool {
    fn enter() -> Self {
        Self(unsafe { objc_autoreleasePoolPush() })
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        unsafe { objc_autoreleasePoolPop(self.0) };
    }
}

pub fn trash(path: &Path, call: &Call) -> Result<()> {
    if !path.is_absolute() {
        return Err(Error::unsupported(format!(
            "{} cannot go to Trash; give a full path",
            path.display()
        )));
    }
    let written = path
        .to_str()
        .ok_or_else(|| Error::invalid("the name is not text"))?;
    let meta = fs::symlink_metadata(path).map_err(|error| place::failed(path, &error))?;
    let is_dir = !meta.file_type().is_symlink() && meta.is_dir();
    let done = {
        let _pool = Pool::enter();
        let url = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(written), is_dir);
        call.check()?;
        NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&url, None)
            .map_err(|error| {
                let domain = error.domain().to_string();
                let code = error.code();
                let message = format!("{written}: {}", error.localizedDescription());
                classify_error(&domain, code, message)
            })
    };
    done?;
    if fs::symlink_metadata(path).is_ok() {
        return Err(Error::failed(format!("{} is still there", path.display())));
    }
    Ok(())
}

fn classify_error(domain: &str, code: isize, message: String) -> Error {
    match (domain, code) {
        (COCOA_DOMAIN, FEATURE_UNSUPPORTED) | (POSIX_DOMAIN, POSIX_ENOTSUP) => {
            Error::unsupported(message)
        }
        (COCOA_DOMAIN, FILE_NO_SUCH_FILE) | (POSIX_DOMAIN, POSIX_ENOENT) => {
            Error::not_found(message)
        }
        (POSIX_DOMAIN, POSIX_EPERM) => Error::os_permission("files-and-folders", message),
        _ => Error::failed(message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_system_base::{Code, test_dir::TestDir};

    #[test]
    fn relative_paths_and_trash_errors_are_classified_without_touching_trash() {
        let refused = trash(Path::new("relative/file"), &Call::default()).unwrap_err();
        assert_eq!(refused.code, Code::Unsupported);
        assert_eq!(
            classify_error(COCOA_DOMAIN, FEATURE_UNSUPPORTED, "x".into()).code,
            Code::Unsupported
        );
        assert_eq!(
            classify_error(POSIX_DOMAIN, POSIX_ENOTSUP, "x".into()).code,
            Code::Unsupported
        );
        assert_eq!(
            classify_error(COCOA_DOMAIN, FILE_NO_SUCH_FILE, "x".into()).code,
            Code::NotFound
        );
        assert_eq!(
            classify_error(POSIX_DOMAIN, POSIX_ENOENT, "x".into()).code,
            Code::NotFound
        );
        let perm = classify_error(POSIX_DOMAIN, POSIX_EPERM, "x".into());
        assert_eq!(perm.code, Code::OsPermission);
        assert_eq!(perm.permission.as_deref(), Some("files-and-folders"));
        assert_eq!(
            classify_error(COCOA_DOMAIN, 513, "x".into()).code,
            Code::Failed
        );
    }

    #[test]
    #[ignore = "moves a temporary file into the real macOS Trash; run manually on a Mac"]
    fn moves_a_temporary_file_into_real_macos_trash() {
        let dir = TestDir::new("fs-mac-trash-real");
        let file = dir.join("binned.txt");
        fs::write(&file, b"bye").unwrap();
        trash(&file, &Call::default()).unwrap();
        assert!(!file.exists());
    }
}
