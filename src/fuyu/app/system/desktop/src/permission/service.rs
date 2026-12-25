use std::{sync::Arc, time::Duration};

use app_system_base::{
    contract::{BoxFuture, Caller, Failure},
    reply::within_time,
};
use fuyu_system_desktop::permission::{About, OsPermission as Contract, Page, State};

use super::Permissions;

const BUDGET: Duration = Duration::from_secs(5);

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

pub struct PermissionService(pub Arc<Permissions>);

impl Contract for PermissionService {
    fn state(&self, _: Caller, about: About) -> Answer<'_, State> {
        let permissions = Arc::clone(&self.0);
        within_time(BUDGET, move || {
            permissions.state(&about.name, about.target.as_deref())
        })
    }

    fn open_settings(&self, _: Caller, page: Page) -> Answer<'_, ()> {
        let permissions = Arc::clone(&self.0);
        within_time(BUDGET, move || permissions.open_settings(&page.name))
    }
}
