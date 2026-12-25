use std::{
    path::{Path, PathBuf},
    rc::Rc,
    time::{SystemTime, UNIX_EPOCH},
};

use app_kit::{Lang, Look, Spec, Theme};
use app_shell_core::{
    arbiter::desk::{Desk, Wishes},
    bar::peek::PeekLayout,
    open::{collapse::Trigger, session::OpenedBy},
    place::{Notch, TuckStyle},
    settings::IslandSettings,
};
use app_shell_ui::{Island, Room};
use gpui::{
    AnyWindowHandle, App, AppContext, AsyncApp, Bounds, Context, ExternalPaths, FileDropEvent,
    MouseMoveEvent, PlatformInput, QuitMode, Window, WindowBounds, WindowHandle, WindowOptions,
    point, px, size,
};

use crate::{Done, fake::Fake};

pub const ROOM: Room = Room {
    width: 900.0,
    height: 560.0,
};

const CAMERA: Notch = Notch::real(200.0, 34.0);

type Set = fn(&mut Island, &Rc<Fake>, &mut Window, &mut Context<Island>);

const STATES: &[(&str, Set)] = &[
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

fn point_at(island: &WindowHandle<Island>, cx: &mut gpui::App) -> Done<()> {
    let moved = MouseMoveEvent {
        position: point(px(842.0), px(190.0)),
        ..MouseMoveEvent::default()
    };
    cx.update_window((*island).into(), |_, window, cx| {
        window.dispatch_event(PlatformInput::MouseMove(moved), cx);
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

pub async fn all(folder: &Path, cx: &mut AsyncApp) -> Done<()> {
    std::fs::create_dir_all(folder)?;
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        cx.set_quit_mode(QuitMode::Explicit);
    });
    let now = u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())?;
    for (lang, look, name) in [
        (Lang::Zh, Look::Dark, "zh-dark"),
        (Lang::En, Look::Light, "en-light"),
        (Lang::Zh, Look::Dark, "zh-strong"),
    ] {
        for (state, set) in STATES {
            let options = hidden(size(px(900.0), px(560.0)));
            let opening = cx.update(|cx| {
                cx.set_reduce_motion(*state != "bar-sung");
                Theme::new(&Spec {
                    lang,
                    look,
                    contrast: name.ends_with("strong"),
                    ..Spec::default()
                })
                .install(cx);
                let fake = Fake::new(lang, now, cx);
                cx.open_window(options, move |window, cx| {
                    cx.new(|cx| {
                        let desk = Desk::new(Wishes::default(), []);
                        let mut island =
                            Island::new(fake.clone(), IslandSettings::default(), desk, ROOM);
                        island.set_pages(fake.pages(), cx);
                        island.set_headers(fake.headers(), cx);
                        island.set_trail(fake.trail(false), cx);
                        set(&mut island, &fake, window, cx);
                        island
                    })
                })
            });
            let rest = cx.update(|cx| Theme::of(cx).motion.fast);
            let island = opening.await?;
            for _ in 0..3 {
                cx.update(|cx| {
                    draw(&island, cx)?;
                    if *state == "panel-pointed" {
                        point_at(&island, cx)?;
                    }
                    if *state == "approval-read" {
                        island.update(cx, |island, _, cx| {
                            for _ in 0..12 {
                                island.page_card(cx);
                            }
                        })?;
                    }
                    if *state == "panel-files" {
                        drag_files(&island, cx)?;
                    }
                    Done::Ok(())
                })?;
                cx.background_executor().timer(rest).await;
            }
            let file = folder.join(format!("{name}-{state}.png"));
            cx.update(|cx| {
                draw(&island, cx)?;
                save(picture(&island, cx)?, &file)?;
                if *state == "panel-files" {
                    cx.update_window(island.into(), |_, window, cx| {
                        let left = PlatformInput::FileDrop(FileDropEvent::Exited);
                        window.dispatch_event(left, cx);
                    })?;
                }
                island.update(cx, |_, window, _| window.remove_window())?;
                Done::Ok(())
            })?;
        }
        crate::popup::shoot(folder, lang, name, cx).await?;
    }
    cx.update(|cx| cx.quit());
    Ok(())
}
