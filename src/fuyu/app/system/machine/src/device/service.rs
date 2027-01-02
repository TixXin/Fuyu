use std::{sync::Arc, time::Duration};

use app_system_base::contract::{BoxFuture, Caller, Failure};
use app_system_base::reply::{in_background, reply, within_time};
use fuyu_system_machine::device::{Device as Contract, InUse, LockState, Peripheral, SetLock};

use super::Devices;

const PATIENCE: Duration = Duration::from_secs(20);

pub struct DeviceService(pub Arc<Devices>);

impl Contract for DeviceService {
    fn peripherals(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Vec<Peripheral>, Failure>> {
        let devices = Arc::clone(&self.0);
        within_time(PATIENCE, move || devices.peripherals())
    }

    fn in_use(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<InUse, Failure>> {
        let devices = Arc::clone(&self.0);
        in_background(move || devices.in_use())
    }

    fn caps_lock(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<LockState, Failure>> {
        reply(Ok(self.0.caps_lock()))
    }

    fn num_lock(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<LockState, Failure>> {
        reply(Ok(self.0.num_lock()))
    }

    fn set_caps_lock(&self, _: Caller, request: SetLock) -> BoxFuture<'_, Result<(), Failure>> {
        let devices = Arc::clone(&self.0);
        in_background(move || devices.set_caps_lock(request))
    }
}
