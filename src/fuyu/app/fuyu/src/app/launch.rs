use std::sync::Arc;

use app_shell_settings::Desk as SettingsDesk;
use futures::channel::mpsc::UnboundedSender;

use super::{Event, Running, tray};
use crate::{
    engine::{Engine, Setup},
    old, old_desktop,
    permissions::Grants,
    phones::Allowed,
    places::Places,
    plugin_secrets::Keychain,
    proxy::Password,
    tastes::Tastes,
};

pub(super) fn preferences(opening: Places, preferences: UnboundedSender<Event>) -> (Tastes, bool, bool) {
    let returning = opening.settings().is_file() || opening.engine().join("board.json").is_file()
        || opening.data.join(crate::bundled::RECORD).is_file() || old::home().is_some()
        || opening.fresh_plugins().is_some();
    let tastes = Tastes::open(opening.settings(), preferences);
    old::bring_island(tastes.kept());
    old_desktop::bring(tastes.kept());
    let off = tastes.kept().get::<bool>(tray::OFF).ok().flatten().unwrap_or(false);
    (tastes, returning, off)
}

pub(super) fn start_engine(engine: &Running, setup: Setup, settings: Arc<SettingsDesk>) {
    let running = Arc::clone(engine);
    let (changed, events) = (Arc::clone(&setup.changed), setup.events.clone());
    let failure = events.clone();
    let work = move || match Engine::start(setup) {
        Ok(engine) => {
            settings.ready(engine.kernel());
            if let Some(secrets) = engine.secrets() {
                settings.secrets_ready(Arc::new(Keychain(secrets.clone())));
                settings.passwords_ready(Arc::new(Password { secrets, events: events.clone() }));
            }
            if let Some(stall) = engine.stall() {
                settings.market_ready(Arc::new(stall));
            }
            settings.phones_ready(Arc::new(Allowed(engine.phones())));
            settings.permissions_ready(Arc::new(Grants(engine.permissions())));
            drop(running.set(engine));
            changed();
        }
        Err(error) => {
            log::error!("plugins cannot run: {error}");
            drop(events.unbounded_send(Event::PluginsFailed));
        }
    };
    if let Err(error) = std::thread::Builder::new().name("engine-start".into()).spawn(work) {
        log::error!("plugins cannot run: {error}");
        drop(failure.unbounded_send(Event::PluginsFailed));
    }
}
