mod guard;
mod words;

use std::{cell::RefCell, rc::Rc, time::UNIX_EPOCH};

use app_kit::{
    badge::Keys,
    editing::{Copy, Cut, Paste, Redo, SelectAll, Undo},
    icon::IconSource,
    toast::Toast,
};
use app_shell_core::arbiter::{attention::Cause, banner::Banner};
use app_shell_native::{
    Moment,
    menu::{Trigger, about, close_typed_in, list_windows_in_the_last_one, trigger},
};
use app_shell_settings::{CloseWindow, MinimizeWindow, ZoomWindow};
use app_shell_ui::{Island, Notice};
use futures::channel::mpsc::UnboundedSender;
use gpui::{App, Global, KeyBinding, Menu, MenuItem, OsAction, SharedString, SystemMenuType, Task, WindowHandle, actions};

use crate::{app::Event, ring::FUYU, settings::Settings, words::Lang};
use guard::{Answer, Guard, TWICE_WITHIN};
use words::Words;

const ONCE_MORE: &str = "quit";
const POWER: &str = "power";
const QUIT_KEYS: &str = "Cmd+Q";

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
    said: RefCell<Task<()>>,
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

fn install_hearing(reach: Reach, lang: Lang, trigger: impl Fn() -> Trigger + 'static, cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-m", MinimizeWindow, None),
        KeyBinding::new("cmd-w", CloseWindow, None),
    ]);
    let (opened, hidden) = (reach.settings.clone(), reach.settings.clone());
    let quitting = Rc::new(Quitting { reach, guard: RefCell::default(), said: RefCell::new(Task::ready(())) });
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

    fn say(self: &Rc<Self>, cx: &mut App) {
        let words = Words::of(cx.global::<Spoken>().0).once_more.replace("{}", &Keys::in_window(QUIT_KEYS).shown());
        let toast = Toast::new(ONCE_MORE, words.clone()).icon(POWER).stay(TWICE_WITHIN);
        if !self.reach.settings.say_if_typed_in(toast, cx) {
            self.say_on_the_island(words, cx);
        }
        let quitting = Rc::downgrade(self);
        *self.said.borrow_mut() = cx.spawn(async move |cx| {
            cx.background_executor().timer(TWICE_WITHIN).await;
            if let Some(quitting) = quitting.upgrade() {
                cx.update(|cx| quitting.unsay(cx));
            }
        });
    }

    fn say_on_the_island(&self, title: String, cx: &mut App) {
        let at = cx.background_executor().utc_now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64() * 1000.0;
        let lasts_ms = Some(TWICE_WITHIN.as_secs_f64() * 1000.0);
        let banner = Banner { plugin: FUYU.to_owned(), id: ONCE_MORE.to_owned(), cause: Cause::UserEvent { at }, title, lasts_ms, ..Banner::default() };
        let notice = Notice { banner, icon: Some(IconSource::Name(POWER.into())), ..Notice::default() };
        let said = self.reach.island.update(cx, |island, window, cx| {
            let reply = island.notify_user(notice, window, cx);
            island.bring_up(FUYU, ONCE_MORE, window, cx);
            reply
        });
        log::info!("asked to press the keys once more: {said:?}");
    }

    fn unsay(&self, cx: &mut App) {
        self.reach.settings.unsay(&SharedString::from(ONCE_MORE), cx);
        drop(self.reach.island.update(cx, |island, window, cx| island.withdraw(FUYU, ONCE_MORE, window, cx)));
    }
}

#[cfg(test)]
mod tests;
