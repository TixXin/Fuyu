use std::{sync::Arc, time::Duration};

use app_system_base::{
    Error,
    contract::{BoxFuture, Caller, Failure},
    reply::{in_background, reply, within_time},
};
use fuyu_system_desktop::windows::{
    Bounds, Focus, Place, SetState, Window, Windows as Contract,
};

use super::Windows;

const PLACE_BUDGET: Duration = Duration::from_secs(5);
const FOCUS_BUDGET: Duration = Duration::from_secs(3);

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

pub struct WindowsService(pub Arc<Windows>);

impl Contract for WindowsService {
    fn list(&self, _: Caller, _: ()) -> Answer<'_, Vec<Window>> {
        let desk = Arc::clone(&self.0.desk);
        in_background(move || desk.list())
    }

    fn front(&self, _: Caller, _: ()) -> Answer<'_, Option<Window>> {
        let desk = Arc::clone(&self.0.desk);
        in_background(move || Ok(desk.front()))
    }

    fn focus(&self, _: Caller, request: Focus) -> Answer<'_, ()> {
        let desk = Arc::clone(&self.0.desk);
        within_time(FOCUS_BUDGET, move || desk.focus(request.id))
    }

    fn place(&self, _: Caller, request: Place) -> Answer<'_, Bounds> {
        let windows = Arc::clone(&self.0);
        within_time(PLACE_BUDGET, move || windows.place(request))
    }

    fn set_state(&self, caller: Caller, request: SetState) -> Answer<'_, ()> {
        if !caller.by_user {
            return reply(Err(Error::unsupported("a user action is required")));
        }
        let windows = Arc::clone(&self.0);
        within_time(PLACE_BUDGET, move || windows.set_state(request))
    }

    fn covered(&self, _: Caller, _: ()) -> Answer<'_, Vec<Bounds>> {
        let covering = self.0.covering();
        in_background(move || Ok(covering?()))
    }
}
