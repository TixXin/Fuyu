use std::sync::Arc;

use app_system_base::{
    Error,
    contract::{BoxFuture, Caller, Failure},
    reply::{in_background, reply},
};
use fuyu_system_integration::notify::{Allowed, Notify as Contract, Sender};

use super::Notifications;

pub struct NotifyService(pub Arc<Notifications>);

impl Contract for NotifyService {
    fn access(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Allowed, Failure>> {
        let notifications = Arc::clone(&self.0);
        in_background(move || notifications.access())
    }

    fn ask(&self, caller: Caller, _: ()) -> BoxFuture<'_, Result<Allowed, Failure>> {
        if !caller.by_user {
            return reply(Err(Error::unsupported(
                "the user can only be asked after pressing something for it",
            )));
        }
        let notifications = Arc::clone(&self.0);
        in_background(move || notifications.ask())
    }

    fn senders(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Vec<Sender>, Failure>> {
        let notifications = Arc::clone(&self.0);
        in_background(move || notifications.senders())
    }
}
