use std::{sync::Arc, time::Duration};

use app_system_base::{
    contract::{BoxFuture, Caller, Failure},
    reply::{owner, reply, within_time},
};
use fuyu_system_desktop::apps::{App, Apps as Contract, Installed, Launch};

use super::{Apps, installed::Library};

const LISTING: Duration = Duration::from_secs(30);
const STARTING: Duration = Duration::from_secs(120);

pub struct AppsService {
    pub apps: Arc<Apps>,
    pub library: Arc<Library>,
}

impl Contract for AppsService {
    fn front(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Option<App>, Failure>> {
        reply(Ok(self.apps.front()))
    }

    fn installed(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Vec<Installed>, Failure>> {
        let library = Arc::clone(&self.library);
        within_time(LISTING, move || library.installed())
    }

    fn launch(&self, caller: Caller, request: Launch) -> BoxFuture<'_, Result<(), Failure>> {
        let library = Arc::clone(&self.library);
        let who = owner(&caller).to_owned();
        within_time(STARTING, move || library.launch(&who, &request.path))
    }
}
