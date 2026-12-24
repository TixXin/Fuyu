use std::sync::Arc;

use app_system_base::contract::{BoxFuture, Caller, Failure};
use app_system_base::reply::{in_background, reply};
use fuyu_system_capture::screen::{Brightness, Displays, Screen as Contract, SetBrightness};

use super::Screens;

pub struct ScreenService(pub Arc<Screens>);

impl Contract for ScreenService {
    fn displays(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Displays, Failure>> {
        reply(self.0.displays())
    }

    fn brightness(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Brightness, Failure>> {
        let screens = Arc::clone(&self.0);
        in_background(move || screens.brightness())
    }

    fn set_brightness(
        &self,
        _: Caller,
        request: SetBrightness,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        let screens = Arc::clone(&self.0);
        in_background(move || screens.set_brightness(request))
    }
}
