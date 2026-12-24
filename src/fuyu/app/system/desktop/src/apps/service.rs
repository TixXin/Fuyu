use std::sync::Arc;

use app_system_base::{
    Error,
    contract::{BoxFuture, Caller, Failure},
    reply::reply,
};
use fuyu_system_desktop::apps::{App, Apps as Contract, Installed, Launch};

use super::Apps;

pub struct AppsService(pub Arc<Apps>);

impl Contract for AppsService {
    fn front(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Option<App>, Failure>> {
        reply(Ok(self.0.front()))
    }

    fn installed(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Vec<Installed>, Failure>> {
        reply(Err(Error::unsupported("not written yet")))
    }

    fn launch(&self, _: Caller, _: Launch) -> BoxFuture<'_, Result<(), Failure>> {
        reply(Err(Error::unsupported("not written yet")))
    }
}
