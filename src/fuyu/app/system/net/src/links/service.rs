use fuyu_system_base::{BoxFuture, Caller, Failure, Out};
use fuyu_system_net::links::{
    Close, Dial, HangUp, Happened, Hold, Links as Contract, Listen, Listening, Send,
};

use super::Links;

type Reply<'a, T> = BoxFuture<'a, Result<T, Failure>>;

pub struct LinksService(pub Links);

fn owner(caller: &Caller) -> &str {
    caller.plugin().unwrap_or("")
}

impl LinksService {
    pub fn happened(
        &self,
        caller: &Caller,
        out: Out<Happened>,
    ) -> BoxFuture<'static, Result<(), Failure>> {
        let book = std::sync::Arc::clone(&self.0.book);
        let who = owner(caller).to_owned();
        let hearing = book.hearing.listen(&who, out);
        Box::pin(async move {
            let begun = async {
                book.flush(&who);
                book.hears.notify_waiters();
                Ok(())
            };
            tokio::try_join!(biased; hearing, begun).map(drop)
        })
    }
}

impl Contract for LinksService {
    fn listen(&self, caller: Caller, listen: Listen) -> Reply<'_, Listening> {
        Box::pin(async move { self.0.listen(owner(&caller), listen).await })
    }

    fn unlisten(&self, caller: Caller, (): ()) -> Reply<'_, ()> {
        Box::pin(async move {
            self.0.unlisten(owner(&caller)).await;
            Ok(())
        })
    }

    fn dial(&self, caller: Caller, dial: Dial) -> Reply<'_, ()> {
        Box::pin(async move { self.0.dial(owner(&caller), dial) })
    }

    fn hang_up(&self, caller: Caller, hang_up: HangUp) -> Reply<'_, ()> {
        Box::pin(async move {
            self.0.hang_up(owner(&caller), &hang_up);
            Ok(())
        })
    }

    fn send(&self, caller: Caller, send: Send) -> Reply<'_, ()> {
        Box::pin(async move { self.0.send(owner(&caller), send).await })
    }

    fn hold(&self, caller: Caller, hold: Hold) -> Reply<'_, ()> {
        Box::pin(async move { self.0.hold(owner(&caller), hold) })
    }

    fn close(&self, caller: Caller, close: Close) -> Reply<'_, ()> {
        Box::pin(async move { self.0.close(owner(&caller), &close) })
    }

    fn list(&self, caller: Caller, (): ()) -> Reply<'_, Vec<u64>> {
        Box::pin(async move { Ok(self.0.list(owner(&caller))) })
    }
}
