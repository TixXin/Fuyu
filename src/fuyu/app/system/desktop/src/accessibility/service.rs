use std::sync::Arc;

use app_system_base::contract::{BoxFuture, Caller, Failure};
use app_system_base::reply::in_background;
use fuyu_system_desktop::accessibility::{Accessibility as Contract, Focused};

use super::Focus;

pub struct AccessibilityService(pub Arc<dyn Focus>);

impl Contract for AccessibilityService {
    fn focused(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Focused, Failure>> {
        let focus = Arc::clone(&self.0);
        in_background(move || (focus.open_reader())())
    }
}
