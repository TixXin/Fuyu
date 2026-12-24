use app_kit::image_annotate::{Cut, Dot, Mark, Picture, Span, Style, Tool};
use app_kit::screen_pick::{PickButton, PickScreen, PickSession, PickSpec, PickWindow, ScreenPick};
use gpui::{App, AppContext, Entity, ParentElement, Styled, Window, div, px};

use super::{State, say, state};

const WIDE: u32 = 960;
const TALL: u32 = 540;
const FRONT: Cut = Cut { x: 96, y: 72, width: 420, height: 270 };
const BACK: Cut = Cut { x: 420, y: 180, width: 460, height: 300 };

fn inside(cut: Cut, x: u32, y: u32) -> bool {
    (x as i32) >= cut.x && (x as i32) < cut.x + cut.width as i32 && (y as i32) >= cut.y && (y as i32) < cut.y + cut.height as i32
}

fn desktop() -> Picture {
    let rgba = (0..TALL)
        .flat_map(|y| {
            (0..WIDE).flat_map(move |x| match [FRONT, BACK].into_iter().find(|cut| inside(*cut, x, y)) {
                Some(cut) if (y as i32) < cut.y + 32 => [222, 226, 234, 255],
                Some(cut) if (y as i32 - cut.y) % 28 > 16 && x as i32 > cut.x + 24 && (x as i32) < cut.x + cut.width as i32 - 80 => [96, 104, 120, 255],
                Some(_) => [248, 249, 252, 255],
                None => [40 + (y / 8) as u8, 90 + (x / 12) as u8, 150, 255],
            })
        })
        .collect();
    Picture::new(WIDE, TALL, rgba).expect("a picture")
}

fn made(chosen: Option<Cut>, spec: PickSpec, under_pointer: bool, window: &mut Window, cx: &mut App) -> Entity<ScreenPick> {
    let session = cx.new(|_| PickSession::new());
    let windows = vec![PickWindow { id: 1, bounds: FRONT, parts: Vec::new() }, PickWindow { id: 2, bounds: BACK, parts: Vec::new() }];
    let screen = PickScreen { id: 1, picture: desktop(), scale: 1.0, windows, chosen, under_pointer };
    cx.new(|cx| ScreenPick::new(screen, spec, session, window, cx))
}

pub fn states(window: &mut Window, cx: &mut App) -> Vec<State> {
    let buttons = vec![PickButton::new("save", "download", say(cx, "保存", "Save")).key("ctrl-s"), PickButton::new("pin", "pin", say(cx, "贴住", "Pin")).key("t")];
    let start = made(None, PickSpec::default(), true, window, cx);
    let chosen = made(Some(FRONT), PickSpec { buttons, ..PickSpec::default() }, false, window, cx);
    chosen.update(cx, |pick, cx| {
        let mut arrow = Mark::start(Tool::Arrow, Dot::new(430.0, 300.0), Style::default(), 1.0, &[]);
        if let Some(arrow) = &mut arrow {
            arrow.extend(Dot::new(300.0, 200.0), false);
        }
        pick.add(arrow.into_iter().chain([Mark::redaction(Span { x: 120.0, y: 116.0, width: 200.0, height: 14.0 })]).collect(), cx);
    });
    let quick = made(None, PickSpec { quick: true, ..PickSpec::default() }, true, window, cx);
    vec![
        state("picking", move |_, _| div().w_full().h(px(270.0)).child(start.clone())),
        state("chosen", move |_, _| div().w_full().h(px(360.0)).child(chosen.clone())),
        state("quick", move |_, _| div().w_full().h(px(200.0)).child(quick.clone())),
    ]
}
