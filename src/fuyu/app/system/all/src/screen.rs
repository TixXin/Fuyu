use std::{path::PathBuf, sync::Arc};

use app_kernel::Kernel;
use app_system_base::{
    Error,
    blob::Blobs,
    contract::Out,
    reply::owner,
    subscription::Subscription,
};
use app_system_capture::{
    record::{
        Backend as RecordBackend, ScreenRecordService, ScreenRecorder, SleepCallback, SleepWatch,
        System as RecordSystem,
    },
    screen::{ScreenService, Screens, System},
};
use fuyu_system_capture::{record::ScreenRecordV1, screen::ScreenV1};
use fuyu_system_machine::power::PowerV1;

use crate::{levels::Levels, trace::tracer};

pub fn screen(kernel: &Kernel) -> Result<(), String> {
    screen_keeping(kernel, None, &Levels::default()).map(drop)
}

pub fn screen_record(
    kernel: &Arc<Kernel>,
    folder: PathBuf,
    blobs: Blobs,
) -> Result<ScreenRecorder, String> {
    register_screen_record(kernel, folder, blobs, Arc::new(RecordSystem))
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

fn register_screen_record(
    kernel: &Arc<Kernel>,
    folder: PathBuf,
    blobs: Blobs,
    backend: Arc<dyn RecordBackend>,
) -> Result<ScreenRecorder, String> {
    let recorder =
        ScreenRecorder::new(backend, folder, blobs).with_sleep_watch(sleep_watch(kernel));
    let released = recorder.clone();
    let run_ended = recorder.clone();
    let served = recorder.clone();
    kernel.system(
        "screen-record",
        move |plugin| released.release(plugin),
        move |ctx| {
            ctx.run_ended(move |plugin| run_ended.release(plugin));
            let progress = served.clone();
            let ended = served.clone();
            ctx.provide::<ScreenRecordV1>(Arc::new(ScreenRecordService(served)))
                .own(ScreenRecordV1::progress(), move |caller, (), out| {
                    progress.watch_progress(owner(&caller), out)
                })
                .own(ScreenRecordV1::ended(), move |caller, (), out| {
                    ended.watch_ended(owner(&caller), out)
                });
            Ok(())
        },
    )?;
    Ok(recorder)
}

pub fn screen_keeping(kernel: &Kernel, blobs: Option<Blobs>, levels: &Levels) -> Result<Arc<Screens>, String> {
    #[cfg(windows)]
    let system = System {
        messages: Default::default(),
    };
    #[cfg(target_os = "macos")]
    let system = System {
        poller: Default::default(),
    };
    let system = Arc::new(system);
    let mut screens = Screens::new(Arc::clone(&system) as _, system).traced(tracer(kernel));
    if let Some(blobs) = blobs {
        screens = screens.keeping(blobs);
    }
    let screens = Arc::new(screens);
    let kept = Arc::clone(&screens);
    let released = Arc::clone(&screens);
    let levels = levels.clone();
    kernel.system(
        "screen",
        move |plugin| released.release(plugin),
        move |ctx| {
            let (displays, brightness) = (Arc::clone(&screens), Arc::clone(&screens));
            ctx.provide::<ScreenV1>(Arc::new(ScreenService(screens)))
                .state(ScreenV1::displays(), move |_, (), out| {
                    displays.watch_displays(out)
                })
                .by_user()
                .state(ScreenV1::brightness(), move |_, (), out| {
                    brightness.watch_brightness(Out::new(levels.heard(out.into_parts())))
                })
                .by_user();
            Ok(())
        },
    )?;
    Ok(kept)
}

#[cfg(test)]
mod tests;
