use std::sync::Arc;

use app_system_base::{
    Error,
    contract::{BoxFuture, Caller, Failure},
    reply::{in_background, owner, reply},
};
use fuyu_system_sound::audio::{
    Audio as Contract, Mute, Output, Play, SetOutput, SetVolume, Stop, Volume,
};

use super::Audio;

pub struct AudioService(pub Arc<Audio>);

impl Contract for AudioService {
    fn play(&self, caller: Caller, request: Play) -> BoxFuture<'_, Result<(), Failure>> {
        let audio = Arc::clone(&self.0);
        let owner = owner(&caller).to_owned();
        in_background(move || audio.play(&owner, request))
    }

    fn stop(&self, caller: Caller, request: Stop) -> BoxFuture<'_, Result<(), Failure>> {
        self.0.stop(owner(&caller), &request);
        reply(Ok(()))
    }

    fn volume(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Volume, Failure>> {
        reply(self.0.volume())
    }

    fn set_volume(&self, _: Caller, request: SetVolume) -> BoxFuture<'_, Result<(), Failure>> {
        reply(self.0.set_volume(request))
    }

    fn mute(&self, _: Caller, request: Mute) -> BoxFuture<'_, Result<(), Failure>> {
        reply(self.0.mute(request))
    }

    fn outputs(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Vec<Output>, Failure>> {
        let audio = Arc::clone(&self.0);
        in_background(move || audio.outputs())
    }

    fn set_output(&self, caller: Caller, request: SetOutput) -> BoxFuture<'_, Result<(), Failure>> {
        if !caller.by_user {
            return reply(Err(Error::unsupported("a user action is required")));
        }
        let audio = Arc::clone(&self.0);
        in_background(move || audio.set_output(request))
    }
}
