use std::sync::Arc;

use serde_json::{Map, Value};

use crate::builtins::{Background, BuiltinRegistry};

pub(crate) const PLUGIN_ID: &str = "local-api";
pub(crate) const SERVER: &str = "server";
pub(crate) const ALLOW_WRITE: &str = "allowWrite";
pub(crate) const ALLOW_NOTIFY: &str = "allowNotify";
pub(crate) const ALLOW_ACTIVITIES: &str = "allowActivities";

pub(super) fn allow_write(config: &Map<String, Value>) -> bool {
    config.get(ALLOW_WRITE).and_then(Value::as_bool).unwrap_or(false)
}

pub(super) fn allow_notify(config: &Map<String, Value>) -> bool {
    config.get(ALLOW_NOTIFY).and_then(Value::as_bool).unwrap_or(false)
}

pub(super) fn allowed(config: &Map<String, Value>) -> super::Allowed {
    super::Allowed {
        write: allow_write(config),
        notify: allow_notify(config),
        activities: config.get(ALLOW_ACTIVITIES).and_then(Value::as_bool).unwrap_or(false),
    }
}

struct Server;

impl Background for Server {
    fn start(&self) -> Result<(), String> {
        let config = super::service()?.env.builtins.config(PLUGIN_ID);
        super::start(allowed(&config)).map(|_| ())
    }

    fn stop(&self) {
        if let Err(error) = super::stop() {
            eprintln!("the local API did not note that it stopped: {error}");
        }
    }

    fn running(&self) -> bool {
        super::server::running_port().is_some()
    }

    fn configure(&self, config: &Map<String, Value>) {
        if let Err(error) = super::set_allowed(allowed(config)) {
            eprintln!("the local API did not take the new settings: {error}");
        }
    }
}

pub(super) fn init(builtins: &BuiltinRegistry) {
    if let Err(error) = builtins.register(PLUGIN_ID, SERVER, Arc::new(Server)) {
        eprintln!("the local API is unavailable: {error}");
    }
}
