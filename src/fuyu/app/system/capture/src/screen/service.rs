use std::sync::Arc;

use app_system_base::reply::reply;
use fuyu_api::{BoxFuture, Caller, Failure};
use fuyu_system_capture::screen::{Brightness, Displays, Screen as Contract, SetBrightness};

use super::Screens;

pub struct ScreenService(pub Arc<Screens>);

impl Contract for ScreenService {
    fn displays(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Displays, Failure>> {
        reply(self.0.displays())
    }

    fn brightness(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Brightness, Failure>> {
        reply(self.0.brightness())
    }

    fn set_brightness(
        &self,
        _: Caller,
        request: SetBrightness,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        reply(self.0.set_brightness(request))
    }
}
