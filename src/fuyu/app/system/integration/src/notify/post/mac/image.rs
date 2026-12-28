use std::{
    fs::{self, File},
    io::{Read, Write},
    time::{SystemTime, UNIX_EPOCH},
};

use app_system_base::{Error, Result};
use objc2::rc::Retained;
use objc2_foundation::{NSString, NSURL};
use objc2_user_notifications::UNNotificationAttachment;

const MOST: u64 = 8 << 20;

fn read(path: &str) -> Result<Vec<u8>> {
    let path = app_system_base::path::from_slash(path);
    let path = path.as_path();
    let failed = |error| app_system_base::place::failed(path, &error);
    let file = File::open(path).map_err(failed)?;
    if !file.metadata().map_err(failed)?.is_file() {
        return Err(Error::invalid("expected an image file"));
    }
    let mut bytes = Vec::new();
    file.take(MOST + 1)
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    if bytes.len() as u64 > MOST {
        return Err(Error::invalid("notification image exceeds 8 MiB"));
    }
    Ok(bytes)
}

fn kind(bytes: &[u8]) -> Result<&'static str> {
    if bytes.starts_with(b"\x89PNG") {
        Ok("png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Ok("jpg")
    } else if bytes.starts_with(b"GIF8") {
        Ok("gif")
    } else {
        Err(Error::invalid(
            "a notification image must be a PNG, JPEG or GIF",
        ))
    }
}

pub(super) fn attachment(tag: &str, path: &str) -> Result<Retained<UNNotificationAttachment>> {
    let bytes = read(path)?;
    let kind = kind(&bytes)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let copy = std::env::temp_dir().join(format!("fuyu-notify-{tag}-{stamp}.{kind}"));
    let failed = |error| app_system_base::place::failed(&copy, &error);
    let mut file = File::options()
        .write(true)
        .create_new(true)
        .open(&copy)
        .map_err(failed)?;
    if let Err(error) = file.write_all(&bytes) {
        let _ = fs::remove_file(&copy);
        return Err(failed(error));
    }
    let url = NSURL::fileURLWithPath(&NSString::from_str(&copy.to_string_lossy()));
    let made = unsafe {
        UNNotificationAttachment::attachmentWithIdentifier_URL_options_error(
            &NSString::from_str("image"),
            &url,
            None,
        )
    };
    made.map_err(|_| {
        let _ = fs::remove_file(&copy);
        Error::failed("the notification image could not be attached")
    })
}
