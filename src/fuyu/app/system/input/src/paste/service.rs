use std::sync::Arc;

use app_system_base::{
    contract::{BoxFuture, Caller, Failure},
    reply::{in_background, owner},
};
use fuyu_system_input::paste::{Paste, Pasted, Pasting as Contract};

use super::{Desk, Leave, Paster};

pub struct PasteService<D> {
    pub paster: Arc<Paster<D>>,
    pub leave: Leave,
}

impl<D: Desk> Contract for PasteService<D> {
    fn paste(&self, caller: Caller, request: Paste) -> BoxFuture<'_, Result<Pasted, Failure>> {
        let left = (self.leave)(owner(&caller));
        let paster = Arc::clone(&self.paster);
        Box::pin(async move {
            if !left.await {
                return Ok(Pasted::NoTarget);
            }
            in_background(move || Ok(paster.send(request.enter))).await
        })
    }
}
