use std::sync::Arc;

use app_kernel::Kernel;
use app_system_desktop::apps;
use app_system_input::{
    clipboard::Clipboard,
    keyboard::{self, KeyboardService, Typer},
    paste::{Leave, PasteService, Paster, System},
};
use fuyu_system_input::{keyboard::KeyboardV1, paste::PasteV1};

pub fn paste(kernel: &Kernel, leave: Leave, clipboard: Option<Clipboard>) -> Result<(), String> {
    let programs = apps::System;
    let pasting = Arc::new(PasteService {
        paster: Arc::new(Paster::new(System::new(clipboard))),
        leave: Arc::clone(&leave),
        target: Arc::new(move || programs.behind()),
    });
    kernel.system(
        "paste",
        |_| {},
        move |ctx| {
            ctx.provide::<PasteV1>(pasting);
            Ok(())
        },
    )?;
    let typing = Arc::new(KeyboardService {
        typer: Arc::new(Typer::new(keyboard::System)),
        leave,
    });
    kernel.system(
        "keyboard",
        |_| {},
        move |ctx| {
            ctx.provide::<KeyboardV1>(typing);
            Ok(())
        },
    )
}
