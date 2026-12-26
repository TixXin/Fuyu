use fuyu_system_base::{BoxFuture, Caller, Failure};
use fuyu_system_net::tls::{
    Close, Connect, Connected, Got, Keep, Kept, Read, Tls as Contract, Write,
};

use super::Tls;

type Reply<'a, T> = BoxFuture<'a, Result<T, Failure>>;

pub struct TlsService(pub Tls);

fn owner(caller: &Caller) -> &str {
    caller.plugin().unwrap_or("")
}

impl Contract for TlsService {
    fn connect(&self, caller: Caller, request: Connect) -> Reply<'_, Connected> {
        Box::pin(async move { self.0.connect(owner(&caller), request).await })
    }

    fn read(&self, caller: Caller, request: Read) -> Reply<'_, Got> {
        Box::pin(async move { self.0.read(owner(&caller), request).await })
    }

    fn write(&self, caller: Caller, request: Write) -> Reply<'_, ()> {
        Box::pin(async move { self.0.write(owner(&caller), request).await })
    }

    fn keep(&self, caller: Caller, request: Keep) -> Reply<'_, Kept> {
        Box::pin(async move { self.0.keep(owner(&caller), request).await })
    }

    fn close(&self, caller: Caller, request: Close) -> Reply<'_, ()> {
        Box::pin(async move {
            self.0.close(owner(&caller), request);
            Ok(())
        })
    }
}
