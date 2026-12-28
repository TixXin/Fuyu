use std::{sync::Arc, time::Duration};

use app_system_base::{
    Error,
    contract::{BoxFuture, Caller, Failure},
    reply::{owner, reply, within_time},
};
use fuyu_system_desktop::apps::{Activate, App, Apps as Contract, Info, Installed, Launch};

use super::{Apps, installed::Library};

const LISTING: Duration = Duration::from_secs(30);
const STARTING: Duration = Duration::from_secs(120);

pub struct AppsService {
    pub apps: Arc<Apps>,
    pub library: Arc<Library>,
}

impl Contract for AppsService {
    fn info(&self, caller: Caller, path: String) -> BoxFuture<'_, Result<Info, Failure>> {
        let library = Arc::clone(&self.library);
        let who = owner(&caller).to_owned();
        Box::pin(async move {
            let mut info = within_time(LISTING, move || library.info(&who, &path)).await?;
            if let Some(icon) = &self.apps.icon {
                info.icon = icon(caller, info.path.clone()).await;
            }
            Ok(info)
        })
    }

    fn front(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Option<App>, Failure>> {
        reply(Ok(self.apps.front()))
    }

    fn installed(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Vec<Installed>, Failure>> {
        let library = Arc::clone(&self.library);
        within_time(LISTING, move || library.installed())
    }

    fn launch(&self, caller: Caller, request: Launch) -> BoxFuture<'_, Result<(), Failure>> {
        if !request.files.is_empty() && !caller.by_user {
            return reply(Err(Error::unsupported("opening files needs a user action")));
        }
        let library = Arc::clone(&self.library);
        let who = owner(&caller).to_owned();
        within_time(STARTING, move || library.launch(&who, &request.path, &request.files))
    }

    fn activate(&self, caller: Caller, request: Activate) -> BoxFuture<'_, Result<(), Failure>> {
        if !caller.by_user {
            return reply(Err(Error::unsupported("a user action is required")));
        }
        let library = Arc::clone(&self.library);
        let who = owner(&caller).to_owned();
        within_time(STARTING, move || library.activate(&who, &request.path))
    }
}
