use std::{
    path::Path,
    time::{Duration, Instant, SystemTime},
};

const FALLBACK_INTERVAL: Duration = Duration::from_secs(30);
const LIBRARY_FILES: [&str; 2] = ["wpndatabase.db", "wpndatabase.db-wal"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryStamp(Vec<Option<(u64, Option<SystemTime>)>>);

impl LibraryStamp {
    pub fn read(directory: &Path) -> Option<Self> {
        let files: Vec<_> = LIBRARY_FILES
            .iter()
            .map(|name| {
                std::fs::metadata(directory.join(name))
                    .ok()
                    .map(|metadata| (metadata.len(), metadata.modified().ok()))
            })
            .collect();
        files.iter().any(Option::is_some).then_some(Self(files))
    }
}

#[derive(Default)]
pub struct ReadGate {
    last_read: Option<Instant>,
    seen: Option<LibraryStamp>,
    running: bool,
    blocked: bool,
}

impl ReadGate {
    pub fn should_read(
        &self,
        forced: bool,
        running: bool,
        stamp: Option<&LibraryStamp>,
        now: Instant,
    ) -> bool {
        if forced || self.blocked || running != self.running {
            return true;
        }
        if !running {
            return false;
        }
        stamp.is_none()
            || stamp != self.seen.as_ref()
            || self
                .last_read
                .is_none_or(|at| now.duration_since(at) >= FALLBACK_INTERVAL)
    }

    pub fn record(
        &mut self,
        running: bool,
        blocked: bool,
        stamp: Option<LibraryStamp>,
        now: Instant,
    ) {
        self.last_read = Some(now);
        self.running = running;
        self.blocked = blocked;
        self.seen = stamp;
    }
}
