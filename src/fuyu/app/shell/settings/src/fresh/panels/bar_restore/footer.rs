use std::{cell::Cell, rc::Rc, time::Instant};

use app_kit::{
    Lang, Size, Theme, Tone,
    button::{Button, ButtonStyle},
    input::{EditorFocus, editor_focus},
    text::Text, unit,
};
use gpui::{
    AnyElement, App, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div,
};

use super::{FreshSettings, ID, Offer, Panel, Panels, Row, Rows, Scope, Word};
use crate::fresh::undo;

type Footer = Box<dyn Fn(bool, &mut Window, &mut App) -> AnyElement>;

impl Panels {
    pub(super) fn bar_keys(&self, window: &Window, cx: &App) -> bool {
        let focus = editor_focus(window, cx);
        !app_kit::has_open_popup(cx) && !super::general_restore::editing(focus, window)
            && (focus == EditorFocus::Floor || self.is_in_list(window, cx)
                || focus == EditorFocus::Control && window.focused(cx).is_some_and(|handle| handle.tab_stop))
    }

    pub(in crate::fresh::panels) fn bar_footer(&mut self, row: &Row, window: &Window, cx: &App) -> Option<Footer> {
        if self.panel != Panel::Changed || self.bar.row.is_none() && self.bar.report.is_none() && !row.busy {
            return self.restore_footer(window, cx);
        }
        let lang = self.lang;
        let keys = self.undo_keys;
        let priority = self.bar.has_shortcut();
        if priority || self.bar.asking {
            self.list.undo_keys = "";
        }
        let mut actions = None;
        let tail: Option<Footer> = if row.busy {
            self.restore_set.leave();
            None
        } else if row.ready || row.reason.is_some() || self.bar.saved.is_some() {
            self.restore_set.leave();
            let rows = Rc::new(Rows::read(self));
            let selected = rows.selected(self, self.changed.read(cx).picked());
            let mut other = self.changes.clone();
            for group in &mut other {
                group.items.retain(|item| item.id != ID && !rows.includes(&item.id));
            }
            std::mem::swap(&mut self.list.changes, &mut other);
            let tail = self.sidebar_footer(window, cx);
            self.list.changes = other;
            actions = Some((rows, selected));
            tail.map(|tail| Box::new(move |_: bool, _: &mut Window, cx: &mut App| tail(cx)) as Footer)
        } else {
            self.restore_footer(window, cx)
        };
        self.list.undo_keys = keys;
        let report = if row.busy { Some(Word::BarSaving) } else { self.bar.report };
        let reason = row.reason.map(|word| {
            format!("{} · {}\n{}", Word::BarReviewOnly.text(lang), word.text(lang), Word::BarReviewAtHome.text(lang))
        });
        let saved = self.bar.saved.as_ref().map(|saved| saved.stamp);
        let shortcut = if priority && !self.bar.asking && self.bar_keys(window, cx) { undo::KEYS } else { "" };
        let back = self.back.clone();
        let row = row.clone();
        Some(Box::new(move |right, window, cx| {
            let mut area = div().flex_none().w_full().flex().flex_col();
            if let Some(reason) = &reason {
                area = area.child(status("bar-locked", reason, false));
            }
            if let Some(word) = report {
                let mut result = div().w_full().flex().items_center().flex_wrap().pr(unit(8.0))
                    .child(div().flex_auto().min_w_0().child(status("bar-report", word.text(lang), true)));
                if let Some(stamp) = saved && !row.busy {
                    let undo = back.clone();
                    let name = format!("{} · {}", Word::UndoSetting.text(lang), Word::BarItems.text(lang));
                    result = result.child(Button::undo(("bar-restore-undo", stamp), Word::UndoSetting.shared(lang), shortcut)
                        .name(name).on_press(move |window, cx| {
                            let _ = undo.update(cx, |view, cx| view.undo_sidebar_bar(stamp, window, cx));
                        }));
                }
                area = area.child(result);
            }
            if let Some(tail) = &tail {
                area = area.child(tail(right, window, cx));
            }
            if let Some((rows, selected)) = &actions {
                let controls = back.update(cx, |view, cx| {
                    view.bar_actions(&row, rows, selected.clone(), right, window, cx)
                }).ok().flatten();
                area = area.children(controls);
            }
            area.into_any_element()
        }))
    }
}

fn status(id: &'static str, line: &str, bold: bool) -> impl IntoElement + use<> {
    div().id(id).role(Role::Status).aria_label(line.to_owned())
        .w_full().flex_none().px(unit(12.0)).py(unit(5.0))
        .child(Text::plain("message", line.to_owned()).size(Size::S).bold(bold)
            .paint(if bold { Tone::Plain } else { Tone::Dim }))
}

impl FreshSettings {
    fn bar_actions(
        &mut self, row: &Row, rows: &Rc<Rows>, selected: Option<(SharedString, String)>, right: bool,
        window: &Window, cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.bar_available(window, cx) || self.sides.read(cx).is_on_right() != right
            || rows.ids.is_empty() || rows.ids.iter().any(|id| id == ID) != row.ready
            || self.panels.bar.number != row.number
        {
            return None;
        }
        let old = self.panels.bar.offer.as_ref();
        if let Some(old) = old && !old.scope.matches(self, rows, window, cx) {
            self.panels.bar.discard();
        }
        let offer = if let Some(old) = &self.panels.bar.offer {
            old.clone()
        } else {
            let scope = Scope::new(self, rows, window, cx)?;
            let bar = &mut self.panels.bar;
            let plan = row.plan.clone();
            let offer = Rc::new(Offer {
                number: bar.number, scope, plan, touched: Cell::default(),
                key: Cell::default(), waiting: Cell::default(),
            });
            bar.offer = Some(offer.clone());
            offer
        };
        let lang = self.panels.lang;
        let theme = Theme::of(cx);
        let effect = row.scope(lang);
        let mut actions = div().w_full().flex_none().px(unit(8.0)).py(theme.space(Size::M))
            .flex().flex_col().gap(theme.space(Size::S))
            .children(row.ready.then(|| status("bar-effect", &effect, self.panels.bar.asking)));
        let number = offer.number;
        let back = cx.weak_entity();
        if self.panels.bar.asking {
            let cancel = cx.weak_entity();
            let items = offer.plan.as_ref()?.items(lang);
            let lines = if rows.ids.len() > 1 || rows.has_skipped() { 3.0 } else { 5.0 };
            actions = actions.child(div().id("bar-scope").max_h(theme.line_height(Size::Xs) * lines)
                .w_full().px(unit(4.0)).overflow_y_scroll()
                .child(Text::plain("bar-items", items).size(Size::Xs).paint(Tone::Dim)));
            actions = actions.child(div().flex().items_center().flex_wrap().gap(theme.space(Size::S))
                .child(Button::new(("bar-cancel", number), Word::QuitCancel.shared(lang))
                    .size(Size::S).style(ButtonStyle::Ghost).on_press(move |_, cx| {
                        let _ = cancel.update(cx, |view, cx| {
                            if view.panels.bar.number == number {
                                view.panels.bar.discard();
                                cx.notify();
                            }
                        });
                    }))
                .child(Button::new(("bar-confirm", number), Word::BarResetAsk.shared(lang))
                    .name(effect).size(Size::S).disabled(offer.waiting.get())
                    .on_press(move |window, cx| {
                        let _ = back.update(cx, |view, cx| view.accept_bar(offer.clone(), false, window, cx));
                    })));
        } else {
            if let Some((id, name)) = selected {
                let picked = offer.clone();
                let chosen = cx.weak_entity();
                actions = actions.child(Button::new((gpui::ElementId::from(("bar-picked", number)), id.clone()), Word::SidebarSelected.shared(lang))
                    .name(name).wide(true).size(Size::S).style(ButtonStyle::Ghost)
                    .on_press(move |window, cx| {
                        let _ = chosen.update(cx, |view, cx| {
                            if !view.current_bar(&picked, window, cx) || view.panels.changed.read(cx).picked() != &id {
                                return;
                            }
                            if id == ID {
                                view.panels.bar.asking = true;
                                cx.notify();
                            } else {
                                view.restore_rows(picked.scope.rows.revision, vec![id.clone()], window, cx);
                            }
                        });
                    }));
            }
            let count = rows.ids.len();
            let label = phrase(Word::RestoreSetOne, Word::RestoreSet, count, lang);
            let ask = phrase(Word::RestoreSetAskOne, Word::RestoreSetAsk, count, lang);
            let mut extra = if row.ready { format!(" · {effect}") } else { String::new() };
            if rows.has_skipped() {
                extra.push_str(&format!(" · {}", Word::RestoreSetSkip.text(lang)));
            }
            let touch = offer.clone();
            let key = offer.clone();
            let lift = offer.clone();
            let cancel = offer.clone();
            actions = actions.child(div().w_full().flex_none()
                .capture_any_mouse_down(move |event, _, _| {
                    if event.button == MouseButton::Left {
                        touch.touched.set(Some(Instant::now()));
                    }
                })
                .capture_key_down(move |event, window, cx| {
                    if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        if event.is_held {
                            key.key.set(None);
                            window.prevent_default();
                            cx.stop_propagation();
                        } else if !event.keystroke.modifiers.modified() {
                            key.touched.set(Some(Instant::now()));
                            key.key.set(Some(if event.keystroke.key == "enter" { "enter" } else { "space" }));
                        }
                    }
                })
                .capture_key_up(move |event, window, cx| {
                    let key = event.keystroke.key.as_str();
                    if matches!(key, "enter" | "space") && lift.key.take() != Some(key) {
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                })
                .child(Button::new(("bar-restore-set", number), label.clone())
                    .name(format!("{label}{extra}")).wide(true).icon("rotate-ccw")
                    .confirm(ask.clone()).confirm_name(format!("{ask}{extra}"))
                    .disabled(offer.waiting.get())
                    .on_confirm_escape(move |_, _, _| cancel.touched.set(None))
                    .on_press(move |window, cx| {
                        let _ = back.update(cx, |view, cx| view.accept_bar(offer.clone(), true, window, cx));
                    })));
        }
        Some(actions.into_any_element())
    }
}

fn phrase(one: Word, many: Word, count: usize, lang: Lang) -> String {
    if count == 1 { one.text(lang).to_owned() } else { many.text(lang).replace("{}", &count.to_string()) }
}
