use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use fuyu_contracts_capture::pins::{Pin, Pinned, Pins as Service};
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::{Failure, Handle};
use fuyu_system_capture::pin_window::PinWindows;
use fuyu_system_data::fs::Fs;
use fuyu_system_image::Source;
use fuyu_system_image::image::Image;

use crate::{Act, intake, window_id};

pub struct Server {
    pub fs: Arc<dyn Fs>,
    pub image: Arc<dyn Image>,
    pub windows: Arc<dyn PinWindows>,
    pub counter: Arc<AtomicU64>,
    pub handle: Handle<Act>,
}

impl Service for Server {
    fn pin(&self, _caller: Caller, request: Pin) -> BoxFuture<'_, Result<Pinned, Failure>> {
        Box::pin(async move {
            if request.path.trim().is_empty() {
                return Err(Failure::new(Failure::BAD_PARAMS, "there is no picture"));
            }
            let n = self.counter.fetch_add(1, Ordering::Relaxed) + 1;
            let added = intake::copy_in(&*self.fs, &*self.image, Source::Path(request.path), n, request.at).await?;
            self.handle.post(Act::Added(added));
            self.windows.list(Caller::default(), ()).await?;
            Ok(Pinned { id: window_id(n) })
        })
    }
}
