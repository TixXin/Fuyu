use std::sync::Arc;

use app_kernel::Kernel;
use app_system_capture::screen::{ScreenService, Screens, System};
use fuyu_system_capture::screen::ScreenV1;

use crate::trace::tracer;

pub fn screen(kernel: &Kernel) -> Result<(), String> {
    #[cfg(windows)]
    let system = System {
        messages: Default::default(),
    };
    #[cfg(target_os = "macos")]
    let system = System {
        poller: Default::default(),
    };
    let system = Arc::new(system);
    let screens = Screens::new(Arc::clone(&system) as _, system).traced(tracer(kernel));
    let screens = Arc::new(screens);
    kernel.system(
        "screen",
        |_| {},
        move |ctx| {
            let (displays, brightness) = (Arc::clone(&screens), Arc::clone(&screens));
            ctx.provide::<ScreenV1>(Arc::new(ScreenService(screens)))
                .state(ScreenV1::displays(), move |_, (), out| {
                    displays.watch_displays(out)
                })
                .by_user()
                .state(ScreenV1::brightness(), move |_, (), out| {
                    brightness.watch_brightness(out)
                })
                .by_user();
            Ok(())
        },
    )
}
