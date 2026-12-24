use std::sync::Arc;

use app_system_base::{
    contract::{BoxFuture, Caller, Failure},
    reply::{owner, reply},
};
use fuyu_system_input::hotkey::{Check, Conflicts, Grab, Hotkey as Contract, Register, Unregister};

use super::Hotkeys;

pub struct HotkeyService(pub Arc<Hotkeys>);

impl Contract for HotkeyService {
    fn register(&self, caller: Caller, request: Register) -> BoxFuture<'_, Result<(), Failure>> {
        reply(self.0.register(owner(&caller), request))
    }

    fn unregister(
        &self,
        caller: Caller,
        request: Unregister,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        reply(self.0.unregister(owner(&caller), request))
    }

    fn conflicts(
        &self,
        caller: Caller,
        request: Check,
    ) -> BoxFuture<'_, Result<Conflicts, Failure>> {
        reply(self.0.conflicts(owner(&caller), request))
    }

    fn record(&self, caller: Caller, _: ()) -> BoxFuture<'_, Result<(), Failure>> {
        reply(self.0.record(owner(&caller)))
    }

    fn stop_recording(&self, caller: Caller, _: ()) -> BoxFuture<'_, Result<(), Failure>> {
        reply(self.0.stop_recording(owner(&caller)))
    }

    fn grab(&self, caller: Caller, request: Grab) -> BoxFuture<'_, Result<(), Failure>> {
        reply(self.0.grab(owner(&caller), request))
    }
}
