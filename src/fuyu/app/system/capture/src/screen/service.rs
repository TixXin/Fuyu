use std::sync::Arc;

use app_system_base::contract::{BoxFuture, Caller, Failure};
use app_system_base::reply::{in_background, owner};
use fuyu_system_capture::screen::{
    Brightness, Capture, Captured, Color, Displays, Point, ReadTargets, Screen as Contract,
    SetBrightness, Targets,
};

use super::Screens;

pub struct ScreenService(pub Arc<Screens>);

impl Contract for ScreenService {
    fn displays(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Displays, Failure>> {
        let screens = Arc::clone(&self.0);
        in_background(move || screens.displays())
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

    fn capture(
        &self,
        caller: Caller,
        request: Capture,
    ) -> BoxFuture<'_, Result<Captured, Failure>> {
        let screens = Arc::clone(&self.0);
        in_background(move || screens.capture(owner(&caller), request))
    }

    fn pixel(&self, _: Caller, request: Point) -> BoxFuture<'_, Result<Color, Failure>> {
        let screens = Arc::clone(&self.0);
        in_background(move || screens.pixel(request))
    }

    fn targets(&self, _: Caller, request: ReadTargets) -> BoxFuture<'_, Result<Targets, Failure>> {
        let screens = Arc::clone(&self.0);
        in_background(move || screens.targets(request))
    }
}
