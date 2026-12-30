mod direct;

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard, Once, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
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
const LATELY: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Slip {
    Stamped { revision: u64, slip: Box<Slip> },
    Pressed { plugin: String, id: String, action: Option<String> },
    Shown { plugin: String, id: String },
    Refused { plugin: String, id: String },
    NeverShown { plugin: String, id: String },
    MoreRefused,
    More,
    Opened { plugin: String, id: String },
    Unread { plugin: String, id: String },
}

pub trait Post: Send + Sync {
    fn show(&self, toast: Toast);
    fn close(&self, id: &str);
    fn sweep(&self);
    fn finish(&self, patience: Duration);
}

impl Post for Toasts {
    fn show(&self, toast: Toast) {
        Self::show(self, toast);
    }

    fn close(&self, id: &str) {
        Self::close(self, id);
    }

    fn sweep(&self) {
        Self::sweep(self);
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
    const UNKNOWN: Self = Self { locked: true, hides: true };

    fn now() -> Option<Self> {
        let locked = power::is_locked().inspect_err(|error| log::debug!("whether the screen is locked is not known: {error}")).ok()?;
        Some(Self { locked, hides: locked && !shows_words_when_locked(places::NAME) })
    }
}

type Covered = Box<dyn Fn() -> Option<Cover> + Send + Sync>;
type Titles = Box<dyn Fn(&str, Lang) -> Option<String> + Send + Sync>;

struct CoveredToast {
    id: String,
    errand: Errand,
    retired: Option<Arc<AtomicBool>>,
}

pub struct Slips {
    direct: Arc<OnceLock<direct::Mailbox>>,
    post: Box<dyn Post>,
    titles: Titles,
    covered: Covered,
    lang: Mutex<Lang>,
    picture: PathBuf,
    drawn: Once,
    swept: Once,
    revisions: Mutex<HashMap<String, u64>>,
    sounding: Mutex<HashSet<String>>,
    unnoticed: Mutex<HashSet<String>>,
    under_cover: Mutex<Vec<CoveredToast>>,
    lifted: Mutex<Vec<(String, Instant)>>,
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

pub fn heard(mut told: ToastTold) -> Option<Slip> {
    let key = match &mut told {
        ToastTold::Pressed { id, .. } | ToastTold::Shown { id } |
        ToastTold::Refused { id } | ToastTold::NeverShown { id } => id,
    };
    let revision = if let Some((number, raw)) = key.strip_prefix("banner ").and_then(|key| key.split_once(' ')) {
        let revision = number.parse().ok()?;
        *key = raw.to_owned();
        Some(revision)
    } else {
        None
    };
    let slip = match told {
        ToastTold::Pressed { id, .. } if id == MORE => Some(Slip::More),
        ToastTold::Pressed { id, action } => unpacked(&id).map(|(plugin, id)| Slip::Pressed { plugin, id, action }),
        ToastTold::Shown { id } => unpacked(&id).map(|(plugin, id)| Slip::Shown { plugin, id }),
        ToastTold::Refused { id } if id == MORE => Some(Slip::MoreRefused),
        ToastTold::Refused { id } => unpacked(&id).map(|(plugin, id)| Slip::Refused { plugin, id }),
        ToastTold::NeverShown { id } => unpacked(&id).map(|(plugin, id)| Slip::NeverShown { plugin, id }),
    }?;
    Some(match revision {
        Some(revision) => Slip::Stamped { revision, slip: Box::new(slip) },
        None => slip,
    })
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
        let direct = Arc::new(OnceLock::<direct::Mailbox>::new());
        let mailbox = Arc::clone(&direct);
        let told = move |told| {
            if let Some(desk) = mailbox.get()
                && desk.heard(&told)
            {
                return;
            }
            if let Some(slip) = heard(told) {
                drop(events.unbounded_send(Event::Slip(slip)));
            }
        };
        let post = Toasts::open(identity, Arc::new(told));
        let engine = Arc::downgrade(&engine);
        let titles = move |plugin: &str, lang| engine.upgrade()?.get()?.title_of(plugin, lang);
        let mut slips = Self::with(Box::new(post), Box::new(titles), Box::new(Cover::now), lang, picture);
        slips.direct = direct;
        slips
    }

    pub fn with(post: Box<dyn Post>, titles: Titles, covered: Covered, lang: Lang, picture: PathBuf) -> Self {
        Self { direct: Arc::default(), post, titles, covered, lang: Mutex::new(lang), picture, drawn: Once::new(), swept: Once::new(), revisions: Mutex::default(), sounding: Mutex::default(), unnoticed: Mutex::default(), under_cover: Mutex::default(), lifted: Mutex::default(), refused: AtomicBool::new(false), over: AtomicBool::new(false) }
    }

    pub fn speak(&self, lang: Lang) {
        *lock(&self.lang) = lang;
    }

    fn lang(&self) -> Lang {
        *lock(&self.lang)
    }

    fn sounding(&self) -> MutexGuard<'_, HashSet<String>> {
        lock(&self.sounding)
    }

    fn cover(&self) -> Cover {
        (self.covered)().unwrap_or(Cover::UNKNOWN)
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
        owner(&banner.plugin, &banner.id).and_then(|owner| (self.titles)(&owner, self.lang())).filter(|name| !name.trim().is_empty())
    }

    fn title(&self, banner: &Banner) -> String {
        match self.named(banner) {
            Some(name) if !banner.title.contains(&name) => [name.as_str(), &banner.title].map(str::trim).into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(BETWEEN),
            _ => banner.title.clone(),
        }
    }

    fn written(&self, errand: &Errand, cover: Cover) -> Option<Toast> {
        match errand {
            Errand::Show(banner) => Some(self.toast(banner, cover)),
            Errand::PutBack(banner) => Some(Toast { silent: true, passive: true, ..self.toast(banner, cover) }),
            Errand::More { count, titles } => {
                let title = Word::MoreWait.text(self.lang()).replace("{}", &count.to_string());
                let body = if cover.hides { String::new() } else { titles.join(BETWEEN) };
                Some(Toast { id: MORE.to_owned(), title, body, buttons: Vec::new(), silent: true, passive: false })
            }
            Errand::Close { .. } | Errand::CloseMore => None,
        }
    }

    fn toast(&self, banner: &Banner, cover: Cover) -> Toast {
        let id = packed(&banner.plugin, &banner.id);
        let buttons = banner.buttons.iter().filter(|button| button.travels() && !cover.locked);
        let (title, body) = if cover.hides {
            (self.named(banner).unwrap_or_else(|| Word::Reminder.text(self.lang()).to_owned()), Word::OneReminder.text(self.lang()).to_owned())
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
        self.dispatch(errand, None);
    }

    pub(crate) fn show_fallback(&self, banner: Banner, retired: &Arc<AtomicBool>) -> bool {
        self.dispatch(Errand::Show(banner), Some(Arc::clone(retired)))
    }

    fn current(&self, retired: Option<&AtomicBool>) -> bool {
        !self.over.load(Ordering::SeqCst) && !retired.is_some_and(|flag| flag.load(Ordering::Acquire))
    }

    fn dispatch(&self, errand: Errand, retired: Option<Arc<AtomicBool>>) -> bool {
        if !self.current(retired.as_deref()) {
            return false;
        }
        match &errand {
            Errand::Show(banner) | Errand::PutBack(banner) if banner.is_request() => log::error!("{} asked something that only the island can ask", banner.plugin),
            Errand::Show(_) | Errand::PutBack(_) | Errand::More { .. } => {
                self.draw();
                let cover = self.cover();
                if !self.current(retired.as_deref()) {
                    return false;
                }
                let Some(toast) = self.written(&errand, cover) else { return false };
                if let Errand::Show(banner) | Errand::PutBack(banner) = &errand && banner.revision != 0 {
                    let previous = lock(&self.revisions).insert(toast.id.clone(), banner.revision);
                    if let Some(old) = previous && old != banner.revision {
                        self.post.close(&format!("banner {old} {}", toast.id));
                    }
                }
                let hidden = self.written(&errand, Cover::default()).as_ref() != Some(&toast);
                return self.hand_over(toast, |id| {
                    let mut covered = lock(&self.under_cover);
                    covered.retain(|item| item.id != id);
                    if !self.current(retired.as_deref()) {
                        return false;
                    }
                    if hidden {
                        covered.push(CoveredToast { id: id.to_owned(), errand, retired });
                    }
                    true
                });
            }
            Errand::Close { plugin, id } => self.close(&packed(plugin, id)),
            Errand::CloseMore => self.close(MORE),
        }
        false
    }

    fn close(&self, id: &str) {
        self.uncover(id);
        lock(&self.unnoticed).remove(id);
        let revision = lock(&self.revisions).remove(id);
        match revision {
            Some(seq) => self.post.close(&format!("banner {seq} {id}")),
            None => self.post.close(id),
        }
    }

    fn hand_over(&self, mut toast: Toast, ready: impl FnOnce(&str) -> bool) -> bool {
        if toast.passive {
            lock(&self.unnoticed).insert(toast.id.clone());
        } else {
            lock(&self.unnoticed).remove(&toast.id);
        }
        let revision = lock(&self.revisions).get(&toast.id).copied();
        if !ready(&toast.id) {
            lock(&self.unnoticed).remove(&toast.id);
            return false;
        }
        if let Some(seq) = revision {
            toast.id = format!("banner {seq} {}", toast.id);
        }
        self.post.show(toast);
        true
    }

    pub fn sorted(&self, slip: Slip, now: Instant, is_unseen: impl FnOnce(&str, &str) -> bool) -> Option<Slip> {
        match slip {
            Slip::Shown { plugin, id } if self.is_covered(&plugin, &id) || self.came_unnoticed(&plugin, &id) => None,
            Slip::Pressed { plugin, id, action: None } if self.is_covered(&plugin, &id) || self.was_covered_lately(&plugin, &id, now) || is_unseen(&plugin, &id) => Some(Slip::Unread { plugin, id }),
            slip => Some(slip),
        }
    }

    fn came_unnoticed(&self, plugin: &str, id: &str) -> bool {
        lock(&self.unnoticed).contains(&packed(plugin, id))
    }

    fn uncover(&self, id: &str) {
        lock(&self.under_cover).retain(|item| item.id != id);
    }

    fn is_covered(&self, plugin: &str, id: &str) -> bool {
        let id = packed(plugin, id);
        lock(&self.under_cover).iter().any(|item| item.id == id && self.current(item.retired.as_deref()))
    }

    fn was_covered_lately(&self, plugin: &str, id: &str, now: Instant) -> bool {
        let id = packed(plugin, id);
        lock(&self.lifted).iter().any(|(lifted, at)| *lifted == id && now.saturating_duration_since(*at) < LATELY)
    }

    pub fn look(&self, is_quiet: bool, now: Instant) {
        self.swept.call_once(|| self.sweep());
        if !is_quiet {
            self.lift_covers(now);
            if let Some(desk) = self.direct.get() {
                desk.lift();
            }
        }
    }

    fn lift_covers(&self, now: Instant) {
        if self.over.load(Ordering::SeqCst) || lock(&self.under_cover).is_empty() || self.cover().locked {
            return;
        }
        let mut covered = std::mem::take(&mut *lock(&self.under_cover));
        covered.retain(|item| self.current(item.retired.as_deref()));
        if covered.is_empty() {
            return;
        }
        *lock(&self.lifted) = covered.iter()
            .filter(|item| item.retired.is_none())
            .map(|item| (item.id.clone(), now))
            .collect();
        for item in covered {
            let current = || self.current(item.retired.as_deref());
            if !current() {
                continue;
            }
            let Some(toast) = self.written(&item.errand, Cover::default()) else { continue };
            let shown = self.hand_over(Toast { silent: true, passive: true, ..toast }, |_| current());
            if shown && item.retired.is_some() {
                let mut lifted = lock(&self.lifted);
                if current() {
                    lifted.push((item.id, now));
                }
            }
        }
    }

    pub fn more_refused(&self) {
        self.uncover(MORE);
        self.warn_once();
    }

    pub fn refused(&self, plugin: &str, id: &str) {
        let id = packed(plugin, id);
        self.uncover(&id);
        lock(&self.unnoticed).remove(&id);
        lock(&self.revisions).remove(&id);
        self.warn_once();
    }

    fn warn_once(&self) {
        if !self.refused.swap(true, Ordering::SeqCst) {
            log::warn!("the system does not show notifications, reminders wait for the island");
        }
    }

    fn sweep(&self) {
        if !self.over.load(Ordering::SeqCst) {
            self.post.sweep();
        }
    }

    pub fn stop(&self) {
        self.over.store(true, Ordering::SeqCst);
    }

    pub fn finish(&self) {
        self.stop();
        if let Some(desk) = self.direct.get() {
            desk.finish();
        }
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
