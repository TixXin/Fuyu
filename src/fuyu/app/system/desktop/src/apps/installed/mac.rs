use std::{
    any::Any,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

use app_system_base::{Error, Result, path::to_slash, poll::Poller};
use fuyu_system_desktop::apps::Source;
use objc2::rc::autoreleasepool;
use objc2_foundation::{
    NSFileManager, NSString, NSStringTransformStripDiacritics, NSStringTransformToLatin,
};

use super::{
    Found, Ring, Seen, Shelf, Target,
    tidy::{extension_of, walk},
};
use crate::{
    apps::{System, running_from},
    windows::{Desk, System as Screen, window_in_sight},
};

const BUNDLE: [&str; 1] = ["app"];
const LOOK_EVERY: Duration = Duration::from_secs(30);

impl Shelf for System {
    fn found(&self) -> Result<Vec<Found>> {
        let bundles = roots()
            .into_iter()
            .flat_map(|root| walk(&root, &BUNDLE, true))
            .filter(|bundle| bundle.path.is_dir());
        Ok(bundles
            .map(|bundle| Found {
                name: shown_name(&bundle.path).unwrap_or_else(|| bundle.stem.clone()),
                path: to_slash(&bundle.path),
                folder: bundle.folder,
                source: Source::Applications,
                file: bundle.stem,
                program: None,
                same: real_path(&bundle.path),
            })
            .collect())
    }

    fn order(&self, name: &str) -> Vec<u8> {
        if name.is_empty() {
            return Vec::new();
        }
        let plain = autoreleasepool(|_| {
            let text = NSString::from_str(name);
            let latin = text
                .stringByApplyingTransform_reverse(unsafe { NSStringTransformToLatin }, false)
                .unwrap_or(text);
            let stripped = latin
                .stringByApplyingTransform_reverse(
                    unsafe { NSStringTransformStripDiacritics },
                    false,
                )
                .unwrap_or(latin);
            stripped.to_string()
        });
        natural_key(&plain)
    }

    fn launch(&self, target: &Target, files: &[PathBuf]) -> Result<()> {
        let Target::File(path) = target else {
            return Err(Error::invalid("macOS starts programs by their path"));
        };
        let done = Command::new("/usr/bin/open")
            .arg("-a")
            .arg(path)
            .args(files)
            .stdin(Stdio::null())
            .output()
            .map_err(|error| Error::failed(error.to_string()))?;
        if done.status.success() {
            return Ok(());
        }
        let message = String::from_utf8_lossy(&done.stderr).trim().to_owned();
        Err(Error::failed(if message.is_empty() {
            "macOS could not start the program".to_owned()
        } else {
            message
        }))
    }

    fn seek(&self, target: &Target) -> Result<Seen> {
        let Target::File(path) = target else {
            return Err(Error::invalid("macOS knows programs by their path"));
        };
        let running = running_from(path);
        if running.is_empty() {
            return Ok(Seen::Gone);
        }
        Ok(window_in_sight(&running).map_or(Seen::Hidden, Seen::Window))
    }

    fn raise(&self, window: u64) -> Result<()> {
        Screen::default().focus(window)
    }

    fn watch(&self, ring: Ring) -> Box<dyn Any> {
        let mut last = bundles();
        Box::new(Poller::default().add(LOOK_EVERY, move || {
            let now = bundles();
            if now != last {
                last = now;
                ring();
            }
            Some(LOOK_EVERY)
        }))
    }
}

fn natural_key(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch.is_ascii_digit() {
            let mut digits = String::from(ch);
            while chars.peek().is_some_and(char::is_ascii_digit) {
                if let Some(next) = chars.next() {
                    digits.push(next);
                }
            }
            let trimmed = digits.trim_start_matches('0');
            let significant = if trimmed.is_empty() { "0" } else { trimmed };
            out.push(b'0');
            out.push(significant.len().min(usize::from(u8::MAX)) as u8);
            out.extend_from_slice(significant.as_bytes());
        } else {
            for lower in ch.to_lowercase() {
                let mut buf = [0u8; 4];
                out.extend_from_slice(lower.encode_utf8(&mut buf).as_bytes());
            }
        }
    }
    out
}

fn roots() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(|home| Path::new(&home).join("Applications"));
    let shared = [
        "/Applications",
        "/System/Applications",
        "/System/Cryptexes/App/System/Applications",
    ];
    shared.iter().map(PathBuf::from).chain(home).collect()
}

fn bundles() -> Vec<PathBuf> {
    roots()
        .into_iter()
        .flat_map(|root| walk(&root, &BUNDLE, true))
        .filter(|bundle| bundle.path.is_dir())
        .map(|bundle| bundle.path)
        .collect()
}

fn real_path(path: &Path) -> Option<String> {
    let real = path.canonicalize().ok()?;
    Some(real.to_string_lossy().into_owned())
}

fn strip_bundle_suffix(name: &str) -> Option<String> {
    let cut = extension_of(name, &BUNDLE).map_or(0, |extension| extension.len() + 1);
    let name = name[..name.len() - cut].trim();
    (!name.is_empty()).then(|| name.to_owned())
}

pub(super) fn shown_name(path: &Path) -> Option<String> {
    let path = path.to_str()?;
    let name = autoreleasepool(|_| {
        NSFileManager::defaultManager()
            .displayNameAtPath(&NSString::from_str(path))
            .to_string()
    });
    strip_bundle_suffix(&name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_sort_without_case_diacritics_or_digit_width_surprises() {
        let mut names = ["app 10", "Zed", "App 9", "app 2", "beta"];
        names.sort_by_cached_key(|name| System.order(name));
        assert_eq!(names, ["app 2", "App 9", "app 10", "beta", "Zed"]);
        assert!(System.order("").is_empty());

        let mut mixed = ["Zed", "计算器", "Alpha", "备忘录"];
        mixed.sort_by_cached_key(|name| System.order(name));
        assert_eq!(mixed, ["Alpha", "备忘录", "计算器", "Zed"]);
    }

    #[test]
    fn bundle_suffix_is_removed_from_display_names() {
        assert_eq!(strip_bundle_suffix("Safari.app").as_deref(), Some("Safari"));
        assert_eq!(strip_bundle_suffix("Tool.APP").as_deref(), Some("Tool"));
        assert_eq!(strip_bundle_suffix("计算器").as_deref(), Some("计算器"));
        assert_eq!(strip_bundle_suffix("   "), None);
    }

    #[test]
    fn store_targets_are_refused_on_macos() {
        let error = System
            .launch(&Target::App("Calc_1!App".into()), &[])
            .unwrap_err();
        assert_eq!(error.code, app_system_base::Code::Invalid);
    }

    #[test]
    #[ignore = "reads installed applications from this Mac"]
    fn this_mac_can_list_applications() {
        let found = System.found().unwrap();
        assert!(
            found
                .iter()
                .all(|one| !one.name.is_empty() && !one.path.is_empty())
        );
    }
}
