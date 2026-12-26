use std::sync::Arc;

use app_system_base::{
    contract::{BoxFuture, Caller, Failure},
    reply::{in_background, owner, reply},
};
use fuyu_system_capture::pick::{Finish, LongShot, Open, Opened, Patching, Redact, ScreenPick as Contract};

use super::Picks;

pub struct ScreenPickService(pub Arc<Picks>);

impl Contract for ScreenPickService {
    fn open(&self, caller: Caller, request: Open) -> BoxFuture<'_, Result<Opened, Failure>> {
        let picks = Arc::clone(&self.0);
        in_background(move || picks.open(owner(&caller), request))
    }

    fn long(&self, caller: Caller, request: LongShot) -> BoxFuture<'_, Result<Opened, Failure>> {
        let picks = Arc::clone(&self.0);
        in_background(move || picks.long(owner(&caller), request))
    }

    fn redact(&self, caller: Caller, request: Redact) -> BoxFuture<'_, Result<(), Failure>> {
        reply(self.0.redact(owner(&caller), request))
    }

    fn patch(&self, caller: Caller, request: Patching) -> BoxFuture<'_, Result<(), Failure>> {
        reply(self.0.patch(owner(&caller), request))
    }

    fn finish(&self, caller: Caller, request: Finish) -> BoxFuture<'_, Result<(), Failure>> {
        reply(self.0.finish(owner(&caller), request))
    }
}
