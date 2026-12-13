use std::sync::{Arc, OnceLock};

use fuyu_base::user_error::UserError;

use crate::runtime::{DefaultHooks, KernelHooks};

static HOOKS: OnceLock<Arc<dyn KernelHooks>> = OnceLock::new();

pub fn install(hooks: Arc<dyn KernelHooks>) {
    let _ = HOOKS.set(hooks);
}

fn current() -> &'static dyn KernelHooks {
    static FALLBACK: DefaultHooks = DefaultHooks;
    match HOOKS.get() {
        Some(hooks) => hooks.as_ref(),
        None => &FALLBACK,
    }
}

pub(super) fn apply_proxy(builder: reqwest::ClientBuilder) -> Result<reqwest::ClientBuilder, UserError> {
    current().apply_proxy(builder)
}

pub(super) fn read_secret(id: &str) -> Result<Option<String>, UserError> {
    current().read_calendar_secret(id)
}

pub(super) fn save_secret(id: &str, secret: &str) -> Result<(), UserError> {
    current().save_calendar_secret(id, secret)
}

pub(super) fn delete_secret(id: &str) -> Result<(), UserError> {
    current().delete_calendar_secret(id)
}
