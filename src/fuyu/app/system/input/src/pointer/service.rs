use std::sync::Arc;

use app_system_base::{
    contract::{BoxFuture, Caller, Failure},
    reply::{owner, reply},
};
use fuyu_system_input::pointer::{PointerMonitor as Contract, SetRegions};

use super::Pointer;

pub struct PointerService(pub Arc<Pointer>);

impl Contract for PointerService {
    fn set_regions(
        &self,
        caller: Caller,
        request: SetRegions,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        reply(self.0.set_regions(owner(&caller), request))
    }
}
