mod guard;
mod words;

use std::{cell::RefCell, rc::Rc};

use app_kit::{
    badge::Keys,
    editing::{Copy, Cut, Paste, Redo, SelectAll, Undo},
    toast::Toast,
};
use app_shell_native::{
    Moment,
    menu::{Trigger, about, close_typed_in, list_windows_in_the_last_one, trigger},
};
use app_shell_settings::{CloseWindow, MinimizeWindow, ZoomWindow};
use app_shell_ui::Island;
use futures::channel::mpsc::UnboundedSender;
use gpui::{App, Global, KeyBinding, Keystroke, Menu, MenuItem, OsAction, SystemMenuType, WindowHandle, actions};

use crate::{app::Event, settings::Settings, words::Lang};
use guard::{Answer, Guard, TWICE_WITHIN};
use words::Words;

const ONCE_MORE: &str = "quit";
const POWER: &str = "power";
const QUIT_KEYS: &str = "Cmd+Q";
const PRESSED_ONCE: [&str; 4] = ["cmd-w", "cmd-m", "cmd-h", "alt-cmd-h"];

actions!(fuyu, [About, OpenSettings, Hide, HideOthers, ShowAll, Quit]);

pub struct Reach {
    pub settings: Settings,
    pub island: WindowHandle<Island>,
    pub events: UnboundedSender<Event>,
}

struct Spoken(Lang);

impl Global for Spoken {}

struct Quitting {
    reach: Reach,
    guard: RefCell<Guard>,
}

fn bar(words: &Words) -> [Menu; 3] {
    let application = Menu::new(words.name).items([
        MenuItem::action(words.about, About),
        MenuItem::separator(),
        MenuItem::action(words.settings, OpenSettings),
        MenuItem::separator(),
        MenuItem::os_submenu(words.services, SystemMenuType::Services),
        MenuItem::separator(),
        MenuItem::action(words.hide, Hide),
        MenuItem::action(words.hide_others, HideOthers),
        MenuItem::action(words.show_all, ShowAll),
        MenuItem::separator(),
        MenuItem::action(words.quit, Quit),
    ]);
    let edit = Menu::new(words.edit).items([
        MenuItem::os_action(words.undo, Undo, OsAction::Undo),
        MenuItem::os_action(words.redo, Redo, OsAction::Redo),
        MenuItem::separator(),
        MenuItem::os_action(words.cut, Cut, OsAction::Cut),
        MenuItem::os_action(words.copy, Copy, OsAction::Copy),
        MenuItem::os_action(words.paste, Paste, OsAction::Paste),
        MenuItem::os_action(words.select_all, SelectAll, OsAction::SelectAll),
    ]);
    let window = Menu::new(words.window).items([
        MenuItem::action(words.minimize, MinimizeWindow),
        MenuItem::action(words.zoom, ZoomWindow),
        MenuItem::separator(),
        MenuItem::action(words.close, CloseWindow),
    ]);
    [application, edit, window]
}

fn speak(lang: Lang, cx: &mut App) {
    cx.set_global(Spoken(lang));
    cx.set_menus(bar(Words::of(lang)));
    list_windows_in_the_last_one();
}

pub fn follow(lang: Lang, cx: &mut App) {
    if cx.try_global::<Spoken>().is_some_and(|spoken| spoken.0 != lang) {
        speak(lang, cx);
    }
}

pub fn install(reach: Reach, lang: Lang, cx: &mut App) {
    install_hearing(reach, lang, trigger, cx);
}

fn drop_what_a_held_key_repeats(trigger: Rc<impl Fn() -> Trigger + 'static>, cx: &mut App) {
    let once: Vec<_> = PRESSED_ONCE.iter().filter_map(|keys| Keystroke::parse(keys).ok()).collect();
    cx.intercept_keystrokes(move |event, _, cx| {
        let pressed = &event.keystroke;
        if once.iter().any(|keys| keys.key == pressed.key && keys.modifiers == pressed.modifiers) && trigger() == (Trigger::Key { repeat: true }) {
            cx.stop_propagation();
        }
    })
    .detach();
}

fn install_hearing(reach: Reach, lang: Lang, trigger: impl Fn() -> Trigger + 'static, cx: &mut App) {
    let trigger = Rc::new(trigger);
    drop_what_a_held_key_repeats(Rc::clone(&trigger), cx);
    cx.bind_keys([
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-m", MinimizeWindow, None),
        KeyBinding::new("cmd-w", CloseWindow, None),
    ]);
    let (opened, hidden) = (reach.settings.clone(), reach.settings.clone());
    let quitting = Rc::new(Quitting { reach, guard: RefCell::default() });
    cx.on_action(|_: &About, cx| {
        let name = Words::of(cx.global::<Spoken>().0).name;
        cx.spawn(async move |_| about(name, env!("CARGO_PKG_VERSION"))).detach();
    });
    cx.on_action(move |_: &OpenSettings, cx| {
        let settings = opened.clone();
        cx.defer(move |cx| settings.bring(cx));
    });
    cx.on_action(move |_: &Hide, cx| {
        if hidden.is_open() {
            cx.hide();
        }
    });
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &CloseWindow, cx| match close_typed_in() {
        Some(close) => cx.spawn(async move |_| close()).detach(),
        None => cx.propagate(),
    });
    cx.on_action(move |_: &Quit, cx| quitting.wanted(trigger(), cx));
    speak(lang, cx);
}

impl Quitting {
    fn wanted(self: &Rc<Self>, by: Trigger, cx: &mut App) {
        let answer = self.guard.borrow_mut().answer(by, cx.background_executor().now());
        match answer {
            Answer::Nothing => {}
            Answer::Quit => drop(self.reach.events.unbounded_send(Event::Moment(Moment::AskedToClose))),
            Answer::Ask => {
                let quitting = Rc::clone(self);
                cx.defer(move |cx| quitting.say(cx));
            }
        }
    }

    fn say(&self, cx: &mut App) {
        let words = Words::of(cx.global::<Spoken>().0).once_more.replace("{}", &Keys::in_window(QUIT_KEYS).shown());
        let toast = Toast::new(ONCE_MORE, words).icon(POWER).stay(TWICE_WITHIN);
        let typed_in = cx.active_window().filter(|window| *window != self.reach.island.into());
        if typed_in.is_some_and(|window| toast.clone().show_over(window, cx)) {
            return;
        }
        if let Err(error) = self.reach.island.update(cx, |island, window, cx| island.say(toast, window, cx)) {
            log::error!("nobody could be asked to press the keys once more: {error:#}");
        }
    }
}

#[cfg(test)]
mod tests;
