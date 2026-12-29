use app_kit::{Lang, Theme};
use futures::StreamExt;
use gpui::{
    Context, FocusHandle, KeyDownEvent, ScrollHandle, Subscription, Task, WeakEntity, WeakFocusHandle,
    Window, point, px,
};

use super::{Board, Inventory, Welcome};
use crate::restoration::{Notice, State, Subscription as Feed};

mod card;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    Install,
    Skip,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Summary,
    List,
    Ask(Choice),
    Sent,
}

#[derive(Clone, Copy, Debug)]
enum Press {
    Toggle,
    Install,
    Skip,
    Cancel,
    Confirm,
}

pub(in crate::board) struct Restoration {
    owner: WeakEntity<Board>,
    notice: Notice,
    _task: Task<()>,
    revision: u64,
    lang: Lang,
    step: Step,
    scroll: ScrollHandle,
    header: FocusHandle,
    footer: FocusHandle,
    greeting: FocusHandle,
    first: FocusHandle,
    second: FocusHandle,
    focus_next: Option<FocusHandle>,
    last_focus: Option<WeakFocusHandle>,
    _activation: Subscription,
}

impl Board {
    pub(in crate::board) fn connect_restoration(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Feed { initial, mut changes }) = self.host.restoration(cx.entity_id()) else {
            return;
        };
        let task = cx.spawn(async move |board, cx| {
            while let Some(notice) = changes.next().await {
                if board
                    .update(cx, |board, cx| {
                        if let Some(here) = &mut board.restoration {
                            here.notice = notice;
                            here.reset(Step::Summary);
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    return;
                }
            }
            let _ = board.update(cx, |board, cx| {
                board.restoration = None;
                cx.notify();
            });
        });
        self.restoration = Some(Restoration {
            owner: cx.weak_entity(),
            notice: initial,
            _task: task,
            revision: 0,
            lang: Theme::of(cx).lang,
            step: Step::Summary,
            scroll: ScrollHandle::new(),
            header: cx.focus_handle(),
            footer: cx.focus_handle(),
            greeting: cx.focus_handle(),
            first: cx.focus_handle(),
            second: cx.focus_handle(),
            focus_next: None,
            last_focus: None,
            _activation: Self::review_activation(window, cx),
        });
    }

    pub(in crate::board) fn bind_restoration(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(here) = &mut self.restoration else { return };
        here.close();
        here.last_focus = None;
        here._activation = Self::review_activation(window, cx);
    }

    fn review_activation(window: &mut Window, cx: &Context<Self>) -> Subscription {
        cx.observe_window_activation(window, |board, window, cx| {
            if !window.is_window_active() {
                board.close_review();
                cx.notify();
            }
        })
    }

    pub(in crate::board) fn follow_review_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_review() {
            return;
        }
        let Some(here) = &mut self.restoration else { return };
        if !here.visible() {
            return;
        }
        if let Some(target) = here.focus_next.take() {
            let revision = here.revision;
            cx.defer_in(window, move |board, window, cx| {
                if target.is_focused(window)
                    && target.is_rendered(window)
                    && board.current(revision, window, cx).is_some()
                {
                    window.focus_next(cx);
                }
            });
        }
        let Some(focus) = window.focused(cx) else {
            here.last_focus = None;
            return;
        };
        if here
            .last_focus
            .as_ref()
            .and_then(WeakFocusHandle::upgrade)
            .as_ref()
            == Some(&focus)
        {
            return;
        }
        here.last_focus = Some(focus.downgrade());
        if !window.last_input_was_keyboard() || !here.header.is_rendered(window) {
            return;
        }
        let skipping = here.step == Step::Ask(Choice::Skip);
        let viewport = here.scroll.bounds();
        if here.header.contains(&focus, window) {
            if skipping
                && let Some(header) = here.scroll.bounds_for_item(0)
                && header.size.height > viewport.size.height
            {
                let y = (viewport.size.height - header.size.height) * 0.5;
                here.scroll.set_offset(point(px(0.), y));
            } else {
                here.scroll.scroll_to_item(0);
            }
        } else if here.footer.contains(&focus, window) {
            here.scroll.scroll_to_item(2);
        } else if here.greeting.contains(&focus, window) {
            let index = if here.expanded() { 3 } else { 1 };
            if skipping
                && self.step.is_none()
                && let Some(card) = here.scroll.bounds_for_item(index)
                && card.size.height > viewport.size.height
            {
                let theme = Theme::of(cx);
                let padding = if self.layout.items.is_empty() {
                    app_kit::unit(20.)
                } else {
                    theme.space(app_kit::Size::M)
                };
                let height = theme.control_height(app_kit::Size::S).to_pixels(window.rem_size());
                let trim = padding.to_pixels(window.rem_size()) - (viewport.size.height - height) * 0.5;
                let y = viewport.bottom() - card.bottom() + trim.max(px(0.));
                here.scroll.set_offset(point(px(0.), y));
            } else {
                here.scroll.scroll_to_item(index);
            }
        } else if self.focus.contains(&focus, window) {
            here.scroll.scroll_to_bottom();
        }
    }

    pub(in crate::board) fn close_review(&mut self) {
        if let Some(here) = &mut self.restoration {
            here.close();
        }
    }

    pub(in crate::board) fn turn_review_page(&mut self) {
        if self.can_review()
            && let Some(here) = &mut self.restoration
            && here.visible()
        {
            here.close();
            here.scroll.scroll_to_bottom();
        }
    }

    pub(super) fn can_review(&self) -> bool {
        self.is_shown
            && !self.is_editing
            && self
                .arrival
                .as_ref()
                .is_none_or(|here| here.welcome == Welcome::Idle && here.inventory != Inventory::Loading)
    }

    fn current(&mut self, revision: u64, window: &Window, cx: &Context<Self>) -> Option<&mut Restoration> {
        if !self.can_review()
            || !matches!(&self.mode, crate::board::Mode::Island { bound, .. } if *bound == window.window_handle())
            || self.menu().is_some_and(|menu| menu.read(cx).is_open())
        {
            return None;
        }
        self.restoration.as_mut().filter(|here| {
            here.revision == revision && here.header.is_rendered(window) && here.lang == Theme::of(cx).lang
        })
    }

    fn review_key(
        &mut self,
        revision: u64,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let Some(here) = self.current(revision, window, cx) else {
            return;
        };
        let key = event.keystroke.key.as_str();
        if key == "escape" && here.expanded() {
            if !event.is_held {
                let press = if here.step == Step::List {
                    Press::Toggle
                } else {
                    Press::Cancel
                };
                here.press(press, window, cx);
            }
        } else if here.header.contains_focused(window, cx) || here.footer.contains_focused(window, cx) {
            let scroll = &here.scroll;
            let page = scroll.bounds().size.height * 0.85;
            let most = scroll.max_offset().y;
            let y = scroll.offset().y;
            let next = match key {
                "home" => px(0.),
                "end" => -most,
                "pageup" => (y + page).min(px(0.)),
                "pagedown" => (y - page).max(-most),
                _ => return,
            };
            scroll.set_offset(point(px(0.), next));
            cx.notify();
        } else {
            return;
        }
        cx.stop_propagation();
    }
}

impl Restoration {
    fn reset(&mut self, step: Step) {
        self.revision += 1;
        self.step = step;
        self.focus_next = None;
        if self.expanded() {
            self.scroll.scroll_to_top_of_item(0);
        } else {
            self.scroll = ScrollHandle::new();
        }
    }

    fn close(&mut self) {
        self.reset(if self.step == Step::Sent {
            Step::Sent
        } else {
            Step::Summary
        });
    }

    fn expanded(&self) -> bool {
        matches!(self.step, Step::List | Step::Ask(_))
    }

    fn press(&mut self, press: Press, window: &mut Window, cx: &mut Context<Board>) {
        let State::Ready(plan) = &self.notice.state else {
            return;
        };
        let (step, target) = match (self.step, press) {
            (Step::Summary, Press::Toggle) => (Step::List, &self.header),
            (Step::List | Step::Ask(_), Press::Toggle) => (Step::Summary, &self.header),
            (Step::List, Press::Install) if !plan.items.is_empty() && self.notice.confirm.is_some() => {
                (Step::Ask(Choice::Install), &self.first)
            }
            (Step::List, Press::Skip) if self.notice.skip.is_some() => (Step::Ask(Choice::Skip), &self.first),
            (Step::Ask(choice), Press::Cancel) => {
                let target = if choice == Choice::Skip {
                    &self.second
                } else {
                    &self.first
                };
                (Step::List, target)
            }
            (Step::Ask(choice), Press::Confirm) => {
                let callback = match choice {
                    Choice::Install => self.notice.confirm.take(),
                    Choice::Skip => self.notice.skip.take(),
                };
                let Some(callback) = callback else { return };
                self.notice.confirm = None;
                self.notice.skip = None;
                self.reset(Step::Sent);
                cx.notify();
                callback();
                return;
            }
            _ => return,
        };
        let target = target.clone();
        self.reset(step);
        if target != self.header {
            self.scroll.scroll_to_item(2);
        }
        window.focus(&target, cx);
        self.focus_next = Some(target);
        cx.notify();
    }
}
