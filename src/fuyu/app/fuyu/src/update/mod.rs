#[cfg_attr(windows, path = "runs/win.rs")]
#[cfg_attr(target_os = "macos", path = "runs/mac.rs")]
mod runs;
mod desk;
mod setup;
mod wire;

pub use desk::{Outside, Said, State, Updates};

use desk::CHOSEN;
pub use setup::{Setup, VERSION};
pub use wire::Wire;

use std::path::Path;

use app_market::update::{Fetch, HEALTHY, PENDING, Plan, finish};
use app_migrate::{keys::UPDATE_CHANNEL, settings};
use futures::channel::mpsc::UnboundedSender;

use crate::{
    app::{Event, Running},
    journal, old,
};

struct InApp {
    engine: Running,
    events: UnboundedSender<Event>,
}

impl Outside for InApp {
    fn fetch(&self) -> Option<Box<dyn Fetch>> {
        let net = self.engine.get()?.network()?;
        Some(Box::new(Wire(net)))
    }

    fn say(&self, said: Said) {
        let _ = self.events.unbounded_send(Event::Update(said));
    }
}

fn chosen_before() -> Option<String> {
    match settings::read(&old::home()?) {
        Ok(settings::State::Loaded(document)) => document.keys().remove(UPDATE_CHANNEL),
        _ => None,
    }
}

pub fn start(data: &Path, engine: Running, events: UnboundedSender<Event>) -> Option<Updates> {
    let program = std::env::current_exe().ok()?;
    let work = data.join("update");
    let chosen = std::fs::read_to_string(work.join(CHOSEN)).ok().or_else(chosen_before);
    let setup = Setup::of(&program, &work, chosen.as_deref())?;
    let started = Updates::start(setup, InApp { engine, events });
    started.inspect_err(|error| log::error!("Fuyu will not update itself: {error}")).ok()
}

pub fn waits_to_be_confirmed(work: &Path) -> bool {
    pending(&work.join(PENDING)).is_some_and(|plan| plan.to == VERSION)
}

pub fn confirm(work: &Path) {
    if waits_to_be_confirmed(work)
        && let Err(error) = std::fs::write(work.join(HEALTHY), VERSION)
    {
        log::warn!("the update is not marked as working: {error}");
    }
}

fn pending(at: &Path) -> Option<Plan> {
    serde_json::from_slice(&std::fs::read(at).ok()?).ok()
}

pub fn watch(at: &Path) -> bool {
    let Some(plan) = pending(at) else { return false };
    let _ = journal::start(&plan.work.join("update.log"));
    log::info!("updating from {} to {}", plan.from, plan.to);
    let outcome = finish(&plan, &runs::Here);
    log::info!("the update ended as {outcome:?}");
    log::logger().flush();
    true
}
