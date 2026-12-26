use std::sync::Arc;

use app_kernel::Kernel;
use app_system_base::{main_thread::MainThread, poll::Poller};
use app_system_desktop::permission::{PermissionService, Permissions, System, Turn};
use fuyu_system_desktop::permission::OsPermissionV1;

#[cfg(target_os = "macos")]
fn turn() -> Turn {
    Arc::new(|| {
        let turn = app_system_input::clipboard::take_turn()?;
        Some(Box::new(turn) as Box<dyn std::any::Any>)
    })
}

#[cfg(not(target_os = "macos"))]
fn turn() -> Turn {
    Arc::new(|| None)
}

pub fn permissions(main: MainThread) -> Arc<Permissions> {
    let system = Arc::new(System::new(main, turn()));
    let permissions = Permissions::new(system, Poller::default());
    #[cfg(target_os = "macos")]
    let permissions = permissions.with_notifications(|| {
        use fuyu_system_desktop::permission::State;
        use fuyu_system_integration::notify::Access;
        match app_system_integration::notify::notification_access()? {
            Access::Allowed => Some(State::Granted),
            Access::Denied | Access::Undecided => Some(State::Missing),
            Access::Unsupported => Some(State::Unknown),
        }
    });
    Arc::new(permissions)
}

pub fn permission(kernel: &Kernel, permissions: Arc<Permissions>) -> Result<(), String> {
    kernel.system(
        "os-permission",
        |_| {},
        move |ctx| {
            let changed = Arc::clone(&permissions);
            ctx.provide::<OsPermissionV1>(Arc::new(PermissionService(permissions)))
                .event(OsPermissionV1::changed(), move |_, (), out| {
                    changed.watch(out)
                });
            Ok(())
        },
    )
}
