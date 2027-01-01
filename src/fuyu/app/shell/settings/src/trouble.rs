use std::{path::PathBuf, pin::Pin};

use crate::Word;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Official,
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Safe {
    pub level: Level,
    pub crashed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reopen {
    Usual,
    Safe(Level),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Begin,
    StillThere,
    Gone,
    Stop,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Looking,
    Found(String),
    NoPlugin,
    Stopped,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Trouble {
    pub safe: Option<Safe>,
    pub is_running: bool,
    pub step: Option<u32>,
}

pub type Searching = Pin<Box<dyn Future<Output = Result<Answer, String>> + Send>>;
pub type Reporting = Pin<Box<dyn Future<Output = String> + Send>>;

pub trait Helper: Send + Sync + 'static {
    fn safe(&self) -> Option<Safe>;

    fn version(&self) -> String;

    fn log(&self) -> PathBuf;

    fn request_quit(&self) -> bool {
        false
    }

    fn arrange_glance(&self) -> bool {
        false
    }

    fn reopen(&self, how: Reopen);

    fn copy_unrecorded(&self, text: &str) -> bool;
}

pub const BLOCKS: [(Word, Word); 3] = [
    (Word::SafeMode, Word::SafeModeHelp),
    (Word::FindPlugin, Word::FindPluginHelp),
    (Word::Diagnostics, Word::DiagnosticsHelp),
];
