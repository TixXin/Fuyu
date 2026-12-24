use fuyu_contracts_ai::translation::{Show, Translations};
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::{Failure, Handle};

use crate::Act;

pub struct Server(pub Handle<Act>);

impl Translations for Server {
    fn show(&self, _caller: Caller, request: Show) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            if request.text.trim().is_empty() {
                return Err(Failure::new(Failure::BAD_PARAMS, "there is no text"));
            }
            self.0.post(Act::Shown(request));
            Ok(())
        })
    }
}
