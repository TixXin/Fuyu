use std::sync::Arc;

use app_system_base::{
    Error, oneshot,
    contract::{BoxFuture, Caller, Failure},
    reply::{in_background, owner, reply},
};
use fuyu_system_integration::notify::{Allowed, Notify as Contract, Post, Quiet, Sender};

use super::Notifications;

pub struct NotifyService(pub Arc<Notifications>);

impl NotifyService {
    fn put(&self, caller: Caller, post: Post, update: bool) -> BoxFuture<'_, Result<(), Failure>> {
        let host = Arc::clone(&self.0);
        Box::pin(async move {
            let (check, live) = oneshot::channel::<()>();
            let result = in_background(move || {
                host.posting()?.put(owner(&caller), post, update, caller.by_user, &host.tracer, || check.is_abandoned())
            }).await;
            drop(live);
            result
        })
    }
}

impl Contract for NotifyService {
    fn show(&self, caller: Caller, post: Post) -> BoxFuture<'_, Result<(), Failure>> {
        self.put(caller, post, false)
    }

    fn update(&self, caller: Caller, post: Post) -> BoxFuture<'_, Result<(), Failure>> {
        self.put(caller, post, true)
    }

    fn close(&self, caller: Caller, id: String) -> BoxFuture<'_, Result<bool, Failure>> {
        let host = Arc::clone(&self.0);
        in_background(move || host.posting()?.close(owner(&caller), id))
    }

    fn quiet_state(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Quiet, Failure>> {
        let host = Arc::clone(&self.0);
        in_background(move || host.posting()?.state())
    }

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
