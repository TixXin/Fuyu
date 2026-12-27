use std::{
    io,
    path::PathBuf,
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{self, RecvTimeoutError},
    },
    time::{Duration, Instant},
};

use app_market::update::{
    Channel, Fetch, Offer, Plan, cancel_handoff, check_again, download, failed_version, keep_previous,
    last_failure, news_of_failure, verify,
};
use app_shell_settings::{Last, News, Stage, Undone, Updater};
use app_system_base::clock::wall_ms;
use semver::Version;

use super::{DATA_FORMAT, confirm, runs, setup::{Setup, VERSION}, waits_to_be_confirmed};

const EVERY: Duration = Duration::from_secs(3600);
const AGAIN: [Duration; 3] = [Duration::from_secs(60), Duration::from_secs(300), Duration::from_secs(900)];
#[cfg(windows)]
pub(super) const PLATFORMS: [&str; 2] = ["windows-x86_64-nsis", "windows-x86_64"];
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub(super) const PLATFORMS: [&str; 2] = ["darwin-aarch64-app", "darwin-aarch64"];
#[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
pub(super) const PLATFORMS: [&str; 2] = ["darwin-x86_64-app", "darwin-x86_64"];
const RELEASES: &str = "https://github.com/TixXin/fuyu/releases/tag/v";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    Moved,
    Portable(String),
    Ready(String),
    NotUpdated(String),
    PutBack(String, String),
    NoBackup(String, u64),
    DataStays(String),
    Latest,
    NotChecked,
    NotStarted,
    Leaving,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle,
    Checking,
    Downloading(String),
    Ready(Offer, PathBuf),
    Portable(String),
    Installing(String),
}

pub trait Outside: Send + 'static {
    fn ready(&self) -> bool;
    fn fetch(&self) -> Option<Box<dyn Fetch>>;
    fn say(&self, said: Said);
    fn confirmed(&self);
    fn prepare(&self, offer: &Offer, plan: &Plan) -> Result<Option<super::guard::Held>, String>;
    fn hand_over(&self, plan: &Plan) -> io::Result<()> {
        runs::hand_over(plan)
    }
    fn browse(&self, address: &str) -> io::Result<()> {
        runs::browse(address)
    }
}

enum Ask {
    Check,
    Install(String),
    Browse(String),
    Channel(Channel),
}

#[derive(Default)]
struct Shown {
    state: State,
    last: Last,
    beta: bool,
}

fn lock(shown: &Mutex<Shown>) -> std::sync::MutexGuard<'_, Shown> {
    shown.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone)]
pub struct Updates {
    asks: mpsc::Sender<Ask>,
    shown: Arc<Mutex<Shown>>,
    work: PathBuf,
}

pub const CHOSEN: &str = "channel";

impl Updater for Updates {
    fn news(&self) -> News {
        let undone = last_failure(&self.work)
            .filter(|(version, _)| Version::parse(version).ok() > Version::parse(VERSION).ok())
            .map(|(version, installed)| Undone { version, installed });
        let shown = lock(&self.shown);
        let stage = match &shown.state {
            State::Idle => Stage::Idle,
            State::Checking => Stage::Checking,
            State::Downloading(version) => Stage::Downloading(version.clone()),
            State::Ready(offer, _) => Stage::Ready(offer.version.to_string()),
            State::Portable(version) => Stage::Portable(version.clone()),
            State::Installing(version) => Stage::Installing(version.clone()),
        };
        News { stage, beta: shown.beta, last: shown.last.clone(), undone }
    }

    fn pick(&self, version: Option<String>) {
        Updates::pick(self, version);
    }

    fn take_betas(&self, on: bool) -> Result<(), String> {
        let (channel, word) = if on { (Channel::Beta, "beta") } else { (Channel::Stable, "stable") };
        std::fs::create_dir_all(&self.work)
            .and_then(|()| std::fs::write(self.work.join(CHOSEN), word))
            .map_err(|error| error.to_string())?;
        lock(&self.shown).beta = on;
        let _ = self.asks.send(Ask::Channel(channel));
        Ok(())
    }
}

impl Updates {
    pub fn start(setup: Setup, outside: impl Outside) -> io::Result<Self> {
        let (asks, asked) = mpsc::channel();
        let shown = Arc::new(Mutex::new(Shown { beta: setup.channel == Channel::Beta, ..Shown::default() }));
        let work = setup.work.clone();
        let mut desk = Desk { setup, outside, shown: Arc::clone(&shown), failures: 0 };
        let run = move || {
            if !desk.settle() {
                return;
            }
            if let Some(setback) = news_of_failure(&desk.setup.work) {
                desk.outside.say(match (setback.short, setback.kept) {
                    _ if setback.stuck => Said::DataStays(setback.version),
                    (Some(short), _) => Said::NoBackup(setback.version, short.div_ceil(1 << 20)),
                    (None, Some(aside)) => Said::PutBack(setback.version, aside.display().to_string()),
                    (None, None) => Said::NotUpdated(setback.version),
                });
            }
            let mut next = Instant::now() + desk.setup.first;
            loop {
                match asked.recv_timeout(next.saturating_duration_since(Instant::now())) {
                    Ok(ask) => {
                        if let Some(wait) = desk.picked(ask) {
                            next = Instant::now() + wait;
                        }
                        if matches!(desk.state(), State::Installing(_)) {
                            return;
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => next = Instant::now() + desk.look(false),
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        };
        std::thread::Builder::new().name("updates".into()).spawn(run)?;
        Ok(Self { asks, shown, work })
    }

    pub fn state(&self) -> State {
        lock(&self.shown).state.clone()
    }

    pub fn waiting(&self) -> Option<String> {
        match self.state() {
            State::Ready(offer, _) => Some(offer.version.to_string()),
            State::Portable(version) => Some(version),
            _ => None,
        }
    }

    pub fn pick(&self, version: Option<String>) {
        let ask = match (version, self.state()) {
            (None, State::Idle) => Ask::Check,
            (Some(version), State::Ready(offer, _)) if offer.version.to_string() == version => Ask::Install(version),
            (Some(version), State::Portable(shown)) if shown == version => Ask::Browse(version),
            _ => return,
        };
        let _ = self.asks.send(ask);
    }
}

struct Desk<O> {
    setup: Setup,
    outside: O,
    shown: Arc<Mutex<Shown>>,
    failures: usize,
}

impl<O: Outside> Desk<O> {
    fn settle(&self) -> bool {
        if !waits_to_be_confirmed(&self.setup.work) {
            return true;
        }
        std::thread::sleep(self.setup.settled);
        if !self.outside.ready() {
            return false;
        }
        confirm(&self.setup.work);
        let healthy = self.setup.work.join(app_market::update::HEALTHY);
        if std::fs::read_to_string(healthy).is_ok_and(|version| version == VERSION) {
            self.outside.confirmed();
        }
        !waits_to_be_confirmed(&self.setup.work)
    }

    fn state(&self) -> State {
        lock(&self.shown).state.clone()
    }

    fn set(&self, state: State) {
        lock(&self.shown).state = state;
        self.outside.say(Said::Moved);
    }

    fn end(&self, state: State, last: Last) {
        lock(&self.shown).last = last;
        self.set(state);
    }

    fn turn_to(&mut self, channel: Channel) -> Duration {
        self.setup.channel = channel;
        self.failures = 0;
        self.end(State::Idle, Last::Never);
        self.look(false)
    }

    fn failed(&mut self, before: State, asked: bool, last: Last) -> Duration {
        if let Last::NotChecked(why) | Last::NotDownloaded(why) | Last::NotStarted(why) = &last {
            log::warn!("no update this time: {why}");
        }
        self.end(before, last);
        if asked {
            self.outside.say(Said::NotChecked);
        }
        let wait = AGAIN.get(self.failures).copied().unwrap_or(EVERY);
        self.failures += 1;
        wait
    }

    fn look(&mut self, asked: bool) -> Duration {
        let before = self.state();
        self.set(State::Checking);
        let Some(fetch) = self.outside.fetch() else {
            return self.failed(before, asked, Last::NotChecked("the network is not up".into()));
        };
        let current = Version::parse(VERSION).expect("cargo checks the version");
        let platforms = super::guard::platforms(&self.setup.install, &PLATFORMS);
        let waiting = match &before {
            State::Ready(held, _) => Some(&held.version),
            _ => None,
        };
        let found = check_again(fetch.as_ref(), &self.setup.endpoints, self.setup.channel, &current, platforms, waiting);
        let offer = match found {
            Ok(Some(offer)) => offer,
            Ok(None) => {
                self.failures = 0;
                self.end(State::Idle, Last::Current);
                if asked {
                    self.outside.say(Said::Latest);
                }
                return EVERY;
            }
            Err(error) => return self.failed(before, asked, Last::NotChecked(error)),
        };
        if !self.setup.portable && !super::guard::matches_install(&self.setup.install, &offer) {
            return self.failed(before, asked, Last::NotDownloaded("安装包类型不符 / Wrong installer type".into()));
        }
        let version = offer.version.to_string();
        let known = matches!(&before, State::Ready(held, _) if held.version == offer.version)
            || before == State::Portable(version.clone());
        lock(&self.shown).last = Last::Never;
        if matches!(&before, State::Ready(held, _) if held.version == offer.version && held.signature == offer.signature && held.companions == offer.companions) {
            self.set(before);
            return EVERY;
        }
        if !asked && failed_version(&self.setup.work).as_deref() == Some(version.as_str()) {
            self.set(State::Idle);
            return EVERY;
        }
        if self.setup.portable {
            self.set(State::Portable(version.clone()));
            if asked || !known {
                self.outside.say(Said::Portable(version));
            }
            return EVERY;
        }
        self.set(State::Downloading(version.clone()));
        let folder = self.setup.work.join("download");
        match download(fetch.as_ref(), &offer, &self.setup.endpoints.mirrors, &self.setup.key, &folder) {
            Ok(installer) => {
                self.failures = 0;
                self.set(State::Ready(offer, installer));
                if asked || !known {
                    self.outside.say(Said::Ready(version));
                }
                EVERY
            }
            Err(error) => self.failed(before, asked, Last::NotDownloaded(error)),
        }
    }

    fn install(&self, offer: &Offer, installer: PathBuf) -> Result<(), String> {
        let plan = Plan {
            from: VERSION.to_owned(),
            to: offer.version.to_string(),
            install: self.setup.install.clone(),
            program: self.setup.program.clone(),
            installer,
            work: self.setup.work.clone(),
            waits_for: std::process::id(),
            made_ms: wall_ms(),
            format: DATA_FORMAT,
            give_up: false,
        };
        let _held = self.outside.prepare(offer, &plan)?;
        keep_previous(&plan).map_err(|error| format!("the old version cannot be kept: {error}"))?;
        self.outside.hand_over(&plan).map_err(|error| {
            if let Err(why) = cancel_handoff(&plan) {
                log::error!("the pending update could not be cancelled: {why}");
            }
            format!("the updater cannot be started: {error}")
        })
    }

    fn not_started(&self, state: State, error: String) {
        log::error!("{error}");
        self.end(state, Last::NotStarted(error));
        self.outside.say(Said::NotStarted);
    }

    fn picked(&mut self, ask: Ask) -> Option<Duration> {
        match (ask, self.state()) {
            (_, State::Installing(_)) => {}
            (Ask::Channel(channel), _) => return Some(self.turn_to(channel)),
            (Ask::Check, State::Idle) => {
                self.look(true);
            }
            (Ask::Install(version), State::Ready(offer, installer)) if offer.version.to_string() == version => {
                self.set(State::Installing(version.clone()));
                if let Err(error) = verify(&installer, &offer.signature, &self.setup.key, &version) {
                    self.not_started(State::Idle, error);
                } else if let Err(error) = self.install(&offer, installer.clone()) {
                    self.not_started(State::Ready(offer, installer), error);
                } else {
                    self.outside.say(Said::Leaving);
                }
            }
            (Ask::Browse(version), State::Portable(shown)) if version == shown => {
                if let Err(error) = self.outside.browse(&format!("{RELEASES}{version}")) {
                    log::warn!("the download page does not open: {error}");
                }
            }
            _ => {}
        }
        None
    }
}

#[cfg(test)]
mod tests;
