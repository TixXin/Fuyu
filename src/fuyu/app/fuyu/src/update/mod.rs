#[cfg_attr(windows, path = "runs/win.rs")]
#[cfg_attr(target_os = "macos", path = "runs/mac.rs")]
mod runs;
mod desk;
mod guard;
#[allow(dead_code)]
pub mod legacy;
mod setup;
mod wire;
#[cfg(all(test, windows))]
mod tests;

pub use desk::{Outside, Said, State, Updates};

use desk::CHOSEN;
use setup::home_of;
pub use setup::{Setup, VERSION};
pub use wire::Wire;

use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock, mpsc},
};

use app_market::{
    backup::Trouble,
    update::{CLOSED, Fetch, Resume, TurnBack, finish},
};
use app_migrate::{keys::UPDATE_CHANNEL, settings};
use app_sandbox::Sandbox;
use futures::channel::mpsc::UnboundedSender;

pub const DATA_FORMAT: u32 = 1;

use crate::{
    app::{Event, Running},
    backup, journal, old,
};

struct InApp {
    engine: Running,
    started: mpsc::Receiver<()>,
    events: UnboundedSender<Event>,
    sandbox: Arc<Sandbox>,
}

impl Outside for InApp {
    fn ready(&self) -> bool {
        let (reply, heard) = mpsc::channel();
        self.started.recv().is_ok() && self.events.unbounded_send(Event::UpdateProbe(reply)).is_ok() && heard.recv().is_ok()
    }

    fn fetch(&self) -> Option<Box<dyn Fetch>> {
        let net = self.engine.get()?.network()?;
        Some(Box::new(Wire(net)))
    }

    fn say(&self, said: Said) {
        let _ = self.events.unbounded_send(Event::Update(said));
    }

    fn prepare(&self, offer: &app_market::update::Offer, plan: &app_market::update::Plan) -> Result<Option<guard::Held>, String> {
        let engine = self.engine.get().ok_or("主程序还在启动 / Fuyu is starting")?;
        guard::prepare(engine, offer, plan).map(Some)
    }

    fn confirmed(&self) {
        self.sandbox.set_on_trial(false);
    }
}

fn chosen_before() -> Option<String> {
    match settings::read(&old::home()?) {
        Ok(settings::State::Loaded(document)) => document.keys().remove(UPDATE_CHANNEL),
        _ => None,
    }
}

pub fn start(
    data: &Path,
    engine: Running,
    started: mpsc::Receiver<()>,
    events: UnboundedSender<Event>,
    sandbox: Arc<Sandbox>,
) -> Option<Updates> {
    let program = std::env::current_exe().ok()?;
    let work = data.join("update");
    let chosen = std::fs::read_to_string(work.join(CHOSEN)).ok().or_else(chosen_before);
    let setup = Setup::of(&program, &work, chosen.as_deref())?;
    let updates = Updates::start(setup, InApp { engine, started, events, sandbox });
    updates.inspect_err(|error| log::error!("Fuyu will not update itself: {error}")).ok()
}

fn work(data: &Path) -> PathBuf {
    data.join("update")
}

static ON_TRIAL: OnceLock<PathBuf> = OnceLock::new();

fn closing_note(data: &Path, watched: bool) -> Option<PathBuf> {
    let work = work(data);
    (watched && waits_to_be_confirmed(&work)).then(|| work.join(CLOSED))
}

pub fn note_a_trial(data: &Path, watched: bool) {
    if let Some(note) = closing_note(data, watched) {
        let _ = ON_TRIAL.set(note);
    }
}

pub fn closes_by_itself() {
    if let Some(note) = ON_TRIAL.get() {
        let _ = std::fs::write(note, VERSION);
    }
}

pub fn stays_open() {
    if let Some(note) = ON_TRIAL.get() {
        let _ = std::fs::remove_file(note);
    }
}

pub fn resume(data: &Path) -> bool {
    let Ok(program) = std::env::current_exe() else { return true };
    let Some((install, _)) = home_of(&program, cfg!(target_os = "macos")) else { return true };
    match app_market::update::resume(&work(data), VERSION, &install, DATA_FORMAT, std::process::id()) {
        Resume::Open => true,
        Resume::Stop => {
            log::error!("the interrupted update is not resolved, Fuyu stays closed");
            false
        }
        Resume::HandBack(plan) => {
            log::warn!("{} did not stay up, going back to {}", plan.to, plan.from);
            let handed = runs::hand_over(&plan);
            if let Err(error) = handed {
                log::error!("the updater cannot be started: {error}");
            }
            false
        }
    }
}

pub enum Untouched {
    Carry,
    Close { unsaid: Option<u64> },
}

pub fn keep_data_safe(data: &Path) -> Untouched {
    let work = work(data);
    let Err(trouble) = app_market::update::safe_to_change(&work, VERSION, DATA_FORMAT, &backup::room) else {
        return Untouched::Carry;
    };
    log::error!("the data cannot be backed up and this version would change it, going back: {trouble}");
    let short = match trouble {
        Trouble::NoRoom { short } => short,
        _ => 0,
    };
    let alone = match app_market::update::turn_back(&work, short, std::process::id()) {
        TurnBack::Watched => false,
        TurnBack::Alone => true,
        TurnBack::HandBack(plan) => {
            let handed = runs::hand_over(&plan);
            handed.inspect_err(|error| log::error!("the updater cannot be started: {error}")).is_err()
        }
    };
    Untouched::Close { unsaid: alone.then(|| short.div_ceil(1 << 20)) }
}

pub fn waits_to_be_confirmed(work: &Path) -> bool {
    app_market::update::waits_to_be_confirmed(work, VERSION)
}

fn confirm(work: &Path) {
    if let Err(error) = app_market::update::confirm(work, VERSION) {
        log::warn!("the update is not marked as working: {error}");
    }
}

fn checkpoint(plan: &app_market::update::Plan) -> std::io::Result<()> {
    app_market::update::checkpoint(plan, &backup::room).map_err(|error| {
        log::error!("the update stopped before installation: {error}");
        std::io::Error::other(error.to_string())
    })
}

pub fn watch(at: &Path) -> bool {
    let Some(plan) = at.parent().and_then(app_market::update::pending) else { return false };
    let _ = journal::start(&plan.work.join("update.log"));
    log::info!("updating from {} to {}", plan.from, plan.to);
    let outcome = finish(&plan, &runs::Here);
    log::info!("the update ended as {outcome:?}");
    log::logger().flush();
    true
}
