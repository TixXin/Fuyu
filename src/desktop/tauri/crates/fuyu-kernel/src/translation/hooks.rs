use std::sync::OnceLock;

use fuyu_base::user_error::UserError;

use super::provider::Provider;

pub struct Hooks {
    pub apply_proxy: fn(reqwest::ClientBuilder) -> Result<reqwest::ClientBuilder, UserError>,
    pub read_secret: fn(&Provider) -> Result<Option<String>, UserError>,
    pub has_secret: fn(&Provider) -> Result<bool, UserError>,
    pub stored_address: fn() -> Result<Option<String>, UserError>,
}

static HOOKS: OnceLock<Hooks> = OnceLock::new();

pub fn install(hooks: Hooks) {
    let _ = HOOKS.set(hooks);
}

pub fn apply_proxy(client: reqwest::ClientBuilder) -> Result<reqwest::ClientBuilder, UserError> {
    match HOOKS.get() {
        Some(hooks) => (hooks.apply_proxy)(client),
        None => Ok(client),
    }
}

pub fn read_secret(provider: &Provider) -> Result<Option<String>, UserError> {
    match HOOKS.get() {
        Some(hooks) => (hooks.read_secret)(provider),
        None => Ok(None),
    }
}

pub fn has_secret(provider: &Provider) -> Result<bool, UserError> {
    match HOOKS.get() {
        Some(hooks) => (hooks.has_secret)(provider),
        None => Ok(false),
    }
}

pub fn stored_address() -> Result<Option<String>, UserError> {
    match HOOKS.get() {
        Some(hooks) => (hooks.stored_address)(),
        None => Ok(None),
    }
}
