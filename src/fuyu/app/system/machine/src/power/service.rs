use std::sync::Arc;

use app_system_base::Error;
use app_system_base::contract::{BoxFuture, Caller, Failure};
use app_system_base::reply::{in_background, reply};
use fuyu_system_machine::power::{Idle, Locked, Power as Contract, Source};

use super::PowerEvents;

pub struct PowerService(pub Arc<PowerEvents>);

fn require_user(caller: &Caller) -> Result<(), Error> {
    if caller.by_user {
        Ok(())
    } else {
        Err(Error::unsupported("a user action is required"))
    }
}

impl Contract for PowerService {
    fn is_locked(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Locked, Failure>> {
        let events = Arc::clone(&self.0);
        in_background(move || events.is_locked())
    }

    fn idle(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Idle, Failure>> {
        let events = Arc::clone(&self.0);
        in_background(move || events.idle())
    }

    fn source(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Source, Failure>> {
        let events = Arc::clone(&self.0);
        in_background(move || events.source())
    }

    fn lock_screen(&self, caller: Caller, _: ()) -> BoxFuture<'_, Result<(), Failure>> {
        if let Err(error) = require_user(&caller) {
            return reply(Err(error));
        }
        let events = Arc::clone(&self.0);
        in_background(move || events.lock_screen())
    }

    fn sleep(&self, caller: Caller, _: ()) -> BoxFuture<'_, Result<(), Failure>> {
        if let Err(error) = require_user(&caller) {
            return reply(Err(error));
        }
        let events = Arc::clone(&self.0);
        in_background(move || events.sleep())
    }

    fn display_off(&self, caller: Caller, _: ()) -> BoxFuture<'_, Result<(), Failure>> {
        if let Err(error) = require_user(&caller) {
            return reply(Err(error));
        }
        let events = Arc::clone(&self.0);
        in_background(move || events.display_off())
    }
}
