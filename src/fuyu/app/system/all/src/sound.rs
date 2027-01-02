use std::sync::Arc;

use app_kernel::Kernel;
use app_system_base::{
    Error,
    blob::Blobs,
    contract::Out,
    place::DataDir,
    reply::owner,
    subscription::Subscription,
};
use app_system_sound::{
    audio::{Audio, AudioService, System},
    record::{Backend, RecordService, Recorder, SleepCallback, SleepWatch, System as RecordSystem},
};
use fuyu_system_machine::power::PowerV1;
use fuyu_system_sound::{audio::AudioV1, record::AudioRecordV1};

use crate::{levels::Levels, places::places};

pub fn sound(kernel: &Kernel, levels: &Levels) -> Result<Arc<Audio>, String> {
    register(kernel, levels, Audio::new(Arc::new(System)))
}

pub fn sound_in(
    kernel: &Kernel,
    levels: &Levels,
    data_dir: DataDir,
) -> Result<Arc<Audio>, String> {
    let audio = Audio::new(Arc::new(System)).with_places(places(kernel, data_dir));
    register(kernel, levels, audio)
}

pub fn record(kernel: &Arc<Kernel>, blobs: Blobs) -> Result<Recorder, String> {
    register_record(kernel, blobs, Arc::new(RecordSystem))
}

fn sleep_watch(kernel: &Arc<Kernel>) -> Arc<dyn SleepWatch> {
    let weak = Arc::downgrade(kernel);
    Arc::new(move |on_sleep: SleepCallback| {
        let Some(kernel) = weak.upgrade() else {
            return Err(Error::gone("kernel closed"));
        };
        let listening = kernel
            .listen(PowerV1::sleep(), &(), move |()| on_sleep())
            .map_err(|failure| Error::failed(failure.message))?;
        Ok(Subscription::new(move || drop(listening)))
    })
}

fn register_record(
    kernel: &Arc<Kernel>,
    blobs: Blobs,
    backend: Arc<dyn Backend>,
) -> Result<Recorder, String> {
    let recorder = Recorder::new(backend, blobs).with_sleep_watch(sleep_watch(kernel));
    let released = recorder.clone();
    let run_ended = recorder.clone();
    let served = recorder.clone();
    kernel.system(
        "audio-record",
        move |plugin| released.release(plugin),
        move |ctx| {
            ctx.run_ended(move |plugin| run_ended.release(plugin));
            let levels = served.clone();
            let ended = served.clone();
            ctx.provide::<AudioRecordV1>(Arc::new(RecordService(served)))
                .own(AudioRecordV1::level(), move |caller, (), out| {
                    levels.watch_level(owner(&caller), out)
                })
                .own(AudioRecordV1::ended(), move |caller, (), out| {
                    ended.watch_ended(owner(&caller), out)
                });
            Ok(())
        },
    )?;
    Ok(recorder)
}

fn register(kernel: &Kernel, levels: &Levels, audio: Audio) -> Result<Arc<Audio>, String> {
    let audio = Arc::new(audio);
    let levels = levels.clone();
    let (released, served) = (Arc::clone(&audio), Arc::clone(&audio));
    kernel.system(
        "sound",
        move |plugin| released.release(plugin),
        move |ctx| {
            let outputs = Arc::clone(&served);
            ctx.provide::<AudioV1>(Arc::new(AudioService(Arc::clone(&served))))
                .state(AudioV1::volume(), move |_, (), out| {
                    served.watch(Out::new(levels.heard(out.into_parts())))
                })
                .by_user()
                .state(AudioV1::outputs(), move |_, (), out| {
                    outputs.watch_outputs(out)
                })
                .by_user();
            Ok(())
        },
    )?;
    Ok(audio)
}

#[cfg(test)]
mod tests;
