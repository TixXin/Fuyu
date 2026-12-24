use std::sync::Arc;

use app_kernel::Kernel;
use app_system_base::poll::Poller;
use app_system_desktop::{
    accessibility::{self, AccessibilityService, Focus, watch_focused},
    apps::{self, Apps, AppsService},
};
use fuyu_system_desktop::{accessibility::AccessibilityV1, apps::AppsV1};

pub fn desktop(kernel: &Kernel) -> Result<(), String> {
    programs(kernel)?;
    focus(kernel)
}

fn programs(kernel: &Kernel) -> Result<(), String> {
    let programs = Arc::new(Apps::new(Arc::new(apps::System), Poller::default()));
    kernel.system(
        "apps",
        |_| {},
        move |ctx| {
            ctx.provide::<AppsV1>(Arc::new(AppsService(Arc::clone(&programs))))
                .state(AppsV1::front(), move |_, (), out| programs.watch_front(out));
            Ok(())
        },
    )
}

fn focus(kernel: &Kernel) -> Result<(), String> {
    let focus: Arc<dyn Focus> = Arc::new(accessibility::System);
    kernel.system(
        "accessibility",
        |_| {},
        move |ctx| {
            ctx.provide::<AccessibilityV1>(Arc::new(AccessibilityService(Arc::clone(&focus))))
                .state(AccessibilityV1::focused(), move |_, (), out| {
                    watch_focused(Arc::clone(&focus), out)
                });
            Ok(())
        },
    )
}
