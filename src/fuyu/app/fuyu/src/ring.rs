use std::{rc::Rc, sync::Arc};

use app_shell_core::arbiter::{
    attention::Cause,
    banner::{Banner, Button},
    lane::Lane,
};
use app_shell_ui::{Deed, Host, Notice as Shown, PageEntry};
use app_system_base::timer::{DueSink, Timer};
use fuyu_system_base::timer::{Due, Notice};
use futures::channel::mpsc::UnboundedSender;
use gpui::{AnyElement, App, Pixels, Size, Window};

use crate::{
    app::{Event, Running},
    chime::Chime,
    offer::{self, Told},
    words::{Lang, Word},
};

pub const FUYU: &str = "fuyu";
const HEAD: &str = "ring ";
const LATER: &str = "later";
const PRESSED: &str = "press ";
const LATER_MS: u64 = 5 * 60_000;

pub enum Ring {
    Rang { owner: String, id: String, at: i64, notice: Notice },
    Over { owner: String, id: String },
}

pub struct Bells {
    pub events: UnboundedSender<Event>,
    pub chime: Arc<Chime>,
}

impl DueSink for Bells {
    fn due(&self, owner: &str, due: &Due, notice: &Notice) {
        if let Some(sound) = &notice.sound {
            self.chime.ring(&key(owner, &due.id), sound, notice.repeat);
        }
        let ring = Ring::Rang { owner: owner.to_owned(), id: due.id.clone(), at: due.fired_ms, notice: notice.clone() };
        drop(self.events.unbounded_send(Event::Ring(ring)));
    }

    fn dismiss(&self, owner: &str, id: &str) {
        self.chime.hush(&key(owner, id));
        drop(self.events.unbounded_send(Event::Ring(Ring::Over { owner: owner.to_owned(), id: id.to_owned() })));
    }
}

pub fn key(owner: &str, id: &str) -> String {
    format!("{HEAD}{owner} {id}")
}

fn read(key: &str) -> Option<(&str, &str)> {
    key.strip_prefix(HEAD)?.split_once(' ')
}

pub fn banner(owner: &str, id: &str, at: i64, notice: &Notice, lang: Lang) -> Shown {
    let asked = notice.actions.iter().map(|action| Button { action: format!("{PRESSED}{}", action.id), label: action.label.clone(), ..Button::default() });
    let later = notice.snooze.then(|| Button { action: LATER.to_owned(), label: Word::Later.text(lang).to_owned(), ..Button::default() });
    let buttons: Vec<Button> = asked.chain(later).collect();
    let (lane, cause) = if buttons.is_empty() { (Lane::Ongoing, Cause::UserEvent { at: at as f64 }) } else { (Lane::NeedsYou, Cause::NeedsAnswer) };
    let banner = Banner { plugin: FUYU.to_owned(), id: key(owner, id), lane, cause, title: notice.title.clone(), body: notice.body.clone(), buttons, ..Banner::default() };
    Shown { banner, ..Shown::default() }
}

fn press(timer: &Timer, key: &str, action: &str) {
    let Some((owner, id)) = read(key) else { return };
    let done = match action.strip_prefix(PRESSED) {
        Some(action) => timer.acted(owner, id, action),
        None => timer.snooze(owner, id, LATER_MS),
    };
    if let Err(error) = done {
        log::warn!("the button on a ring of {owner} did nothing: {}", error.message);
    }
}

pub struct Desktop {
    pub plugins: Rc<dyn Host>,
    pub engine: Running,
    pub events: UnboundedSender<Event>,
}

impl Host for Desktop {
    fn page(&self, page: &PageEntry, size: Size<Pixels>, window: &mut Window, cx: &mut App) -> AnyElement {
        self.plugins.page(page, size, window, cx)
    }

    fn banner(&self, plugin: &str, id: &str, window: &mut Window, cx: &mut App) -> AnyElement {
        self.plugins.banner(plugin, id, window, cx)
    }

    fn told(&self, deed: Deed, cx: &mut App) {
        match deed {
            Deed::BannerPressed { plugin, id, action } if plugin == FUYU && offer::is_key(&id) => {
                drop(self.events.unbounded_send(Event::Offer(Told::Pressed { key: id, action })));
            }
            Deed::BannerPressed { plugin, id, action } if plugin == FUYU => {
                let engine = Arc::clone(&self.engine);
                let work = async move {
                    if let Some(timer) = engine.get().and_then(|engine| engine.timer()) {
                        press(timer, &id, &action);
                    }
                };
                cx.background_executor().spawn(work).detach();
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
        let actions = actions.iter().map(|id| Action { id: (*id).to_owned(), label: id.to_uppercase() }).collect();
        Notice { title: "tea".into(), actions, snooze, ..Notice::default() }
    }

    #[test]
    fn a_ring_with_buttons_stays_until_it_is_answered() {
        let shown = banner("@a/b", "tea 1", 5, &notice(&["later", "done"], true), Lang::En).banner;
        assert_eq!((shown.lane, shown.cause), (Lane::NeedsYou, Cause::NeedsAnswer));
        assert_eq!(shown.buttons.iter().map(|button| button.action.as_str()).collect::<Vec<_>>(), ["press later", "press done", "later"]);
        assert_eq!(read(&shown.id), Some(("@a/b", "tea 1")));
        let plain = banner("@a/b", "tea", 5, &notice(&[], false), Lang::En).banner;
        assert_eq!((plain.lane, plain.cause), (Lane::Ongoing, Cause::UserEvent { at: 5.0 }));
        assert_eq!(read("mood"), None);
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
            timer.after("@a/b", After { id: id.into(), millis: 1, notice: Some(notice(&["done"], true)) }).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
            timer.step();
            press(&timer, &key("@a/b", id), action);
        }
        assert_eq!(*heard.0.lock().unwrap(), ["rang ring @a/b tea", "over ring @a/b tea", "rang ring @a/b egg", "over ring @a/b egg"]);
        assert!(timer.cancel("@a/b", &fuyu_system_base::timer::Cancel { id: "egg".into() }).unwrap(), "it rings again later");
    }
}
