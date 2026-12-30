use std::rc::Rc;

use app_kit::{
    Lang, Size, Theme, Tone,
    button::{Button, ButtonStyle},
    input::{EditorFocus, editor_focus},
    text::Text, unit,
};
use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, Window, div,
};

use super::{Panel, Panels, State, Word, field, general_restore};
use crate::fresh::{pages, topics::{docks, gestures}, undo};

type Tail = Rc<dyn Fn(&App) -> AnyElement>;

fn count(word: Word, number: usize, lang: Lang) -> String {
    word.text(lang).replace("{}", &number.to_string())
}

impl State {
    fn summary(&self, lang: Lang) -> String {
        let mut lines = Vec::new();
        if self.pending() {
            lines.push(count(Word::SidebarWaiting, self.pending, lang));
        } else if self.report.done > 0 {
            let action = if self.report.undo { Word::SidebarUndone } else { Word::Restored };
            lines.push(count(action, self.report.done, lang));
        }
        for (title, why) in &self.report.issues {
            lines.push(format!("{title} · {}", why.text(lang)));
        }
        if lines.is_empty() { String::new() } else { format!("{} · {}", Word::TabLook.text(lang), lines.join("\n")) }
    }
}

impl Panels {
    pub(super) fn look_keys(&self, window: &Window, cx: &App) -> bool {
        let focus = editor_focus(window, cx);
        !app_kit::has_open_popup(cx) && !general_restore::editing(focus, window)
            && (focus == EditorFocus::Floor || self.is_in_list(window, cx)
                || focus == EditorFocus::Control && window.focused(cx).is_some_and(|handle| handle.tab_stop))
    }

    fn included(&self, id: &str) -> bool {
        !gestures::in_sidebar(id) && !docks::in_sidebar(id)
            && self.list.blocked(id).is_none() && self.index.can_restore(id)
    }

    fn menu_actions(&self, cx: &App) -> Option<Tail> {
        let picked = self.changed.read(cx).picked();
        let rows = self.changes.iter().flat_map(|section| &section.items);
        let ids: Vec<_> = rows.filter(|row| self.included(&row.id)).map(|row| row.id.clone()).collect();
        if !ids.iter().any(|id| field(id)) { return None; }
        let lang = self.lang;
        let revision = self.list.restore.revision;
        let back = self.back.clone();
        let selected = ids.iter().find(|id| *id == picked).map(|id| {
            let name = self.label(id);
            let prefix = pages::plugin_of(pages::page_of(id)).map_or(String::new(), |owner| {
                format!("{owner} › {} · ", pages::field_of(id).and_then(crate::spec::parts).map_or("", |(_, key)| key))
            });
            (id.clone(), format!("{} · {prefix}{name}", Word::SidebarSelected.text(lang)))
        });
        Some(Rc::new(move |cx| {
            let (chosen, all, ids) = (back.clone(), back.clone(), ids.clone());
            let theme = Theme::of(cx);
            div().w_full().flex_none().px(unit(8.0)).py(theme.space(Size::M))
                .flex().flex_col().gap(theme.space(Size::S))
                .children(selected.clone().map(|(id, name)| {
                    Button::new((gpui::ElementId::from(("restore-picked", revision)), id.clone()), Word::SidebarSelected.shared(lang))
                        .name(name).wide(true).size(Size::S).style(ButtonStyle::Ghost)
                        .on_press(move |window, cx| {
                            let _ = chosen.update(cx, |view, cx| view.restore_rows(revision, vec![id.clone()], window, cx));
                        })
                }))
                .child(Button::new(("restore-all", revision), count(Word::RestoreAll, ids.len(), lang))
                    .icon("rotate-ccw").wide(true).confirm(Word::RestoreAllAsk.shared(lang))
                    .on_press(move |window, cx| {
                        let _ = all.update(cx, |view, cx| view.restore_rows(revision, ids.clone(), window, cx));
                    }))
                .into_any_element()
        }))
    }

    pub(in crate::fresh::panels) fn sidebar_footer(&mut self, window: &Window, cx: &App) -> Option<Tail> {
        if self.panel != Panel::Changed {
            return self.list.footer(window, cx);
        }
        let busy = self.look.pending() || self.list.busy();
        let actions = self.menu_actions(cx);
        let summary = self.look.summary(self.lang);
        if actions.is_none() && summary.is_empty() {
            return self.list.footer(window, cx);
        }
        let saved = self.look.report.saved.len();
        let revision = self.list.restore.revision;
        let lang = self.lang;
        let back = self.back.clone();
        let shortcut = if self.look.has_shortcut() && self.look_keys(window, cx) { undo::KEYS } else { "" };
        let keys = self.undo_keys;
        if self.look.has_shortcut() || self.look.pending() {
            self.list.undo_keys = "";
        }
        let previous = if self.look.pending() {
            None
        } else if actions.is_some() {
            let mut other = self.changes.clone();
            for group in &mut other {
                group.items.retain(|row| !self.included(&row.id));
            }
            std::mem::swap(&mut self.list.changes, &mut other);
            let tail = self.list.footer(window, cx);
            self.list.changes = other;
            tail
        } else {
            self.list.footer(window, cx)
        };
        self.list.undo_keys = keys;
        Some(Rc::new(move |cx| {
            let theme = Theme::of(cx);
            let back = back.clone();
            let status = div().id("look-restore-result").role(Role::Status).aria_label(summary.clone())
                .max_h(theme.line_height(Size::S) * 4.0).overflow_y_scroll()
                .child(Text::plain("look-summary", summary.clone()).size(Size::S).bold(true));
            let report = div().w_full().flex_none().px(unit(12.0)).py(theme.space(Size::S))
                .flex().flex_col().gap(theme.space(Size::S)).child(status)
                .children((!busy && saved > 0).then(|| {
                    let label = count(Word::SidebarUndo, saved, lang);
                    let name = format!("{} · {} · {label}", Word::UndoSetting.text(lang), Word::TabLook.text(lang));
                    div().flex().w_full().items_center().flex_wrap().gap(theme.space(Size::S))
                        .child(div().flex_auto().child(Text::plain("look-count", label).size(Size::S).paint(Tone::Dim)))
                        .child(Button::undo(("undo-look-restore", revision), Word::UndoSetting.shared(lang), shortcut)
                            .name(name).on_press(move |window, cx| {
                                let _ = back.update(cx, |view, cx| view.undo_sidebar_look(revision, window, cx));
                            }))
                }));
            div().w_full().flex_none().flex().flex_col()
                .children((!summary.is_empty()).then_some(report))
                .children(previous.as_ref().map(|tail| tail(cx)))
                .children(actions.as_ref().filter(|_| !busy).map(|tail| tail(cx)))
                .into_any_element()
        }))
    }
}
