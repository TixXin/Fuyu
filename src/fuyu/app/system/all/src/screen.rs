use std::sync::Arc;

use app_kernel::Kernel;
use app_system_capture::screen::{ScreenService, Screens, System};
use fuyu_system_capture::screen::ScreenV1;

pub fn screen(kernel: &Kernel) -> Result<(), String> {
    #[cfg(windows)]
    let system = System {
        messages: Default::default(),
    };
    #[cfg(target_os = "macos")]
    let system = System {
        poller: Default::default(),
    };
    let screens = Arc::new(Screens::new(Arc::new(system)));
    kernel.system(
        "screen",
        |_| {},
        move |ctx| {
            let (displays, brightness) = (Arc::clone(&screens), Arc::clone(&screens));
            ctx.provide::<ScreenV1>(Arc::new(ScreenService(screens)))
                .state(ScreenV1::displays(), move |_, (), out| {
                    displays.watch_displays(out)
                })
                .state(ScreenV1::brightness(), move |_, (), out| {
                    brightness.watch_brightness(out)
                });
            Ok(())
        },
    )
}
