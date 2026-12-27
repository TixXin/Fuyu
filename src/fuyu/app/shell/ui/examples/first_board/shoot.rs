use std::{cell::RefCell, path::Path, rc::Rc};

use app_kit::{Radius, Spec, Theme, install, stage};
use app_shell_core::board::layout::Layout;
use app_shell_ui::board::{Board, welcome::Action};
use gpui::{
    App, AppContext, AsyncApp, Bounds, Context, Entity, FocusHandle, Focusable, InputEvent,
    IntoElement, KeyUpEvent, Keystroke, Modifiers, ParentElement, QuitMode, Render, ScrollDelta,
    ScrollEvent, Styled, TouchPhase, Window, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowOptions, div, point, px, size,
};

use crate::{
    Done,
    data::{self, Case},
    samples,
    scenarios::{FocusMode, RoomPreset, Shot},
};

pub const PAD: f32 = 20.0;

pub struct Stage {
    pub board: Entity<Board>,
}

impl Render for Stage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let frame = div()
            .size_full()
            .p(px(PAD))
            .rounded(theme.radius(Radius::Large))
            .bg(theme.colors.base)
            .child(self.board.clone());
        stage(theme, frame)
    }
}

pub struct Opened {
    pub window: WindowHandle<Stage>,
    pub board: Entity<Board>,
    pub actions: Rc<RefCell<Vec<Action>>>,
}

pub async fn open(
    spec: Spec,
    room_preset: RoomPreset,
    case: Case,
    cx: &mut AsyncApp,
) -> Done<Opened> {
    let (w, h) = room_preset.room();
    let room = size(w, h);
    let whole = size(px(w + 2.0 * PAD), px(h + 2.0 * PAD));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(0.0), px(0.0)),
            whole,
        ))),
        titlebar: None,
        show: false,
        focus: false,
        is_resizable: false,
        window_min_size: Some(whole),
        window_background: WindowBackgroundAppearance::Transparent,
        ..WindowOptions::default()
    };
    let actions: Rc<RefCell<Vec<Action>>> = Rc::default();
    let held: Rc<RefCell<Option<Entity<Board>>>> = Rc::default();
    let recorded = Rc::clone(&actions);
    let keep = Rc::clone(&held);
    let lang = spec.lang;
    let opening = cx.update(|cx| {
        cx.set_reduce_motion(true);
        cx.set_quit_mode(QuitMode::Explicit);
        install(Theme::new(&spec), cx);
        cx.open_window(options, move |window, cx| {
            let fake = samples::Fake::new(lang);
            let board = cx.new(|cx| {
                let mut board = Board::new(fake.clone(), Layout::default(), window, cx);
                board.on_welcome(move |action| recorded.borrow_mut().push(action));
                board.set_room(room, cx);
                board.set_shown(true, cx);
                data::apply(case, lang, &fake, &mut board, cx);
                board
            });
            *keep.borrow_mut() = Some(board.clone());
            cx.new(|_| Stage { board })
        })
    });
    let window = opening.await?;
    let board = held.borrow().clone().ok_or("board was not created")?;
    let rest = cx.update(|cx| Theme::of(cx).motion.fast);
    for _ in 0..2 {
        cx.update(|cx| draw(&window, cx))?;
        cx.background_executor().timer(rest).await;
    }
    Ok(Opened {
        window,
        board,
        actions,
    })
}

pub fn draw(window: &WindowHandle<Stage>, cx: &mut App) -> Done<()> {
    cx.update_window((*window).into(), |_, window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    })?;
    Ok(())
}

pub fn send_key(window: &WindowHandle<Stage>, key: &'static str, cx: &mut App) -> Done<()> {
    let stroke = Keystroke::parse(key).map_err(|error| format!("bad key {key:?}: {error}"))?;
    cx.update_window((*window).into(), |_, window, cx| {
        window.dispatch_keystroke(stroke.clone(), cx);
        window.dispatch_event(KeyUpEvent { keystroke: stroke }.to_platform_input(), cx);
        window.refresh();
        window.draw(cx).clear(cx);
    })?;
    Ok(())
}

pub fn scroll_down(
    window: &WindowHandle<Stage>,
    room_preset: RoomPreset,
    steps: usize,
    cx: &mut App,
) -> Done<()> {
    let (w, h) = room_preset.room();
    let position = point(px(PAD + w / 2.0), px(PAD + h / 2.0));
    cx.update_window((*window).into(), |_, window, cx| {
        for _ in 0..steps {
            let event = ScrollEvent {
                position,
                delta: ScrollDelta::Pixels(point(px(0.0), px(-80.0))),
                modifiers: Modifiers::default(),
                touch_phase: TouchPhase::Moved,
                ..ScrollEvent::default()
            };
            window.dispatch_event(event.to_platform_input(), cx);
            window.refresh();
            window.draw(cx).clear(cx);
        }
    })?;
    Ok(())
}

pub fn scroll_to_bottom(
    window: &WindowHandle<Stage>,
    room_preset: RoomPreset,
    cx: &mut App,
) -> Done<()> {
    scroll_down(window, room_preset, 24, cx)
}

pub fn tab_to_last(
    opened: &Opened,
    stop_at_board: bool,
    cx: &mut App,
) -> Done<usize> {
    let board_focus = opened.board.read(cx).focus_handle(cx);
    let mut visited: Vec<FocusHandle> = Vec::new();
    let mut last_welcome = None;
    for step in 1..=64 {
        send_key(&opened.window, "tab", cx)?;
        let (focused, in_board) = cx.update_window(opened.window.into(), |_, window, cx| {
            (
                window.focused(cx),
                board_focus.contains_focused(window, cx),
            )
        })?;
        let Some(handle) = focused else {
            continue;
        };
        if visited.iter().any(|seen| *seen == handle) {
            break;
        }
        if stop_at_board && (handle == board_focus || in_board) {
            break;
        }
        last_welcome = Some(handle.clone());
        visited.push(handle);
        if step == 64 {
            break;
        }
    }
    let Some(target) = last_welcome else {
        return Ok(0);
    };
    for _ in 0..64 {
        let current = cx.update_window(opened.window.into(), |_, window, cx| window.focused(cx))?;
        if current.as_ref() == Some(&target) {
            break;
        }
        send_key(&opened.window, "tab", cx)?;
    }
    Ok(visited.len())
}

pub fn close(window: WindowHandle<Stage>, cx: &mut App) -> Done<()> {
    window.update(cx, |_, window, _| window.remove_window())?;
    Ok(())
}

fn save(picture: gpui::BgraImage, file: &Path) -> Done<()> {
    let extent = picture.size();
    let (width, height) = (u32::try_from(extent.width.0)?, u32::try_from(extent.height.0)?);
    let mut bytes = picture.into_bytes();
    for pixel in bytes.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        let solid = u32::from(pixel[3]);
        for (part, under) in pixel.iter_mut().zip([110_u32, 140, 170]) {
            *part = ((u32::from(*part) * solid + under * (255 - solid)) / 255) as u8;
        }
        pixel[3] = 255;
    }
    let image = image::RgbaImage::from_raw(width, height, bytes).ok_or("invalid RGBA buffer")?;
    Ok(image.save(file)?)
}

pub async fn all(folder: &Path, shots: &[Shot], cx: &mut AsyncApp) -> Done<()> {
    if shots.is_empty() {
        return Ok(());
    }
    std::fs::create_dir_all(folder)?;
    for shot in shots {
        let opened = open(shot.spec(), shot.room, shot.case, cx).await?;
        let rest = cx.update(|cx| Theme::of(cx).motion.fast);
        let tab_stops = match shot.focus {
            FocusMode::None => 0,
            FocusMode::ScrollBottomTabLast => {
                cx.update(|cx| scroll_to_bottom(&opened.window, shot.room, cx))?;
                cx.background_executor().timer(rest).await;
                let count = cx.update(|cx| tab_to_last(&opened, false, cx))?;
                cx.update(|cx| scroll_to_bottom(&opened.window, shot.room, cx))?;
                count
            }
            FocusMode::ScrollBottomTabLastWelcome => {
                cx.update(|cx| scroll_down(&opened.window, shot.room, 1, cx))?;
                cx.background_executor().timer(rest).await;
                let count = cx.update(|cx| tab_to_last(&opened, true, cx))?;
                count
            }
        };
        cx.background_executor().timer(rest).await;
        let file = folder.join(shot.filename());
        let (rw, rh) = shot.room.room();
        let (pw, ph) = shot.room.panel();
        cx.update(|cx| {
            draw(&opened.window, cx)?;
            let picture = opened
                .window
                .update(cx, |_, window, _| window.render_to_image())??;
            let extent = picture.size();
            let recorded = opened.actions.borrow().clone();
            println!(
                "SHOT {} board={}x{} panel={}x{} scale={}% png={}x{} tabs={} actions={:?}",
                file.display(),
                rw as u32,
                rh as u32,
                pw as u32,
                ph as u32,
                shot.scale_pct,
                extent.width.0,
                extent.height.0,
                tab_stops,
                recorded
            );
            save(picture, &file)?;
            close(opened.window, cx)?;
            Done::Ok(())
        })?;
    }
    Ok(())
}
