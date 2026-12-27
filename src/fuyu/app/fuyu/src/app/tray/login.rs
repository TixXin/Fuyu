mod watch;
#[cfg(test)]
mod tests;

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{Arc, OnceLock, atomic::{AtomicBool, Ordering}},
    time::{Duration, Instant},
};

use app_kit::{Tone, toast::Toast};
use app_shell_core::{arbiter::banner::Banner, tray::{Deed, IslandNow, TrayStyle}};
use app_shell_settings::{AtLogin, Desk, LoginItem, LoginOutcome, LoginReceipt, LoginRequest, LoginSaves, Source, Word};
use app_shell_ui::tray::{TrayCard, TrayHost};
use futures::channel::mpsc::UnboundedSender;
use gpui::{AnyElement, App, AsyncApp, Context, SharedString, WeakEntity, Window};

use super::{Event, Front};
use crate::{app::SAYS_WHO, ring::FUYU};
use watch::{Changes, Watched};

const VALID_FOR: Duration = Duration::from_secs(30);
const WARNING: &str = "tray-login";

#[derive(Clone, Copy)]
struct Sample {
    now: Option<AtLogin>,
    read_at: Instant,
    revision: u64,
}

impl Sample {
    fn read(saves: &LoginSaves, changes: &Changes) -> Self {
        let revision = changes.revision();
        let now = saves.now();
        Self { now, read_at: Instant::now(), revision }
    }

    fn switch(&self) -> Option<bool> {
        match self.now? {
            AtLogin::On => Some(true),
            AtLogin::Off => Some(false),
            AtLogin::Blocked | AtLogin::Elsewhere => None,
        }
    }

    fn fresh(&self, at: Instant, revision: u64) -> bool {
        self.revision == revision && at.saturating_duration_since(self.read_at) < VALID_FOR
    }
}

struct Save {
    request: LoginRequest,
    from: AtLogin,
    target: bool,
    done: OnceLock<(LoginReceipt, Sample)>,
}

impl Save {
    fn run(&self, saves: &LoginSaves, changes: &Changes) {
        self.done.get_or_init(|| {
            let receipt = saves.save(&self.request);
            let sample = Sample { now: receipt.now, read_at: Instant::now(), revision: changes.revision() };
            (receipt, sample)
        });
    }

    fn take(&self, saves: &LoginSaves) -> Option<(&LoginReceipt, &Sample)> {
        let (receipt, sample) = self.done.get()?;
        (receipt.request == self.request && saves.take(receipt)).then_some((receipt, sample))
    }
}

pub struct LoginEvent(Report);

enum Report {
    Read(Arc<()>, Sample),
    Written(u64),
    Saved(Arc<Save>),
}

#[derive(Default)]
struct Notice {
    reload: bool,
    warning: Option<Word>,
}

fn warning(outcome: &LoginOutcome) -> Option<Word> {
    match outcome {
        LoginOutcome::Failed(_) if cfg!(target_os = "macos") => Some(Word::LoginFailedMac),
        LoginOutcome::Failed(_) => Some(Word::LoginFailed),
        LoginOutcome::Pending if cfg!(target_os = "macos") => Some(Word::LoginPendingMac),
        LoginOutcome::Pending => Some(Word::LoginPending),
        LoginOutcome::Changed => Some(Word::SaveConflict),
        LoginOutcome::Unread => Some(Word::LoginUnknown),
        LoginOutcome::Saved | LoginOutcome::Unchanged | LoginOutcome::Superseded => None,
    }
}

#[derive(Default)]
struct State {
    reading: Option<Arc<()>>,
    shown: Option<Sample>,
    pending: Option<Arc<Save>>,
}

impl State {
    fn close(&mut self) {
        self.shown = None;
        self.reading = None;
    }

    fn saving(&self, saves: &LoginSaves) -> bool {
        self.pending.as_ref().is_some_and(|save| saves.is_current(&save.request))
    }

    fn probe(&mut self, saves: &LoginSaves) -> Option<Arc<()>> {
        self.shown = None;
        if self.saving(saves) || self.reading.is_some() {
            return None;
        }
        self.pending = None;
        let ticket = Arc::new(());
        self.reading = Some(ticket.clone());
        Some(ticket)
    }

    fn begin(&mut self, saves: &LoginSaves, target: bool, at: Instant, revision: u64) -> Option<Arc<Save>> {
        let shown = self.shown.as_ref()?;
        let mut from = shown.now?;
        let on = shown.switch()?;
        if let Some(last) = &self.pending {
            if last.target == target || !saves.is_current(&last.request) {
                return None;
            }
            if let Some((receipt, sample)) = last.done.get() {
                if !matches!(receipt.result, LoginOutcome::Saved | LoginOutcome::Unchanged)
                    || sample.switch() != Some(last.target) || !sample.fresh(at, revision)
                {
                    return None;
                }
                let (_, confirmed) = last.take(saves)?;
                from = confirmed.now?;
            } else if at.saturating_duration_since(shown.read_at) >= VALID_FOR {
                return None;
            } else {
                from = last.from;
            }
        } else if on == target || !shown.fresh(at, revision) {
            return None;
        }
        let request = saves.begin(from, target);
        let save = Arc::new(Save { request, from, target, done: OnceLock::new() });
        self.pending = Some(save.clone());
        Some(save)
    }

    fn accept(&mut self, saves: &LoginSaves, report: Report, at: Instant, revision: u64) -> Option<Notice> {
        match report {
            Report::Read(ticket, sample) => {
                if !Arc::ptr_eq(self.reading.as_ref()?, &ticket) {
                    return None;
                }
                self.reading = None;
                self.shown = sample.fresh(at, revision).then_some(sample);
            }
            Report::Written(number) => {
                let stale = self.pending.is_some() || self.shown.is_some_and(|sample| sample.revision != number);
                if number != revision || !stale || self.saving(saves) {
                    return None;
                }
                self.pending = None;
                self.shown = None;
            }
            Report::Saved(save) => {
                if !Arc::ptr_eq(self.pending.as_ref()?, &save) {
                    return None;
                }
                let Some((receipt, sample)) = save.take(saves) else {
                    if saves.is_current(&save.request) {
                        return None;
                    }
                    self.pending = None;
                    self.shown = None;
                    return Some(Notice::default());
                };
                self.pending = None;
                if sample.revision != revision {
                    self.shown = None;
                    return Some(Notice::default());
                }
                let before = self.shown.and_then(|sample| sample.now).unwrap_or(save.from);
                self.shown = self.shown.filter(|_| sample.fresh(at, revision)).map(|_| *sample);
                return Some(Notice {
                    reload: receipt.now != Some(before) || receipt.result == LoginOutcome::Saved,
                    warning: warning(&receipt.result),
                });
            }
        }
        Some(Notice::default())
    }
}

pub(in crate::app) struct Login {
    desk: Arc<Desk>,
    changes: Arc<Changes>,
    state: RefCell<State>,
    available: Cell<bool>,
    fallback: RefCell<Option<(u64, Arc<AtomicBool>)>>,
    events: UnboundedSender<Event>,
}

impl Login {
    pub(in crate::app) fn new(desk: Arc<Desk>, item: Option<Arc<dyn LoginItem>>, events: UnboundedSender<Event>) -> Rc<Self> {
        let changes = Arc::new(Changes::default());
        if let Some(item) = item {
            desk.login_ready(Arc::new(Watched { item, changes: changes.clone(), events: events.clone() }));
        }
        Rc::new(Self {
            desk, changes, events, state: RefCell::default(),
            available: Cell::new(false), fallback: RefCell::default(),
        })
    }

    pub(in crate::app) fn host(self: &Rc<Self>, next: Rc<dyn TrayHost>, card: WeakEntity<TrayCard>) -> Rc<dyn TrayHost> {
        Rc::new(Host { login: self.clone(), next, card })
    }

    pub(in crate::app) fn stop(&self) {
        self.changes.stop();
        self.retire();
        self.state.replace(State::default());
    }

    fn retire(&self) {
        if let Some((_, retired)) = self.fallback.take() {
            retired.store(true, Ordering::Release);
        }
    }

    pub(in crate::app) fn layout(&self, style: TrayStyle, card: &mut TrayCard, cx: &mut Context<TrayCard>) {
        let available = style == TrayStyle::Entry;
        if self.available.replace(available) != available {
            self.refresh(card, cx);
        }
    }

    pub(super) fn close(&self, card: &mut TrayCard, cx: &mut Context<TrayCard>) {
        self.state.borrow_mut().close();
        display(card, None, cx);
    }

    pub(super) fn refresh(&self, card: &mut TrayCard, cx: &mut Context<TrayCard>) {
        if self.changes.stopped() || !self.available.get() || !card.is_open(cx) {
            return self.close(card, cx);
        }
        let Some(saves) = self.desk.login_saves() else { return self.close(card, cx) };
        display(card, None, cx);
        let Some(ticket) = self.state.borrow_mut().probe(saves) else { return };
        let (desk, changes, events) = (self.desk.clone(), self.changes.clone(), self.events.clone());
        cx.background_executor().spawn(async move {
            if changes.stopped() {
                return;
            }
            let Some(saves) = desk.login_saves() else { return };
            let sample = Sample::read(saves, &changes);
            drop(events.unbounded_send(Event::Autostart(LoginEvent(Report::Read(ticket, sample)))));
        }).detach();
    }

    fn press(&self, target: bool, card: &mut TrayCard, cx: &mut Context<TrayCard>) {
        if self.changes.stopped() || !self.available.get() || !card.is_open(cx) || card.state().starts_with_system != Some(target) {
            return self.refresh(card, cx);
        }
        let Some(saves) = self.desk.login_saves() else { return self.close(card, cx) };
        let save = self.state.borrow_mut().begin(saves, target, Instant::now(), self.changes.revision());
        let Some(save) = save else { return self.refresh(card, cx) };
        self.retire();
        let (desk, changes, events) = (self.desk.clone(), self.changes.clone(), self.events.clone());
        cx.background_executor().spawn(async move {
            if changes.stopped() {
                return;
            }
            let Some(saves) = desk.login_saves() else { return };
            save.run(saves, &changes);
            drop(events.unbounded_send(Event::Autostart(LoginEvent(Report::Saved(save)))));
        }).detach();
    }

    fn receive(&self, event: LoginEvent, card: &mut TrayCard, cx: &mut Context<TrayCard>) -> Option<Notice> {
        if self.changes.stopped() {
            return None;
        }
        if let Report::Written(number) = &event.0 {
            let stale = self.fallback.borrow().as_ref().is_some_and(|(revision, _)| number > revision);
            if stale {
                self.retire();
            }
        }
        if !card.is_open(cx) {
            self.close(card, cx);
        }
        let saves = self.desk.login_saves()?;
        let notice = self.state.borrow_mut().accept(saves, event.0, Instant::now(), self.changes.revision())?;
        let switch = self.state.borrow().shown.as_ref().map(Sample::switch);
        match switch {
            Some(on) => display(card, on, cx),
            None if card.is_open(cx) => self.refresh(card, cx),
            None => {}
        }
        Some(notice)
    }
}

fn display(card: &mut TrayCard, on: Option<bool>, cx: &mut Context<TrayCard>) {
    if card.state().starts_with_system != on {
        card.update_state(|state| state.starts_with_system = on, cx);
    }
}

struct Host {
    login: Rc<Login>,
    next: Rc<dyn TrayHost>,
    card: WeakEntity<TrayCard>,
}

impl TrayHost for Host {
    fn deed(&self, deed: Deed, cx: &mut App) {
        if let Deed::StartWithSystem(target) = deed {
            drop(self.card.update(cx, |card, cx| self.login.press(target, card, cx)));
        } else {
            self.next.deed(deed, cx);
        }
    }

    fn card(&self, plugin: &str, window: &mut Window, cx: &mut App) -> AnyElement {
        self.next.card(plugin, window, cx)
    }

    fn cards_seen(&self, plugins: &[SharedString], cx: &mut App) {
        self.next.cards_seen(plugins, cx);
    }

    fn menu_wanted(&self, cx: &mut App) {
        self.next.menu_wanted(cx);
    }

    fn can_draw(&self) -> bool {
        self.next.can_draw()
    }
}

impl Front {
    pub(in crate::app) fn login_told(&self, event: LoginEvent, cx: &mut AsyncApp) {
        if self.leaving.get() {
            return;
        }
        let notice = cx.update(|cx| self.tray_card.update(cx, |card, cx| self.login.receive(event, card, cx)));
        let Some(notice) = notice else { return };
        if notice.reload {
            cx.update(|cx| self.settings.reload(cx));
        }
        let Some(warning) = notice.warning else { return };
        let lang = self.lang.get().kit();
        let title = Word::LoginFeedback.text(lang);
        let body = warning.text(lang);
        if self.shown.get() == IslandNow::Shown && self.windows.attached() {
            let toast = Toast::new(WARNING, format!("{title} · {body}")).tone(Tone::Warn).icon("triangle-alert").stay(SAYS_WHO);
            if self.island().update(cx, |island, window, cx| island.say(toast, window, cx)).is_ok() {
                return;
            }
        }
        let banner = Banner { plugin: FUYU.to_owned(), id: WARNING.to_owned(), title: title.into(), body: body.into(), ..Banner::default() };
        let slips = self.slips.clone();
        let retired = Arc::new(AtomicBool::new(false));
        *self.login.fallback.borrow_mut() = Some((self.login.changes.revision(), retired.clone()));
        cx.background_executor().spawn(async move {
            slips.show_fallback(banner, &retired);
        }).detach();
    }
}
