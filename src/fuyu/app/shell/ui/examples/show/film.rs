use std::{
    cell::RefCell,
    path::Path,
    rc::Rc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use app_kit::{Lang, Spec, Theme};
use app_shell_core::{
    arbiter::desk::{Desk, Wishes},
    open::session::OpenedBy,
    settings::IslandSettings,
};
use app_shell_ui::Island;
use gpui::{AppContext, AsyncApp, Bounds, Context, QuitMode, TestAppContext, Window, WindowBounds, WindowHandle, WindowKind, WindowOptions, point, px, size};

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

async fn stage(lang: Lang, cx: &mut AsyncApp) -> Done<WindowHandle<Island>> {
    stage_in(lang, |options| options, cx).await
}

async fn stage_in(lang: Lang, change: fn(WindowOptions) -> WindowOptions, cx: &mut AsyncApp) -> Done<WindowHandle<Island>> {
    cx.update(|cx| cx.set_quit_mode(QuitMode::Explicit));
    let now = u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())?;
    let opening = cx.update(|cx| {
        let fake = Fake::new(lang, now, cx);
        cx.open_window(change(hidden(size(px(900.0), px(560.0)))), move |_, cx| {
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
    for _ in 0..4 {
        cx.update(|cx| draw(&island, cx))?;
        cx.background_executor()
            .timer(Duration::from_secs(1) / 5)
            .await;
    }
    Ok(island)
}

fn report(round: usize, name: &str, mut spent: Vec<Duration>) {
    let first = spent[0];
    spent.sort();
    let ms = |time: Duration| time.as_secs_f64() * 1000.0;
    let at = |part: usize| ms(spent[(spent.len() - 1) * part / 100]);
    println!(
        "{round} {name}: {} frames, first {:.1} ms, half under {:.1} ms, 95% under {:.1} ms, longest {:.1} ms",
        spent.len(), ms(first), at(50), at(95), at(100)
    );
}

type Beats = Rc<RefCell<Vec<Instant>>>;

fn beat(beats: Beats, window: &mut Window) {
    beats.borrow_mut().push(Instant::now());
    window.on_next_frame(move |window, _| beat(beats, window));
}

pub async fn pace_on_screen(lang: Lang, cx: &mut AsyncApp) -> Done<()> {
    let shown = |options: WindowOptions| WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(40.0), px(1080.0)), size(px(900.0), px(560.0))))),
        show: true,
        kind: WindowKind::PopUp,
        inactive_frame_interval: None,
        ..options
    };
    let island = stage_in(lang, shown, cx).await?;
    let beats = Beats::default();
    let own = Rc::clone(&beats);
    cx.update_window(island.into(), |_, window, _| beat(own, window))?;
    for round in 1..=4 {
        for (name, act) in [("open", SCENES[0].2), ("close", SCENES[2].2)] {
            cx.background_executor().timer(Duration::from_secs(1) / 2).await;
            beats.borrow_mut().clear();
            let asked = Instant::now();
            cx.update(|cx| island.update(cx, act))?;
            cx.background_executor().timer(Duration::from_secs(2) / 5).await;
            let seen = beats.borrow().clone();
            let first = seen.first().map_or(Duration::ZERO, |first| *first - asked);
            let gaps: Vec<_> = seen.windows(2).map(|pair| pair[1] - pair[0]).collect();
            let late = |ms: u64| gaps.iter().filter(|gap| **gap > Duration::from_millis(ms)).count();
            println!(
                "{round} {name}: first frame after {:.0} ms, {} frames in 400 ms, over 12 ms: {}, over 20 ms: {}, over 34 ms: {}, longest {:.0} ms",
                first.as_secs_f64() * 1e3, seen.len(), late(12), late(20), late(34),
                gaps.iter().max().map_or(0.0, |gap| gap.as_secs_f64() * 1e3)
            );
        }
    }
    cx.update(|cx| cx.quit());
    Ok(())
}

pub fn pace_without_a_window(lang: Lang) {
    let mut cx = TestAppContext::single();
    let now = 1_766_800_000_000;
    let (island, cx) = cx.add_window_view(move |_, cx| {
        app_kit::install(Theme::new(&Spec { lang, ..Spec::default() }), cx);
        let fake = Fake::new(lang, now, cx);
        let desk = Desk::new(Wishes::default(), []);
        let mut island = Island::new(fake.clone(), IslandSettings::default(), desk, ROOM);
        island.set_pages(fake.pages(), cx);
        island.set_trail(fake.trail(false), cx);
        island
    });
    cx.simulate_resize(size(px(900.0), px(560.0)));
    cx.run_until_parked();
    for round in 1..=3 {
        for (name, lasts, act) in SCENES {
            cx.update(|window, cx| island.update(cx, |island, cx| act(island, window, cx)));
            let mut spent = Vec::new();
            for _ in 0..*lasts / 8 {
                spent.push(cx.update(|window, cx| {
                    let began = Instant::now();
                    window.refresh();
                    window.draw(cx).clear(cx);
                    began.elapsed()
                }));
                cx.executor().advance_clock(Duration::from_secs(1) / 125);
                cx.run_until_parked();
            }
            report(round, name, spent);
        }
    }
}

pub async fn pace(lang: Lang, cx: &mut AsyncApp) -> Done<()> {
    let island = stage(lang, cx).await?;
    for round in 1..=3 {
        for (name, lasts, act) in SCENES {
            cx.update(|cx| island.update(cx, act))?;
            let began = Instant::now();
            let mut spent = Vec::new();
            while began.elapsed().as_millis() < *lasts {
                spent.push(cx.update(|cx| {
                    let began = Instant::now();
                    draw(&island, cx).map(|()| began.elapsed())
                })?);
                cx.background_executor()
                    .timer(Duration::from_secs(1) / 1000)
                    .await;
            }
            report(round, name, spent);
        }
    }
    cx.update(|cx| cx.quit());
    Ok(())
}

pub async fn all(folder: &Path, lang: Lang, cx: &mut AsyncApp) -> Done<()> {
    std::fs::create_dir_all(folder)?;
    let island = stage(lang, cx).await?;
    let mut frames = Vec::new();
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
