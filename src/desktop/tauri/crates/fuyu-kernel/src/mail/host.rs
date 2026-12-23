use std::sync::{Arc, OnceLock};

use fuyu_base::user_error::UserError;
use serde_json::Value;

use crate::{
    integration_health::IntegrationHealth,
    runtime::{DefaultHooks, KernelHooks},
};

pub trait MailHost: Send + Sync {
    fn banner_allowed(&self) -> bool {
        true
    }

    fn island_banner_visible(&self) -> bool {
        false
    }

    fn computer_online(&self) -> bool {
        true
    }

    fn emit(&self, _event: &str, _payload: Value) {}

    fn on_health(&self, _email: &str, _active: bool, _health: IntegrationHealth) {}

    fn on_arrival(&self, _email: String, _message_id: String, _sender: String, _subject: String) {}

    fn on_cleared(&self, _email: &str) {}

    fn on_config_changed(&self) {}
}

struct NoHost;

impl MailHost for NoHost {}

static HOOKS: OnceLock<Arc<dyn KernelHooks>> = OnceLock::new();
static HOST: OnceLock<Arc<dyn MailHost>> = OnceLock::new();

pub fn install(hooks: Arc<dyn KernelHooks>, host: Arc<dyn MailHost>) {
    let _ = HOOKS.set(hooks);
    let _ = HOST.set(host);
}

pub(crate) fn host() -> &'static dyn MailHost {
    static FALLBACK: NoHost = NoHost;
    match HOST.get() {
        Some(host) => host.as_ref(),
        None => &FALLBACK,
    }
}

fn hooks() -> &'static dyn KernelHooks {
    static FALLBACK: DefaultHooks = DefaultHooks;
    match HOOKS.get() {
        Some(hooks) => hooks.as_ref(),
        None => &FALLBACK,
    }
}

pub(crate) fn read_secret(email: &str) -> Result<Option<String>, UserError> {
    hooks().read_mail_secret(email)
}

pub(crate) fn save_secret(email: &str, secret: &str) -> Result<(), UserError> {
    hooks().save_mail_secret(email, secret)
}

pub(crate) fn delete_secret(email: &str) -> Result<(), UserError> {
    hooks().delete_mail_secret(email)
}
