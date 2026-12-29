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

use super::{FreshSettings, GENERAL, Known, PER_PAGE, Review, Setting, attention, copy, field, pending};
use crate::{SaveId, SaveIssue, SaveSnapshot, SaveTarget, Word, spec::text};

#[derive(Clone, Copy)]
enum Action {
    Retry,
    Keep(Setting),
    Locate,
}

impl FreshSettings {
    pub(in crate::fresh) fn review_entry(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let review = self.issues.as_ref()?;
        let summary = review.summary(theme.lang);
        let holder = div().flex_none().px(unit(SideShell::INSET)).pt(theme.space(Size::M));
        if summary.count == 0 && !review.open && !review.done {
            return (summary.waiting > 0 && (self.at != GENERAL || review.shown.omitted_pending > 0))
                .then(|| holder.child(Text::plain("saving", summary.label).size(Size::S).paint(Tone::Dim)).into_any_element());
        }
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
        .on_open(move |open, _, cx| {
            let _ = this.update(cx, |this, cx| {
                let Some(review) = &mut this.issues else { return };
                if open && review.done && review.last.is_some_and(|at| at.elapsed() < Theme::of(cx).motion.hold) {
                    return;
                }
                if !open || review.done {
                    this.close_review(cx);
                    return;
                }
                review.cancel_keep();
                review.open = true;
                review.checking = true;
                this.reload(cx);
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
        if !review.open || review.checking || generation != review.generation || !Arc::ptr_eq(shown, &review.shown)
            || !Arc::ptr_eq(shown, &review.log.view()) || review.last.is_some_and(|last| last.elapsed() < gap)
        {
            return;
        }
        let Some((slot, entry)) = shown.entries.iter().filter(attention)
            .skip(review.start).take(PER_PAGE).enumerate().find(|(_, entry)| entry.id == *id)
        else { return };
        let Some(key) = field(&entry.target) else { return };
        if self.general.saving(key) || pending(shown, key) {
            return;
        }
        if let Action::Keep(value) = action && review.value(entry, &self.known) != Some(value) {
            return;
        }
        review.last = Some(Instant::now());
        window.focus(&review.rows[slot], cx);
        match action {
            Action::Keep(value) => self.keep_current(shown.clone(), id.clone(), value, window, cx),
            Action::Retry => {
                if let Some(change) = review.retry(entry, &self.known) {
                    self.submit_general(change, Some(id), window, cx);
                }
            }
            Action::Locate => {
                self.close_review(cx);
                self.go(GENERAL.into(), window, cx);
                self.point_general(key, cx);
            }
        }
        cx.notify();
    }
}

impl Review {
    fn panel(&self, known: &Known, theme: &Theme, view: &WeakEntity<FreshSettings>) -> AnyElement {
        let lang = theme.lang;
        let summary = self.summary(lang);
        let close = view.clone();
        let reload = view.clone();
        let count = self.shown.entries.iter().filter(attention).count();
        let title = Text::plain("heading", copy::page_name(self, lang)).bold(true).size(Size::L);
        let mut controls = div().flex().items_center().gap(theme.space(Size::S))
            .child(div().min_w_0().flex_1().child(title));
        if count > PER_PAGE {
            for next in [false, true] {
                let view = view.clone();
                let (id, label, disabled) = if next {
                    ("next", text(lang, "下一页", "Next"), self.start + PER_PAGE >= count)
                } else {
                    ("previous", text(lang, "上一页", "Previous"), self.start == 0)
                };
                let icon = if next { "chevron-right" } else { "chevron-left" };
                controls = controls.child(Button::icon_only(id, icon, label).size(Size::S).disabled(disabled)
                    .on_press(move |window, cx| {
                        let _ = view.update(cx, |this, cx| {
                            let Some(review) = &mut this.issues else { return };
                            review.cancel_keep();
                            let count = review.shown.entries.iter().filter(attention).count();
                            if next && review.start + PER_PAGE < count {
                                review.start += PER_PAGE;
                            } else if !next {
                                review.start = review.start.saturating_sub(PER_PAGE);
                            }
                            window.focus(&review.rows[0], cx);
                            cx.notify();
                        });
                    }));
            }
        }
        let controls = controls
            .child(Button::new("reload", Word::ReadAgain.shared(lang)).size(Size::S)
                .disabled(self.checking)
                .on_press(move |_, cx| {
                    let _ = reload.update(cx, |this, cx| {
                        let Some(review) = &mut this.issues else { return };
                        if review.open && !review.checking {
                            review.generation += 1;
                            review.feedback.clear();
                            review.checking = true;
                            this.reload(cx);
                            cx.notify();
                        }
                    });
                }))
            .child(Button::new("close", Word::Close.shared(lang)).size(Size::S)
                .on_press(move |_, cx| {
                    let _ = close.update(cx, FreshSettings::close_review);
                }));
        let rows = self.shown.entries.iter().filter(attention).skip(self.start).take(PER_PAGE)
            .enumerate().map(|(slot, entry)| self.row(slot, entry, known, theme, view));
        div()
            .id("review-body")
            .flex().flex_col().gap(theme.space(Size::S))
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
                    let generation = self.generation;
                    Button::new("ack-omitted", text(lang, "已知晓", "Got it"))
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
        slot: usize,
        entry: &SaveIssue,
        known: &Known,
        theme: &Theme,
        view: &WeakEntity<FreshSettings>,
    ) -> AnyElement {
        let lang = theme.lang;
        let now = self.value(entry, known);
        let mut words = self.words(entry, now, lang);
        let available = !self.checking && field(&entry.target).is_some_and(|key| !pending(&self.shown, key));
        let name = if available && let Some(problem) = self.feedback.get(&entry.id.number()) {
            let (status, hint) = problem.words(lang);
            words.status = status;
            words.hint = if entry.target == SaveTarget::AtLogin {
                format!("{hint} {}", words.hint).into()
            } else {
                hint
            };
            format!("{} · {} · {} · {}", words.title, words.values, words.status, words.hint)
        } else {
            format!("{} · {} · {}", words.title, words.values, words.status)
        };
        let generation = self.generation;
        let button = |key: &'static str, label: gpui::SharedString, action| {
            let (id, shown, view) = (entry.id.clone(), self.shown.clone(), view.clone());
            Button::new(key, label.clone())
                .name(format!("{label} · {name}"))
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
        let locate = field(&entry.target).map(|_| button("locate", text(lang, "去设置", "Go to setting"), Action::Locate));
        let actions = div().flex().flex_wrap().gap(theme.space(Size::S))
            .children(retry).children(keep).children(locate);
        let heading = div().flex().items_center().flex_wrap().gap(theme.space(Size::M))
            .child(Text::plain("title", words.title).bold(true))
            .child(Text::plain("status", words.status).size(Size::S).paint(Tone::Warn));
        div()
            .id(("save", entry.id.number() as usize))
            .role(Role::Group)
            .aria_label(name)
            .track_focus(&self.rows[slot])
            .rounded(theme.radius(Radius::Medium))
            .bg(theme.colors.hover)
            .focus(|style| style.border_color(theme.colors.accent))
            .border_1().border_color(theme.colors.edge)
            .flex().flex_col().gap(theme.space(Size::Xs))
            .px(theme.space(Size::L)).py(theme.space(Size::S))
            .child(heading)
            .child(Text::plain("values", words.values))
            .child(Text::plain("hint", words.hint).size(Size::S).paint(Tone::Dim))
            .when(field(&entry.target).is_some(), |row| row.child(actions))
            .into_any_element()
    }
}
