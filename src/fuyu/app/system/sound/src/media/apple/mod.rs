mod adapter;
mod child;
mod front;
mod script;

use std::{
    path::{Path, PathBuf},
    process::Command,
    result::Result as Answer,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU32, AtomicU64, Ordering},
    },
};

use app_system_base::{Error, Result};
use fuyu_system_sound::media_session::Key;

use super::{Act, Hear, Players, Trouble};
use adapter::Adapter;
use front::Front;
use script::Scripts;

const FRAMEWORK: &str = "MediaRemoteAdapter.framework";
const SCRIPT: &str = "Resources/mediaremote-adapter.pl";
const END_WITH_US: &str =
    r#""$@" & child=$!; exec >/dev/null; read -r _; kill "$child" 2>/dev/null; wait "$child" 2>/dev/null"#;
const GIVE_UP_AFTER: u32 = 3;

pub(super) trait Tools: Send + Sync {
    fn has_adapter(&self) -> bool;
    fn stream(&self) -> Command;
    fn adapter(&self, args: &[String]) -> Command;
    fn script(&self, text: &str) -> Command;
    fn is_sounding(&self, pid: Option<i32>, app: &str, bundle_id: &str) -> bool {
        let _ = (pid, app, bundle_id);
        false
    }
}

pub(super) struct Bundled {
    framework: Option<PathBuf>,
}

impl Bundled {
    pub(super) fn new(frameworks: Option<PathBuf>) -> Self {
        Self {
            framework: frameworks
                .map(|folder| folder.join(FRAMEWORK))
                .filter(|framework| framework.join(SCRIPT).is_file()),
        }
    }

    fn adapter_in(&self, mut command: Command) -> Command {
        let framework = self.framework.as_deref().unwrap_or(Path::new(""));
        command.arg(framework.join(SCRIPT)).arg(framework);
        command
    }
}

impl Tools for Bundled {
    fn has_adapter(&self) -> bool {
        self.framework.is_some()
    }

    fn stream(&self) -> Command {
        let mut shell = Command::new("/bin/sh");
        shell.args(["-c", END_WITH_US, "fuyu-media-adapter", "/usr/bin/perl"]);
        let mut command = self.adapter_in(shell);
        command.args(["stream", "--micros"]);
        command
    }

    fn adapter(&self, args: &[String]) -> Command {
        let mut command = self.adapter_in(Command::new("/usr/bin/perl"));
        command.args(args);
        command
    }

    fn script(&self, text: &str) -> Command {
        let mut command = Command::new("/usr/bin/osascript");
        command.arg("-e").arg(text);
        command
    }

    fn is_sounding(&self, pid: Option<i32>, app: &str, bundle_id: &str) -> bool {
        #[cfg(target_os = "macos")]
        {
            super::outputs::is_app_sounding(pid, app, bundle_id)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (pid, app, bundle_id);
            false
        }
    }
}

type ActiveFront = Option<(u64, Arc<Mutex<Front>>)>;

#[derive(Clone)]
pub(super) struct Apple {
    tools: Arc<dyn Tools>,
    keys: Arc<AtomicU64>,
    adapters: Arc<AtomicU64>,
    failures: Arc<AtomicU32>,
    current: Arc<Mutex<ActiveFront>>,
}

impl Apple {
    pub(super) fn new(tools: Arc<dyn Tools>) -> Self {
        Self {
            tools,
            keys: Arc::default(),
            adapters: Arc::default(),
            failures: Arc::default(),
            current: Arc::default(),
        }
    }

    fn uses_adapter(&self) -> bool {
        self.tools.has_adapter() && self.failures.load(Ordering::SeqCst) < GIVE_UP_AFTER
    }

    pub(super) fn open(&self, hear: Hear) -> Answer<Box<dyn Players>, Trouble> {
        if self.uses_adapter() {
            Ok(Box::new(Adapter::open(self.clone(), hear)?))
        } else {
            Ok(Box::new(Scripts::new(Arc::clone(&self.tools))))
        }
    }

    pub(super) fn press(&self, key: Key) -> Result<()> {
        let act = match key {
            Key::PlayPause => Act::PlayPause,
            Key::Next => Act::Next,
            Key::Previous => Act::Previous,
        };
        let nobody = || Error::unsupported("the system does not tell which player this is");
        let refused = |trouble| match trouble {
            Trouble::Lost(message) => Error::unreachable(message),
            Trouble::Refused(error) => error,
        };
        if !self.uses_adapter() {
            let mut scripts = Scripts::new(Arc::clone(&self.tools));
            let found = scripts.list().map_err(refused)?;
            let one = found.iter().find(|one| one.current).ok_or_else(nobody)?;
            return if scripts.act(one.key, act).map_err(refused)? {
                Ok(())
            } else {
                Err(nobody())
            };
        }
        let active = {
            let current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
            current.as_ref().map(|(_, front)| Arc::clone(front))
        };
        let known = match active {
            Some(front) => front.lock().unwrap_or_else(PoisonError::into_inner).is_known(),
            None => {
                let asked = child::run(self.tools.adapter(&["get".into()]), adapter::COMMAND);
                Front::once(&asked.map_err(Error::unreachable)?).is_known()
            }
        };
        if known {
            adapter::send(self.tools.as_ref(), act).map_err(Error::failed)
        } else {
            Err(nobody())
        }
    }
}

#[cfg(test)]
mod tests;
