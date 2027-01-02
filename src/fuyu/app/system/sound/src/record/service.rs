use app_system_base::{
    contract::{BoxFuture, Caller, Failure},
    reply::{in_background, owner},
};
use fuyu_system_sound::record::{AudioRecord as Contract, Cancel, Recorded, Start, Started, Stop};

use super::Recorder;

pub struct RecordService(pub Recorder);

impl Contract for RecordService {
    fn start(&self, caller: Caller, request: Start) -> BoxFuture<'_, Result<Started, Failure>> {
        let recorder = self.0.clone();
        let who = owner(&caller).to_owned();
        in_background(move || recorder.start(&who, request))
    }

    fn stop(&self, caller: Caller, request: Stop) -> BoxFuture<'_, Result<Recorded, Failure>> {
        let recorder = self.0.clone();
        let who = owner(&caller).to_owned();
        in_background(move || recorder.stop(&who, request))
    }

    fn cancel(&self, caller: Caller, request: Cancel) -> BoxFuture<'_, Result<bool, Failure>> {
        let recorder = self.0.clone();
        let who = owner(&caller).to_owned();
        in_background(move || recorder.cancel(&who, request))
    }
}
