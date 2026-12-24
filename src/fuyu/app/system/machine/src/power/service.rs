use std::sync::Arc;

use app_system_base::contract::{BoxFuture, Caller, Failure};
use app_system_base::reply::reply;
use fuyu_system_machine::power::{Locked, Power as Contract};

use super::PowerEvents;

pub struct PowerService(pub Arc<PowerEvents>);

impl Contract for PowerService {
    fn is_locked(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Locked, Failure>> {
        reply(self.0.is_locked())
    }
}
