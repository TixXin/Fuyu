use std::sync::Arc;

use app_system_base::{
    contract::{BoxFuture, Caller, Failure},
    reply::reply,
};
use fuyu_system_desktop::apps::{App, Apps as Contract};

use super::Apps;

pub struct AppsService(pub Arc<Apps>);

impl Contract for AppsService {
    fn front(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Option<App>, Failure>> {
        reply(Ok(self.0.front()))
    }
}
