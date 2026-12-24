use std::time::{Duration, Instant};

use app_kit::{Spec, Theme, list::{List, ListEvent, ListSpec, Ways}, stage};
use gpui::{AppContext, AsyncApp, Bounds, Context, Entity, InputEvent, IntoElement, ParentElement, QuitMode, Render, ScrollDelta, ScrollEvent, Styled, Window, WindowBounds, WindowOptions, div, point, px, size};

use crate::{Done, pages};

const ROWS: usize = 1000;
const STEP: f32 = 120.0;

struct Page {
    list: Entity<List>,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(Theme::of(cx), div().size_full().child(self.list.clone()))
    }
}

pub async fn measure(cx: &mut AsyncApp) -> Done<()> {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.0), px(0.0)), size(px(420.0), px(600.0))))),
        titlebar: None,
        show: false,
        focus: false,
        ..WindowOptions::default()
    };
    cx.update(|cx| {
        cx.set_quit_mode(QuitMode::Explicit);
        Theme::new(&Spec::default()).install(cx);
    });
    let opening = cx.update(|cx| {
        cx.open_window(options, |_, cx| {
            let list = cx.new(|cx| List::new(ListSpec { name: "1000".into(), total: ROWS, ..ListSpec::default() }, cx));
            list.update(cx, |list, cx| list.set_ways(Ways { many: true, sorts: true, digits: Some(0), ..Ways::default() }, cx));
            cx.subscribe(&list, |list, event: &ListEvent, cx| {
                if let ListEvent::Need(range) = event {
                    let rows = range.clone().map(|at| pages::clip(at, 1_760_000_000_000, cx)).collect();
                    list.update(cx, |list, cx| list.put_rows(range.start, rows, cx));
                }
            })
            .detach();
            cx.new(|_| Page { list })
        })
    });
    let page = opening.await?;
    let mut spent = Vec::new();
    for _ in 0..ROWS * 60 / 120 {
        spent.push(cx.update(|cx| {
            cx.update_window(page.into(), |_, window, cx| {
                let began = Instant::now();
                window.dispatch_event(ScrollEvent { position: point(px(200.0), px(300.0)), delta: ScrollDelta::Pixels(point(px(0.0), px(-STEP))), ..ScrollEvent::default() }.to_platform_input(), cx);
                window.draw(cx).clear(cx);
                began.elapsed()
            })
        })?);
        cx.background_executor().timer(Duration::from_millis(1)).await;
    }
    let top = page.update(cx, |page, _, cx| page.list.read(cx).top())?;
    spent.sort();
    let at = |part: usize| spent[(spent.len() - 1) * part / 100].as_secs_f64() * 1000.0;
    println!("{} frames, reached row {top}: half under {:.2} ms, 95% under {:.2} ms, longest {:.2} ms", spent.len(), at(50), at(95), at(100));
    cx.update(|cx| cx.quit());
    Ok(())
}
