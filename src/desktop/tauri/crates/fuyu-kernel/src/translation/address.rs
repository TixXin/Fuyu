use fuyu_base::user_error::UserError;

use super::provider::Provider;

pub fn no_address(provider: &Provider) -> UserError {
    let name = provider.name;
    UserError::new("translation.noAddress", format!("Fill in the address of {name} in Settings > AI services first.")).arg("service", name)
}

pub fn stored_or(provider: &Provider, given: Option<&str>, stored: impl FnOnce() -> Result<Option<String>, UserError>) -> Result<Option<String>, UserError> {
    if !provider.needs_address() || given.is_some() {
        return Ok(given.map(str::to_owned));
    }
    stored()?.map(Some).ok_or_else(|| no_address(provider))
}
