use std::sync::Arc;

use app_kernel::Ctx;

use super::{Desk, Failure, Island, IslandV1};

pub(super) fn register(ctx: &mut Ctx, desk: Arc<Desk>) {
    let owner = Arc::downgrade(&desk);
    let pages = owner.clone();
    ctx.provide::<IslandV1>(desk)
        .own(IslandV1::window_changed(), move |caller, (), out| {
            let Some(desk) = owner.upgrade() else {
                return Box::pin(async { Err(Failure::new(Failure::NOT_READY, "Fuyu is closing")) });
            };
            match desk.window_host() {
                Some(host) => host.window_changed(caller, out),
                None => Box::pin(async {
                    Err(Failure::new(Failure::UNSUPPORTED, "window management is unavailable"))
                }),
            }
        })
        .own(IslandV1::page_message(), move |caller, (), out| {
            let Some(desk) = pages.upgrade() else {
                return Box::pin(async { Err(Failure::new(Failure::NOT_READY, "Fuyu is closing")) });
            };
            match desk.window_host() {
                Some(host) => host.page_message(caller, out),
                None => Box::pin(async {
                    Err(Failure::new(Failure::UNSUPPORTED, "window management is unavailable"))
                }),
            }
        });
}
