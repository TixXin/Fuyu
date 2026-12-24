use std::{
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, PoisonError},
    time::Duration,
};

use app_system_base::{Error, Result, path::to_slash};
use fuyu_system_data::fs::KnownDirs;
use objc2_foundation::{NSFileManager, NSString, NSURL};

use super::watch::Woke;

const FEATURE_UNSUPPORTED: isize = 3328;

pub(super) fn trash(path: &Path) -> Result<()> {
    let written = path
        .to_str()
        .ok_or_else(|| Error::invalid("the name is not text"))?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(written));
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, None)
        .map_err(|error| {
            let message = format!("{written}: {}", error.localizedDescription());
            if error.code() == FEATURE_UNSUPPORTED {
                Error::unsupported(message)
            } else {
                Error::failed(message)
            }
        })
}

pub(super) fn known_dirs() -> KnownDirs {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let under = |name: &str| home.as_ref().map(|home| to_slash(&home.join(name)));
    KnownDirs {
        home: home.as_deref().map(to_slash),
        desktop: under("Desktop"),
        documents: under("Documents"),
        downloads: under("Downloads"),
        pictures: under("Pictures"),
        music: under("Music"),
        videos: under("Movies"),
        config: under("Library/Application Support"),
        local_data: under("Library/Application Support"),
        temp: Some(to_slash(&std::env::temp_dir())),
        data: None,
    }
}

pub(super) fn others_can_write(path: &Path) -> Option<bool> {
    let found = std::fs::metadata(path).ok()?;
    Some(found.mode() & 0o022 != 0)
}

#[derive(Clone)]
pub(super) struct Stop(Arc<(Mutex<bool>, Condvar)>);

impl Stop {
    pub fn new() -> Result<Self> {
        Ok(Self(Arc::default()))
    }

    pub fn set(&self) {
        let (stopped, told) = &*self.0;
        *stopped.lock().unwrap_or_else(PoisonError::into_inner) = true;
        told.notify_all();
    }
}

pub(super) struct Ears {
    stop: Stop,
}

impl Ears {
    pub fn open(_root: &Path, _recursive: bool, stop: &Stop) -> Self {
        Self { stop: stop.clone() }
    }

    #[cfg(test)]
    pub fn deaf(stop: &Stop) -> Self {
        Self { stop: stop.clone() }
    }

    pub fn stopped_within(&self, pause: Duration) -> bool {
        let (stopped, told) = &*self.stop.0;
        let held = stopped.lock().unwrap_or_else(PoisonError::into_inner);
        let (held, _) = told
            .wait_timeout_while(held, pause, |stopped| !*stopped)
            .unwrap_or_else(PoisonError::into_inner);
        *held
    }

    pub fn wait(&mut self, timeout: Duration) -> Woke {
        if self.stopped_within(timeout.min(Duration::from_secs(1))) {
            Woke::Stopped
        } else {
            Woke::Quiet
        }
    }
}
