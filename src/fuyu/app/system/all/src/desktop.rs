use std::sync::Arc;

use app_kernel::Kernel;
use app_system_base::poll::Poller;
use app_system_desktop::{
    accessibility::{self, AccessibilityService, Focus, watch_focused},
    apps::{self, Apps, AppsService},
    windows::{self, Covering, Windows, WindowsService},
};
use fuyu_system_desktop::{accessibility::AccessibilityV1, apps::AppsV1, windows::WindowsV1};

pub fn desktop(kernel: &Kernel) -> Result<(), String> {
    desktop_with(kernel, None)
}

pub fn desktop_with(kernel: &Kernel, covering: Option<Covering>) -> Result<(), String> {
    programs(kernel)?;
    focus(kernel)?;
    other_windows(kernel, covering)
}

fn other_windows(kernel: &Kernel, covering: Option<Covering>) -> Result<(), String> {
    let desk = Arc::new(windows::System);
    let windows = Arc::new(Windows::new(desk, covering, Poller::default()));
    kernel.system(
        "windows",
        |_| {},
        move |ctx| {
            let (front, covered) = (Arc::clone(&windows), Arc::clone(&windows));
            ctx.provide::<WindowsV1>(Arc::new(WindowsService(windows)))
                .state(WindowsV1::front(), move |_, (), out| front.watch_front(out))
                .state(WindowsV1::covered(), move |_, (), out| {
                    covered.watch_covered(out)
                });
            Ok(())
        },
    )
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
