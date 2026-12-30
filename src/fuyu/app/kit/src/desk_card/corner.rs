use std::time::Duration;

use gpui::{AnyElement, App, Context, InteractiveElement, IntoElement, ParentElement, RenderOnce, StatefulInteractiveElement, Styled, Task, Window, div};

use crate::{theme::{Theme, unit}, tween::Tween};

const STAY: Duration = Duration::from_secs(4);
const INSET: f32 = 10.0;

#[derive(IntoElement)]
pub(super) struct Corner {
    pub(super) stamp: u64,
    pub(super) child: Option<AnyElement>,
    pub(super) idle: Option<AnyElement>,
}

struct Passing {
    stamp: u64,
    is_due: bool,
    is_up: bool,
    is_held: bool,
    along: Tween,
    wait: Option<Task<()>>,
}

impl RenderOnce for Corner {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { stamp, child, idle } = self;
        let state = window.use_keyed_state("corner", cx, |_, _| Passing { stamp, is_due: false, is_up: false, is_held: false, along: Tween::new(0.0), wait: None });
        let shown = state.update(cx, |state, cx| {
            if state.stamp != stamp {
                state.stamp = stamp;
                state.is_due = true;
            }
            if state.is_due && child.is_some() {
                state.is_due = false;
                state.is_up = true;
                state.wait = (!state.is_held).then(|| leaving(cx));
            }
            state.along.aim(if state.is_up && child.is_some() { 1.0 } else { 0.0 }, cx);
            state.along.now(window, cx)
        });
        let theme = Theme::of(cx);
        let bubble = child.filter(|_| shown > 0.0).map(|child| {
            div()
                .id("corner")
                .absolute()
                .top(unit(INSET))
                .right(unit(INSET))
                .occlude()
                .flex()
                .items_center()
                .p(unit(2.0))
                .rounded_full()
                .bg(theme.colors.base)
                .shadow(vec![theme.sheet_rim()])
                .opacity(shown)
                .on_hover(move |over, _, cx| {
                    let over = *over;
                    state.update(cx, |state, cx| {
                        state.is_held = over;
                        state.wait = (!over && state.is_up).then(|| leaving(cx));
                    });
                })
                .child(child)
        });
        let shown_item = bubble.or_else(|| idle.map(|idle| {
            div()
                .id("corner-idle")
                .absolute()
                .top(unit(INSET))
                .right(unit(INSET))
                .occlude()
                .flex()
                .items_center()
                .p(unit(2.0))
                .rounded_full()
                .bg(theme.colors.base)
                .shadow(vec![theme.sheet_rim()])
                .opacity(0.75)
                .hover(|style| style.opacity(1.0))
                .child(idle)
        }));
        div().children(shown_item)
    }
}

pub(super) fn leading(child: AnyElement) -> impl IntoElement {
    Leading(child)
}

#[derive(IntoElement)]
struct Leading(AnyElement);

impl RenderOnce for Leading {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        div()
            .id("corner-lead")
            .absolute()
            .top(unit(INSET))
            .left(unit(INSET))
            .occlude()
            .flex()
            .items_center()
            .p(unit(2.0))
            .rounded_full()
            .bg(theme.colors.base)
            .shadow(vec![theme.sheet_rim()])
            .child(self.0)
    }
}

fn leaving(cx: &mut Context<Passing>) -> Task<()> {
    cx.spawn(async move |state, cx| {
        cx.background_executor().timer(STAY).await;
        let _ = state.update(cx, |state, cx| {
            state.is_up = false;
            cx.notify();
        });
    })
}
