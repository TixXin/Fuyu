use std::{
    path::{Path, PathBuf},
    rc::Rc,
    time::{SystemTime, UNIX_EPOCH},
};

use app_kit::Theme;
use app_shell_core::{
    arbiter::{desk::{Desk, Wishes}, notices::{Mode, Notices}},
    bar::{closed::{ClosedBar, Content}, peek::PeekLayout},
    open::{collapse::Trigger, session::OpenedBy},
    place::{Notch, TuckStyle},
    settings::IslandSettings,
};
use app_shell_ui::{Island, Room};
use gpui::{
    AnyWindowHandle, App, AppContext, AsyncApp, Bounds, Context, ExternalPaths, FileDropEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput, QuitMode, Window,
    WindowBounds, WindowHandle, WindowOptions, point, px, size,
};

use crate::{
    Done,
    fake::Fake,
    scenes::{self, Scene, Shot},
};

pub const ROOM: Room = Room {
    width: 900.0,
    height: 560.0,
};

const CAMERA: Notch = Notch::real(200.0, 34.0);

pub type Set = fn(&mut Island, &Rc<Fake>, &mut Window, &mut Context<Island>);

fn fixed(island: &mut Island, content: Content, mode: Mode, window: &mut Window, cx: &mut Context<Island>) {
    let items = ["timer/trail", "issues/trail"].map(str::to_owned).to_vec();
    let closed = ClosedBar { content, items, ..ClosedBar::default() };
    island.set_settings(IslandSettings { closed, bar_fixed_width: 260.0, ..IslandSettings::default() }, cx);
    let notices = Notices { mode, missed: true, ..Notices::default() };
    island.configure_notices(notices, Default::default(), window, cx);
}

fn paged(island: &mut Island, fake: &Rc<Fake>, (rows, dual): (u8, bool), window: &mut Window, cx: &mut Context<Island>) {
    let mut settings = IslandSettings { trigger: Trigger::Preview, ..IslandSettings::default() };
    settings.peek.rows = rows;
    settings.peek.layout = if dual { PeekLayout::Dual } else { PeekLayout::Single };
    island.set_settings(settings, cx);
    let glance = fake.glance.get_or_init(|| crate::home::Glance::new(fake.lang, false, window, cx));
    let own = glance.pages(island.glance_room(), cx);
    island.set_own_pages(own, window, cx);
}

fn missed(island: &mut Island, fake: &Rc<Fake>, count: usize, window: &mut Window, cx: &mut Context<Island>) {
    island.configure_notices(Notices { mode: Mode::Glance, missed: true, ..Notices::default() }, Default::default(), window, cx);
    for at in 0..count {
        let mut one = fake.chat();
        one.banner.id = format!("chat-{at}");
        one.banner.title = format!("{} {}", one.banner.title, at + 1);
        island.notify_user(one, window, cx);
    }
}

fn tagged(island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
    let mut notices = Notices { missed: true, merges: true, brief: true, mode: Mode::Peek, ..Notices::default() };
    for (plugin, id) in [("issues", "3"), ("agent", "short"), ("agent", "next"), ("issues", "4")] {
        let route = notices.routes.entry(format!("{plugin}#{id}")).or_default();
        route.mode = Some(Mode::Tag);
    }
    island.configure_notices(notices, Default::default(), window, cx);
}

fn ebbing(island: &mut Island, fake: &Rc<Fake>, seconds: f64, mode: Mode, window: &mut Window, cx: &mut Context<Island>) {
    let mut notices = Notices { tide: true, ..Notices::default() };
    notices.routes.entry("agent#short".to_owned()).or_default().mode = Some(mode);
    island.configure_notices(notices, Default::default(), window, cx);
    let mut asks = fake.request("short");
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64();
    asks.banner.expires_at = Some((now + seconds) * 1000.0);
    island.notify_user(asks, window, cx);
}

fn dripping(island: &mut Island, fake: &Rc<Fake>, window: &mut Window, cx: &mut Context<Island>) {
    fixed(island, Content::Borrow, Mode::Drop, window, cx);
    for (id, icon, tone) in [("a", "message-circle", app_kit::Tone::Info), ("b", "check", app_kit::Tone::Good), ("c", "mail", app_kit::Tone::Accent)] {
        let mut one = fake.chat();
        (one.banner.id, one.icon, one.tone) = (id.into(), Some(icon.into()), tone);
        island.notify_user(one, window, cx);
    }
}

async fn alone<V: gpui::Render>(shot: Shot, folder: &Path, size: gpui::Size<gpui::Pixels>, view: V, cx: &mut AsyncApp) -> Done<()> {
    let opening = cx.update(|cx| cx.open_window(hidden(size), move |_, cx| cx.new(|_| view)));
    let window = opening.await?;
    let rest = cx.update(|cx| Theme::of(cx).motion.fast);
    cx.background_executor().timer(rest).await;
    let file = folder.join(format!("{}-{}.png", shot.style, shot.name));
    cx.update(|cx| {
        cx.update_window(window.into(), |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        })?;
        let image = window.update(cx, |_, window, _| window.render_to_image())??;
        window.update(cx, |_, window, _| window.remove_window())?;
        save(image, &file)
    })
}

async fn falling(shot: Shot, folder: &Path, island: &WindowHandle<Island>, cx: &mut AsyncApp) -> Done<()> {
    let frame = cx.update(|cx| Theme::of(cx).motion.fast) / 3;
    for step in 0..16 {
        let file = folder.join(format!("{}-{}-{step:02}.png", shot.style, shot.name));
        cx.update(|cx| {
            draw(island, cx)?;
            save(picture(island, cx)?, &file)
        })?;
        cx.background_executor().timer(frame).await;
    }
    Ok(())
}

async fn bubble(shot: Shot, folder: &Path, cx: &mut AsyncApp) -> Done<()> {
    let corner = shot.name == "pointer-corner";
    let lang = shot.spec().lang;
    let options = hidden(size(px(app_shell_ui::pointed::WIDE), px(app_shell_ui::pointed::TALL)));
    let opening = cx.update(|cx| {
        let mut said = Fake::new(lang, 0, cx).chat();
        said.icon = Some(if corner { "clipboard" } else { "languages" }.into());
        said.banner.title = match (corner, lang) {
            (true, app_kit::Lang::Zh) => "复制了一条",
            (true, app_kit::Lang::En) => "Copied one item",
            (false, app_kit::Lang::Zh) => "一座漂着的小岛，停在屏幕边上，不挡路。它平时只有一条，要用的时候往下长。",
            (false, app_kit::Lang::En) => "A small island that floats at the edge of the screen and stays out of the way until you need it.",
        }.into();
        said.banner.body.clear();
        said.page = Some("main".into());
        cx.open_window(options, move |_, cx| cx.new(|_| app_shell_ui::pointed::Bubble::picture(said, corner)))
    });
    let window = opening.await?;
    let rest = cx.update(|cx| Theme::of(cx).motion.fast);
    cx.background_executor().timer(rest).await;
    let file = folder.join(format!("{}-{}.png", shot.style, shot.name));
    cx.update(|cx| {
        cx.update_window(window.into(), |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        })?;
        let image = window.update(cx, |_, window, _| window.render_to_image())??;
        window.update(cx, |_, window, _| window.remove_window())?;
        save(image, &file)
    })
}

pub const STATES: &[(&str, Set)] = &[
    ("bar-empty", |island, _, _, cx| {
        island.set_trail(Vec::new(), cx)
    }),
    ("bar", |_, _, _, _| {}),
    ("bar-sung", |island, fake, _, cx| {
        island.set_trail(fake.sung_trail(), cx)
    }),
    ("strip", |island, _, window, cx| {
        island.tuck_away(window, cx)
    }),
    ("strip-line", |island, _, window, cx| {
        let mut settings = IslandSettings::default();
        settings.tuck.style = TuckStyle::Line;
        settings.tuck.lip_width = 160.0;
        island.set_settings(settings, cx);
        island.tuck_away(window, cx);
    }),
    ("bar-full", |island, fake, _, cx| {
        island.set_trail(fake.trail(true), cx)
    }),
    ("bar-more", |island, fake, window, cx| {
        island.set_trail(fake.trail(true), cx);
        island.list_more(window, cx);
    }),
    ("peek-cover", |island, fake, window, cx| {
        let mut settings = IslandSettings {
            trigger: Trigger::Preview,
            ..IslandSettings::default()
        };
        settings.peek.layout = PeekLayout::Single;
        island.set_settings(settings, cx);
        island.set_hovers(fake.hover_cover(), cx);
        island.peek(window, cx);
    }),
    ("peek-dual", |island, fake, window, cx| {
        let mut settings = IslandSettings {
            trigger: Trigger::Preview,
            ..IslandSettings::default()
        };
        settings.peek.layout = PeekLayout::Dual;
        island.set_settings(settings, cx);
        island.set_hovers(fake.hover_dual(), cx);
        island.peek(window, cx);
    }),
    ("banner", |island, fake, window, cx| {
        island.notify_user(fake.reminder("1"), window, cx);
    }),
    ("banner-line", |island, fake, window, cx| {
        island.notify_user(fake.caps_banner(), window, cx);
    }),
    ("banner-view", |island, fake, window, cx| {
        island.notify_user(fake.volume_banner(), window, cx);
    }),
    ("banner-question", |island, fake, window, cx| {
        island.notify_user(fake.reminder("1"), window, cx);
        island.notify_user(fake.reminder("2"), window, cx);
        island.notify_user(fake.question("3"), window, cx);
    }),
    ("approval", |island, fake, window, cx| {
        island.notify_user(fake.request("short"), window, cx);
        island.notify_user(fake.request("next"), window, cx);
    }),
    ("approval-long", |island, fake, window, cx| {
        island.notify_user(fake.request("long"), window, cx);
    }),
    ("approval-read", |island, fake, window, cx| {
        island.notify_user(fake.request("long"), window, cx);
    }),
    ("panel-approval", |island, fake, window, cx| {
        island.notify_user(fake.request("long"), window, cx);
        island.open_at(Some("levels/main"), OpenedBy::Click, window, cx);
    }),
    ("panel", |island, _, window, cx| {
        island.unfold(OpenedBy::Click, window, cx)
    }),
    ("panel-near", |island, _, window, cx| {
        island.unfold(OpenedBy::Click, window, cx)
    }),
    ("panel-pointed", |island, _, window, cx| {
        island.unfold(OpenedBy::Click, window, cx)
    }),
    ("panel-files", |_, _, _, _| {}),
    ("panel-turned", |island, _, window, cx| {
        island.unfold(OpenedBy::Click, window, cx);
        island.step(true, window, cx);
    }),
    ("panel-list", |island, _, window, cx| {
        island.open_at(Some("issues/main"), OpenedBy::Click, window, cx)
    }),
    ("panel-starting", |island, _, window, cx| {
        island.open_at(Some("late/main"), OpenedBy::Click, window, cx)
    }),
    ("panel-stuck", |island, _, window, cx| {
        island.open_at(Some("gone/main"), OpenedBy::Click, window, cx)
    }),
    ("panel-banner", |island, fake, window, cx| {
        island.notify_user(fake.question("3"), window, cx);
        island.open_at(Some("levels/main"), OpenedBy::Click, window, cx);
    }),
    ("panel-no-pages", |island, _, window, cx| {
        island.set_pages(Vec::new(), cx);
        island.unfold(OpenedBy::Click, window, cx);
    }),
    ("panel-narrow", |island, _, window, cx| {
        let mut settings = IslandSettings::default();
        settings.panel.width = 480.0;
        island.set_settings(settings, cx);
        island.open_at(Some("levels/main"), OpenedBy::Click, window, cx);
    }),
    ("notch-bar", |island, fake, _, cx| {
        island.set_notch(Some(CAMERA), cx);
        island.set_trail(fake.trail(true), cx);
    }),
    ("notch-strip", |island, _, window, cx| {
        island.set_notch(Some(CAMERA), cx);
        island.tuck_away(window, cx);
    }),
    ("notch-banner", |island, fake, window, cx| {
        island.set_notch(Some(CAMERA), cx);
        island.notify_user(fake.reminder("1"), window, cx);
    }),
    ("notch-banner-line", |island, fake, window, cx| {
        island.set_notch(Some(CAMERA), cx);
        island.notify_user(fake.caps_banner(), window, cx);
    }),
    ("fixed-mark", |island, fake, window, cx| {
        fixed(island, Content::Fixed, Mode::Peek, window, cx);
        island.set_trail(fake.waiting_trail(), cx);
    }),
    ("fixed-borrow", |island, fake, window, cx| {
        fixed(island, Content::Borrow, Mode::Peek, window, cx);
        island.set_trail(fake.waiting_trail(), cx);
    }),
    ("fixed-peek", |island, fake, window, cx| {
        fixed(island, Content::Fixed, Mode::Peek, window, cx);
        island.set_trail(fake.waiting_trail(), cx);
        island.notify_user(fake.chat(), window, cx);
    }),
    ("fixed-flip", |island, fake, window, cx| {
        fixed(island, Content::Fixed, Mode::Flip, window, cx);
        island.set_trail(fake.trail(false), cx);
    }),
    ("notch-borrow", |island, fake, window, cx| {
        island.set_notch(Some(CAMERA), cx);
        fixed(island, Content::Borrow, Mode::Peek, window, cx);
        island.set_trail(fake.waiting_trail(), cx);
    }),
    ("notch-peek", |island, fake, window, cx| {
        island.set_notch(Some(CAMERA), cx);
        fixed(island, Content::Fixed, Mode::Peek, window, cx);
        island.set_trail(fake.waiting_trail(), cx);
        island.notify_user(fake.chat(), window, cx);
    }),
    ("glance-now", |island, fake, window, cx| {
        paged(island, fake, (1, false), window, cx);
        missed(island, fake, 4, window, cx);
        island.peek(window, cx);
    }),
    ("glance-now-tall", |island, fake, window, cx| {
        paged(island, fake, (2, true), window, cx);
        island.set_hovers(fake.hover_dual(), cx);
        missed(island, fake, 3, window, cx);
        island.peek(window, cx);
    }),
    ("glance-empty", |island, fake, window, cx| {
        paged(island, fake, (1, false), window, cx);
        island.peek(window, cx);
        island.go_glance(0, window, cx);
    }),
    ("glance-own", |island, fake, window, cx| {
        paged(island, fake, (1, false), window, cx);
        island.peek(window, cx);
    }),
    ("glance-own-tall", |island, fake, window, cx| {
        paged(island, fake, (2, false), window, cx);
        island.peek(window, cx);
    }),
    ("glance-edit", |island, fake, window, cx| {
        fake.glance.get_or_init(|| crate::home::Glance::new(fake.lang, true, window, cx));
        let entry = app_shell_ui::PageEntry { key: "fuyu#glance".into(), title: fake.say("浮笺", "Glance").into(), ..crate::home::entry(fake) };
        island.set_pages(vec![entry], cx);
        island.open_at(Some("fuyu#glance"), OpenedBy::Click, window, cx);
    }),
    ("tags", |island, fake, window, cx| {
        tagged(island, window, cx);
        island.notify_user(fake.question("3"), window, cx);
        island.notify_user(fake.request("short"), window, cx);
        island.notify_user(fake.request("next"), window, cx);
    }),
    ("tags-one", |island, fake, window, cx| {
        island.set_notch(Some(CAMERA), cx);
        tagged(island, window, cx);
        island.notify_user(fake.request("short"), window, cx);
    }),
    ("merged", |island, fake, window, cx| {
        tagged(island, window, cx);
        for (id, title) in [("a", "小林"), ("b", "产品群"), ("c", "老王")] {
            let mut one = fake.chat();
            one.banner.id = id.into();
            one.banner.title = title.into();
            island.notify_user(one, window, cx);
        }
    }),
    ("brief", |island, fake, window, cx| {
        tagged(island, window, cx);
        fake.locked.set(true);
        for title in ["小林：晚上八点还开会吗？", "构建完成", "产品群有 6 条新消息", "快递到了", "明天有雨", "老王：收到"] {
            let mut one = fake.chat();
            one.banner.id = title.into();
            one.banner.title = title.into();
            island.notify_user(one, window, cx);
        }
        fake.locked.set(false);
        island.look_back(window, cx);
    }),
    ("ripple", |island, fake, window, cx| {
        fixed(island, Content::Fixed, Mode::Ripple, window, cx);
        island.notify_user(fake.chat(), window, cx);
    }),
    ("jelly", |island, fake, window, cx| {
        fixed(island, Content::Borrow, Mode::Jelly, window, cx);
        island.notify_user(fake.chat(), window, cx);
    }),
    ("jelly-still", |island, fake, window, cx| {
        island.set_notch(Some(CAMERA), cx);
        fixed(island, Content::Borrow, Mode::Jelly, window, cx);
        let mut done = fake.chat();
        done.tone = app_kit::Tone::Good;
        done.icon = Some("check".into());
        island.notify_user(done, window, cx);
    }),
    ("drops-fall", |island, fake, window, cx| {
        fixed(island, Content::Borrow, Mode::Drop, window, cx);
        island.notify_user(fake.chat(), window, cx);
    }),
    ("drops", |island, fake, window, cx| dripping(island, fake, window, cx)),
    ("drops-open", |island, fake, window, cx| dripping(island, fake, window, cx)),
    ("drops-notch", |island, fake, window, cx| {
        island.set_notch(Some(CAMERA), cx);
        dripping(island, fake, window, cx);
    }),
    ("sign", |_, _, _, _| {}),
    ("edge-light", |_, _, _, _| {}),
    ("tide-tag", |island, fake, window, cx| ebbing(island, fake, 80.0, Mode::Tag, window, cx)),
    ("tide-last", |island, fake, window, cx| ebbing(island, fake, 20.0, Mode::Tag, window, cx)),
    ("tide-card", |island, fake, window, cx| ebbing(island, fake, 50.0, Mode::Banner, window, cx)),
    ("tide-still", |island, fake, window, cx| ebbing(island, fake, 20.0, Mode::Tag, window, cx)),
    ("pointer", |_, _, _, _| {}),
    ("pointer-corner", |_, _, _, _| {}),
    ("notch-panel", |island, _, window, cx| {
        island.set_notch(Some(CAMERA), cx);
        island.unfold(OpenedBy::Click, window, cx);
    }),
];

pub fn hidden(size: gpui::Size<gpui::Pixels>) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(0.0), px(0.0)),
            size,
        ))),
        titlebar: None,
        show: false,
        focus: false,
        window_background: gpui::WindowBackgroundAppearance::Transparent,
        ..WindowOptions::default()
    }
}

pub fn save(picture: gpui::BgraImage, file: &Path) -> Done<()> {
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
    let picture = image::RgbaImage::from_raw(width, height, bytes)
        .ok_or("the picture has the wrong length")?;
    Ok(picture.save(file)?)
}

pub fn picture(island: &WindowHandle<Island>, cx: &mut gpui::App) -> Done<gpui::BgraImage> {
    Ok(island.update(cx, |_, window, _| window.render_to_image())??)
}

fn point_at(island: &WindowHandle<Island>, (x, y): (f32, f32), cx: &mut gpui::App) -> Done<()> {
    let moved = MouseMoveEvent {
        position: point(px(x), px(y)),
        ..MouseMoveEvent::default()
    };
    cx.update_window((*island).into(), |_, window, cx| {
        window.dispatch_event(PlatformInput::MouseMove(moved), cx);
    })?;
    Ok(())
}

fn pull(island: &WindowHandle<Island>, at: (f32, f32), by: (i32, i32), round: usize, cx: &mut App) -> Done<()> {
    let position = point(px(at.0), px(at.1));
    let (put, event) = match round {
        0 => return point_at(island, at, cx),
        1 => ((0, 0), PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position, click_count: 1, ..MouseDownEvent::default() })),
        2 => (by, PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: Some(MouseButton::Left), ..MouseMoveEvent::default() })),
        _ => return Ok(()),
    };
    scenes::CURSOR.set(Some(app_shell_native::Point { x: put.0, y: put.1 }));
    cx.update_window((*island).into(), |_, window, cx| {
        window.dispatch_event(event, cx);
    })?;
    Ok(())
}

pub fn draw(island: &WindowHandle<Island>, cx: &mut gpui::App) -> Done<()> {
    cx.update_window((*island).into(), |_, window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    })?;
    Ok(())
}

fn drag_files(island: &WindowHandle<Island>, cx: &mut App) -> Done<()> {
    let entered = FileDropEvent::Entered {
        position: point(px(450.0), px(20.0)),
        paths: ExternalPaths([PathBuf::from("notes.txt")].into_iter().collect()),
    };
    AnyWindowHandle::from(*island).update(cx, |_, window, cx| {
        window.dispatch_event(PlatformInput::FileDrop(entered), cx);
        window.draw(cx).clear(cx);
    })?;
    Ok(())
}

fn open_menu(island: &WindowHandle<Island>, scene: Scene, cx: &mut App) -> Done<()> {
    let bounds = island
        .update(cx, |island, _, _| island.outline_drawn())?
        .ok_or("the panel has no bounds")?;
    let x = if matches!(scene, Scene::Menu | Scene::Pages) {
        218.0
    } else {
        370.0
    };
    let position = bounds.origin + point(px(x), px(27.0));
    cx.update_window((*island).into(), |_, window, cx| {
        window.dispatch_event(
            PlatformInput::MouseMove(MouseMoveEvent {
                position,
                ..MouseMoveEvent::default()
            }),
            cx,
        );
        window.dispatch_event(
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position,
                modifiers: Default::default(),
                click_count: 1,
                first_mouse: false,
            }),
            cx,
        );
        window.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position,
                modifiers: Default::default(),
                click_count: 1,
            }),
            cx,
        );
    })?;
    Ok(())
}

fn prepare(shot: Shot, island: &WindowHandle<Island>, round: usize, cx: &mut App) -> Done<()> {
    draw(island, cx)?;
    match shot.scene {
        Scene::Original(_) if shot.name == "panel-pointed" => point_at(island, (842.0, 190.0), cx)?,
        Scene::Original(_) if shot.name == "drops-open" => point_at(island, (450.0, 60.0), cx)?,
        Scene::Original(_) if shot.name == "panel-near" => point_at(island, (800.0, 190.0), cx)?,
        Scene::Original(_) if shot.name == "approval-read" => {
            island.update(cx, |island, _, cx| {
                for _ in 0..12 {
                    island.page_card(cx);
                }
            })?
        }
        Scene::Original(_) if shot.name == "panel-files" => drag_files(island, cx)?,
        Scene::Floating(true) | Scene::Dock(_, true) => {
            let Some(shown) = island.update(cx, |island, _, _| island.outline_drawn())? else { return Ok(()) };
            let [left, top, right, bottom] = [shown.left(), shown.top(), shown.right(), shown.bottom()].map(f32::from);
            let at = match shot.name {
                "float-top" => (left + 120.0, top + 5.0),
                "float-top-corner" | "bottom-top-corner" => (left + 6.0, top + 6.0),
                "float-corner" | "top-corner" => (right - 6.0, bottom - 6.0),
                "float-outside" => (right + 8.0, top + 160.0),
                "float-lifted" => return pull(island, (left - 8.0, top - 8.0), (-40, -60), round, cx),
                "size-near" => return pull(island, (right - 5.0, top + 100.0), (95, 0), round, cx),
                "size-on" => return pull(island, (right - 5.0, top + 100.0), (119, 0), round, cx),
                "size-height" => return pull(island, (left + 120.0, bottom - 5.0), (0, 180), round, cx),
                "size-corner" => return pull(island, (right - 6.0, bottom - 6.0), (100, 200), round, cx),
                "size-corner-on" => return pull(island, (right - 6.0, bottom - 6.0), (118, 236), round, cx),
                _ => return Ok(()),
            };
            point_at(island, at, cx)?
        }
        Scene::Dock(_, false) | Scene::Floating(false) => {
            let Some(shown) = island.update(cx, |island, _, _| island.outline_drawn())? else { return Ok(()) };
            let at = (f32::from(shown.right()) + 6.0, f32::from(shown.top()) + 20.0);
            match shot.name {
                "bar-rim" => point_at(island, at, cx)?,
                "bar-wide" | "bar-float-wide" => return pull(island, at, (45, 0), round, cx),
                "bar-fits" => return pull(island, at, (3, 0), round, cx),
                _ => {}
            }
        }
        Scene::Actions | Scene::Menu | Scene::Pages if round == 1 => {
            open_menu(island, shot.scene, cx)?
        }
        Scene::Pages if round == 2 => {
            let end = gpui::Keystroke::parse("end").map_err(|_| "invalid End keystroke")?;
            cx.update_window((*island).into(), |_, window, cx| {
                window.dispatch_keystroke(end, cx);
            })?;
        }
        _ => {}
    }
    Ok(())
}

async fn take(shot: Shot, folder: &Path, now: u64, cx: &mut AsyncApp) -> Done<()> {
    let spec = shot.spec();
    let lang = spec.lang;
    cx.update(|cx| {
        cx.set_reduce_motion(!matches!(shot.name, "bar-sung" | "drops-fall" | "ripple" | "jelly" | "tide-tag" | "tide-last" | "tide-card"));
        Theme::new(&spec).install(cx);
    });
    if matches!(shot.scene, Scene::Popup) {
        return crate::popup::shoot(folder, lang, shot.style, cx).await;
    }
    if shot.name == "sign" {
        let title = if lang == app_kit::Lang::Zh { "fuyu 等你批准：Bash cargo build" } else { "fuyu wants to run cargo build" };
        let said = app_shell_ui::stuck::Said { title: title.into(), label: title.into(), icon: Some("bot".into()), others: 1 };
        let room = size(px(app_shell_ui::stuck::WIDE), px(app_shell_ui::stuck::TALL));
        return alone(shot, folder, room, app_shell_ui::stuck::Sign::picture(said), cx).await;
    }
    if shot.name == "edge-light" {
        let room = size(px(900.0), px(40.0));
        return alone(shot, folder, room, app_shell_ui::edge::EdgeLight::new(app_kit::Tone::Warn), cx).await;
    }
    if shot.name.starts_with("pointer") {
        return bubble(shot, folder, cx).await;
    }
    let canvas = shot.scene.canvas();
    let dimensions = size(px(canvas.width as f32), px(canvas.height as f32));
    let mut options = hidden(dimensions);
    if !matches!(shot.scene, Scene::Original(_)) {
        options.kind = gpui::WindowKind::PopUp;
        options.is_resizable = false;
        options.window_min_size = Some(dimensions);
    }
    let fake = cx.update(|cx| Fake::new(lang, now, cx));
    let host = fake.clone();
    let opening = cx.update(|cx| {
        cx.open_window(options, move |window, cx| {
            cx.new(|cx| {
                let desk = Desk::new(Wishes::default(), []);
                let mut island = Island::new(host.clone(), IslandSettings::default(), desk, canvas);
                shot.scene.setup(&mut island, &host, window, cx);
                island
            })
        })
    });
    let rest = cx.update(|cx| Theme::of(cx).motion.fast);
    let island = opening.await?;
    if shot.name == "drops-fall" {
        falling(shot, folder, &island, cx).await?;
    }
    for round in 0..3 {
        cx.update(|cx| prepare(shot, &island, round, cx))?;
        if shot.name == "fixed-flip" && round == 0 {
            let fake = fake.clone();
            island.update(cx, |island, window, cx| island.notify_user(fake.chat(), window, cx))?;
        }
        cx.background_executor().timer(rest).await;
    }
    if shot.name == "jelly" {
        for _ in 0..8 {
            cx.background_executor().timer(rest).await;
            cx.update(|cx| draw(&island, cx))?;
        }
    }
    let file = folder.join(format!("{}-{}.png", shot.style, shot.name));
    cx.update(|cx| {
        draw(&island, cx)?;
        let image = picture(&island, cx)?;
        if !matches!(shot.scene, Scene::Original(_)) {
            let work = shot.scene.work();
            island.update(cx, |island, window, _| {
                let viewport = window.viewport_size();
                let drawn = island.outline_drawn();
                let visible = drawn.map(|area| {
                    let left = area.origin.x.max(px(0.0));
                    let right = (area.origin.x + area.size.width).min(viewport.width);
                    (right - left).max(px(0.0))
                });
                println!(
                    "{} work={}x{} panel-request={} available={} viewport={viewport:?} png={:?} {:?} {drawn:?} visible-width={visible:?} active={:?}",
                    file.display(), work.width, work.height, shot.scene.width(), shot.scene.available(),
                    image.size(), island.face(), island.active_page()
                );
            })?;
            if let Some(home) = fake.home.get() {
                home.report(cx);
            }
        }
        save(image, &file)?;
        if shot.name == "panel-files" {
            cx.update_window(island.into(), |_, window, cx| {
                let left = PlatformInput::FileDrop(FileDropEvent::Exited);
                window.dispatch_event(left, cx);
            })?;
        }
        island.update(cx, |_, window, _| window.remove_window())?;
        Done::Ok(())
    })
}

pub async fn all(folder: &Path, words: &[String], cx: &mut AsyncApp) -> Done<()> {
    let shots = scenes::select(words)?;
    std::fs::create_dir_all(folder)?;
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        cx.set_quit_mode(QuitMode::Explicit);
    });
    let now = u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())?;
    for shot in shots {
        take(shot, folder, now, cx).await?;
    }
    cx.update(|cx| cx.quit());
    Ok(())
}
