use app_kit::{DragOut, Keys, Lang, editing::Undo, input::{EditorFocus, editor_focus, undo_passes_to_page}, strip::StripButton};
use gpui::{App, Context, Global, KeyBinding, KeyDownEvent, Modifiers, SharedString, Window};

use super::{FreshSettings, pages, panels::Panel};
use crate::{CloseWindow, Word};

pub(super) const CONTEXT: &str = "FreshSettings";

pub(super) const FIND: &str = "Ctrl+F";
pub(super) const SIDE: &str = "Ctrl+B";
pub(super) const BACK: &str = if cfg!(target_os = "macos") { "Ctrl+[" } else { "Alt+Left" };
pub(super) const AHEAD: &str = if cfg!(target_os = "macos") { "Ctrl+]" } else { "Alt+Right" };

struct Bound;

impl Global for Bound {}

pub(super) fn bind(cx: &mut App) {
    if cfg!(target_os = "macos") || cx.has_global::<Bound>() {
        return;
    }
    cx.set_global(Bound);
    cx.bind_keys([KeyBinding::new("ctrl-w", CloseWindow, Some(CONTEXT))]);
}

pub(super) fn turn(key: &str, held: Modifiers, focus: EditorFocus, is_mac: bool) -> Option<bool> {
    if held.number_of_modifiers() != 1 {
        return None;
    }
    let moves_the_caret = is_mac && !matches!(focus, EditorFocus::Floor | EditorFocus::Control);
    match key {
        "[" | "]" if is_mac && held.platform => Some(key == "["),
        "left" | "right" if held.alt && !moves_the_caret => Some(key == "left"),
        _ => None,
    }
}

pub(super) fn drawn(keys: &str) -> SharedString {
    Keys::in_window(keys).shown()
}

fn place(key: &str) -> Option<usize> {
    let digit: usize = key.parse().ok()?;
    digit.checked_sub(1)
}

impl FreshSettings {
    pub(super) fn look_for(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sides.update(cx, |sides, cx| {
            if !sides.is_open() {
                sides.toggle(cx);
            }
        });
        self.show(Panel::Search, window, cx);
    }

    pub(super) fn search_button(&self, on_right: bool, lang: Lang, cx: &Context<Self>) -> StripButton {
        let this = cx.entity().downgrade();
        StripButton::icon(("look-for", usize::from(on_right)), Word::Search.shared(lang), "search")
            .tip(format!("{} {}", Word::Search.text(lang), drawn(FIND)))
            .on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.look_for(window, cx));
            })
    }

    pub(super) fn land(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sides.update(cx, |sides, cx| sides.close_drawer(cx)) {
            window.blur(cx);
        }
    }

    pub(super) fn up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(above) = self.parent().filter(|_| pages::has_above(&self.at)) {
            self.enter(above.into(), window, cx);
            cx.stop_propagation();
        }
    }

    pub(super) fn window_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let (key, held) = (event.keystroke.key.as_str(), event.keystroke.modifiers);
        let command = if cfg!(target_os = "macos") { held.platform } else { held.control };
        if !command || held.number_of_modifiers() != 1 || event.is_held {
            return false;
        }
        match key {
            "f" => self.look_for(window, cx),
            "b" => self.sides.update(cx, |sides, cx| sides.toggle(cx)),
            _ => {
                let Some(page) = place(key).and_then(|at| pages::visible(&self.panels.layout.menu, &self.known.facts).nth(at)) else { return false };
                self.land(window, cx);
                let target = self.menu_target(page.0.into());
                self.enter(target, window, cx);
            }
        }
        true
    }

    pub(super) fn try_undo_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if cx.has_active_drag() || DragOut::is_on(cx)
            || self.asking_quit || self.options || app_kit::has_open_popup(cx)
            || self.sides.read(cx).is_drawer_open()
            || !pages::is_tab(&self.at) || !self.tab_undoable()
            || !undo_passes_to_page(window, cx)
        {
            return false;
        }
        self.undo_tab(window, cx);
        true
    }

    pub(super) fn undo_action(&mut self, _: &Undo, window: &mut Window, cx: &mut Context<Self>) {
        if self.try_undo_tab(window, cx) {
            cx.stop_propagation();
        }
    }

    pub(super) fn back_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if window.default_prevented() || cx.has_active_drag() || DragOut::is_on(cx) {
            return;
        }
        let focus = editor_focus(window, cx);
        if focus == EditorFocus::Composing {
            return;
        }
        if self.asking_quit || self.options || app_kit::has_open_popup(cx) {
            return;
        }
        let (key, held) = (event.keystroke.key.as_str(), event.keystroke.modifiers);
        let drawer_open = self.sides.read(cx).is_drawer_open();
        if key == "escape" && !held.modified() && !event.is_held
            && (self.sides.update(cx, |sides, cx| sides.close_drawer(cx)) || self.leave_search(window, cx))
        {
            cx.stop_propagation();
            return;
        }
        if matches!(key, "enter" | "space") && !held.modified() && !event.is_held && drawer_open && self.panels.is_in_list(window, cx) {
            self.land(window, cx);
            cx.stop_propagation();
            return;
        }
        let command = if cfg!(target_os = "macos") { held.platform } else { held.control };
        if command && held.number_of_modifiers() == 1 && key.eq_ignore_ascii_case("z")
            && !event.is_held && self.try_undo_tab(window, cx)
        {
            cx.stop_propagation();
            return;
        }
        if self.window_key(event, window, cx) {
            cx.stop_propagation();
            return;
        }
        let turn = turn(key, held, focus, cfg!(target_os = "macos"));
        let escape = key == "escape" && !held.modified();
        if (turn.is_none() && !escape) || event.is_held {
            return;
        }
        if escape && !matches!(focus, EditorFocus::Floor | EditorFocus::Control) {
            return;
        }
        if escape {
            self.up(window, cx);
        } else if let Some(back) = turn {
            self.step(back, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use app_kit::input::EditorFocus;
    use gpui::Modifiers;

    use super::{place, turn};

    #[test]
    fn digits_count_the_pages_from_one() {
        assert_eq!(["1", "8", "0", "b"].map(place), [Some(0), Some(7), None, None]);
    }

    #[test]
    fn brackets_turn_pages_only_with_the_command_key_of_a_mac() {
        let command = Modifiers { platform: true, ..Modifiers::default() };
        let both = Modifiers { alt: true, ..command };
        for focus in [EditorFocus::Floor, EditorFocus::Filled] {
            assert_eq!(["[", "]"].map(|key| turn(key, command, focus, true)), [Some(true), Some(false)]);
            assert_eq!(["[", "]"].map(|key| turn(key, command, focus, false)), [None, None]);
            assert_eq!(["[", "]"].map(|key| turn(key, both, focus, true)), [None, None]);
        }
    }

    #[test]
    fn option_and_an_arrow_stay_with_the_caret_while_typing_on_a_mac() {
        let alt = Modifiers { alt: true, ..Modifiers::default() };
        let turns = |focus, is_mac| ["left", "right"].map(|key| turn(key, alt, focus, is_mac));
        for focus in [EditorFocus::Floor, EditorFocus::Control] {
            assert_eq!(turns(focus, true), [Some(true), Some(false)]);
        }
        for focus in [EditorFocus::Empty, EditorFocus::Filled, EditorFocus::Arrows, EditorFocus::Composing] {
            assert_eq!(turns(focus, true), [None, None]);
            assert_eq!(turns(focus, false), [Some(true), Some(false)]);
        }
    }

    #[gpui::test]
    fn undo_after_adding_an_app_works_while_focused_in_the_empty_box(cx: &mut gpui::TestAppContext) {
        use std::sync::Arc;
        use app_kernel::Preferences;
        use gpui::Role;
        use crate::{Desk, Target, fresh::open_apps, tests::screen::{open_on, press_starting, wait}};

        let folder = tempfile::tempdir().unwrap();
        let kept = Preferences::open(folder.path().join("settings.json")).0;
        let desk = Arc::new(Desk::new(kept));
        let (view, cx) = open_on(cx, desk, Target::Page(open_apps::PAGE), 1100.0);
        press_starting(cx, Role::TextInput, "Add ");
        cx.simulate_input("app-a");
        cx.simulate_keystrokes("enter");
        wait(cx);
        view.read_with(cx, |view, _| assert_eq!(view.known.island.scenes.apps.len(), 1));

        cx.simulate_keystrokes("secondary-z");
        wait(cx);
        view.read_with(cx, |view, _| assert!(view.known.island.scenes.apps.is_empty()));

        cx.simulate_input("app-a");
        cx.simulate_keystrokes("enter");
        wait(cx);
        view.read_with(cx, |view, _| assert_eq!(view.known.island.scenes.apps.len(), 1));

        cx.simulate_input("app-b");
        cx.simulate_keystrokes("secondary-z");
        wait(cx);
        view.read_with(cx, |view, _| assert_eq!(view.known.island.scenes.apps.len(), 1));

        cx.simulate_input("x");
        cx.simulate_keystrokes("backspace");
        cx.simulate_keystrokes("secondary-z");
        wait(cx);
        view.read_with(cx, |view, _| assert_eq!(view.known.island.scenes.apps.len(), 1));
    }
}
