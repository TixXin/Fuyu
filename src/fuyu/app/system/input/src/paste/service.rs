use std::sync::Arc;

use app_system_base::{
    Error,
    contract::{BoxFuture, Caller, Failure},
    reply::{in_background, owner},
};
use fuyu_system_input::paste::{App, Paste, PasteTo, Pasted, Pasting as Contract, WindowKey};

use super::{Desk, Leave, Paster, Target};

pub struct PasteService<D> {
    pub paster: Arc<Paster<D>>,
    pub leave: Leave,
    pub target: Target,
}

fn require_user(caller: &Caller, what: &str) -> Result<(), Failure> {
    if caller.by_user {
        Ok(())
    } else {
        Err(Error::unsupported(what).into())
    }
}

impl<D: Desk> Contract for PasteService<D> {
    fn paste(&self, caller: Caller, request: Paste) -> BoxFuture<'_, Result<Pasted, Failure>> {
        let left = (self.leave)(owner(&caller), caller.by_user);
        let paster = Arc::clone(&self.paster);
        Box::pin(async move {
            if !left.await {
                return Ok(Pasted::NoTarget);
            }
            in_background(move || Ok(paster.send(request.enter))).await
        })
    }

    fn target(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Option<App>, Failure>> {
        let target = Arc::clone(&self.target);
        Box::pin(async move { in_background(move || Ok(target())).await })
    }

    fn paste_to(&self, caller: Caller, request: PasteTo) -> BoxFuture<'_, Result<Pasted, Failure>> {
        if let Err(failure) =
            require_user(&caller, "pasting into a target window requires a user action")
        {
            return Box::pin(async { Err(failure) });
        }
        if request.text.is_empty() || request.text.contains('\0') {
            return Box::pin(async {
                Err(Error::invalid("text must not be empty or contain NUL").into())
            });
        }
        if request.window == 0 {
            return Box::pin(async { Ok(Pasted::NoTarget) });
        }
        let left = (self.leave)(owner(&caller), caller.by_user);
        let paster = Arc::clone(&self.paster);
        Box::pin(async move {
            let _ = left.await;
            in_background(move || Ok(paster.paste_to(&request))).await
        })
    }

    fn send_key(
        &self,
        caller: Caller,
        request: WindowKey,
    ) -> BoxFuture<'_, Result<Pasted, Failure>> {
        if let Err(failure) =
            require_user(&caller, "sending a key to a window requires a user action")
        {
            return Box::pin(async { Err(failure) });
        }
        if request.window == 0 {
            return Box::pin(async { Ok(Pasted::NoTarget) });
        }
        let left = (self.leave)(owner(&caller), caller.by_user);
        let paster = Arc::clone(&self.paster);
        Box::pin(async move {
            let _ = left.await;
            in_background(move || Ok(paster.send_key(request))).await
        })
    }
}
