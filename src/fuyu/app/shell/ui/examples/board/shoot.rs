use std::path::Path;

use app_kit::{Lang, Look, Radius, Spec, Theme};
use app_shell_core::board::size::WidgetSize::{L, M, S, W};
use app_shell_ui::{
    Standing,
    board::{Board, WidgetKind},
};
use gpui::{
    AppContext, AsyncApp, Bounds, Context, Entity, IntoElement, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement, PlatformInput, QuitMode, Render, Styled, Window,
    WindowBounds, WindowHandle, WindowOptions, div, point, px, size,
};

use crate::{
    Done,
    fake::{Fake, layout, usual},
};

const PAD: f32 = 20.0;
const USUAL: (f32, f32) = (760.0, 250.0);
const NARROW: (f32, f32) = (340.0, 420.0);

type Set = fn(&mut Board, &mut Context<Board>);
type Moves = &'static [(f32, f32)];

struct State {
    name: &'static str,
    room: (f32, f32),
    set: Set,
    drag: Moves,
    keys: &'static str,
}

const STATES: &[State] = &[
    State {
        name: "normal",
        room: USUAL,
        set: |_, _| {},
        drag: &[],
        keys: "",
    },
    State {
        name: "edit",
        room: USUAL,
        set: |board, cx| board.edit(true, cx),
        drag: &[],
        keys: "",
    },
    State {
        name: "edit-keys",
        room: USUAL,
        set: |board, cx| board.edit(true, cx),
        drag: &[],
        keys: "right",
    },
    State {
        name: "edit-menu",
        room: (760.0, 360.0),
        set: |board, cx| board.edit(true, cx),
        drag: &[],
        keys: "right enter",
    },
    State {
        name: "drag",
        room: USUAL,
        set: |board, cx| board.edit(true, cx),
        drag: &[(400.0, 60.0), (300.0, 80.0), (150.0, 100.0)],
        keys: "",
    },
    State {
        name: "drag-pushes",
        room: USUAL,
        set: |board, cx| {
            board.set_layout(
                layout(&[
                    ("today", L),
                    ("music", W),
                    ("weather", M),
                    ("battery", S),
                    ("network", S),
                ]),
                cx,
            );
            board.edit(true, cx);
        },
        drag: &[(543.0, 160.0), (400.0, 120.0), (80.0, 60.0)],
        keys: "",
    },
    State {
        name: "empty",
        room: USUAL,
        set: |board, cx| board.set_layout(layout(&[]), cx),
        drag: &[],
        keys: "",
    },
    State {
        name: "empty-edit",
        room: USUAL,
        set: |board, cx| {
            board.set_layout(layout(&[]), cx);
            board.edit(true, cx);
        },
        drag: &[],
        keys: "",
    },
    State {
        name: "pages",
        room: USUAL,
        set: |board, cx| {
            board.set_layout(
                layout(&[
                    ("today", L),
                    ("music", W),
                    ("weather", M),
                    ("todos", M),
                    ("battery", S),
                    ("network", S),
                ]),
                cx,
            );
        },
        drag: &[],
        keys: "",
    },
    State {
        name: "away",
        room: USUAL,
        set: |board, cx| {
            board.set_layout(
                layout(&[
                    ("today", L),
                    ("weather", M),
                    ("todos", M),
                    ("gone", M),
                    ("battery", S),
                    ("gone", S),
                ]),
                cx,
            );
        },
        drag: &[],
        keys: "",
    },
    State {
        name: "narrow",
        room: NARROW,
        set: |_, _| {},
        drag: &[],
        keys: "",
    },
    State {
        name: "narrow-edit",
        room: NARROW,
        set: |board, cx| board.edit(true, cx),
        drag: &[],
        keys: "",
    },
    State {
        name: "low",
        room: (760.0, 160.0),
        set: |_, _| {},
        drag: &[],
        keys: "",
    },
    State {
        name: "low-edit",
        room: (760.0, 190.0),
        set: |board, cx| board.edit(true, cx),
        drag: &[],
        keys: "right right down",
    },
    State {
        name: "large",
        room: (1160.0, 560.0),
        set: |_, _| {},
        drag: &[],
        keys: "",
    },
];

struct Stage {
    board: Entity<Board>,
}

impl Render for Stage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        div()
            .size_full()
            .p(px(PAD))
            .rounded(theme.radius(Radius::Large))
            .bg(theme.colors.base)
            .child(self.board.clone())
    }
}

fn save(picture: gpui::BgraImage, file: &Path) -> Done<()> {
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
    let picture = image::RgbaImage::from_raw(width, height, bytes).ok_or("a bad picture")?;
    Ok(picture.save(file)?)
}

fn step(stage: &WindowHandle<Stage>, input: Option<PlatformInput>, cx: &mut gpui::App) -> Done<()> {
    cx.update_window((*stage).into(), |_, window, cx| {
        if let Some(input) = input {
            window.dispatch_event(input, cx);
        }
        window.refresh();
        window.draw(cx).clear(cx);
    })?;
    Ok(())
}

fn drag(stage: &WindowHandle<Stage>, moves: Moves, cx: &mut gpui::App) -> Done<()> {
    for (at, (x, y)) in moves.iter().enumerate() {
        let position = point(px(PAD + x), px(PAD + y));
        let input = if at == 0 {
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position,
                modifiers: Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            })
        } else {
            PlatformInput::MouseMove(MouseMoveEvent {
                position,
                pressed_button: Some(MouseButton::Left),
                ..MouseMoveEvent::default()
            })
        };
        step(stage, Some(input), cx)?;
    }
    Ok(())
}

fn keys(stage: &WindowHandle<Stage>, keys: &'static str, cx: &mut gpui::App) -> Done<()> {
    if keys.is_empty() {
        return Ok(());
    }
    cx.update_window((*stage).into(), |_, window, cx| {
        window.focus_next(cx);
        window.draw(cx).clear(cx);
        for key in keys.split(' ') {
            if let Ok(stroke) = gpui::Keystroke::parse(key) {
                window.dispatch_keystroke(stroke, cx);
                window.draw(cx).clear(cx);
            }
        }
    })?;
    Ok(())
}

fn kinds(fake: &Fake, state: &str) -> Vec<WidgetKind> {
    let mut kinds = fake.kinds();
    if state == "away" {
        for kind in &mut kinds {
            kind.standing = match kind.widget.as_ref() {
                "weather" => Standing::Stuck,
                "todos" => Standing::Starting,
                _ => Standing::Ready,
            };
        }
    }
    kinds
}

pub async fn all(folder: &Path, cx: &mut AsyncApp) -> Done<()> {
    std::fs::create_dir_all(folder)?;
    cx.update(|cx| {
        cx.set_reduce_motion(true);
        cx.set_quit_mode(QuitMode::Explicit);
    });
    let looks = [
        (Lang::Zh, Look::Dark, "zh-dark"),
        (Lang::En, Look::Light, "en-light"),
    ];
    for (lang, look, name) in looks {
        for state in STATES {
            let room = size(state.room.0, state.room.1);
            let whole = size(px(room.width + 2.0 * PAD), px(room.height + 2.0 * PAD));
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    point(px(0.0), px(0.0)),
                    whole,
                ))),
                titlebar: None,
                show: false,
                focus: false,
                window_background: gpui::WindowBackgroundAppearance::Transparent,
                ..WindowOptions::default()
            };
            let opening = cx.update(|cx| {
                let spec = Spec {
                    lang,
                    look,
                    ..Spec::default()
                };
                Theme::new(&spec).install(cx);
                cx.open_window(options, move |window, cx| {
                    let fake = Fake::new(lang);
                    let board = cx.new(|cx| {
                        let mut board = Board::new(fake.clone(), usual(), window, cx);
                        board.set_room(room, cx);
                        board.set_kinds(kinds(&fake, state.name), cx);
                        (state.set)(&mut board, cx);
                        board
                    });
                    cx.new(|_| Stage { board })
                })
            });
            let stage = opening.await?;
            let rest = cx.update(|cx| Theme::of(cx).motion.fast);
            for round in 0..3 {
                cx.update(|cx| {
                    step(&stage, None, cx)?;
                    if round == 0 {
                        drag(&stage, state.drag, cx)?;
                        keys(&stage, state.keys, cx)?;
                    }
                    step(&stage, None, cx)
                })?;
                cx.background_executor().timer(rest).await;
            }
            let file = folder.join(format!("{name}-{}.png", state.name));
            cx.update(|cx| {
                step(&stage, None, cx)?;
                let picture = stage.update(cx, |_, window, _| window.render_to_image())??;
                save(picture, &file)?;
                stage.update(cx, |_, window, _| window.remove_window())?;
                Done::Ok(())
            })?;
        }
    }
    cx.update(|cx| cx.quit());
    Ok(())
}
