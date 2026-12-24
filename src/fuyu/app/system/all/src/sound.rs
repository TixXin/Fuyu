use std::sync::Arc;

use app_kernel::Kernel;
use app_system_sound::audio::{Audio, AudioService, System};
use fuyu_system_sound::audio::AudioV1;

pub fn sound(kernel: &Kernel) -> Result<(), String> {
    let audio = Arc::new(Audio::new(Arc::new(System)));
    let released = Arc::clone(&audio);
    kernel.system(
        "sound",
        move |plugin| released.release(plugin),
        move |ctx| {
            ctx.provide::<AudioV1>(Arc::new(AudioService(Arc::clone(&audio))))
                .state(AudioV1::volume(), move |_, (), out| audio.watch(out))
                .by_user();
            Ok(())
        },
    )
}
