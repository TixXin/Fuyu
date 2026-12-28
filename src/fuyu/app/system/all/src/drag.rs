use std::sync::Arc;

use app_kernel::Kernel;
use app_system_input::drag::{Carry, DragService};
use fuyu_system_input::drag::DragV1;

pub fn drag(kernel: &Kernel, carry: Carry) -> Result<(), String> {
    let service = Arc::new(DragService { carry });
    kernel.system(
        "drag",
        |_| {},
        move |ctx| {
            ctx.provide::<DragV1>(service);
            Ok(())
        },
    )
}
