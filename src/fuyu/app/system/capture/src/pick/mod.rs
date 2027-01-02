mod frozen;
mod long;
mod service;

use std::{
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak, mpsc::Sender},
    thread,
};

use app_system_base::{
    Error, Result,
    blob::Blobs,
    contract::Out,
    flow::{Flow, PerPlugin},
    subscription::Subscription,
};
use fuyu_system_capture::{
    pick::{Finish, MAX_BUTTONS, MAX_PATCH_CHARS, MAX_PATCHES, MAX_REDACTIONS, Open, Opened, Patch, Patching, Picked, Redact, Shot, Style, Then, What},
    screen::{Display, Rect, Source},
};

use crate::{
    long::{Progress, Steer, Wheel},
    screen::{Picture, Screens, encode},
};

pub use frozen::{Found, Frozen};
pub use service::ScreenPickService;

pub enum Order {
    Open { session: u64, open: Box<Open>, screens: Vec<Frozen>, ear: Ear },
    Windows { session: u64, screen: u64, windows: Vec<Found> },
    Mark { session: u64, areas: Vec<Rect> },
    Patch { session: u64, patches: Vec<Patch> },
    GoOn { session: u64, notice: String },
    Close { session: u64 },
    Escape { session: u64 },
    Long { session: u64, area: Rect, ear: Ear, live: Weak<Sender<Steer>> },
    Progress { session: u64, progress: Box<Progress> },
}

pub trait Stage: Send + Sync + 'static {
    fn order(&self, order: Order);
}

pub type Pressed = Arc<dyn Fn() + Send + Sync>;
pub type Ear = Arc<dyn Fn(Heard) + Send + Sync>;

pub trait Keys: Send + Sync + 'static {
    fn hold_escape(&self, pressed: Pressed) -> Result<Subscription>;
}

pub struct Selection {
    pub button: Option<String>,
    pub screen: u64,
    pub area: Rect,
    pub window: Option<u64>,
    pub marked: bool,
    pub picture: Picture,
}

pub enum Heard {
    Picked(Box<Selection>),
    Color(String),
    Hints(bool),
    Styled(Style),
    Steer(Steer),
    Cancelled,
    NeedsEscape(bool),
    Closed,
}

struct Active {
    session: u64,
    owner: String,
    displays: Vec<(u64, Display, f64)>,
    windows: Vec<String>,
    isolate: bool,
    waiting: bool,
    delivered: Option<Rect>,
    wants_escape: bool,
    escape: Option<Subscription>,
    long: Option<Arc<Sender<Steer>>>,
}

#[derive(Default)]
struct State {
    last: u64,
    active: Option<Active>,
}

impl State {
    fn of(&mut self, session: u64) -> Option<&mut Active> {
        self.active.as_mut().filter(|active| active.session == session)
    }

    fn owned(&mut self, owner: &str, session: u64) -> Option<&mut Active> {
        self.of(session).filter(|active| active.owner == owner)
    }

    fn take_active(&mut self) -> Option<Active> {
        let mut ended = self.active.take()?;
        drop(ended.long.take());
        Some(ended)
    }
}

pub struct Picks {
    screens: Arc<Screens>,
    blobs: Blobs,
    stage: Arc<dyn Stage>,
    keys: Arc<dyn Keys>,
    wheel: OnceLock<Arc<dyn Wheel>>,
    sinks: PerPlugin<Picked>,
    state: Mutex<State>,
    me: Weak<Self>,
}

impl Picks {
    pub fn new(screens: Arc<Screens>, blobs: Blobs, stage: Arc<dyn Stage>, keys: Arc<dyn Keys>) -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
            screens,
            blobs,
            stage,
            keys,
            wheel: OnceLock::new(),
            sinks: PerPlugin::default(),
            state: Mutex::default(),
            me: me.clone(),
        })
    }

    pub fn listen(&self, owner: &str, out: Out<Picked>) -> Flow {
        self.sinks.listen(owner, out)
    }

    pub fn open(&self, owner: &str, open: Open) -> Result<Opened> {
        check(&open)?;
        let session = self.reserve(owner)?;
        let frozen = match frozen::freeze(&self.screens, &open) {
            Ok(frozen) => frozen,
            Err(error) => {
                drop(self.end(session));
                return Err(error);
            }
        };
        let controls = !open.windows_only;
        let outlines = frozen.outlines;
        let displays: Vec<(u64, Display, f64)> = frozen.screens.iter().map(|screen| (screen.screen, screen.display.clone(), frozen::ratio(&screen.picture, screen.display.bounds))).collect();
        {
            let mut state = self.lock();
            let Some(active) = state.of(session) else {
                return Ok(Opened::new(session));
            };
            active.displays = displays.clone();
            active.isolate = open.isolate_window;
            active.windows = outlines.iter().map(|(window, _)| window.clone()).collect();
            let ear = self.ear(session);
            self.stage.order(Order::Open { session, open: Box::new(open), screens: frozen.screens, ear });
        }
        if controls && !outlines.is_empty() {
            self.read_controls(session, outlines, displays);
        }
        Ok(Opened::new(session))
    }

    fn ear(&self, session: u64) -> Ear {
        let me = self.me.clone();
        Arc::new(move |heard| {
            if let Some(me) = me.upgrade() {
                me.heard(session, heard);
            }
        })
    }

    fn read_controls(&self, session: u64, outlines: Vec<(String, Rect)>, displays: Vec<(u64, Display, f64)>) {
        let Some(me) = self.me.upgrade() else { return };
        let work = move || {
            if me.lock().of(session).is_none() {
                return;
            }
            let parts = me.screens.controls(&outlines);
            if parts.iter().all(Vec::is_empty) {
                return;
            }
            let mut state = me.lock();
            if state.of(session).is_none() {
                return;
            }
            for (screen, display, ratio) in displays {
                let windows = frozen::found(&outlines, &parts, display.bounds, ratio);
                me.stage.order(Order::Windows { session, screen, windows });
            }
        };
        drop(thread::Builder::new().name("fuyu-controls".into()).spawn(work));
    }

    pub fn heard(&self, session: u64, heard: Heard) {
        let mut state = self.lock();
        let Some(active) = state.of(session) else { return };
        match heard {
            Heard::Picked(selection) => {
                if !std::mem::replace(&mut active.waiting, true) {
                    drop(state);
                    self.keep(session, *selection);
                }
            }
            Heard::Color(color) => {
                self.tell(&active.owner, session, What::color(color));
            }
            Heard::Hints(shown) => {
                self.tell(&active.owner, session, What::hints(shown));
            }
            Heard::Styled(style) => {
                self.tell(&active.owner, session, What::styled(style));
            }
            Heard::Steer(steer) => {
                if let Some(long) = &active.long {
                    _ = long.send(steer);
                }
            }
            Heard::Cancelled | Heard::Closed => {
                let ended = state.take_active();
                if let Some(ended) = &ended {
                    self.tell(&ended.owner, session, What::Cancelled);
                }
                drop(state);
                drop(ended);
            }
            Heard::NeedsEscape(on) => {
                active.wants_escape = on;
                let held = if on { None } else { active.escape.take() };
                let wanted = on && active.escape.is_none();
                drop(state);
                drop(held);
                if wanted {
                    self.grab_escape(session);
                }
            }
        }
    }

    fn grab_escape(&self, session: u64) {
        let me = self.me.clone();
        let pressed: Pressed = Arc::new(move || {
            if let Some(me) = me.upgrade() {
                me.escape(session);
            }
        });
        if let Ok(held) = self.keys.hold_escape(pressed) {
            let mut held = Some(held);
            let mut state = self.lock();
            if let Some(active) = state.of(session).filter(|active| active.wants_escape && active.escape.is_none()) {
                active.escape = held.take();
            }
            drop(state);
            drop(held);
        }
    }

    fn escape(&self, session: u64) {
        let mut state = self.lock();
        match state.of(session).map(|active| active.long.clone()) {
            Some(Some(long)) => _ = long.send(Steer::Cancel),
            Some(None) => self.stage.order(Order::Escape { session }),
            None => {}
        }
    }

    fn keep(&self, session: u64, selection: Selection) {
        let Some(me) = self.me.upgrade() else { return };
        let work = move || me.deliver(session, selection);
        if let Err(error) = thread::Builder::new().name("fuyu-picked".into()).spawn(work) {
            self.fail(session, &error.to_string());
        }
    }

    fn deliver(&self, session: u64, selection: Selection) {
        let Some(owner) = self.lock().of(session).map(|active| active.owner.clone()) else { return };
        let alone = self.alone(session, &selection);
        let isolated = alone.is_some();
        let blob = encode(alone.as_ref().unwrap_or(&selection.picture)).and_then(|png| self.blobs.put(&owner, png));
        let blob = match blob {
            Ok(blob) => blob,
            Err(error) => return self.fail(session, &error.message),
        };
        let mut state = self.lock();
        let shot = state.of(session).and_then(|active| {
            let (_, display, ratio) = active.displays.iter().find(|(screen, _, _)| *screen == selection.screen)?;
            let area = frozen::desktop(selection.area, display.bounds, *ratio);
            let window = selection.window.and_then(|id| active.windows.get(usize::try_from(id).ok()?).cloned());
            let shot = Shot::new(blob, area, display.id.clone()).with_window(window).with_isolated(isolated);
            active.delivered = selection.button.is_some().then_some(selection.area);
            Some(shot)
        });
        let Some(shot) = shot else {
            drop(state);
            self.blobs.remove(&owner, blob);
            return;
        };
        let what = match selection.button {
            Some(button) => What::button(button, shot),
            None => What::Done(shot),
        };
        if !self.tell(&owner, session, what) {
            let ended = state.take_active();
            drop(state);
            drop(ended);
            self.blobs.remove(&owner, blob);
            self.stage.order(Order::Close { session });
        }
    }

    fn alone(&self, session: u64, selection: &Selection) -> Option<Picture> {
        if selection.marked {
            return None;
        }
        let window = {
            let mut state = self.lock();
            let active = state.of(session).filter(|active| active.isolate)?;
            active.windows.get(usize::try_from(selection.window?).ok()?)?.clone()
        };
        let (_, picture) = self.screens.take(&Source::Window(window)).ok()?;
        let wanted = (selection.picture.width, selection.picture.height);
        ((picture.width, picture.height) == wanted).then_some(picture)
    }

    fn fail(&self, session: u64, reason: &str) {
        let mut state = self.lock();
        let Some(active) = state.of(session) else { return };
        active.waiting = false;
        self.tell(&active.owner, session, What::failed(reason.to_owned(), true));
        self.stage.order(Order::GoOn { session, notice: String::new() });
    }

    pub fn redact(&self, owner: &str, request: Redact) -> Result<()> {
        if request.areas.len() > MAX_REDACTIONS {
            return Err(Error::invalid("too many areas to cover at once"));
        }
        let session = request.session;
        let mut state = self.lock();
        let active = state.owned(owner, session).ok_or_else(|| Error::not_found("that cover is gone"))?;
        let picked = active.delivered.ok_or_else(|| Error::invalid("no button was pressed on this cover"))?;
        let areas: Vec<Rect> = request.areas.into_iter().filter_map(|area| frozen::inside(area, picked)).collect();
        active.waiting = false;
        if !areas.is_empty() {
            self.stage.order(Order::Mark { session, areas });
        }
        self.stage.order(Order::GoOn { session, notice: String::new() });
        Ok(())
    }

    pub fn patch(&self, owner: &str, request: Patching) -> Result<()> {
        let chars: usize = request.patches.iter().map(|patch| patch.text.chars().count()).sum();
        if request.patches.len() > MAX_PATCHES || chars > MAX_PATCH_CHARS {
            return Err(Error::invalid("too much to lay over the picture at once"));
        }
        let session = request.session;
        let mut state = self.lock();
        let active = state.owned(owner, session).ok_or_else(|| Error::not_found("that cover is gone"))?;
        let picked = active.delivered.ok_or_else(|| Error::invalid("no button was pressed on this cover"))?;
        let patches = request.patches.into_iter().filter_map(|mut patch| {
            patch.area = frozen::inside(patch.area, picked)?;
            Some(patch)
        }).collect();
        active.waiting = false;
        self.stage.order(Order::Patch { session, patches });
        self.stage.order(Order::GoOn { session, notice: request.notice });
        Ok(())
    }

    pub fn finish(&self, owner: &str, request: Finish) -> Result<()> {
        let session = request.session;
        let mut state = self.lock();
        let Some(active) = state.owned(owner, session) else { return Ok(()) };
        match request.then {
            Then::Close => {
                let ended = state.take_active();
                self.stage.order(Order::Close { session });
                drop(state);
                drop(ended);
            }
            Then::GoOn { notice } => {
                active.waiting = false;
                self.stage.order(Order::GoOn { session, notice });
            }
        }
        Ok(())
    }

    pub fn release(&self, owner: &str) {
        let mut state = self.lock();
        let Some(session) = state.active.as_ref().filter(|active| active.owner == owner).map(|active| active.session) else { return };
        let ended = state.take_active();
        self.stage.order(Order::Close { session });
        drop(state);
        drop(ended);
    }

    fn reserve(&self, owner: &str) -> Result<u64> {
        let mut state = self.lock();
        if state.active.is_some() {
            return Err(Error::busy("the screen is already being picked"));
        }
        state.last += 1;
        let session = state.last;
        state.active = Some(Active {
            session,
            owner: owner.to_owned(),
            displays: Vec::new(),
            windows: Vec::new(),
            isolate: false,
            waiting: false,
            delivered: None,
            wants_escape: false,
            escape: None,
            long: None,
        });
        Ok(session)
    }

    fn end(&self, session: u64) -> Option<Active> {
        let mut state = self.lock();
        state.of(session)?;
        state.take_active()
    }

    fn tell(&self, owner: &str, session: u64, what: What) -> bool {
        self.sinks.send(owner, &Picked::new(session, what))
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn check(open: &Open) -> Result<()> {
    if open.buttons.len() > MAX_BUTTONS {
        return Err(Error::invalid("too many buttons"));
    }
    let named = |id: &str| open.buttons.iter().filter(|button| button.id == id).count();
    if open.buttons.iter().any(|button| button.id.is_empty() || named(&button.id) > 1) {
        return Err(Error::invalid("every button needs its own id"));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
