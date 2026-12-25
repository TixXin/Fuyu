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
use gpui::{AsyncApp, Context, Window, WindowHandle};

use crate::{Done, fake::Fake};

const BETWEEN: Duration = Duration::from_secs(15);
const NOTICES: u32 = 5;

type Act = fn(&mut Island, &Fake, &mut Window, &mut Context<Island>);

const STEPS: &[(&str, u64, Act)] = &[
    ("bar", 3, |_, _, _, _| {}),
    ("tucked", 3, |island, _, window, cx| {
        island.tuck_away(window, cx)
    }),
    ("request", 3, |island, fake, window, cx| {
        island.notify_user(fake.request("long"), window, cx);
    }),
    ("paged", 3, |island, _, window, cx| {
        for _ in 0..3 {
            island.press_card_key("Ctrl+Alt+Y", window, cx);
        }
    }),
    ("denied", 3, |island, _, window, cx| {
        island.press_card_key("Ctrl+Alt+N", window, cx);
    }),
    ("out", 3, |island, _, window, cx| {
        island.bring_out(window, cx)
    }),
    ("nobody-takes-files", 7, |island, _, _, cx| {
        let settings = IslandSettings {
            opens_for_files: false,
            ..IslandSettings::default()
        };
        island.set_settings(settings, cx);
    }),
    ("takes-files", 9, |island, _, _, cx| {
        island.set_settings(IslandSettings::default(), cx);
    }),
];

fn hear(island: &WindowHandle<Island>, moment: Moment, cx: &mut AsyncApp) {
    drop(island.update(cx, |island, window, cx| match moment {
        Moment::Pressed(at) => island.pressed(at, window, cx),
        Moment::ScreensChanged | Moment::Rescaled(_) => island.sit(cx),
        _ => {}
    }));
}

async fn walk(island: &WindowHandle<Island>, fake: &Fake, cx: &mut AsyncApp) -> Done<()> {
    for (name, seconds, act) in STEPS {
        println!("step {name}");
        island.update(cx, |island, window, cx| act(island, fake, window, cx))?;
        cx.background_executor()
            .timer(Duration::from_secs(*seconds))
            .await;
    }
    cx.update(|cx| cx.quit());
    Ok(())
}

pub async fn open(lang: Lang, tour: bool, cx: &mut AsyncApp) -> Done<()> {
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
        island.set_headers(fake.headers(), cx);
        island.set_trail(fake.trail(false), cx);
    })?;
    if tour {
        return walk(&island, &fake, cx).await;
    }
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
