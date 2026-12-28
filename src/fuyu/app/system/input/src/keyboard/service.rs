use std::sync::Arc;

use app_system_base::{
    Error,
    contract::{BoxFuture, Caller, Failure},
    reply::{in_background, owner, reply},
};
use fuyu_system_input::keyboard::{
    KeyTap, Keyboard as Contract, TypeText, clean_text, ordered_modifiers, parse_key,
};

use super::{Desk, Leave, Typer};

pub struct KeyboardService<D> {
    pub typer: Arc<Typer<D>>,
    pub leave: Leave,
}

impl<D: Desk> Contract for KeyboardService<D> {
    fn type_text(&self, caller: Caller, request: TypeText) -> BoxFuture<'_, Result<(), Failure>> {
        if !caller.by_user {
            return reply(Err(Error::unsupported("a user action is required")));
        }
        let Some(text) = clean_text(&request.text) else {
            return reply(Err(Error::invalid(
                "text must be 1..=2000 characters without control characters other than newline and tab",
            )));
        };
        let enter = request.enter;
        let left = (self.leave)(owner(&caller), caller.by_user);
        let typer = Arc::clone(&self.typer);
        Box::pin(async move {
            let _ = left.await;
            in_background(move || typer.type_text(&text, enter)).await
        })
    }

    fn key_tap(&self, caller: Caller, request: KeyTap) -> BoxFuture<'_, Result<(), Failure>> {
        if !caller.by_user {
            return reply(Err(Error::unsupported("a user action is required")));
        }
        let Some(key) = parse_key(&request.key) else {
            return reply(Err(Error::invalid("unknown key")));
        };
        let modifiers = ordered_modifiers(&request.modifiers);
        let left = (self.leave)(owner(&caller), caller.by_user);
        let typer = Arc::clone(&self.typer);
        Box::pin(async move {
            let _ = left.await;
            in_background(move || typer.key_tap(key, &modifiers)).await
        })
    }
}
