use std::{sync::Arc, time::Duration};

use app_system_base::{
    Error,
    contract::{BoxFuture, Caller, Failure},
    reply::{reply, within_time},
};
use fuyu_system_machine::volumes::{Eject, Volume, Volumes as Contract};

use super::Bays;

const PATIENCE: Duration = Duration::from_secs(20);
const EJECT_PATIENCE: Duration = Duration::from_secs(55);

pub struct VolumesService(pub Arc<dyn Bays>);

impl Contract for VolumesService {
    fn external(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Vec<Volume>, Failure>> {
        let bays = Arc::clone(&self.0);
        within_time(PATIENCE, move || bays.external())
    }

    fn eject(&self, caller: Caller, request: Eject) -> BoxFuture<'_, Result<(), Failure>> {
        if !caller.by_user {
            return reply(Err(Error::unsupported("a user action is required")));
        }
        let bays = Arc::clone(&self.0);
        within_time(EJECT_PATIENCE, move || bays.eject(&request.root))
    }
}
