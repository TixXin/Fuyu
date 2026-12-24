use std::sync::Arc;

use app_kernel::Kernel;
use app_system_desktop::apps;
use app_system_input::paste::{Leave, PasteService, Paster, System};
use fuyu_system_input::paste::PasteV1;

pub fn paste(kernel: &Kernel, leave: Leave) -> Result<(), String> {
    let programs = apps::System;
    let service = Arc::new(PasteService {
        paster: Arc::new(Paster::new(System)),
        leave,
        target: Arc::new(move || programs.behind()),
    });
    kernel.system(
        "paste",
        |_| {},
        move |ctx| {
            ctx.provide::<PasteV1>(service);
            Ok(())
        },
    )
}
