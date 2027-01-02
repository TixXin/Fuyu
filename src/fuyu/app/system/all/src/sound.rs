use std::sync::Arc;

use app_kernel::Kernel;
use app_system_base::{contract::Out, place::DataDir};
use app_system_sound::audio::{Audio, AudioService, System};
use fuyu_system_sound::audio::AudioV1;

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
