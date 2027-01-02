use std::sync::Arc;

use app_kernel::Kernel;
use app_system_base::{blob::Blobs, contract::Out};
use app_system_capture::screen::{ScreenService, Screens, System};
use fuyu_system_capture::screen::ScreenV1;

use crate::{levels::Levels, trace::tracer};

pub fn screen(kernel: &Kernel) -> Result<(), String> {
    screen_keeping(kernel, None, &Levels::default()).map(drop)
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
