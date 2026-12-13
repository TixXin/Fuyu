use std::sync::Arc;

use fuyu_base::user_error::UserError;

use crate::runtime::KernelHooks;

pub fn install(hooks: Arc<dyn KernelHooks>) {
    crate::shell_hooks::install(hooks);
}

fn current() -> &'static dyn KernelHooks {
    crate::shell_hooks::current()
}

pub(super) fn apply_proxy(builder: reqwest::ClientBuilder) -> Result<reqwest::ClientBuilder, UserError> {
    crate::system::proxy::apply_reqwest(builder)
}

pub(super) fn snapshot_updated(snapshot: &super::snapshot::CalendarSnapshot, sources: &[super::sources::CalendarSource]) {
    current().calendar_snapshot_updated(snapshot, sources);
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
