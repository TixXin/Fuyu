use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use app_kit::Lang;
use app_shell_core::{
    arbiter::desk::{Desk, Wishes},
    settings::IslandSettings,
};
use app_shell_native::{Moment, Signals};
use app_shell_ui::{Island, OpenIsland, open as open_island};
use gpui::{AsyncApp, WindowHandle};

use crate::{Done, fake::Fake};

const BETWEEN: Duration = Duration::from_secs(15);
const NOTICES: u32 = 5;

fn hear(island: &WindowHandle<Island>, moment: Moment, cx: &mut AsyncApp) {
    drop(island.update(cx, |island, window, cx| match moment {
        Moment::Pressed(at) => island.pressed(at, window, cx),
        Moment::ScreensChanged | Moment::Rescaled(_) => island.sit(cx),
        _ => {}
    }));
}

pub async fn open(lang: Lang, cx: &mut AsyncApp) -> Done<()> {
    let now = u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())?;
    let shown: Rc<RefCell<Option<WindowHandle<Island>>>> = Rc::default();
    let (reached, app) = (Rc::clone(&shown), cx.clone());
    let told: Rc<dyn Fn(Moment)> = Rc::new(move |moment| {
        let reached = Rc::clone(&reached);
        app.spawn(async move |cx| {
            let island = *reached.borrow();
            if let Some(island) = island {
                hear(&island, moment, cx);
            }
        })
        .detach();
    });
    let signals = Signals::listen(Rc::clone(&told))?;
    let fake = cx.update(|cx| Fake::new(lang, now, cx));
    let asked = OpenIsland {
        host: fake.clone(),
        settings: IslandSettings::default(),
        desk: Desk::new(Wishes::default(), []),
        signals,
        told,
    };
    let island = open_island(asked, cx).await?;
    *shown.borrow_mut() = Some(island);
    island.update(cx, |island, _, cx| {
        island.set_pages(fake.pages(), cx);
        island.set_trail(fake.trail(false), cx);
    })?;
    for turn in 1..=NOTICES {
        cx.background_executor().timer(BETWEEN).await;
        let id = turn.to_string();
        let notice = if turn.is_multiple_of(2) {
            fake.question(&id)
        } else {
            fake.reminder(&id)
        };
        let reply = island.update(cx, |island, window, cx| {
            island.notify_user(notice, window, cx)
        })?;
        println!("{reply:?}");
    }
    cx.background_executor().timer(BETWEEN).await;
    cx.update(|cx| cx.quit());
    Ok(())
}
