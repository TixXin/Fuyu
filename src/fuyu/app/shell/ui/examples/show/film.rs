use std::{
    path::Path,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use app_kit::Lang;
use app_shell_core::{
    arbiter::desk::{Desk, Wishes},
    open::session::OpenedBy,
    settings::IslandSettings,
};
use app_shell_ui::Island;
use gpui::{AppContext, AsyncApp, Context, QuitMode, Window, px, size};

use crate::{
    Done,
    fake::Fake,
    shoot::{ROOM, draw, hidden, picture, save},
};

type Act = fn(&mut Island, &mut Window, &mut Context<Island>);

const SCENES: &[(&str, u128, Act)] = &[
    ("1-open", 640, |island, window, cx| {
        island.unfold(OpenedBy::Click, window, cx)
    }),
    ("2-turn", 640, |island, window, cx| {
        island.step(true, window, cx)
    }),
    ("3-close", 480, |island, window, cx| island.fold(window, cx)),
    ("4-open-again", 120, |island, window, cx| {
        island.unfold(OpenedBy::Click, window, cx)
    }),
    ("5-turned-back", 480, |island, window, cx| {
        island.fold(window, cx)
    }),
    ("6-tuck", 400, |island, window, cx| {
        island.tuck_away(window, cx)
    }),
    ("7-out", 400, |island, window, cx| {
        island.bring_out(window, cx)
    }),
    ("8-open", 640, |island, window, cx| {
        island.unfold(OpenedBy::Click, window, cx)
    }),
    ("9-tuck-open", 480, |island, window, cx| {
        island.tuck_away(window, cx)
    }),
];

pub async fn all(folder: &Path, lang: Lang, cx: &mut AsyncApp) -> Done<()> {
    std::fs::create_dir_all(folder)?;
    cx.update(|cx| cx.set_quit_mode(QuitMode::Explicit));
    let now = u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())?;
    let opening = cx.update(|cx| {
        let fake = Fake::new(lang, now, cx);
        cx.open_window(hidden(size(px(900.0), px(560.0))), move |_, cx| {
            cx.new(|cx| {
                let desk = Desk::new(Wishes::default(), []);
                let mut island = Island::new(fake.clone(), IslandSettings::default(), desk, ROOM);
                island.set_pages(fake.pages(), cx);
                island.set_trail(fake.trail(false), cx);
                island
            })
        })
    });
    let island = opening.await?;
    let mut frames = Vec::new();
    for _ in 0..4 {
        cx.update(|cx| draw(&island, cx))?;
        cx.background_executor()
            .timer(Duration::from_secs(1) / 5)
            .await;
    }
    for (name, lasts, act) in SCENES {
        cx.update(|cx| island.update(cx, act))?;
        let began = Instant::now();
        loop {
            let at = began.elapsed().as_millis();
            let frame = cx.update(|cx| {
                draw(&island, cx)?;
                picture(&island, cx)
            })?;
            frames.push((folder.join(format!("{name}-{at:04}.png")), frame));
            if at >= *lasts {
                break;
            }
            cx.background_executor()
                .timer(Duration::from_secs(1) / 120)
                .await;
        }
    }
    for (file, frame) in frames {
        save(frame, &file)?;
    }
    cx.update(|cx| cx.quit());
    Ok(())
}
