use std::{path::PathBuf, sync::Arc};

use app_kernel::Kernel;
use app_system_base::{blob::Blobs, clock::SystemClock, poll::Poller, reply};
use app_system_input::clipboard::{Clipboard, ClipboardService, System};
use fuyu_system_input::clipboard::ClipboardV1;

use crate::trace::tracer;

pub fn clipboard(kernel: &Kernel, folder: PathBuf, blobs: Blobs) -> Result<Clipboard, String> {
    let clipboard = Clipboard::new(
        Arc::new(System::default()),
        folder,
        blobs,
        Arc::new(SystemClock),
        Poller::default(),
        tracer(kernel),
    );
    let service = Arc::new(ClipboardService(clipboard.clone()));
    let (released, watched, ahead) = (clipboard.clone(), clipboard.clone(), clipboard.clone());
    kernel.system(
        "clipboard",
        move |plugin| released.release(plugin),
        move |ctx| {
            ctx.provide::<ClipboardV1>(service)
                .own(ClipboardV1::watch(), move |caller, watch, out| {
                    watched.watch(reply::owner(&caller), watch, out)
                });
            ctx.listens("clipboard", move || {
                ahead.keep_listening().map_err(|error| error.message)
            });
            Ok(())
        },
    )?;
    Ok(clipboard)
}
