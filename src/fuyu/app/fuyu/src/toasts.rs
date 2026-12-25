use std::{
    collections::HashSet,
    fs,
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard, Once, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use app_shell_core::arbiter::{banner::Banner, outlet::Errand};
use app_shell_native::{Toast, ToastButton, ToastIdentity, ToastTold, Toasts, shows_words_when_locked};
use app_system_machine::power;
use futures::channel::mpsc::UnboundedSender;

use crate::{
    app::{Event, Running},
    places,
    ring::{self, FUYU},
    words::{Lang, Word},
};

const PICTURE: &[u8] = include_bytes!("../icons/tray.png");
const MORE: &str = "more";
const OF: &str = "of ";
const BETWEEN: &str = " · ";
const PATIENCE: Duration = Duration::from_millis(250);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Slip {
    Pressed { plugin: String, id: String, action: Option<String> },
    Shown { plugin: String, id: String },
    Refused { plugin: String, id: String },
    NeverShown { plugin: String, id: String },
    More,
    Opened { plugin: String, id: String },
    Unread { plugin: String, id: String },
}

pub trait Post: Send + Sync {
    fn show(&self, toast: Toast);
    fn close(&self, id: &str);
    fn finish(&self, patience: Duration);
}

impl Post for Toasts {
    fn show(&self, toast: Toast) {
        Self::show(self, toast);
    }

    fn close(&self, id: &str) {
        Self::close(self, id);
    }

    fn finish(&self, patience: Duration) {
        Self::finish(self, patience);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cover {
    pub locked: bool,
    pub hides: bool,
}

impl Cover {
    fn now() -> Self {
        let locked = power::is_locked().unwrap_or_else(|error| {
            log::debug!("whether the screen is locked is not known: {error}");
            false
        });
        Self { locked, hides: locked && !shows_words_when_locked(places::NAME) }
    }
}

type Covered = Box<dyn Fn() -> Cover + Send + Sync>;
type Titles = Box<dyn Fn(&str) -> Option<String> + Send + Sync>;

pub struct Slips {
    post: Box<dyn Post>,
    titles: Titles,
    covered: Covered,
    lang: Lang,
    picture: PathBuf,
    drawn: Once,
    sounding: Mutex<HashSet<String>>,
    unnoticed: Mutex<HashSet<String>>,
    refused: AtomicBool,
    over: AtomicBool,
}

fn packed(plugin: &str, id: &str) -> String {
    format!("{OF}{plugin} {id}")
}

fn unpacked(id: &str) -> Option<(String, String)> {
    let (plugin, id) = id.strip_prefix(OF)?.split_once(' ')?;
    Some((plugin.to_owned(), id.to_owned()))
}

pub fn heard(told: ToastTold) -> Option<Slip> {
    match told {
        ToastTold::Pressed { id, .. } if id == MORE => Some(Slip::More),
        ToastTold::Pressed { id, action } => unpacked(&id).map(|(plugin, id)| Slip::Pressed { plugin, id, action }),
        ToastTold::Shown { id } => unpacked(&id).map(|(plugin, id)| Slip::Shown { plugin, id }),
        ToastTold::Refused { id } => unpacked(&id).map(|(plugin, id)| Slip::Refused { plugin, id }),
        ToastTold::NeverShown { id } => unpacked(&id).map(|(plugin, id)| Slip::NeverShown { plugin, id }),
    }
}

pub fn owner(plugin: &str, id: &str) -> Option<String> {
    if plugin == FUYU { ring::read(id).map(|(owner, _)| owner.to_owned()) } else { Some(plugin.to_owned()) }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Slips {
    pub fn open(engine: Running, lang: Lang, picture: PathBuf, events: UnboundedSender<Event>) -> Self {
        let identity = ToastIdentity { id: places::NAME.to_owned(), name: shown_name(places::NAME, lang), icon: Some(picture.clone()) };
        let told = move |told| {
            if let Some(slip) = heard(told) {
                drop(events.unbounded_send(Event::Slip(slip)));
            }
        };
        let post = Toasts::open(identity, Arc::new(told));
        let titles = move |plugin: &str| engine.get()?.title_of(plugin, lang);
        Self::with(Box::new(post), Box::new(titles), Box::new(Cover::now), lang, picture)
    }

    pub fn with(post: Box<dyn Post>, titles: Titles, covered: Covered, lang: Lang, picture: PathBuf) -> Self {
        Self { post, titles, covered, lang, picture, drawn: Once::new(), sounding: Mutex::default(), unnoticed: Mutex::default(), refused: AtomicBool::new(false), over: AtomicBool::new(false) }
    }

    fn sounding(&self) -> MutexGuard<'_, HashSet<String>> {
        lock(&self.sounding)
    }

    fn draw(&self) {
        self.drawn.call_once(|| {
            let there = fs::metadata(&self.picture).is_ok_and(|about| about.len() == PICTURE.len() as u64);
            if there {
                return;
            }
            let made = self.picture.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::write(&self.picture, PICTURE));
            if let Err(error) = made {
                log::warn!("notifications have no picture: {error}");
            }
        });
    }

    fn named(&self, banner: &Banner) -> Option<String> {
        owner(&banner.plugin, &banner.id).and_then(|owner| (self.titles)(&owner)).filter(|name| !name.trim().is_empty())
    }

    fn title(&self, banner: &Banner) -> String {
        match self.named(banner) {
            Some(name) if !banner.title.contains(&name) => [name.as_str(), &banner.title].map(str::trim).into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(BETWEEN),
            _ => banner.title.clone(),
        }
    }

    fn toast(&self, banner: &Banner) -> Toast {
        let id = packed(&banner.plugin, &banner.id);
        let cover = (self.covered)();
        let buttons = banner.buttons.iter().filter(|button| button.travels() && !cover.locked);
        let (title, body) = if cover.hides {
            (self.named(banner).unwrap_or_else(|| Word::Reminder.text(self.lang).to_owned()), Word::OneReminder.text(self.lang).to_owned())
        } else {
            (self.title(banner), banner.body.clone())
        };
        Toast {
            title,
            body,
            buttons: buttons.map(|button| ToastButton { action: button.action.clone(), label: button.label.clone() }).collect(),
            silent: self.sounding().contains(&id),
            passive: false,
            id,
        }
    }

    pub fn sounds_by_itself(&self, plugin: &str, id: &str, does: bool) {
        let id = packed(plugin, id);
        if does {
            self.sounding().insert(id);
        } else {
            self.sounding().remove(&id);
        }
    }

    pub fn send(&self, errand: Errand) {
        if self.over.load(Ordering::SeqCst) {
            return;
        }
        match errand {
            Errand::Show(banner) | Errand::PutBack(banner) if banner.is_request() => log::error!("{} asked something that only the island can ask", banner.plugin),
            Errand::Show(banner) => {
                self.draw();
                self.hand_over(self.toast(&banner));
            }
            Errand::PutBack(banner) => {
                self.draw();
                self.hand_over(Toast { silent: true, passive: true, ..self.toast(&banner) });
            }
            Errand::More { count, titles } => {
                self.draw();
                let title = Word::MoreWait.text(self.lang).replace("{}", &count.to_string());
                let body = if (self.covered)().hides { String::new() } else { titles.join(BETWEEN) };
                self.hand_over(Toast { id: MORE.to_owned(), title, body, buttons: Vec::new(), silent: true, passive: false });
            }
            Errand::Close { plugin, id } => self.close(&packed(&plugin, &id)),
            Errand::CloseMore => self.close(MORE),
        }
    }

    fn close(&self, id: &str) {
        lock(&self.unnoticed).remove(id);
        self.post.close(id);
    }

    fn hand_over(&self, toast: Toast) {
        if toast.passive {
            lock(&self.unnoticed).insert(toast.id.clone());
        } else {
            lock(&self.unnoticed).remove(&toast.id);
        }
        self.post.show(toast);
    }

    pub fn sorted(&self, slip: Slip, is_unseen: impl FnOnce(&str, &str) -> bool) -> Option<Slip> {
        match slip {
            Slip::Shown { plugin, id } if lock(&self.unnoticed).contains(&packed(&plugin, &id)) => None,
            Slip::Pressed { plugin, id, action: None } if is_unseen(&plugin, &id) => Some(Slip::Unread { plugin, id }),
            slip => Some(slip),
        }
    }

    pub fn refused(&self) {
        if !self.refused.swap(true, Ordering::SeqCst) {
            log::warn!("the system does not show notifications, reminders wait for the island");
        }
    }

    pub fn stop(&self) {
        self.over.store(true, Ordering::SeqCst);
    }

    pub fn finish(&self) {
        self.stop();
        self.post.finish(PATIENCE);
    }
}

fn shown_name(identity: &str, lang: Lang) -> String {
    let name = Word::Name.text(lang);
    match identity.rsplit_once('.') {
        Some((_, "dev")) => format!("{name} dev"),
        _ => name.to_owned(),
    }
}

#[cfg(test)]
mod tests;
