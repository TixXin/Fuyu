use std::{
    any::Any,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use app_system_base::{Error, Result, path::to_slash, poll::Poller};
use fuyu_system_desktop::apps::Source;
use objc2::rc::autoreleasepool;
use objc2_foundation::{NSFileManager, NSString, NSStringTransformToLatin};

use super::{
    Found, Ring, Shelf, Target,
    tidy::{extension_of, walk},
};
use crate::apps::System;

const BUNDLE: [&str; 1] = ["app"];
const LOOK_EVERY: Duration = Duration::from_secs(30);

impl Shelf for System {
    fn found(&self) -> Result<Vec<Found>> {
        let bundles = roots()
            .into_iter()
            .flat_map(|root| walk(&root, &BUNDLE, true));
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
        autoreleasepool(|_| {
            let name = NSString::from_str(name);
            let latin =
                name.stringByApplyingTransform_reverse(unsafe { NSStringTransformToLatin }, false);
            latin
                .unwrap_or(name)
                .to_string()
                .to_lowercase()
                .into_bytes()
        })
    }

    fn launch(&self, target: &Target) -> Result<()> {
        let Target::File(path) = target else {
            return Err(Error::invalid("macOS starts programs by their path"));
        };
        let done = Command::new("/usr/bin/open")
            .arg("-a")
            .arg(path)
            .output()
            .map_err(|error| Error::failed(error.to_string()))?;
        if done.status.success() {
            return Ok(());
        }
        Err(Error::failed(
            String::from_utf8_lossy(&done.stderr).trim().to_owned(),
        ))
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
    let found = roots()
        .into_iter()
        .flat_map(|root| walk(&root, &BUNDLE, true));
    found.map(|bundle| bundle.path).collect()
}

fn real_path(path: &Path) -> Option<String> {
    let real = path.canonicalize().ok()?;
    Some(real.to_string_lossy().into_owned())
}

fn shown_name(path: &Path) -> Option<String> {
    let path = NSString::from_str(path.to_str()?);
    let name = autoreleasepool(|_| {
        NSFileManager::defaultManager()
            .displayNameAtPath(&path)
            .to_string()
    });
    let cut = extension_of(&name, &BUNDLE).map_or(0, |extension| extension.len() + 1);
    let name = name[..name.len() - cut].trim();
    (!name.is_empty()).then(|| name.to_owned())
}
