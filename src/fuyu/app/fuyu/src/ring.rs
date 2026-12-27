use std::{cell::RefCell, collections::HashMap, path::PathBuf, rc::Rc, sync::Arc};

use app_shell_core::{
    arbiter::{
        attention::Cause,
        banner::{Banner, Button, Closed},
        desk::Reply,
        lane::Lane,
    },
    bar::gestures::Gesture,
    place::Position,
};
use app_shell_ui::{Deed, HeaderEntry, Host, Notice as Shown, PageEntry, SizeChange, TrailReply, TrailTarget};
use app_system_base::timer::{DueSink, Presentation, Timer};
use fuyu_system_base::timer::{Due, Notice};
use futures::channel::mpsc::UnboundedSender;
use gpui::{AnyElement, App, Pixels, SharedString, Size, Window};

use crate::{
    app::{Event, Running},
    card_keys::CardKeys,
    chime::Chime,
    greeting,
    offer::{self, Told},
    tastes::Noted,
    toasts::{Slip, Slips},
    words::{Lang, Word},
};

pub const FUYU: &str = "fuyu";
const HEAD: &str = "ring ";
const LATER: &str = "later";
const PRESSED: &str = "press ";
const DISMISS: &str = "dismiss";
const LATER_MS: u64 = 5 * 60_000;

pub enum Ring {
    Rang { owner: String, id: String, notice: Notice, ticket: Option<Presentation> },
    Over { owner: String, id: String },
}

#[derive(Clone, Default)]
pub struct Queued(Rc<RefCell<HashMap<String, Presentation>>>);

impl Queued {
    pub fn offer(&self, key: String, ticket: Option<Presentation>, show: impl FnOnce() -> Reply) {
        if ticket.as_ref().is_some_and(|ticket| !ticket.current()) {
            return;
        }
        self.forget(&key);
        let reply = show();
        let Some(ticket) = ticket else { return };
        match reply {
            Reply::Shown => ticket.show(|| true),
            Reply::Queued { .. } => {
                self.0.borrow_mut().insert(key, ticket);
            }
            Reply::Nowhere | Reply::Refused(_) => {}
        }
    }

    fn shown(&self, key: &str) {
        if let Some(ticket) = self.0.borrow_mut().remove(key) {
            ticket.show(|| true);
        }
    }

    pub fn forget(&self, key: &str) {
        self.0.borrow_mut().remove(key);
    }
}

pub struct Bells {
    pub events: UnboundedSender<Event>,
    pub chime: Arc<Chime>,
}

impl Bells {
    fn offer(&self, owner: &str, due: &Due, notice: &Notice, ticket: Option<Presentation>) {
        if ticket.as_ref().is_none_or(|ticket| ticket.first) && let Some(sound) = &notice.sound {
            self.chime.ring(&key(owner, &due.id), sound, notice.repeat);
        }
        let ring = Ring::Rang { owner: owner.to_owned(), id: due.id.clone(), notice: notice.clone(), ticket };
        drop(self.events.unbounded_send(Event::Ring(ring)));
    }
}

impl DueSink for Bells {
    fn due(&self, owner: &str, due: &Due, notice: &Notice) {
        self.offer(owner, due, notice, None);
    }

    fn present(&self, owner: &str, due: &Due, notice: &Notice, ticket: Presentation) {
        self.offer(owner, due, notice, Some(ticket));
    }

    fn dismiss(&self, owner: &str, id: &str) {
        self.chime.hush(&key(owner, id));
        drop(self.events.unbounded_send(Event::Ring(Ring::Over { owner: owner.to_owned(), id: id.to_owned() })));
    }
}

pub fn key(owner: &str, id: &str) -> String {
    format!("{HEAD}{owner} {id}")
}

pub fn read(key: &str) -> Option<(&str, &str)> {
    key.strip_prefix(HEAD)?.split_once(' ')
}

pub fn banner(owner: &str, id: &str, notice: &Notice, lang: Lang) -> Shown {
    let asked = notice.actions.iter().map(|action| Button { action: format!("{PRESSED}{}", action.id), label: action.label.clone(), ..Button::default() });
    let later = notice.snooze.then(|| Button { action: LATER.to_owned(), label: Word::Later.text(lang).to_owned(), ..Button::default() });
    let buttons: Vec<Button> = asked.chain(later).collect();
    let lane = if buttons.is_empty() { Lane::Ongoing } else { Lane::NeedsYou };
    let banner = Banner { plugin: FUYU.to_owned(), id: key(owner, id), lane, cause: Cause::Timer, title: notice.title.clone(), body: notice.body.clone(), buttons, ..Banner::default() };
    Shown { banner, ..Shown::default() }
}

fn press(timer: &Timer, key: &str, action: &str) {
    let Some((owner, id)) = read(key) else { return };
    let done = match action.strip_prefix(PRESSED) {
        Some(action) => timer.acted(owner, id, action),
        None if action == DISMISS => timer.acted(owner, id, DISMISS),
        None => timer.snooze(owner, id, LATER_MS),
    };
    if let Err(error) = done {
        log::warn!("the button on a ring of {owner} did nothing: {}", error.message);
    }
}

pub struct Desktop {
    pub notices: Arc<app_shell_settings::Desk>,
    pub plugins: Rc<dyn Host>,
    pub engine: Running,
    pub events: UnboundedSender<Event>,
    pub card_keys: Arc<CardKeys>,
    pub last_page: Noted<String>,
    pub position: Noted<Option<Position>>,
    pub sizes: UnboundedSender<SizeChange>,
    pub slips: Arc<Slips>,
    pub queued: Queued,
}

impl Desktop {
    fn answer(&self, id: String, action: String, cx: &App) {
        let engine = Arc::clone(&self.engine);
        let work = async move {
            if let Some(timer) = engine.get().and_then(|engine| engine.timer()) {
                press(timer, &id, &action);
            }
        };
        cx.background_executor().spawn(work).detach();
    }
}

impl Host for Desktop {
    fn toggle_notices(&self, cx: &mut App) {
        let desk = self.notices.clone();
        cx.background_executor().spawn(async move {
            if let Err(error) = desk.toggle_notices() {
                log::warn!("could not change notice pause: {error}");
            }
        }).detach();
    }

    fn demoted(&self, plugin: String, demotion: app_shell_core::arbiter::attention::Demotion, cx: &mut App) {
        let desk = self.notices.clone();
        cx.background_executor().spawn(async move {
            if let Err(error) = desk.remember_demotion(&plugin, demotion) {
                log::warn!("could not keep notice demotion: {error}");
            }
        }).detach();
    }

    fn page(&self, page: &PageEntry, size: Size<Pixels>, window: &mut Window, cx: &mut App) -> AnyElement {
        self.plugins.page(page, size, window, cx)
    }

    fn page_picture(&self, page: &PageEntry, size: Size<Pixels>, window: &mut Window, cx: &mut App) -> AnyElement {
        self.plugins.page_picture(page, size, window, cx)
    }

    fn banner(&self, plugin: &str, id: &str, window: &mut Window, cx: &mut App) -> AnyElement {
        self.plugins.banner(plugin, id, window, cx)
    }

    fn inspect_banner(&self, banner: &Banner, action: &str, cx: &mut App) -> bool {
        self.plugin_banner(&banner.plugin) && self.plugins.inspect_banner(banner, action, cx)
    }

    fn dismiss_action(&self, banner: &Banner) -> Option<String> {
        offer::dismiss_action(banner)
    }

    fn utc_offset_minutes(&self) -> i32 {
        self.plugins.utc_offset_minutes()
    }

    fn plugin_banner(&self, plugin: &str) -> bool {
        plugin != FUYU && self.plugins.plugin_banner(plugin)
    }

    fn settings_wanted(&self, _: &mut App) {
        drop(self.events.unbounded_send(Event::Overview));
    }

    fn fresh_settings_wanted(&self, _: &mut App) {
        drop(self.events.unbounded_send(Event::FreshSettings));
    }

    fn header(&self, entry: &HeaderEntry, window: &mut Window, cx: &mut App) -> AnyElement {
        self.plugins.header(entry, window, cx)
    }

    fn headers_seen(&self, keys: &[SharedString], cx: &mut App) {
        self.plugins.headers_seen(keys, cx);
    }

    fn line(&self, key: &SharedString, centered: bool, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        self.plugins.line(key, centered, window, cx)
    }

    fn line_seen(&self, key: Option<&SharedString>, cx: &mut App) {
        self.plugins.line_seen(key, cx);
    }

    fn line_pressed(&self, key: &SharedString, cx: &mut App) {
        self.plugins.line_pressed(key, cx);
    }

    fn try_trail(&self, target: &TrailTarget, cx: &mut App) -> TrailReply {
        self.plugins.try_trail(target, cx)
    }

    fn line_over(&self, key: &SharedString, revision: u64, cx: &mut App) {
        self.plugins.line_over(key, revision, cx);
    }

    fn banner_seen(&self, visible: Option<(&str, &str)>, cx: &mut App) {
        self.plugins.banner_seen(visible, cx);
    }

    fn banner_read(&self, plugin: &str, id: &str, read: bool, cx: &mut App) {
        self.plugins.banner_read(plugin, id, read, cx);
    }

    fn card_targets(&self, targets: &[app_shell_ui::CardKeyTarget], _: bool, cx: &mut App) {
        self.card_keys.publish(targets, cx);
    }

    fn bar_gesture(&self, gesture: &Gesture, _: &mut App) {
        match (gesture, self.engine.get()) {
            (Gesture::Command { plugin, command }, Some(engine)) => engine.press(plugin, command),
            _ => log::info!("nothing answers the gesture {gesture:?}"),
        }
    }

    fn visit_ended(&self) {
        drop(self.events.unbounded_send(Event::Folded));
    }

    fn resized(&self, change: SizeChange, _: &mut App) {
        drop(self.sizes.unbounded_send(change));
    }

    fn position_kept(&self, _: &App) -> Option<Position> {
        self.position.read().flatten()
    }

    fn position_changed(&self, position: Option<&Position>, cx: &mut App) {
        self.position.note(position.copied());
        let position = self.position.clone();
        cx.background_executor().spawn(async move { position.save() }).detach();
    }

    fn takes_files(&self, page: &SharedString, cx: &App) -> bool {
        self.plugins.takes_files(page, cx)
    }

    fn opens_beside(&self, page: &str, by_user: bool, cx: &mut App) -> bool {
        self.plugins.opens_beside(page, by_user, cx)
    }

    fn escape(&self, page: &SharedString, cx: &mut App) -> bool {
        self.plugins.escape(page, cx)
    }

    fn files_dropped(&self, page: &SharedString, paths: Vec<PathBuf>, cx: &mut App) {
        self.plugins.files_dropped(page, paths, cx);
    }

    fn told(&self, deed: Deed, cx: &mut App) {
        match deed {
            Deed::LastPage { key } => {
                self.last_page.note(key.to_string());
                let last_page = self.last_page.clone();
                cx.background_executor().spawn(async move { last_page.save() }).detach();
            }
            Deed::BannerPressed { plugin, id, action } if plugin == FUYU && id.starts_with(crate::handed::CHOOSE) => {
                if let Ok(index) = id[crate::handed::CHOOSE.len()..].parse() {
                    drop(self.events.unbounded_send(Event::FileChoice(index, action.parse().ok())));
                }
            }
            Deed::BannerClosed { plugin, id, .. } if plugin == FUYU && id.starts_with(crate::handed::CHOOSE) => {
                if let Ok(index) = id[crate::handed::CHOOSE.len()..].parse() {
                    drop(self.events.unbounded_send(Event::FileChoice(index, None)));
                }
            }
            Deed::BannerPressed { plugin, id, action } if plugin == FUYU && offer::is_key(&id) => {
                drop(self.events.unbounded_send(Event::Offer(Told::Pressed { key: id, action })));
            }
            Deed::BannerPressed { plugin, id, action } if plugin == FUYU => match greeting::pressed(&id, &action) {
                Some(event) => drop(self.events.unbounded_send(event)),
                None => self.answer(id, action, cx),
            },
            Deed::BannerShown { plugin, id } if plugin == FUYU && read(&id).is_some() => self.queued.shown(&id),
            Deed::BannerClosed { plugin, id, why } if plugin == FUYU && read(&id).is_some() => {
                self.queued.forget(&id);
                if why == Closed::Dismissed {
                    self.answer(id, DISMISS.to_owned(), cx);
                } else {
                    self.plugins.told(Deed::BannerClosed { plugin, id, why }, cx);
                }
            }
            Deed::Toast(errand) => self.slips.send(errand),
            Deed::ToastOpened { plugin, id } if plugin == FUYU => {
                drop(self.events.unbounded_send(Event::Slip(Slip::Opened { plugin, id: id.clone() })));
                if read(&id).is_some() {
                    self.answer(id, DISMISS.to_owned(), cx);
                }
            }
            deed => self.plugins.told(deed, cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use app_system_base::{
        clock::SystemClock,
        events::Streams,
        timer::Setup,
    };
    use fuyu_system_base::timer::{Action, After};

    use super::*;

    #[derive(Default)]
    struct Heard(Mutex<Vec<String>>);

    impl DueSink for Heard {
        fn due(&self, owner: &str, due: &Due, _: &Notice) {
            self.0.lock().unwrap().push(format!("rang {}", key(owner, &due.id)));
        }

        fn dismiss(&self, owner: &str, id: &str) {
            self.0.lock().unwrap().push(format!("over {}", key(owner, id)));
        }
    }

    fn notice(actions: &[&str], snooze: bool) -> Notice {
        let actions = actions.iter().map(|id| Action::new((*id).to_owned(), id.to_uppercase())).collect();
        Notice::new("tea".into()).with_actions(actions).with_snooze(snooze)
    }

    #[test]
    fn a_ring_with_buttons_stays_until_it_is_answered() {
        let shown = banner("@a/b", "tea 1", &notice(&["later", "done"], true), Lang::En).banner;
        assert_eq!((shown.lane, shown.cause), (Lane::NeedsYou, Cause::Timer));
        assert_eq!(shown.buttons.iter().map(|button| button.action.as_str()).collect::<Vec<_>>(), ["press later", "press done", "later"]);
        assert_eq!(read(&shown.id), Some(("@a/b", "tea 1")));
        let plain = banner("@a/b", "tea", &notice(&[], false), Lang::En).banner;
        assert_eq!((plain.lane, plain.cause), (Lane::Ongoing, Cause::Timer));
        assert_eq!(read("mood"), None);
    }

    #[test]
    fn a_queued_banner_recovers_until_the_island_says_it_was_shown() {
        let folder = tempfile::tempdir().unwrap();
        let (events, mut inbox) = futures::channel::mpsc::unbounded();
        let bells = Arc::new(Bells { events, chime: Arc::new(Chime::new(folder.path().join("sounds"))) });
        let open = || Timer::new(Setup {
            file: Some(folder.path().join("timer.json")),
            clock: Arc::new(SystemClock),
            events: Arc::new(Streams::default()),
            due: bells.clone(),
            threaded: false,
            #[cfg(windows)]
            messages: None,
        });
        let timer = open();
        timer.after("a", After::new("tea".into(), 0).with_notice(Some(notice(&[], false)))).unwrap();
        timer.step();
        let queued = Queued::default();
        let id = key("a", "tea");
        let mut receive = || {
            let Ok(Event::Ring(Ring::Rang { ticket: Some(ticket), .. })) = inbox.try_recv() else {
                panic!("a notice should reach the island");
            };
            queued.offer(id.clone(), Some(ticket), || Reply::Queued { ahead: 1 });
        };
        receive();
        timer.step();
        drop(timer);
        let timer = open();
        timer.step();
        receive();
        queued.shown(&id);
        timer.step();
        drop(timer);
        open().step();
        assert!(inbox.try_recv().is_err());
    }

    #[test]
    fn pressing_a_button_answers_the_timer() {
        let heard = Arc::new(Heard::default());
        let timer = Timer::new(Setup {
            file: None,
            clock: Arc::new(SystemClock),
            events: Arc::new(Streams::default()),
            due: heard.clone(),
            threaded: false,
            #[cfg(windows)]
            messages: None,
        });
        for (action, id) in [("press done", "tea"), (LATER, "egg")] {
            timer.after("@a/b", After::new(id.into(), 1).with_notice(Some(notice(&["done"], true)))).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
            timer.step();
            press(&timer, &key("@a/b", id), action);
        }
        assert_eq!(*heard.0.lock().unwrap(), ["rang ring @a/b tea", "over ring @a/b tea", "rang ring @a/b egg", "over ring @a/b egg"]);
        assert!(timer.cancel("@a/b", &fuyu_system_base::timer::Cancel::new("egg".into())).unwrap(), "it rings again later");
    }
}
