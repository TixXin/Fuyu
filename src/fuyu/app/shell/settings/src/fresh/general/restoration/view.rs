use std::{cell::Cell, rc::Rc};

use app_kit::{
    Lang, Motion, Size, Theme, Tone,
    badge::Badge,
    button::{Button, ButtonStyle},
    stack::{Fill, Stack},
    text::Text,
};
use app_shell_ui::restoration::{Item, Notice, Plan, Runtime, State};
use gpui::{
    AnyElement, App, Context, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Pixels, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, WeakFocusHandle, Window,
    div, point, px, prelude::FluentBuilder,
};

use super::{Choice, FreshSettings, GENERAL, Phase, Request, Restoration, copy};
use crate::{Word, fresh::{body, pages::Index}};

#[derive(Clone, PartialEq)]
pub(super) enum Reveal {
    Entry,
    Actions { focus: WeakFocusHandle, viewport: gpui::Size<Pixels>, font: Pixels },
    Search,
}

impl Reveal {
    fn actions(focus: &FocusHandle, window: &Window, cx: &App) -> Self {
        Self::Actions {
            focus: focus.downgrade(),
            viewport: window.viewport_size(),
            font: window.rem_size() * Theme::of(cx).font_scale,
        }
    }
}

#[derive(Clone, Copy)]
enum Action {
    Toggle,
    Ask,
    Cancel,
    Respond(Choice),
}

impl FreshSettings {
    pub(in crate::fresh) fn point_restoration(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.loaded || self.window.window_id() != window.window_handle().window_id()
            || !self.general.restoration.as_ref().is_some_and(|page| page.related)
        {
            return;
        }
        self.land(window, cx);
        self.go(GENERAL.into(), window, cx);
        let Some(page) = self.general.restoration.as_ref().filter(|page| page.related) else { return };
        self.wanted = None;
        self.pending_scroll = None;
        page.reveal.set(Some(Reveal::Search));
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Motion::STANDARD.encore).await;
            let _ = this.update(cx, |this, cx| {
                this.pointed_card = None;
                cx.notify();
            });
        });
        self.pointed_card = Some((Index::RESTORATION.into(), timer));
        cx.notify();
    }

    pub(in crate::fresh) fn prepare_restoration(&mut self, lang: Lang, window: &Window, cx: &Context<Self>) {
        if self.at != GENERAL {
            return;
        }
        if self.panels.lang != lang {
            self.leave_restoration();
            return;
        }
        let Some(page) = &mut self.general.restoration else { return };
        let focused = if self.sides.read(cx).is_drawer_open() {
            None
        } else if page.actions.contains_focused(window, cx) {
            window.focused(cx).map(|focus| Reveal::actions(&focus, window, cx))
        } else if page.entry.contains_focused(window, cx) {
            Some(Reveal::Entry)
        } else {
            None
        };
        if page.phase == Phase::Asking && !matches!(focused, Some(Reveal::Actions { .. })) {
            page.show(Phase::Reviewing);
        }
        if page.focused != focused && (window.last_input_was_keyboard() || page.phase == Phase::Asking) {
            let target = match page.reveal.take() {
                Some(Reveal::Search) => Some(Reveal::Search),
                _ => focused.clone(),
            };
            page.reveal.set(target);
        }
        page.focused = focused;
    }

    pub(in crate::fresh) fn restoration_entry(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let page = self.general.restoration.as_ref().filter(|page| page.related)?;
        let title = copy::title(theme.lang);
        let card = Stack::new("previous-plugins").fill(Fill::Card).gap(Size::M).padded(Size::L);
        let reveal = page.reveal.take();
        let limit = (reveal == Some(Reveal::Search) && page.phase == Phase::Reviewing)
            .then(|| Rc::new(Cell::new(None)));
        let card = if let Some(live) = &page.live {
            let notice = &live.notice;
            if let State::Ready(plan) = &notice.state {
                if page.phase == Phase::Sent {
                    card.child(message(copy::waiting(theme.lang), Tone::Dim))
                } else {
                    let open = page.phase != Phase::Closed;
                    let head = page.summary(plan, notice.confirm.is_some(), theme, cx);
                    let head = div().w_full().child(head).when_some(limit.clone(), |area, limit| {
                        area.on_children_prepainted(move |rows, _, _| limit.set(rows.first().map(|row| row.bottom())))
                    });
                    let details = open.then(|| {
                        let actions = page.controls(notice, plan, theme, cx);
                        let show_actions = matches!(reveal, Some(Reveal::Actions { .. }));
                        let actions = visible(actions, show_actions, &self.scroll, None);
                        page.list(plan, theme).child(actions)
                    });
                    card.child(head).children(details)
                }
            } else {
                let (words, tone) = copy::status(&notice.state, theme.lang)?;
                card.child(message(words, tone))
            }
        } else {
            let stopped = copy::disconnected(theme.lang);
            let (words, tone) = match page.last_error.as_ref().and_then(|state| copy::status(state, theme.lang)) {
                Some((error, tone)) => (format!("{error} {stopped}").into(), tone),
                None => (stopped, Tone::Warn),
            };
            card.child(message(words, tone))
        };
        let card = self.highlight_card(Index::RESTORATION, card, theme);
        let entry = matches!(reveal, Some(Reveal::Entry | Reveal::Search));
        let card = visible(body::headed(title, card, theme), entry, &self.scroll, limit);
        let weak = cx.weak_entity();
        let outside = weak.clone();
        Some(div().id("restoration").w_full()
            .capture_key_down(move |event, window, cx| {
                let _ = weak.update(cx, |this, cx| this.restoration_key(event, window, cx));
            })
            .when(page.phase == Phase::Asking, |card| card.on_mouse_down_out(move |_, _, cx| {
                let _ = outside.update(cx, Self::cancel_skip);
            }))
            .child(card).into_any_element())
    }

    fn restoration_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() || self.at != GENERAL || self.sides.read(cx).is_drawer_open() {
            return;
        }
        let Some(page) = &mut self.general.restoration else { return };
        let scroll = &self.scroll;
        let at = scroll.offset();
        let most = scroll.max_offset().y.abs();
        let screen = scroll.bounds().size.height * 0.85;
        let next = match event.keystroke.key.as_str() {
            "enter" | "space" if event.is_held => {
                cx.stop_propagation();
                return;
            }
            "escape" if matches!(page.phase, Phase::Reviewing | Phase::Asking) => {
                if !event.is_held {
                    if page.phase == Phase::Asking {
                        page.show(Phase::Reviewing);
                        window.focus(&page.actions, cx);
                    } else {
                        page.show(Phase::Closed);
                        window.focus(&page.entry, cx);
                    }
                    cx.notify();
                }
                cx.stop_propagation();
                return;
            }
            "up" => at.y + px(32.0),
            "down" => at.y - px(32.0),
            "pageup" => at.y + screen,
            "pagedown" => at.y - screen,
            "home" => px(0.0),
            "end" => -most,
            _ => return,
        };
        scroll.set_offset(point(at.x, next.clamp(-most, px(0.0))));
        cx.stop_propagation();
        cx.notify();
    }
}

impl Restoration {
    fn button(
        &self, id: &'static str, label: SharedString, action: Action, lang: Lang, cx: &Context<FreshSettings>,
    ) -> Button {
        let weak = cx.weak_entity();
        let revision = self.revision;
        Button::new(id, label).size(Size::S).on_press(move |window, cx| {
            let _ = weak.update(cx, |this, cx| {
                if this.at != GENERAL || this.sides.read(cx).is_drawer_open() || this.window.window_id() != window.window_handle().window_id()
                    || Theme::of(cx).lang != lang
                {
                    return;
                }
                let Some(page) = &mut this.general.restoration else { return };
                if page.revision != revision || page.phase == Phase::Sent {
                    return;
                }
                match action {
                    Action::Toggle => {
                        if page.phase == Phase::Closed {
                            page.show(Phase::Reviewing);
                            page.reveal.set(Some(Reveal::Entry));
                        } else {
                            page.show(Phase::Closed);
                        }
                    }
                    Action::Ask | Action::Cancel => {
                        page.show(if matches!(action, Action::Ask) { Phase::Asking } else { Phase::Reviewing });
                        window.focus(&page.actions, cx);
                        page.reveal.set(Some(Reveal::actions(&page.actions, window, cx)));
                    }
                    Action::Respond(choice) => {
                        if let Some(live) = &page.live {
                            let _ = live.submit.unbounded_send(Request { revision, lang, choice });
                        }
                        return;
                    }
                }
                cx.notify();
            });
        })
    }

    fn summary(&self, plan: &Plan, can_install: bool, theme: &Theme, cx: &Context<FreshSettings>) -> impl IntoElement + use<> {
        let lang = theme.lang;
        let open = self.phase != Phase::Closed;
        let label = copy::toggle(open, plan.items.is_empty(), lang);
        let counts = copy::counts(plan, can_install, lang);
        let name = format!("{} · {counts} · {label}", copy::title(lang));
        let toggle = self.button("toggle", label, Action::Toggle, lang, cx)
            .icon(if open { "chevron-up" } else { "chevron-down" })
            .expanded(open).name(name).without_tooltip();
        div().id("summary").track_focus(&self.entry)
            .w_full().flex().items_center().gap(theme.space(Size::M))
            .child(div().min_w_0().flex_1().child(Text::plain("counts", counts)))
            .child(toggle)
    }

    fn list(&self, plan: &Plan, theme: &Theme) -> gpui::Div {
        let items = plan.items.iter().enumerate().map(|(index, item)| row(index, item, theme));
        div().w_full().flex().flex_col().gap(theme.space(Size::M))
            .when(plan.items.is_empty(), |list| list.child(message(copy::manual(theme.lang), Tone::Dim)))
            .children(items)
    }

    fn controls(&self, notice: &Notice, plan: &Plan, theme: &Theme, cx: &Context<FreshSettings>) -> AnyElement {
        let lang = theme.lang;
        let mut actions = div().id(("choices", self.revision)).flex().items_center().flex_wrap().gap(theme.space(Size::M));
        let mut group = div().id("actions").track_focus(&self.actions)
            .w_full().flex().flex_col().gap(theme.space(Size::M));
        if self.phase == Phase::Asking {
            let consequence = copy::consequence(lang);
            group = group.child(message(consequence.clone(), Tone::Warn));
            actions = actions
                .child(self.button("cancel", app_kit::Word::MarkCancel.shared(lang), Action::Cancel, lang, cx))
                .child(self.button("confirm-skip", copy::confirm(lang), Action::Respond(Choice::Skip), lang, cx)
                    .explain(consequence).without_tooltip()
                    .delay(theme.motion.press_gap).tone(Tone::Danger));
        } else {
            if !plan.items.is_empty() && notice.confirm.is_none() {
                group = group.child(message(copy::unavailable(lang), Tone::Warn));
            }
            if notice.skip.is_some() {
                actions = actions.child(self.button("skip", copy::skip(lang), Action::Ask, lang, cx)
                    .style(ButtonStyle::Ghost));
            }
            if !plan.items.is_empty() && notice.confirm.is_some() {
                let label = copy::install(plan.items.len(), lang);
                if plan.manual > 0 {
                    group = group.child(message(copy::excluded(plan.manual, lang), Tone::Dim));
                }
                actions = actions.child(self.button("install", label.clone(), Action::Respond(Choice::Install), lang, cx)
                    .name(label).tone(Tone::Accent));
            }
        }
        let actionable = notice.skip.is_some() || !plan.items.is_empty() && notice.confirm.is_some();
        group.when(actionable, |group| group.child(actions)).into_any_element()
    }
}

fn message(words: SharedString, tone: Tone) -> AnyElement {
    let role = if matches!(tone, Tone::Danger | Tone::Warn) { Role::Alert } else { Role::Status };
    div().id("message").role(role).aria_label(words.clone()).w_full()
        .child(Text::plain("words", words).paint(tone)).into_any_element()
}

fn row(index: usize, item: &Item, theme: &Theme) -> AnyElement {
    let kind = match item.runtime {
        Runtime::Rust => Word::RustPlugin,
        Runtime::Node => Word::NodePlugin,
    }.shared(theme.lang);
    let name = format!("{} · {} · {kind}", item.label, item.id);
    div().id(("plugin", index)).role(Role::Group).aria_label(name)
        .border_t_1().border_color(theme.colors.line).pt(theme.space(Size::M))
        .w_full().flex().flex_col().gap(theme.space(Size::Xs))
        .child(div().w_full().flex().items_start().gap(theme.space(Size::S))
            .child(div().flex_1().min_w_0().child(Text::plain("name", item.label.clone()).bold(true)))
            .child(Badge::text(kind)))
        .child(Text::plain("id", item.id.clone()).size(Size::S).paint(Tone::Dim).selectable(true))
        .into_any_element()
}

fn visible(child: AnyElement, reveal: bool, scroll: &ScrollHandle, limit: Option<Rc<Cell<Option<Pixels>>>>) -> gpui::Div {
    div().w_full().when(reveal, |area| {
        let scroll = scroll.clone();
        area.on_children_prepainted(move |rows, window, cx| {
            let Some(row) = rows.first() else { return };
            let room = scroll.bounds();
            let top = room.top() + px(8.0) - row.top();
            let end = limit.as_ref().and_then(|limit| limit.get()).unwrap_or_else(|| row.bottom());
            let bottom = room.bottom() - px(8.0) - end;
            let change = top.max(bottom.min(px(0.0)));
            if change != px(0.0) {
                let scroll = scroll.clone();
                window.defer(cx, move |window, _| {
                    let at = scroll.offset();
                    scroll.set_offset(point(at.x, (at.y + change).clamp(-scroll.max_offset().y.abs(), px(0.0))));
                    window.refresh();
                });
            }
        })
    }).child(child)
}
