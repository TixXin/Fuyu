use std::sync::{Arc, Mutex, PoisonError};

use fuyu_contracts_agents::keep_awake::{KeepAwake, Phone, Status};
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::{Failure, Handle};

use crate::Act;

#[derive(Clone, Default)]
pub struct Shared(Arc<Mutex<Status>>);

impl Shared {
    pub fn get(&self) -> Status {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn set(&self, status: Status) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = status;
    }
}

pub struct Service {
    pub handle: Handle<Act>,
    pub shared: Shared,
}

impl KeepAwake for Service {
    fn phone(&self, caller: Caller, phone: Phone) -> BoxFuture<'_, Result<(), Failure>> {
        let from = caller.plugin().unwrap_or_default().to_owned();
        self.handle.post(Act::Phone(from, phone));
        Box::pin(async { Ok(()) })
    }

    fn status(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Status, Failure>> {
        let status = self.shared.get();
        Box::pin(async move { Ok(status) })
    }
}
