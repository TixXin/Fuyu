use std::sync::Arc;

use app_kernel::Kernel;
use app_system_desktop::accessibility::{AccessibilityService, Focus, System, watch_focused};
use fuyu_system_desktop::accessibility::AccessibilityV1;

pub fn desktop(kernel: &Kernel) -> Result<(), String> {
    let focus: Arc<dyn Focus> = Arc::new(System);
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
