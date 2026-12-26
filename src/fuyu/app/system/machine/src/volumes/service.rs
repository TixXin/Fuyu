use std::{sync::Arc, time::Duration};

use app_system_base::{
    contract::{BoxFuture, Caller, Failure},
    reply::within_time,
};
use fuyu_system_machine::volumes::{Volume, Volumes as Contract};

use super::Bays;

const PATIENCE: Duration = Duration::from_secs(20);

pub struct VolumesService(pub Arc<dyn Bays>);

impl Contract for VolumesService {
    fn external(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Vec<Volume>, Failure>> {
        let bays = Arc::clone(&self.0);
        within_time(PATIENCE, move || bays.external())
    }
}
