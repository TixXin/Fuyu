use std::{path::Path, rc::Rc};

use app_kit::{Lang, Look, Spec, Theme, icon::IconSource, text::Span};
use app_shell_core::{
    arbiter::{
        desk::{Desk, Wishes},
        lane::Lane,
    },
    bar::{lanes::Side, room::WidthMode},
    open::dim::SeeThrough,
    place::Notch,
    settings::{BarTextAlign, IslandSettings},
};
use app_shell_ui::{CenterEntry, Island, Room, TrailEntry};
use gpui::{
    AppContext, AsyncApp, Bounds, Context, QuitMode, Window, WindowBackgroundAppearance,
    WindowBounds, WindowHandle, WindowOptions, point, px, size,
};

use crate::{Done, fake::Fake};

const ROOM: Room = Room {
    width: 700.0,
    height: 220.0,
};
const NOTCH: Notch = Notch::real(180.0, 32.0);

type Set = fn(&mut Island, &Rc<Fake>, &mut Window, &mut Context<Island>);

const STATES: &[(&str, Set)] = &[
    ("nothing", |_, _, _, _| {}),
    ("lyrics", |island, fake, _, cx| song(island, fake, cx)),
    ("lyrics-alone", |island, fake, _, cx| {
        island.set_trail(Vec::new(), cx);
        song(island, fake, cx);
    }),
    ("agent", |island, fake, _, cx| {
        song(island, fake, cx);
        let made = filled(Island::set_lines, |line| {
            line.key = "agent".into();
            line.plugin = "agent".into();
            line.name = "Claude".into();
            line.icon = Some(IconSource::Name("bot".into()));
            line.lane = Lane::NeedsYou;
            line.spans = vec![
                Span::new(fake.say("修复登录", "Fix the login")).bold(),
                Span::new(fake.say(" 等你确认", " waits for you")),
            ];
        });
        island.set_lines(vec![made], cx);
    }),
    ("long", |island, fake, _, cx| {
        let made = filled(Island::set_lines, |line| {
            line.key = "words".into();
            line.plugin = "words".into();
            line.icon = Some(IconSource::Name("languages".into()));
            line.spans = vec![Span::new(fake.say(
                "这一句 translation 很长，中英文 mixed together，一行放不下的时候 should end with dots，不能盖住右边",
                "A long sentence that never fits in one row and has to end with dots before it reaches the items",
            ))];
        });
        island.set_lines(vec![made], cx);
    }),
    ("name", |island, _, _, cx| {
        set(island, cx, |settings| settings.shows_name = true)
    }),
    ("name-alone", |island, _, _, cx| {
        island.set_trail(Vec::new(), cx);
        set(island, cx, |settings| settings.shows_name = true);
    }),
    ("no-words", |island, _, _, cx| {
        set(island, cx, |settings| settings.shows_text = false)
    }),
    ("dot", |island, _, _, cx| island.set_trail(Vec::new(), cx)),
    ("ground", |island, _, window, cx| {
        clear(island, (0.5, 1.0), window, cx)
    }),
    ("whole", |island, _, window, cx| {
        clear(island, (1.0, 0.35), window, cx)
    }),
    ("words-left", |island, fake, _, cx| wide(island, fake, BarTextAlign::Left, cx)),
    ("middle-left", |island, fake, _, cx| {
        wide(island, fake, BarTextAlign::Left, cx);
        let mut trail = fake.trail();
        for entry in &mut trail {
            entry.center = entry.key == "timer";
        }
        island.set_trail(trail, cx);
    }),
    ("plugin-middle", |island, _, _, cx| plugin_middle(island, cx)),
    ("plugin-middle-lyrics", |island, fake, _, cx| {
        song(island, fake, cx);
        plugin_middle(island, cx);
    }),
    ("words-center", |island, fake, _, cx| {
        wide(island, fake, BarTextAlign::Center, cx)
    }),
    ("banner", |island, fake, window, cx| {
        song(island, fake, cx);
        island.notify_user(fake.message(), window, cx);
    }),
];

fn set(island: &mut Island, cx: &mut Context<Island>, change: impl FnOnce(&mut IslandSettings)) {
    let mut settings = IslandSettings::default();
    change(&mut settings);
    island.set_settings(settings, cx);
}

fn clear(
    island: &mut Island,
    (ground, whole): (f64, f64),
    window: &mut Window,
    cx: &mut Context<Island>,
) {
    let look = SeeThrough {
        material: app_shell_core::settings::Material::Clear,
        fade: None,
        ground,
        closed: None,
        peek: None,
        island: whole,
        idle: None,
    };
    island.set_see_through(look, window, cx);
}

fn wide(island: &mut Island, fake: &Rc<Fake>, align: BarTextAlign, cx: &mut Context<Island>) {
    let mut trail = fake.trail();
    if let Some(first) = trail.first_mut() {
        first.side = Side::Left;
        first.text = "".into();
    }
    if let Some(last) = trail.last().cloned() {
        trail.push(TrailEntry {
            key: "awake".into(),
            icon: Some(IconSource::Name("coffee".into())),
            text: "".into(),
            ..last
        });
    }
    island.set_trail(trail, cx);
    set(island, cx, |settings| {
        settings.bar_mode = WidthMode::Fixed;
        settings.bar_fixed_width = 560.0;
        settings.shows_name = true;
        settings.text_align = align;
    });
}

fn plugin_middle(island: &mut Island, cx: &mut Context<Island>) {
    let entry = CenterEntry { key: "pattern#center".into(), plugin: "pattern".into() };
    island.set_center(Some(entry), cx);
}

fn filled<T: Default>(
    _: fn(&mut Island, Vec<T>, &mut Context<Island>),
    fill: impl FnOnce(&mut T),
) -> T {
    let mut made = T::default();
    fill(&mut made);
    made
}

fn song(island: &mut Island, fake: &Rc<Fake>, cx: &mut Context<Island>) {
    let words = fake.song().concat();
    let made = filled(Island::set_lines, |line| {
        line.key = "song".into();
        line.plugin = "song".into();
        line.name = fake.say("正在播放", "Now playing").into();
        line.icon = Some(IconSource::Name("music".into()));
        line.measure = words.clone().into();
        line.spans = vec![Span::new(words)];
    });
    island.set_lines(vec![made], cx);
}

fn hidden() -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(0.0), px(0.0)),
            size(px(ROOM.width as f32), px(ROOM.height as f32)),
        ))),
        titlebar: None,
        show: false,
        focus: false,
        window_background: WindowBackgroundAppearance::Transparent,
        ..WindowOptions::default()
    }
}

fn save(picture: gpui::BgraImage, notch: Option<Notch>, file: &Path) -> Done<()> {
    let size = picture.size();
    let (width, height) = (u32::try_from(size.width.0)?, u32::try_from(size.height.0)?);
    let mut bytes = picture.into_bytes();
    for pixel in bytes.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        let solid = u32::from(pixel[3]);
        for (part, under) in pixel.iter_mut().zip([110_u32, 140, 170]) {
            *part = ((u32::from(*part) * solid + under * (255 - solid)) / 255) as u8;
        }
        pixel[3] = 255;
    }
    let mut picture = image::RgbaImage::from_raw(width, height, bytes)
        .ok_or("the picture has the wrong length")?;
    if let Some(notch) = notch {
        let scale = f64::from(width) / ROOM.width;
        let middle = f64::from(width) / 2.0;
        for (x, y, pixel) in picture.enumerate_pixels_mut() {
            let aside = (f64::from(x) - middle).abs();
            if aside < notch.width * scale / 2.0 && f64::from(y) < notch.height * scale {
                *pixel = image::Rgba([60, 60, 60, 255]);
            }
        }
    }
    Ok(picture.save(file)?)
}

fn draw(island: &WindowHandle<Island>, cx: &mut gpui::App) -> Done<()> {
    cx.update_window((*island).into(), |_, window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    })?;
    Ok(())
}

pub async fn all(folder: &Path, cx: &mut AsyncApp) -> Done<()> {
    std::fs::create_dir_all(folder)?;
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        cx.set_quit_mode(QuitMode::Explicit);
    });
    for (lang, look, name) in [
        (Lang::Zh, Look::Dark, "zh-dark"),
        (Lang::En, Look::Light, "en-light"),
    ] {
        for (place, notch) in [("bar", None), ("notch", Some(NOTCH))] {
            for (state, set) in STATES {
                let opening = cx.update(|cx| {
                    let spec = Spec {
                        lang,
                        look,
                        ..Spec::default()
                    };
                    Theme::new(&spec).install(cx);
                    let fake = Fake::new(lang, cx);
                    cx.open_window(hidden(), move |window, cx| {
                        cx.new(|cx| {
                            let desk = Desk::new(Wishes::default(), []);
                            let settings = IslandSettings::default();
                            let mut island = Island::new(fake.clone(), settings, desk, ROOM);
                            island.set_notch(notch, cx);
                            island.set_trail(fake.trail(), cx);
                            set(&mut island, &fake, window, cx);
                            island
                        })
                    })
                });
                let rest = cx.update(|cx| Theme::of(cx).motion.fast);
                let island = opening.await?;
                for _ in 0..4 {
                    cx.update(|cx| draw(&island, cx))?;
                    cx.background_executor().timer(rest).await;
                }
                let file = folder.join(format!("{name}-{place}-{state}.png"));
                cx.update(|cx| {
                    draw(&island, cx)?;
                    let picture = island.update(cx, |_, window, _| window.render_to_image())??;
                    save(picture, notch.filter(|_| *state != "banner"), &file)?;
                    island.update(cx, |_, window, _| window.remove_window())?;
                    Done::Ok(())
                })?;
            }
        }
    }
    cx.update(|cx| cx.quit());
    Ok(())
}
