use std::{sync::Arc, time::Instant};

use app_kit::{
    Radius, Size, Theme, Tone,
    button::Button,
    popover::Popover,
    side_shell::SideShell,
    text::Text,
    unit,
};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    ParentElement, Role, StatefulInteractiveElement, Styled, WeakEntity, Window, canvas, div, prelude::FluentBuilder,
};

use super::{FreshSettings, GENERAL, Known, PER_PAGE, Review, Setting, attention, copy, field, focus::Row, notice, pending, wheel_key};
use crate::{SaveId, SaveIssue, SaveSnapshot, Word, fresh::pages, spec::text};

#[derive(Clone, Copy)]
enum Action {
    Retry,
    Keep(Setting),
    Locate,
    Acknowledge,
}

impl FreshSettings {
    pub(in crate::fresh) fn review_entry(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let review = self.issues.as_ref()?;
        let summary = review.summary(theme.lang);
        let holder = div().flex_none().px(unit(SideShell::INSET)).pt(theme.space(Size::M));
        if summary.count == 0 && review.rows.is_empty() && !review.open && !review.done {
            return (summary.waiting > 0 && (self.at != GENERAL || review.shown.omitted_pending > 0))
                .then(|| holder.child(Text::plain("saving", summary.label).size(Size::S).paint(Tone::Dim)).into_any_element());
        }
        let holder = holder.when(review.shown.entries.iter().filter(attention).any(|entry| entry.dock().is_some() || entry.gesture().is_some()), |holder| {
            holder.pb(theme.space(Size::S))
        });
        let this = cx.weak_entity();
        let show = this.clone();
        let icon = if summary.count > 0 { "triangle-alert" } else if summary.waiting > 0 { "clock" } else { "check" };
        let tone = if summary.count > 0 { Tone::Warn } else { Tone::Plain };
        let button = Button::new("review-saves", summary.label.clone()).size(Size::S).icon(icon).tone(tone)
            .when(review.done, |button| button.name(text(theme.lang, "关闭核对结果", "Dismiss review result")));
        let popover = Popover::button("save-review", button, move |_, cx| {
            let theme = Theme::of(cx);
            show.read_with(cx, |view, _| {
                view.issues.as_ref().map(|review| review.panel(&view.known, &theme, &show))
            }).ok().flatten().unwrap_or_else(|| div().into_any_element())
        })
        .in_the_middle()
        .own_shortcuts()
        .width(536.0)
        .name(summary.label)
        .open(review.open)
        .on_open(move |open, window, cx| {
            let _ = this.update(cx, |this, cx| {
                let Some(review) = &mut this.issues else { return };
                if open && review.done && review.last.is_some_and(|at| at.elapsed() < Theme::of(cx).motion.hold) {
                    return;
                }
                if !open || review.done {
                    this.close_review(cx);
                    return;
                }
                review.open = true;
                this.recheck_with_gestures(window, cx);
                cx.notify();
            });
        });
        let last = review.last;
        let guard = canvas(|_, _, _| {}, move |_, _, window, _| {
            window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
                if phase.capture() && event.button == MouseButton::Left && event.click_count > 1
                    && last.is_some_and(|at| at.elapsed() < Theme::of(cx).motion.hold)
                {
                    cx.stop_propagation();
                }
            });
        }).absolute().size_0();
        Some(holder.id("save-entry").track_focus(&review.entry).flex().child(popover).child(guard).into_any_element())
    }

    fn review_action(
        &mut self,
        generation: u64,
        shown: &Arc<SaveSnapshot>,
        id: &SaveId,
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(review) = &mut self.issues else { return };
        let gap = Theme::of(cx).motion.press_gap;
        if !review.live(generation, shown) || review.checking || review.last.is_some_and(|last| last.elapsed() < gap)
        {
            return;
        }
        let Some(row) = review.rows.iter().skip(review.start).take(PER_PAGE).find(|row| row.id == *id)
        else { return };
        let Some(entry) = shown.entries.iter().find(|entry| entry.id == *id) else { return };
        if let Some(change) = entry.gesture() {
            if !matches!(action, Action::Locate | Action::Acknowledge) || !review.gesture_ready(entry) {
                return;
            }
            review.last = Some(Instant::now());
            window.focus(&row.focus, cx);
            self.check_gesture(id.clone(), change, matches!(action, Action::Locate), window, cx);
            cx.notify();
            return;
        }
        if entry.dock().is_some() {
            if !review.dock_ready(entry) || !matches!(action, Action::Locate | Action::Acknowledge)
                || matches!(action, Action::Locate) && !review.dock_locatable(entry)
            {
                return;
            }
            review.last = Some(Instant::now());
            window.focus(&row.focus, cx);
            self.read_docks(Some((id.clone(), matches!(action, Action::Locate))), window, cx);
            cx.notify();
            return;
        }
        if let Some(change) = entry.turn() {
            if !matches!(action, Action::Locate | Action::Acknowledge) || !review.turn_ready(entry) {
                return;
            }
            review.last = Some(Instant::now());
            window.focus(&row.focus, cx);
            if matches!(action, Action::Acknowledge) {
                self.read_turns(Some((id.clone(), change.field)), [false; 2], window, cx);
            } else {
                self.close_review(cx);
                self.visit(crate::Target::Field {
                    page: crate::SHORTCUTS, plugin: None, key: change.field.key().into(),
                }, window, cx);
                self.expect_locate_focus(window, cx);
            }
            cx.notify();
            return;
        }
        if let Some(key) = notice::key(&entry.target) {
            if !matches!(action, Action::Locate | Action::Acknowledge)
                || !review.notice_ready(entry)
            {
                return;
            }
            review.last = Some(Instant::now());
            window.focus(&row.focus, cx);
            if matches!(action, Action::Acknowledge) {
                review.log.acknowledge_shown(shown, id);
            } else {
                self.locate_notice_setting(key, window, cx);
            }
            cx.notify();
            return;
        }
        if let Some(key) = wheel_key(&entry.target) {
            review.last = Some(Instant::now());
            window.focus(&row.focus, cx);
            if matches!(action, Action::Acknowledge) {
                review.log.acknowledge_shown(shown, id);
            } else if matches!(action, Action::Locate) {
                self.close_review(cx);
                self.go(pages::GESTURES.into(), window, cx);
                self.expect_locate_focus(window, cx);
                self.arm_locate_focus(key.into());
                let (row, scroll) = (gpui::SharedString::from(key), self.scroll.clone());
                self.form.update(cx, |form, cx| form.point(row, Some(scroll), cx));
            }
            cx.notify();
            return;
        }
        let Some(key) = field(&entry.target) else { return };
        if self.general.saving(key) || pending(shown, key) {
            return;
        }
        if let Action::Keep(value) = action && review.value(entry, &self.known) != Some(value) {
            return;
        }
        review.last = Some(Instant::now());
        window.focus(&row.focus, cx);
        match action {
            Action::Acknowledge => return,
            Action::Keep(value) => self.keep_current(shown.clone(), id.clone(), value, window, cx),
            Action::Retry => {
                if let Some(change) = review.retry(entry, &self.known) {
                    self.submit_general(change, Some(id), window, cx);
                }
            }
            Action::Locate => {
                self.close_review(cx);
                self.go(GENERAL.into(), window, cx);
                self.expect_locate_focus(window, cx);
                self.arm_locate_focus(key.into());
                self.point_general(key, cx);
            }
        }
        cx.notify();
    }
}

impl Review {
    fn live(&self, generation: u64, shown: &Arc<SaveSnapshot>) -> bool {
        self.open && generation == self.generation && Arc::ptr_eq(shown, &self.shown)
            && self.log.try_showing(shown) != Ok(false)
    }

    fn panel(&self, known: &Known, theme: &Theme, view: &WeakEntity<FreshSettings>) -> AnyElement {
        let lang = theme.lang;
        let summary = self.summary(lang);
        let close = view.clone();
        let reload = view.clone();
        let generation = self.generation;
        let count = self.rows.len();
        let title = copy::page_name(self, lang);
        let title = div().id("review-title").role(Role::Heading).aria_label(title.clone())
            .track_focus(&self.heading).min_w_0().flex_1()
            .rounded(theme.radius(Radius::Small)).border_1().border_color(gpui::transparent_black())
            .focus(|style| style.border_color(theme.colors.accent))
            .child(Text::plain("heading", title).bold(true).size(Size::L));
        let mut controls = div().flex().items_center().gap(theme.space(Size::S))
            .child(title);
        if count > PER_PAGE {
            let mut pager = div().id("pager").flex().gap(theme.space(Size::S));
            for next in [false, true] {
                let view = view.clone();
                let shown = self.shown.clone();
                let (id, label, disabled) = if next {
                    ("next", text(lang, "下一页", "Next"), self.start + PER_PAGE >= count)
                } else {
                    ("previous", text(lang, "上一页", "Previous"), self.start == 0)
                };
                let icon = if next { "chevron-right" } else { "chevron-left" };
                let button = Button::icon_only((id, self.start), icon, label).size(Size::S).disabled(disabled)
                    .on_press(move |window, cx| {
                        let _ = view.update(cx, |this, cx| {
                            let Some(review) = &mut this.issues else { return };
                            if review.live(generation, &shown) {
                                review.turn(next, window, cx);
                                cx.notify();
                            }
                        });
                    });
                let focus = if next { &self.next } else { &self.previous };
                pager = pager.child(div().id(id).track_focus(focus).child(button));
            }
            controls = controls.child(pager);
        }
        let shown = self.shown.clone();
        let reload = Button::new("reload", Word::ReadAgain.shared(lang)).size(Size::S)
            .disabled(self.checking)
            .on_press(move |window, cx| {
                let _ = reload.update(cx, |this, cx| {
                    let Some(review) = &mut this.issues else { return };
                    if review.live(generation, &shown) && !review.checking {
                        window.focus(&review.heading, cx);
                        this.recheck_with_gestures(window, cx);
                        cx.notify();
                    }
                });
            });
        let controls = controls
            .child(div().id("read-again").track_focus(&self.reload).child(reload))
            .child(Button::new("close", Word::Close.shared(lang)).size(Size::S)
                .on_press(move |_, cx| {
                    let _ = close.update(cx, |this, cx| {
                        if this.issues.as_ref().is_some_and(|review| review.open && review.generation == generation) {
                            this.close_review(cx);
                        }
                    });
                }));
        let rows = self.shown.entries.iter().filter(attention).zip(&self.rows)
            .skip(self.start).take(PER_PAGE).map(|(entry, row)| self.row(row, entry, known, theme, view));
        div()
            .id("review-body")
            .flex().flex_col().gap(theme.space(if summary.extra.is_some() { Size::Xs } else { Size::S }))
            .capture_key_down(|event: &KeyDownEvent, _, cx| {
                if event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    cx.stop_propagation();
                }
            })
            .child(controls)
            .children(rows)
            .children(summary.extra.map(|message| {
                let ack = (self.shown.omitted > 0).then(|| {
                    let (shown, view) = (self.shown.clone(), view.clone());
                    Button::new(("ack-omitted", generation as usize), text(lang, "已知晓", "Got it"))
                        .size(Size::S)
                        .on_press(move |_, cx| {
                            let _ = view.update(cx, |this, cx| {
                                let Some(review) = &mut this.issues else { return };
                                if review.open
                                    && generation == review.generation
                                    && Arc::ptr_eq(&shown, &review.shown)
                                    && review.log.acknowledge_omitted(&shown)
                                {
                                    cx.notify();
                                }
                            });
                        })
                });
                div()
                    .id("other-changes")
                    .track_focus(&self.omitted)
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(theme.space(Size::S))
                    .child(div().flex_1().min_w_0().child(Text::plain("other", message).size(Size::S)))
                    .children(ack)
            }))
            .into_any_element()
    }

    fn row(
        &self,
        row: &Row,
        entry: &SaveIssue,
        known: &Known,
        theme: &Theme,
        view: &WeakEntity<FreshSettings>,
    ) -> AnyElement {
        let lang = theme.lang;
        let now = self.value(entry, known);
        let notice = entry.notice();
        let turn = entry.turn();
        let dock = entry.dock();
        let gesture = entry.gesture();
        let words = match (notice, turn) {
            _ if let Some(change) = gesture => self.gesture_words(entry, change, lang),
            _ if let Some(change) = dock => self.dock_words(entry, change, lang),
            (_, Some(change)) => self.turn_words(entry, change, lang),
            (Some(record), _) => self.notice_words(entry, record, known, lang),
            _ => self.words(entry, now, lang),
        };
        let available = if gesture.is_some() {
            self.gesture_ready(entry)
        } else if dock.is_some() {
            self.dock_ready(entry)
        } else if turn.is_some() {
            self.turn_ready(entry)
        } else if notice.is_some() {
            self.notice_ready(entry)
        } else if wheel_key(&entry.target).is_some() {
            !self.checking
        } else {
            !self.checking && field(&entry.target).is_some_and(|key| !pending(&self.shown, key))
        };
        let name = format!("{} · {} · {} · {}", words.title, words.values, words.status, words.hint);
        let generation = self.generation;
        let button = |key: &'static str, label: gpui::SharedString, action| {
            let (id, shown, view) = (entry.id.clone(), self.shown.clone(), view.clone());
            Button::new((key, generation as usize), label.clone())
                .name(format!("{label} · {name}"))
                .without_tooltip()
                .size(Size::S)
                .disabled(!available)
                .on_press(move |window, cx| {
                    let _ = view.update(cx, |this, cx| this.review_action(generation, &shown, &id, action, window, cx));
                })
        };
        let retry = self.retry(entry, known).map(|change| {
            let label = if change.undo { Word::RetryUndo } else { Word::RetrySetting };
            button("retry", label.shared(lang), Action::Retry).tone(Tone::Accent)
        });
        let keep = now.map(|value| button("keep", Word::KeepSetting.shared(lang), Action::Keep(value)));
        let wheel = wheel_key(&entry.target).is_some();
        let locate = (field(&entry.target).is_some() || notice.is_some() || wheel || dock.is_some() && self.dock_locatable(entry))
            .then(|| button("locate", text(lang, "去设置", "Go to setting"), Action::Locate));
        let acknowledge = (wheel || notice.is_some_and(|record| record.completion.is_some())
            || (turn.is_some() || dock.is_some() || gesture.is_some()) && entry.outcome.is_some()).then(|| {
                let key = if gesture.is_some() { "ack-gesture" } else if dock.is_some() { "ack-dock" } else if turn.is_some() { "ack-turn" } else { "ack-notice" };
                button(key, text(lang, "已阅", "Mark as read"), Action::Acknowledge)
            });
        let actions = div().flex().flex_wrap().gap(theme.space(Size::S))
            .children(retry).children(keep).children(locate).children(acknowledge);
        let heading = div().flex().items_center().flex_wrap().gap(theme.space(Size::M))
            .child(Text::plain("title", words.title).bold(true))
            .child(Text::plain("status", words.status).size(Size::S).paint(Tone::Warn));
        div()
            .id(("save", entry.id.number() as usize))
            .role(Role::Group)
            .aria_label(name)
            .track_focus(&row.focus)
            .rounded(theme.radius(Radius::Medium))
            .bg(theme.colors.hover)
            .focus(|style| style.border_color(theme.colors.accent))
            .border_1().border_color(theme.colors.edge)
            .flex().flex_col().gap(theme.space(Size::Xs))
            .px(theme.space(Size::L)).py(theme.space(Size::S))
            .child(heading)
            .child(Text::plain("values", words.values))
            .child(Text::plain("hint", words.hint).size(Size::S).paint(Tone::Dim))
            .when(field(&entry.target).is_some() || notice.is_some() || wheel || dock.is_some(), |row| row.child(actions))
            .into_any_element()
    }
}
