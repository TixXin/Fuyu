use std::{
    thread,
    time::{Duration, Instant},
};

pub const CAPTURE_HUSH: Duration = Duration::from_millis(1_200);
pub const LATE_COPY_HUSH: Duration = Duration::from_millis(300);

pub struct Before<Saved> {
    pub original: Option<String>,
    pub private: bool,
    pub saved: Option<Saved>,
    pub version: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Target,
    Unknown,
    Unowned,
    Other,
    Cleared,
}

pub struct Unfinished<Saved> {
    pub before: Before<Saved>,
    pub has_arrived: bool,
    pub is_more_due: bool,
}

pub trait ClipboardPort {
    type Saved;

    fn snapshot(&mut self) -> Option<Self::Saved>;
    fn text(&mut self) -> Option<String>;
    fn put_back(&mut self, saved: &Self::Saved) -> Result<(), String>;

    fn version(&mut self) -> Option<u32> {
        None
    }

    fn is_private(&mut self) -> bool {
        false
    }

    fn may_use_unrecorded(&mut self) -> bool {
        false
    }

    fn source(&mut self) -> Source {
        Source::Unknown
    }

    fn target_left_owner(&mut self) {}

    fn has_target_left_owner(&mut self) -> bool {
        false
    }

    fn keys_sent(&mut self) {}

    fn user_acted(&mut self) -> Option<bool> {
        None
    }

    fn put_back_over(&mut self, saved: &Self::Saved, version: Option<u32>) -> Result<bool, String> {
        if version.is_some() && self.version() != version {
            return Ok(false);
        }
        self.put_back(saved).map(|()| true)
    }

    fn before(&mut self) -> Before<Self::Saved> {
        let private = self.is_private();
        let original = self.text();
        let saved = self.snapshot();
        Before {
            original,
            private,
            saved,
            version: self.version(),
        }
    }

    fn keep_out_of_history(&mut self) {}

    fn keep_late_copy_out_of_history(&mut self) {}
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct CopiedSelection {
    pub original: Option<String>,
    pub original_private: bool,
    pub copied: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Copied {
    Done(CopiedSelection),
    Dropped,
    Unsaved,
    Busy,
}

pub trait Clock {
    fn now(&self) -> Duration;
    fn pause(&mut self, duration: Duration);
}

pub struct SystemClock(pub Instant);

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        self.0.elapsed()
    }

    fn pause(&mut self, duration: Duration) {
        thread::sleep(duration);
    }
}
