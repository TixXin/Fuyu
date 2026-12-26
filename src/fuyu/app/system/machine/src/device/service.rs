use std::sync::Arc;

use app_system_base::contract::{BoxFuture, Caller, Failure};
use app_system_base::reply::reply;
use fuyu_system_machine::device::{Device as Contract, InUse, LockState, SetLock};

use super::Devices;

pub struct DeviceService(pub Arc<Devices>);

impl Contract for DeviceService {
    fn in_use(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<InUse, Failure>> {
        reply(self.0.in_use())
    }

    fn caps_lock(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<LockState, Failure>> {
        reply(Ok(self.0.caps_lock()))
    }

    fn num_lock(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<LockState, Failure>> {
        reply(Ok(self.0.num_lock()))
    }

    fn set_caps_lock(&self, _: Caller, request: SetLock) -> BoxFuture<'_, Result<(), Failure>> {
        reply(self.0.set_caps_lock(request))
    }
}
