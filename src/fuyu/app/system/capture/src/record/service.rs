use app_system_base::{
    contract::{BoxFuture, Caller, Failure},
    reply::{in_background, owner},
};
use fuyu_system_capture::record::{
    Cancel, Pause, Progress, Recorded, ScreenRecord as Contract, Start, Started, Stop,
};

use super::ScreenRecorder;

pub struct ScreenRecordService(pub ScreenRecorder);

impl Contract for ScreenRecordService {
    fn start(&self, caller: Caller, request: Start) -> BoxFuture<'_, Result<Started, Failure>> {
        let recorder = self.0.clone();
        let who = owner(&caller).to_owned();
        in_background(move || recorder.start(&who, request))
    }

    fn pause(&self, caller: Caller, request: Pause) -> BoxFuture<'_, Result<Progress, Failure>> {
        let recorder = self.0.clone();
        let who = owner(&caller).to_owned();
        in_background(move || recorder.pause(&who, request))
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

    fn status(&self, caller: Caller, _request: ()) -> BoxFuture<'_, Result<Option<Progress>, Failure>> {
        let recorder = self.0.clone();
        let who = owner(&caller).to_owned();
        in_background(move || Ok(recorder.status(&who)))
    }
}
