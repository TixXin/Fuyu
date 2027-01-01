use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::{Arc, Mutex, PoisonError},
};

use app_shell_core::{
    arbiter::{
        attention::{Cause, Refused},
        banner::{Banner, Button, Closed},
        desk::Reply,
        lane::Lane,
    },
    bar::gestures::Gesture,
    place::Position,
};
use app_shell_ui::{
    CenterEntry, Deed, HeaderEntry, Host, Island, Notice as Shown, PageEntry, SizeChange, TrailReply, TrailSubmission,
    TrailTarget,
};
use app_shell_ui::{PauseReply, PauseRequest};
use app_shell_ui::{AnswerCard, AnswerOutcome, AnswerReceipt, AnswerReply, AnswerRequest};
use app_system_base::timer::{DueSink, Presentation, Timer};
use fuyu_system_base::timer::{Due, Notice};
use futures::channel::mpsc::UnboundedSender;
use gpui::{AnyElement, App, Context, Pixels, SharedString, Size, Window};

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

mod media;
mod pause;

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use tests::answer_host;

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
pub struct Queued {
    presentations: Rc<RefCell<HashMap<String, Presentation>>>,
    active: Rc<RefCell<HashSet<String>>>,
    media: Rc<media::Queue>,
    chime: Option<Arc<Chime>>,
    ringing: Arc<Mutex<(u64, HashMap<String, u64>)>>,
}

impl Queued {
    pub fn with_chime(chime: Arc<Chime>) -> Self {
        Self { chime: Some(chime), ..Self::default() }
    }

    pub fn offer(&self, key: String, ticket: Option<Presentation>, show: impl FnOnce() -> Reply) {
        if ticket.as_ref().is_some_and(|ticket| !ticket.current()) {
            return;
        }
        self.forget(&key);
        let reply = show();
        if matches!(reply, Reply::Shown | Reply::Queued { .. }) {
            self.active.borrow_mut().insert(key.clone());
        } else {
            self.active.borrow_mut().remove(&key);
        }
        let Some(ticket) = ticket else { return };
        match reply {
            Reply::Shown | Reply::Refused(Refused::SwitchedOff) => ticket.show(|| true),
            Reply::Queued { .. } => {
                self.presentations.borrow_mut().insert(key, ticket);
            }
            Reply::Nowhere | Reply::Refused(_) => {}
        }
    }

    fn shown(&self, key: &str) {
        if let Some(ticket) = self.presentations.borrow_mut().remove(key) {
            ticket.show(|| true);
        }
    }

    pub fn forget(&self, key: &str) {
        self.presentations.borrow_mut().remove(key);
    }

    fn sound(&self, key: &str, sound: &str, repeat: u32, slips: &Slips, cx: &App) {
        slips.sounds_by_itself(FUYU, key, true);
        let token = {
            let mut state = self.ringing.lock().unwrap_or_else(PoisonError::into_inner);
            state.0 += 1;
            let token = state.0;
            state.1.insert(key.to_owned(), token);
            token
        };
        let Some(chime) = self.chime.clone() else { return };
        let (ringing, key, sound) = (Arc::clone(&self.ringing), key.to_owned(), sound.to_owned());
        cx.background_executor().spawn(async move {
            if ringing.lock().unwrap_or_else(PoisonError::into_inner).1.get(&key) != Some(&token) {
                return;
            }
            chime.ring(&key, &sound, repeat);
            if ringing.lock().unwrap_or_else(PoisonError::into_inner).1.get(&key) != Some(&token) {
                chime.hush(&key);
            }
        }).detach();
    }

    pub fn hush(&self, key: &str, slips: &Slips) {
        self.ringing.lock().unwrap_or_else(PoisonError::into_inner).1.remove(key);
        slips.sounds_by_itself(FUYU, key, false);
        if let Some(chime) = &self.chime {
            chime.hush(key);
        }
    }

    pub fn hush_all(&self, slips: &Slips) {
        let keys: Vec<String> = self
            .ringing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .1
            .drain()
            .map(|(key, _)| key)
            .collect();
        for key in keys {
            slips.sounds_by_itself(FUYU, &key, false);
            if let Some(chime) = &self.chime {
                chime.hush(&key);
            }
        }
    }

    fn closed(&self, key: &str, slips: &Slips) {
        self.forget(key);
        self.active.borrow_mut().remove(key);
        self.hush(key, slips);
    }
}

pub fn deliver(
    queued: &Queued,
    slips: &Slips,
    ring: Ring,
    lang: Lang,
    island: &mut Island,
    window: &mut Window,
    cx: &mut Context<Island>,
) {
    match ring {
        Ring::Rang { owner, id, notice, ticket } => {
            let first = ticket.as_ref().is_none_or(|ticket| ticket.first);
            let key = key(&owner, &id);
            queued.offer(key.clone(), ticket, || {
                if !island.desk().switches(&owner).interrupts {
                    queued.hush(&key, slips);
                    return Reply::Refused(Refused::SwitchedOff);
                }
                let may_chime = first && notice.sound.is_some() && !island.desk().is_quiet();
                slips.sounds_by_itself(FUYU, &key, may_chime);
                let shown = banner(&owner, &id, &notice, lang);
                let answer = island.notify_user(shown, window, cx);
                log::info!("a timer of {owner} rang: {answer:?}");
                match (answer, may_chime, notice.sound.as_deref()) {
                    (Reply::Shown | Reply::Queued { .. }, true, Some(sound)) => {
                        queued.sound(&key, sound, notice.repeat, slips, cx);
                    }
                    (Reply::Nowhere | Reply::Refused(_), _, _) => queued.hush(&key, slips),
                    _ => {}
                }
                answer
            });
        }
        Ring::Over { owner, id } => {
            let key = key(&owner, &id);
            queued.closed(&key, slips);
            island.withdraw(FUYU, &key, window, cx);
        }
    }
}

pub fn refresh_notices(
    queued: &Queued,
    slips: &Slips,
    island: &mut Island,
    window: &mut Window,
    cx: &mut Context<Island>,
) {
    let muted: Vec<String> = queued
        .active
        .borrow()
        .iter()
        .filter(|id| read(id).is_some_and(|(owner, _)| !island.desk().switches(owner).interrupts))
        .cloned()
        .collect();
    for key in muted {
        queued.closed(&key, slips);
        island.withdraw(FUYU, &key, window, cx);
    }
    if island.desk().is_quiet() {
        queued.hush_all(slips);
    }
}

pub struct Bells {
    pub events: UnboundedSender<Event>,
    pub chime: Arc<Chime>,
}

impl Bells {
    fn offer(&self, owner: &str, due: &Due, notice: &Notice, ticket: Option<Presentation>) {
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
    fn input_idle_ms(&self) -> Option<f64> {
        app_system_machine::power::idle_millis().ok().map(|idle| idle as f64)
    }

    fn is_screen_locked(&self) -> bool {
        app_system_machine::power::is_locked().unwrap_or(false)
    }

    fn go_to_window(&self, id: u64, cx: &mut App) {
        cx.background_executor().spawn(async move { app_system_all::go_to_window(id) }).detach();
    }

    fn glance_page(&self, page: usize, room: Size<f32>, window: &mut Window, cx: &mut App) -> AnyElement {
        self.plugins.glance_page(page, room, window, cx)
    }

    fn glance_seen(&self, page: Option<usize>, cx: &mut App) {
        self.plugins.glance_seen(page, cx);
    }

    fn glance_fits(&self, room: Size<f32>, cx: &mut App) {
        self.plugins.glance_fits(room, cx);
    }

    fn arrange_glance(&self, cx: &mut App) {
        self.plugins.arrange_glance(cx);
    }

    fn read_notices_paused(&self, cx: &mut App) -> gpui::Task<Option<bool>> {
        let desk = Arc::clone(&self.notices);
        cx.background_executor().spawn(async move { pause::read(&desk) })
    }

    fn set_notices_paused(&self, request: PauseRequest, cx: &mut App) -> PauseReply {
        pause::submit(Arc::clone(&self.notices), request, cx)
    }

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

    fn page_with_body(&self, page: &PageEntry, size: Size<Pixels>, window: &mut Window, cx: &mut App) -> (AnyElement, bool) {
        self.plugins.page_with_body(page, size, window, cx)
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

    fn submit_answer(&self, request: &AnswerRequest, cx: &mut App) -> AnswerReply {
        if !self.plugin_banner(request.card().plugin()) {
            return AnswerReply::Unsupported;
        }
        self.plugins.submit_answer(request, cx)
    }

    fn answer_status(&self, request: &AnswerRequest, cx: &mut App) -> AnswerReceipt {
        if !self.plugin_banner(request.card().plugin()) {
            return request.receipt(AnswerOutcome::Unknown);
        }
        self.plugins.answer_status(request, cx)
    }

    fn request_closed(&self, card: &AnswerCard, why: Closed, cx: &mut App) {
        if self.plugin_banner(card.plugin()) {
            self.plugins.request_closed(card, why, cx);
        }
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

    fn update_wanted(&self, _: &mut App) {
        drop(self.events.unbounded_send(Event::OpenUpdateDialog));
    }

    fn page_order_wanted(&self, _: &mut App) {
        drop(self.events.unbounded_send(Event::PageOrder));
    }

    fn header(&self, entry: &HeaderEntry, window: &mut Window, cx: &mut App) -> AnyElement {
        self.plugins.header(entry, window, cx)
    }

    fn headers_seen(&self, keys: &[SharedString], cx: &mut App) {
        self.plugins.headers_seen(keys, cx);
    }

    fn center(&self, entry: &CenterEntry, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        self.plugins.center(entry, window, cx)
    }

    fn center_seen(&self, key: Option<&SharedString>, cx: &mut App) {
        self.plugins.center_seen(key, cx);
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

    fn submit_trail(&self, target: &TrailTarget, cx: &mut App) -> TrailSubmission {
        self.plugins.submit_trail(target, cx)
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

    fn card_key_status(&self, target: &app_shell_ui::CardKeyTarget) -> Option<app_shell_ui::CardKeyStatus> {
        self.card_keys.island_status(target)
    }

    fn card_key_changes(&self) -> app_shell_ui::CardKeyChanges {
        self.card_keys.changes()
    }

    fn bar_gesture(&self, gesture: &Gesture, cx: &mut App) {
        self.queued.media.dispatch(gesture, self.engine.get(), cx);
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
            Deed::HoverPressed { key, action } if key.as_ref() == greeting::UPDATE_HOVER_KEY => {
                drop(self.events.unbounded_send(greeting::hover_pressed(action.as_deref())));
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
                None => {
                    if read(&id).is_some() {
                        self.queued.closed(&id, &self.slips);
                    }
                    self.answer(id, action, cx);
                }
            },
            Deed::BannerShown { plugin, id } if plugin == FUYU && read(&id).is_some() => self.queued.shown(&id),
            Deed::BannerClosed { plugin, id, why } if plugin == FUYU && read(&id).is_some() => {
                self.queued.closed(&id, &self.slips);
                if why == Closed::Dismissed {
                    self.answer(id, DISMISS.to_owned(), cx);
                }
            }
            Deed::Toast(errand) => self.slips.send(errand),
            Deed::ToastOpened { plugin, id } if plugin == FUYU => {
                drop(self.events.unbounded_send(Event::Slip(Slip::Opened { plugin, id: id.clone() })));
                if read(&id).is_some() {
                    self.queued.closed(&id, &self.slips);
                    self.answer(id, DISMISS.to_owned(), cx);
                }
            }
            deed => self.plugins.told(deed, cx),
        }
    }
}
