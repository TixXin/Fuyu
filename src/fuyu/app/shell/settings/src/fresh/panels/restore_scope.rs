use std::rc::Rc;

use app_kit::{
    Lang, Size, Theme, Tone, input::{EditorFocus, editor_focus}, side_nav::{NavSection, NavState}, text::Text, unit,
};
use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Window, div,
};

use super::{FreshSettings, Panel, Panels, Word, pages};

pub(super) fn mark(groups: &mut [NavSection], lang: Lang) -> bool {
    let mut separate = false;
    for group in groups {
        for row in group.items.iter_mut().filter(|row| pages::Index::on_page_only(&row.id)) {
            separate = true;
            if pages::page_of(&row.id) == crate::fresh::open_apps::PAGE {
                group.title = Word::TabApps.shared(lang);
            }
            let name = match pages::field_of(&row.id) {
                Some("island/scenes.never_fullscreen") => Word::RestoreExceptions.text(lang),
                Some("island/scenes.apps") => Word::RestoreRules.text(lang),
                _ => &row.label,
            };
            row.label = format!("{} · {name}", Word::RestoreOnPage.text(lang)).into();
            row.act = None;
        }
    }
    separate
}

pub(super) fn notice(lang: Lang) -> impl IntoElement {
    let words = Word::RestoreKeep.shared(lang);
    div().id("restore-on-page").role(Role::Status).aria_label(words.clone())
        .flex_none().w_full().px(unit(16.0)).py(unit(8.0))
        .child(Text::plain("restore-reason", words).size(Size::S).paint(Tone::Dim))
}

pub(super) fn stop_undo(event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
    let keys = event.keystroke.modifiers;
    let command = if cfg!(target_os = "macos") { keys.platform } else { keys.control };
    if command && keys.number_of_modifiers() == 1 && event.keystroke.key == "z" {
        window.prevent_default();
        cx.stop_propagation();
    }
}

pub(super) fn editing(focus: EditorFocus, window: &Window) -> bool {
    matches!(focus, EditorFocus::Filled | EditorFocus::Empty | EditorFocus::Composing)
        || focus == EditorFocus::Arrows && window.context_stack().iter().any(|part| part.contains("Input"))
}

pub(super) fn return_to_list(target: &FocusHandle, list: &Entity<NavState>, window: &mut Window, cx: &mut App) {
    if !target.is_focused(window) { return; }
    let (target, list) = (target.clone(), list.clone());
    window.defer(cx, move |window, cx| {
        if target.is_focused(window) {
            list.update(cx, |list, cx| list.focus(window, cx));
        }
    });
}

type Tail = Rc<dyn Fn(&App) -> AnyElement>;

pub(super) struct BoundTail {
    revision: usize,
    picked: SharedString,
    theme: Rc<Theme>,
    draw: Tail,
}

impl Panels {
    pub(super) fn changed_tail(&mut self, window: &Window, cx: &App) -> Option<Tail> {
        if self.panel != Panel::Changed {
            self.bound_tail = None;
            return None;
        }
        if self.undo_keys.is_empty() {
            self.bound_tail = None;
            return Some(Rc::new(self.restore_tail(window, cx)?));
        }
        let revision = self.restore.revision;
        let picked = self.changed.read(cx).picked().clone();
        let theme = Theme::of(cx);
        self.bound_tail.take_if(|old| {
            old.revision != revision || old.picked != picked || !Rc::ptr_eq(&old.theme, &theme)
        });
        let focus = editor_focus(window, cx);
        if focus == EditorFocus::Arrows && let Some(bound) = &self.bound_tail {
            let stack = window.context_stack();
            if stack.iter().any(|part| part.contains("Picking"))
                && !stack.iter().any(|part| part.contains("Typing") || part.contains("Input"))
            {
                return Some(bound.draw.clone());
            }
        }
        let draw: Tail = Rc::new(self.restore_tail(window, cx)?);
        if focus == EditorFocus::Floor || focus == EditorFocus::Control && self.is_in_list(window, cx) {
            self.bound_tail = Some(BoundTail { revision, picked, theme, draw: draw.clone() });
        }
        Some(draw)
    }
}

impl FreshSettings {
    pub(super) fn can_visit_setting(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let draft = pages::plugin_of(&self.at).is_some_and(|plugin| {
            self.plugin_edit.sidebar_inputs().1.get(plugin) == Some(&Word::PluginEditDraft)
        });
        if draft || editing(editor_focus(window, cx), window) {
            self.say_note(Word::RestoreOnPage.shared(self.panels.lang), Word::RestoreFinishEdit, cx);
            return false;
        }
        if !self.sides.read(cx).is_drawer_open() {
            self.panels.enter(window, cx);
        }
        true
    }
}
