use std::sync::Arc;

use app_kernel::Kernel;
use app_system_base::{Error, Result as SystemResult, blob::Blobs, reply::owner, subscription::Subscription};
use app_system_capture::{
    long::Wheel,
    pick::{Keys, Picks, Pressed, ScreenPickService, Stage},
    screen::Screens,
};
use app_system_input::{hotkey::Hotkeys, wheel};
use fuyu_system_capture::pick::ScreenPickV1;
use fuyu_system_input::hotkey::Unregister;

const OWNER: &str = "fuyu";
const ESCAPE: &str = "screen-pick";

struct Escape(Option<Arc<Hotkeys>>);

impl Keys for Escape {
    fn hold_escape(&self, pressed: Pressed) -> SystemResult<Subscription> {
        let hotkeys = self.0.clone().ok_or_else(|| Error::unsupported("there are no shortcuts"))?;
        hotkeys.hold_escape(OWNER, ESCAPE, move || pressed())?;
        Ok(Subscription::new(move || {
            drop(hotkeys.unregister(OWNER, Unregister { id: ESCAPE.to_owned() }));
        }))
    }
}

struct Scrolls;

impl Wheel for Scrolls {
    fn scroll(&self, centre: (i32, i32), amount: i32, sideways: bool) -> bool {
        wheel::scroll(centre, amount, sideways)
    }
}

pub fn screen_pick(kernel: &Kernel, screens: Arc<Screens>, blobs: Blobs, stage: Arc<dyn Stage>, hotkeys: Option<Arc<Hotkeys>>) -> Result<(), String> {
    let picks = Picks::new(screens, blobs, stage, Arc::new(Escape(hotkeys)));
    picks.scrolling(Arc::new(Scrolls));
    let released = Arc::clone(&picks);
    let served = Arc::clone(&picks);
    kernel.system(
        "screen-pick",
        move |plugin| released.release(plugin),
        move |ctx| {
            ctx.provide::<ScreenPickV1>(Arc::new(ScreenPickService(served)))
                .own(ScreenPickV1::picked(), move |caller, (), out| picks.listen(owner(&caller), out))
                .by_user();
            Ok(())
        },
    )
}
