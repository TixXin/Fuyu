pub(super) mod copy;
mod view;

use std::cell::Cell;

use app_kit::{Lang, Theme};
use app_shell_ui::restoration::{Notice, State, Subscription};
use futures::{FutureExt, StreamExt, channel::mpsc::{UnboundedSender, unbounded}, select_biased};
use gpui::{Context, FocusHandle, Task, Window};

use super::{FreshSettings, GENERAL};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Closed,
    Reviewing,
    Asking,
    Sent,
}

#[derive(Clone, Copy)]
enum Choice {
    Install,
    Skip,
}

struct Request {
    revision: usize,
    lang: Lang,
    choice: Choice,
}

struct Live {
    notice: Notice,
    submit: UnboundedSender<Request>,
    _watch: Task<()>,
}

pub(super) struct Restoration {
    live: Option<Live>,
    last_error: Option<State>,
    related: bool,
    revision: usize,
    phase: Phase,
    entry: FocusHandle,
    actions: FocusHandle,
    focused: Option<view::Reveal>,
    reveal: Cell<Option<view::Reveal>>,
}

impl Restoration {
    fn show(&mut self, phase: Phase) {
        self.revision = self.revision.wrapping_add(1);
        self.phase = phase;
        self.reveal.set(None);
    }

    fn leave(&mut self) {
        if self.phase != Phase::Sent {
            self.show(Phase::Closed);
        }
    }

    fn replace(&mut self, state: &State) {
        self.show(Phase::Closed);
        self.last_error = None;
        self.related = match state {
            State::Pending => self.live.is_some() && self.related,
            State::Ready(plan) => !plan.items.is_empty() || plan.manual > 0,
            State::WaitingForMarket | State::Damaged | State::Storage | State::Safe => true,
            State::Starting | State::Missing | State::Skipped | State::Complete => false,
        };
    }

    fn end(&mut self) {
        self.last_error = self.live.take().map(|live| live.notice.state)
            .filter(|state| matches!(state, State::Storage | State::Damaged));
        self.show(Phase::Closed);
    }

    fn submit(&mut self, request: Request, cx: &mut Context<FreshSettings>) {
        if self.revision != request.revision || request.lang != Theme::of(cx).lang {
            return;
        }
        let Some(live) = &self.live else { return };
        let State::Ready(plan) = &live.notice.state else { return };
        let respond = match (self.phase, request.choice) {
            (Phase::Reviewing, Choice::Install) if !plan.items.is_empty() => &live.notice.confirm,
            (Phase::Asking, Choice::Skip) => &live.notice.skip,
            _ => return,
        };
        if let Some(respond) = respond.clone() {
            self.show(Phase::Sent);
            cx.notify();
            respond();
        }
    }
}

impl FreshSettings {
    pub(in crate::fresh) fn observe_restoration(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self._heard.push(cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.connect_restoration(cx);
            } else {
                this.leave_restoration();
                cx.notify();
            }
        }));
        let owner = self.window.window_id();
        let weak = cx.weak_entity();
        self._heard.push(cx.on_window_closed(move |cx, id| {
            if id == owner {
                let _ = weak.update(cx, |this, _| this.general.restoration = None);
            }
        }));
        self._heard.push(cx.on_app_quit(|this, _| {
            this.general.restoration = None;
            async {}
        }));
        self.general.restoration = Some(Restoration {
            live: None,
            last_error: None,
            related: false,
            revision: 0,
            phase: Phase::Closed,
            entry: cx.focus_handle(),
            actions: cx.focus_handle(),
            focused: None,
            reveal: Cell::new(None),
        });
        self.connect_restoration(cx);
    }

    fn leave_restoration(&mut self) {
        if let Some(page) = &mut self.general.restoration {
            page.focused = None;
            page.leave();
        }
    }

    pub(in crate::fresh) fn restoration_page(&mut self, cx: &mut Context<Self>) {
        self.leave_restoration();
        if self.at == GENERAL {
            self.connect_restoration(cx);
        }
    }

    fn cancel_skip(&mut self, cx: &mut Context<Self>) {
        if let Some(page) = &mut self.general.restoration && page.phase == Phase::Asking {
            page.show(Phase::Reviewing);
            cx.notify();
        }
    }

    fn connect_restoration(&mut self, cx: &mut Context<Self>) {
        let Some(page) = &mut self.general.restoration else { return };
        if page.live.is_some() {
            return;
        }
        let Some(Subscription { initial, mut changes }) = self.source.restoration() else { return };
        let (submit, mut requests) = unbounded::<Request>();
        let watch = cx.spawn(async move |this, cx| {
            loop {
                select_biased! {
                    next = changes.next().fuse() => {
                        let ended = next.is_none();
                        let updated = this.update(cx, |this, cx| {
                            let Some(page) = &mut this.general.restoration else { return };
                            if let Some(notice) = next {
                                page.replace(&notice.state);
                                if let Some(live) = &mut page.live {
                                    live.notice = notice;
                                }
                            } else {
                                page.end();
                            }
                            let visible = page.related;
                            this.restoration_changed(visible, cx);
                            if this.at == GENERAL {
                                cx.notify();
                            }
                        });
                        if ended || updated.is_err() {
                            break;
                        }
                    },
                    request = requests.next().fuse() => {
                        let Some(request) = request else { break };
                        if this.update(cx, |this, cx| {
                            if this.at == GENERAL && !this.sides.read(cx).is_drawer_open()
                                && let Some(page) = &mut this.general.restoration
                            {
                                page.submit(request, cx);
                            }
                        }).is_err() {
                            break;
                        }
                    },
                }
            }
        });
        page.replace(&initial.state);
        page.live = Some(Live { notice: initial, submit, _watch: watch });
        let visible = page.related;
        self.restoration_changed(visible, cx);
        cx.notify();
    }
}
