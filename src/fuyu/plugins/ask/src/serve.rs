use fuyu_contracts_ai::ask::{Open, QuickAsk};
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::{Failure, Handle};

use crate::{Act, InnerAct};

pub struct Server(pub Handle<Act>);

impl QuickAsk for Server {
    fn open(&self, _caller: Caller, request: Open) -> BoxFuture<'_, Result<(), Failure>> {
        self.0.post(Act::inner(InnerAct::Handed(request.text)));
        Box::pin(async { Ok(()) })
    }
}
