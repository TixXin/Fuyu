use std::sync::Arc;

use app_kernel::Kernel;
use app_system_base::poll::Poller;
use app_system_desktop::{
    accessibility::{self, AccessibilityService, Focus, watch_focused},
    apps::{self, Apps, AppsService, installed::Library},
    windows::{self, Covering, Windows, WindowsService},
};
use fuyu_system_desktop::{accessibility::AccessibilityV1, apps::AppsV1, windows::WindowsV1};
use fuyu_system_image::image::{IconOf, ImageV1, Output};

use crate::trace::tracer;

pub fn desktop(kernel: &Kernel) -> Result<(), String> {
    desktop_with(kernel, None)
}

pub fn desktop_with(kernel: &Kernel, covering: Option<Covering>) -> Result<(), String> {
    programs(kernel)?;
    focus(kernel)?;
    other_windows(kernel, covering)
}

pub fn go_to_window(id: u64) {
    let desk = Arc::<windows::System>::default();
    drop(windows::Desk::focus(&*desk, id));
}

fn other_windows(kernel: &Kernel, covering: Option<Covering>) -> Result<(), String> {
    let desk = Arc::<windows::System>::default();
    let windows = Arc::new(Windows::new(desk, covering, Poller::default()));
    kernel.system(
        "windows",
        |_| {},
        move |ctx| {
            let (front, covered) = (Arc::clone(&windows), Arc::clone(&windows));
            let flashed = Arc::clone(&windows);
            ctx.provide::<WindowsV1>(Arc::new(WindowsService(windows)))
                .state(WindowsV1::front(), move |_, (), out| front.watch_front(out))
                .state(WindowsV1::covered(), move |_, (), out| {
                    covered.watch_covered(out)
                })
                .event(WindowsV1::flashed(), move |_, (), out| {
                    flashed.watch_flashed(out)
                });
            Ok(())
        },
    )
}

fn programs(kernel: &Kernel) -> Result<(), String> {
    let weak = kernel.downgrade();
    let icon: apps::Icon = Arc::new(move |caller, path| {
        let kernel = weak.upgrade();
        Box::pin(async move {
            let image = kernel?.service::<ImageV1>();
            let request = IconOf::new(path, 64).with_output(Output::Blob);
            image.icon_of(caller, request).await.ok()?.blob
        })
    });
    let apps = Arc::new(Apps::new(Arc::new(apps::System), Poller::default()).with_icon(icon));
    let library = Arc::new(Library::new(Arc::new(apps::System), tracer(kernel)));
    kernel.system(
        "apps",
        |_| {},
        move |ctx| {
            let (front, changed) = (Arc::clone(&apps), Arc::clone(&library));
            ctx.provide::<AppsV1>(Arc::new(AppsService { apps, library }))
                .state(AppsV1::front(), move |_, (), out| front.watch_front(out))
                .event(AppsV1::changed(), move |_, (), out| {
                    changed.watch_changed(out)
                });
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
