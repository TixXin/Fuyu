use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{Arc, OnceLock, mpsc},
    time::{Duration, Instant},
};

use app_kit::{Assets, Spec, Theme, toast::Toast};
use app_sandbox::Sandbox;
use app_shell_core::tray::{Deed, IslandNow, IslandStep, MenuPick, icon_shown, reopened};
use app_shell_native::{Moment, Signals, TrayTold, comfort};
use app_shell_settings::{Desk as SettingsDesk, LoginItem, Reopen, Source, TRAY, TROUBLE, Target, WINGS};
use app_shell_ui::{Island, OpenIsland, board::welcome::{Action, Welcome}, tray::TrayCard};
use futures::{StreamExt, channel::{mpsc::{UnboundedReceiver, UnboundedSender}, oneshot}};
#[cfg(target_os = "macos")]
use gpui::WindowingRequest;
use gpui::{App, AppContext, AsyncApp, Entity, QuitMode, WindowHandle};

use crate::{
    again::Again,
    autostart,
    backup::Said,
    beside,
    card_keys::CardKeys,
    chime::Chime,
    dress::{dress, see_through},
    engine::{Engine, Setup},
    goodbye::{Ending, Goodbye, Step, ending, say_and_see_it_end},
    greeting::{about_backup, about_update, greeting},
    handed::{self, Hander},
    helper::Help,
    offer::{self, Offers, Told},
    old, old_desktop,
    permissions::Grants,
    phones::Allowed,
    pick::{self, Picking},
    pins,
    places::{self, Places},
    plugins::Bridge,
    proxy::Password,
    revival::Mood,
    ring::{self, Bells, Desktop, FUYU, Ring},
    settings::Settings,
    start::Asks,
    tastes::Tastes,
    toasts::{self, Slip, Slips},
    tray::Menu,
    update::{self, Said as Updated, Updates},
    words::{Lang, Word},
};

mod first;
mod leaving;
#[cfg(target_os = "macos")]
mod mac;
mod moments;
mod rescue;
mod tray;

use leaving::{goodbye, say_goodbye};
use moments::look_above;

const SAYS_WHO: Duration = Duration::from_secs(8);
const LOOK_AROUND: Duration = Duration::from_millis(800);
const SETTLED: Duration = Duration::from_millis(400);

pub enum Event {
    Moment(Moment),
    Tray(TrayTold),
    Update(Updated),
    UpdatePicked(String),
    UpdateProbe(mpsc::Sender<()>),
    TrayDeed(Deed),
    TrayMenu,
    TraySettings,
    Desktop,
    Autostart(Option<bool>),
    Handed(Asks),
    OldCalled(Asks),
    Migration(String),
    Ring(Ring),
    WindowGone,
    Wings,
    ChooseWings,
    Tastes,
    Notices,
    Look,
    Language,
    #[cfg(target_os = "macos")]
    Mac,
    Proxy,
    Offer(Told),
    HandedFailed(Vec<handed::Failed>),
    HandedTick,
    Slip(Slip),
    Wanted,
    Pick(app_system_all::Order),
    Plugins,
    PluginsFailed,
    Guide(Action),
    Welcome(Welcome),
    IslandOff(Result<bool, String>),
    Folded,
    Market,
    Settings(String),
    Overview,
    Trouble,
    Reopen(Reopen),
    CardKey(String),
    IslandKey(String),
    Popup { plugin: String, id: String },
    Leave { plugin: String, answer: oneshot::Sender<bool> },
    Work(Box<dyn FnOnce() + Send>),
}

pub struct Boot {
    pub begun: Instant,
    pub mood: Mood,
    pub backed_up: Vec<Said>,
    pub lang: Lang,
    pub asks: Asks,
    pub places: Places,
    pub shut: Option<Step>,
    pub sandbox: Arc<Sandbox>,
    pub events: UnboundedSender<Event>,
    pub inbox: UnboundedReceiver<Event>,
}

pub type Running = Arc<OnceLock<Engine>>;

struct Front {
    begun: Instant,
    island: WindowHandle<Island>,
    goodbye: Arc<Goodbye>,
    lang: Cell<Lang>,
    leaving: Cell<bool>,
    restart: Arc<Again>,
    engine: Running,
    tastes: Tastes,
    #[cfg(target_os = "macos")]
    mac: Cell<app_shell_settings::MacSettings>,
    #[cfg(target_os = "macos")]
    spaces: app_shell_native::space::Spaces,
    settings: Settings,
    plugins: Rc<Bridge>,
    offers: RefCell<Offers>,
    handed: RefCell<Hander>,
    handed_armed: Cell<Option<Instant>>,
    picking: Picking,
    pins: pins::Pins,
    events: UnboundedSender<Event>,
    tray: RefCell<Option<Menu>>,
    tray_card: Entity<TrayCard>,
    login: Option<Arc<dyn LoginItem>>,
    shown: Cell<IslandNow>,
    off: Rc<Cell<bool>>,
    saving_off: Cell<bool>,
    first: first::First,
    said_who: Cell<bool>,
    slips: Arc<Slips>,
    queued: ring::Queued,
    updates: Option<Updates>,
}

fn guard(sandbox: &Sandbox) {
    if let Err(error) = sandbox.stand_guard() {
        log::error!("nobody will reopen Fuyu after a crash: {error}");
    }
}

impl Front {
    fn say_who_is_in_use(&self, cx: &mut AsyncApp) {
        if self.said_who.replace(true) {
            return;
        }
        let toast = Toast::new("in-use", Word::NewInUse.text(self.lang.get())).icon("info").stay(SAYS_WHO);
        drop(self.island.update(cx, |island, window, cx| island.say(toast, window, cx)));
    }

    fn show_handed_failures(&self, failed: Vec<handed::Failed>, cx: &mut AsyncApp) {
        for notice in handed::notices(&failed, self.lang.get()) {
            drop(self.island.update(cx, |island, window, cx| {
                let _ = island.notify_user(notice, window, cx);
            }));
        }
    }

    fn arm_handed_timer(&self, cx: &mut AsyncApp) {
        let Some(deadline) = self.handed.borrow().next_deadline() else {
            self.handed_armed.set(None);
            return;
        };
        if self.handed_armed.get().is_some_and(|armed| armed <= deadline) {
            return;
        }
        self.handed_armed.set(Some(deadline));
        let wait = deadline.saturating_duration_since(Instant::now());
        let events = self.events.clone();
        cx.spawn(async move |cx| {
            cx.background_executor().timer(wait).await;
            drop(events.unbounded_send(Event::HandedTick));
        })
        .detach();
    }

    fn wanted(&self, asks: Asks, cx: &mut AsyncApp) {
        let (packages, others): (Vec<String>, Vec<String>) = asks.files.into_iter().partition(|file| offer::is_package(file));
        if !packages.is_empty() {
            offer::look(packages, self.lang.get(), Arc::clone(&self.engine), self.events.clone());
        }
        if !asks.links.is_empty() || !others.is_empty() {
            let kernel = self.engine.get().map(Engine::kernel);
            let failed = self.handed.borrow_mut().take(asks.links, others, kernel);
            self.show_handed_failures(failed, cx);
            self.arm_handed_timer(cx);
        }
    }

    fn speak(&self, lang: Lang, cx: &mut AsyncApp) {
        if self.lang.replace(lang) == lang {
            return;
        }
        cx.update(|cx| dress(self.tastes.look(), lang, cx));
        self.plugins.speak(lang == Lang::Zh);
        self.first.language(lang);
        self.tray_actions(cx);
        self.slips.speak(lang);
        if let Some(engine) = self.engine.get() {
            engine.speak(lang);
        }
        if let Some(Err(error)) = self.tray.borrow_mut().as_mut().map(|tray| tray.speak(lang)) {
            log::warn!("the tray keeps its old name: {error}");
        }
        self.list_in_tray();
    }

    fn list_in_tray(&self) {
        let commands = self.engine.get().map(|engine| engine.kernel().commands()).unwrap_or_default();
        let update = self.updates.as_ref().map(Updates::state);
        if let Some(Err(error)) = self.tray.borrow_mut().as_mut().map(|tray| tray.set(commands, self.shown.get(), update.as_ref())) {
            log::warn!("the tray menu stays as it was: {error}");
        }
    }

    fn pick_update(&self, version: Option<String>) {
        if let Some(updates) = &self.updates {
            updates.pick(version);
        }
    }

    fn updated(&self, said: Updated, cx: &mut AsyncApp) {
        if said == Updated::Leaving {
            return self.hear(Event::TrayDeed(Deed::Quit), cx);
        }
        let waiting = self.updates.as_ref().and_then(Updates::waiting).map(Into::into);
        cx.update(|cx| {
            self.tray_card.update(cx, |card, cx| card.update_state(|state| state.update = waiting, cx));
            self.settings.reload(cx);
        });
        self.list_in_tray();
        let now = app_system_base::clock::wall_ms() as f64;
        if let Some(notice) = about_update(&said, self.lang.get(), now) {
            drop(self.island.update(cx, |island, window, cx| log::info!("about an update: {:?}", island.notify_user(notice, window, cx))));
        }
    }

    fn leave(&self, cx: &mut AsyncApp) {
        if self.leaving.replace(true) {
            return;
        }
        drop(self.tray.take());
        self.slips.stop();
        drop(self.island.update(cx, |island, window, cx| island.close_up(window, cx)));
        let (said, heard) = oneshot::channel::<()>();
        let restart = Arc::clone(&self.restart);
        say_and_see_it_end(Arc::clone(&self.goodbye), move || drop(said), move || restart.open_if_wanted());
        cx.spawn(async move |cx| {
            _ = heard.await;
            cx.update(|cx| cx.quit());
        })
        .detach();
    }

    fn hear(&self, event: Event, cx: &mut AsyncApp) {
        if let Some(ending) = ending(&event) {
            log::info!("leaving: {ending:?}");
            self.restart.want(match ending {
                Ending::Quit => None,
                Ending::Restart(how) => Some(how),
            });
            return self.leave(cx);
        }
        match event {
            Event::Moment(moment) => self.moment(moment, cx),
            Event::Migration(text) => {
                let toast = Toast::new("migration", text).icon("info").stay(SAYS_WHO);
                drop(self.island.update(cx, |island, window, cx| island.say(toast, window, cx)));
            }
            Event::Tray(TrayTold::Clicked(icon)) => {
                tray::ask_login(self.login.as_ref(), &self.events, cx);
                cx.update(|cx| self.tray_card.update(cx, |card, cx| card.clicked(icon, cx)));
            }
            Event::Tray(TrayTold::Picked(id)) if id == crate::tray::UPDATE => self.pick_update(None),
            Event::Tray(TrayTold::Picked(id)) => match (id.strip_prefix(crate::tray::UPDATE_VERSION), MenuPick::read(&id)) {
                (Some(version), _) => self.pick_update(Some(version.to_owned())),
                (_, Some(pick)) => self.tray_deed(pick.deed(self.shown.get()), cx),
                _ if cx.update(|cx| self.plugins.desktop_picked(&id, cx)) => {}
                _ => log::warn!("no menu has a row called {id}"),
            },
            Event::TrayDeed(deed) => self.tray_deed(deed, cx),
            Event::Update(said) => self.updated(said, cx),
            Event::UpdatePicked(version) => self.pick_update(Some(version)),
            Event::UpdateProbe(reply) => {
                if !self.leaving.get() && self.engine.get().is_some() && self.island.update(cx, |_, _, _| ()).is_ok() {
                    let _ = reply.send(());
                }
            }
            Event::TrayMenu => self.tray_menu(cx),
            Event::TraySettings => self.apply_tray_settings(cx),
            Event::Desktop => cx.update(|cx| {
                self.plugins.set_desktop(self.tastes.desktop(), cx);
                self.settings.reload(cx);
            }),
            Event::Autostart(on) => cx.update(|cx| self.login_told(on, cx)),
            Event::Handed(asks) if asks.only_developing() => {
                if let Some(engine) = self.engine.get() {
                    engine.develop(&asks);
                }
            }
            Event::Handed(asks) => {
                if asks.files.is_empty() && asks.links.is_empty() {
                    let action = reopened(self.tastes.tray().visible, !self.off.get());
                    if action.shows_island {
                        self.step(IslandStep::Show { focused: true }, cx);
                    }
                    if action.opens_settings {
                        cx.update(|cx| self.settings.show(Target::Page(TRAY), cx));
                    }
                }
                self.wanted(asks, cx);
            }
            Event::OldCalled(asks) => {
                self.step(IslandStep::Show { focused: true }, cx);
                self.say_who_is_in_use(cx);
                self.wanted(asks, cx);
            }
            Event::Ring(ring) => self.ring(ring, cx),
            Event::Notices => {
                let desk = self.settings.desk();
                drop(self.island.update(cx, |island, window, cx| island.configure_notices(desk.notices().0, desk.notice_demotions(), window, cx)));
                cx.update(|cx| self.settings.reload(cx));
            }
            Event::Tastes => {
                let settings = self.tastes.island();
                let quiet = settings.scenes.quiet_in_fullscreen;
                let layout = settings.layout.clone();
                drop(self.island.update(cx, |island, _, cx| island.set_settings(settings, cx)));
                cx.update(|cx| {
                    self.plugins.set_tray_layout(layout, cx);
                    self.tray_card.update(cx, |card, cx| card.update_state(|state| state.quiet = Some(quiet), cx));
                });
                beside::follow(&self.plugins, self.island, cx);
            }
            Event::Wings => {
                let settings = self.tastes.wings();
                cx.update(|cx| self.plugins.set_wings(settings, cx));
                beside::follow(&self.plugins, self.island, cx);
            }
            Event::ChooseWings => cx.update(|cx| self.settings.show(Target::Page(WINGS), cx)),
            Event::Look => cx.update(|cx| self.redress(cx)),
            Event::Language => self.speak(Lang::chosen(self.tastes.language()), cx),
            #[cfg(target_os = "macos")]
            Event::Mac => self.mac_changed(cx),
            Event::Proxy => {
                let (engine, proxy) = (Arc::clone(&self.engine), self.tastes.proxy());
                let work = async move {
                    if let Some(engine) = engine.get() {
                        engine.go_through(&proxy);
                    }
                };
                cx.background_executor().spawn(work).detach();
            }
            Event::Offer(told) => self.offer(told, cx),
            Event::HandedFailed(failed) => self.show_handed_failures(failed, cx),
            Event::HandedTick => {
                self.handed_armed.set(None);
                let kernel = self.engine.get().map(Engine::kernel);
                let failed = self.handed.borrow_mut().expire(kernel);
                self.show_handed_failures(failed, cx);
                self.arm_handed_timer(cx);
            }
            Event::Slip(slip) => self.slip(slip, cx),
            Event::Wanted => self.step(IslandStep::Show { focused: false }, cx),
            Event::Pick(order) => self.picking.hear(order, cx),
            Event::PluginsFailed => cx.update(|cx| self.plugins.welcome(Welcome::Failed, cx)),
            Event::Welcome(card) => {
                let reveal = matches!(card, Welcome::Hello | Welcome::Changes(_));
                cx.update(|cx| self.plugins.welcome(card, cx));
                if reveal && self.shown.get() == IslandNow::Shown && !self.off.get() {
                    drop(self.island.update(cx, |island, window, cx| self.plugins.open_home(island, window, cx)));
                }
            }
            Event::Guide(action) => self.guide(action, cx),
            Event::IslandOff(result) => {
                self.saving_off.set(false);
                match result {
                    Ok(off) => self.island_off(off, cx),
                    Err(error) => {
                        log::error!("island visibility: {error}");
                        self.tray_actions(cx);
                        cx.update(|cx| self.settings.show(Target::Page(TROUBLE), cx));
                    }
                }
            }
            Event::Folded => self.after_fold(cx),
            Event::Plugins => {
                self.first.plugins();
                if let Some(engine) = self.engine.get() {
                    engine.speak(self.lang.get());
                }
                cx.update(|cx| self.settings.reload(cx));
                self.list_in_tray();
                if let Some(engine) = self.engine.get() {
                    let failed = self.handed.borrow_mut().retry(engine.kernel());
                    self.show_handed_failures(failed, cx);
                    self.arm_handed_timer(cx);
                }
            }
            Event::Market => {
                self.first.market();
                cx.update(|cx| self.settings.reload(cx));
            }
            Event::Settings(plugin) => cx.update(|cx| self.settings.show(Target::Plugin(plugin), cx)),
            Event::Overview => cx.update(|cx| self.settings.show(Target::Overview, cx)),
            Event::CardKey(key) => {
                let known = self.island.update(cx, |island, window, cx| island.press_card_key(&key, window, cx));
                log::info!("{key} was pressed for the card: {known:?}");
            }
            Event::IslandKey(command) => self.island_key(&command, cx),
            Event::Popup { plugin, id } => cx.update(|cx| self.plugins.press_popup(&plugin, &id, cx)),
            Event::Leave { plugin, answer } => {
                let left = cx.update(|cx| self.plugins.leave(&plugin, cx));
                cx.spawn(async move |_| _ = answer.send(left.await)).detach();
            }
            Event::Trouble => cx.update(|cx| self.settings.show(Target::Page(TROUBLE), cx)),
            Event::WindowGone | Event::Reopen(_) => {}
            Event::Work(work) => work(),
        }
    }

    fn redress(&self, cx: &mut App) {
        let before = Theme::of(cx).look;
        let look = self.tastes.look();
        let seen = see_through(&look, comfort().less_see_through);
        dress(look, self.lang.get(), cx);
        drop(self.island.update(cx, |island, window, cx| island.set_see_through(seen, window, cx)));
        if Theme::of(cx).look != before {
            self.plugins.look_changed(cx);
        }
    }

    fn offer(&self, told: Told, cx: &mut AsyncApp) {
        if self.off.get() && matches!(told, Told::Read(_) | Told::Unread { .. }) {
            self.step(IslandStep::Show { focused: true }, cx);
        }
        let notice = match told {
            Told::Read(offer) => {
                let now = self.engine.get().and_then(|engine| engine.version_of(&offer.id));
                self.offers.borrow_mut().ask(offer, now.as_deref(), self.lang.get())
            }
            Told::Unread { file, why } => {
                log::warn!("{file} cannot be installed: {}", why.detail);
                offer::unread(&file, &why, self.lang.get())
            }
            Told::Pressed { key, action } => {
                let wanted = self.offers.borrow_mut().answered(&key, &action);
                if let (Some(offer), Some(engine)) = (wanted, self.engine.get()) {
                    engine.put_in(offer, self.events.clone());
                }
                return;
            }
            Told::Installed { title, well, off } => {
                if well {
                    self.first.plugins();
                }
                offer::installed(&title, well, off, self.lang.get())
            }
        };
        drop(self.island.update(cx, |island, window, cx| log::info!("asked about a package: {:?}", island.notify_user(notice, window, cx))));
    }

    fn ring(&self, ring: Ring, cx: &mut AsyncApp) {
        drop(self.island.update(cx, |island, window, cx| match ring {
            Ring::Rang { owner, id, notice, ticket } => self.queued.offer(ring::key(&owner, &id), ticket, || {
                let shown = ring::banner(&owner, &id, &notice, self.lang.get());
                self.slips.sounds_by_itself(FUYU, &shown.banner.id, notice.sound.is_some());
                let answer = island.notify_user(shown, window, cx);
                log::info!("a timer of {owner} rang: {answer:?}");
                answer
            }),
            Ring::Over { owner, id } => {
                let key = ring::key(&owner, &id);
                self.queued.forget(&key);
                self.slips.sounds_by_itself(FUYU, &key, false);
                island.withdraw(FUYU, &key, window, cx);
            }
        }));
    }

    fn slip(&self, slip: Slip, cx: &mut AsyncApp) {
        let Some(slip) = self.slips.sorted(slip, Instant::now(), |plugin, id| self.is_unseen(plugin, id, cx)) else { return };
        match slip {
            Slip::Unread { plugin, id } => {
                drop(self.island.update(cx, |island, window, cx| island.bring_up(&plugin, &id, window, cx)));
                self.step(IslandStep::Show { focused: false }, cx);
                self.open_for(plugin, &id, cx);
            }
            Slip::Pressed { plugin, id, action } => drop(self.island.update(cx, |island, window, cx| island.toast_pressed(&plugin, &id, action.as_deref(), window, cx))),
            Slip::Shown { plugin, id } => drop(self.island.update(cx, |island, _, _| island.toast_shown(&plugin, &id))),
            Slip::Refused { plugin, id } => {
                self.slips.refused(&plugin, &id);
                drop(self.island.update(cx, |island, _, _| island.toast_refused(&plugin, &id)));
            }
            Slip::NeverShown { plugin, id } => drop(self.island.update(cx, |island, window, cx| island.toast_never_shown(&plugin, &id, window, cx))),
            Slip::More => {
                drop(self.island.update(cx, |island, _, _| island.more_pressed()));
                self.step(IslandStep::Show { focused: true }, cx);
            }
            Slip::MoreRefused => self.slips.more_refused(),
            Slip::Opened { plugin, id } => self.open_for(plugin, &id, cx),
        }
    }

    fn is_unseen(&self, plugin: &str, id: &str, cx: &mut AsyncApp) -> bool {
        self.island.update(cx, |island, _, _| island.desk().toast_unseen(plugin, id)).unwrap_or(false)
    }

    fn open_for(&self, plugin: String, id: &str, cx: &mut AsyncApp) {
        let owner = toasts::owner(&plugin, id).unwrap_or(plugin);
        if self.island.update(cx, |island, _, cx| island.open_beside(&owner, cx)).unwrap_or(false) {
            return;
        }
        self.step(IslandStep::Show { focused: false }, cx);
        drop(self.island.update(cx, |island, window, cx| island.open_page_of(&owner, window, cx)));
    }
}

fn start_engine(engine: &Running, setup: Setup, settings: Arc<SettingsDesk>) -> mpsc::Receiver<()> {
    let (ready, started) = mpsc::channel();
    let running = Arc::clone(engine);
    let (changed, events) = (Arc::clone(&setup.changed), setup.events.clone());
    let failure = events.clone();
    let work = move || match Engine::start(setup) {
        Ok(engine) => {
            settings.ready(engine.kernel());
            if let Some(secrets) = engine.secrets() {
                settings.passwords_ready(Arc::new(Password { secrets, events }));
            }
            if let Some(stall) = engine.stall() {
                settings.market_ready(Arc::new(stall));
            }
            settings.phones_ready(Arc::new(Allowed(engine.phones())));
            settings.permissions_ready(Arc::new(Grants(engine.permissions())));
            drop(running.set(engine));
            changed();
            let _ = ready.send(());
        }
        Err(error) => {
            log::error!("plugins cannot run: {error}");
            drop(events.unbounded_send(Event::PluginsFailed));
        }
    };
    if let Err(error) = std::thread::Builder::new().name("engine-start".into()).spawn(work) {
        log::error!("plugins cannot run: {error}");
        drop(failure.unbounded_send(Event::PluginsFailed));
    }
    started
}

async fn run_desk(boot: Boot, engine: Running, goodbye: Arc<Goodbye>, restart: Arc<Again>, slips: Arc<Slips>, cx: &mut AsyncApp) {
    let Boot { begun, mood, backed_up, lang, asks, places, sandbox, events, mut inbox, .. } = boot;
    let (bridge, teller) = Bridge::new(lang == Lang::Zh);
    let data = places.data.clone();
    bridge.keeps_board(places.engine().join("board.json"), old::board);
    let asked_for = events.clone();
    bridge.on_settings(move |plugin| drop(asked_for.unbounded_send(Event::Settings(plugin.to_owned()))));
    let wanted_by = events.clone();
    bridge.on_wanted(move || drop(wanted_by.unbounded_send(Event::Wanted)));
    let tray_deeds = events.clone();
    bridge.on_tray_deed(move |deed, _| drop(tray_deeds.unbounded_send(Event::TrayDeed(deed))));
    let tray_menus = events.clone();
    bridge.on_tray_menu(move |_| drop(tray_menus.unbounded_send(Event::TrayMenu)));
    let chime = Arc::new(Chime::new(places.sounds()));
    let (opening, preferences) = (places.clone(), events.clone());
    let (tastes, returning, off) = cx.background_executor().spawn(async move {
        let returning = opening.settings().is_file() || opening.engine().join("board.json").is_file()
            || opening.data.join(crate::bundled::RECORD).is_file() || old::home().is_some()
            || opening.fresh_plugins().is_some();
        let tastes = Tastes::open(opening.settings(), preferences.clone());
        old::bring_island(tastes.kept(), lang, move |text| drop(preferences.unbounded_send(Event::Migration(text))));
        old_desktop::bring(tastes.kept());
        let off = tastes.kept().get::<bool>(tray::OFF).ok().flatten().unwrap_or(false);
        (tastes, returning, off)
    }).await;
    cx.update(|cx| dress(tastes.look(), lang, cx));
    let settings = cx.update(|cx| Settings::new(tastes.kept(), cx));
    settings.desk().helper_ready(Arc::new(Help { mood, log: places.log(), engine: Arc::clone(&engine), events: events.clone() }));
    let changes = events.clone();
    let card_keys = Arc::new(CardKeys::new(events.clone()));
    beside::windows(&bridge, &tastes);
    beside::wings(&bridge, &tastes, events.clone(), cx);
    let last_page = tastes.last_page();
    let begins_at = last_page.read();
    let (pins, pinned) = pins::wire();
    cx.update(|cx| pins::run(pinned, cx));
    let setup = Setup {
        places, lang, safe: mood.level(), asks: asks.clone(),
        sandbox: Arc::clone(&sandbox), teller,
        bells: Arc::new(Bells { events: events.clone(), chime: Arc::clone(&chime) }),
        chime, card_keys: Arc::clone(&card_keys), stage: pick::stage(events.clone()),
        pins: pins.clone(), kept: tastes.kept(),
        changed: Arc::new(move || drop(changes.unbounded_send(Event::Plugins))),
        not_free: {
            let desk = settings.desk();
            Arc::new(move |all| desk.keys_not_free(all))
        },
        events: events.clone(),
        main: {
            let works = events.clone();
            Arc::new(move |work| drop(works.unbounded_send(Event::Work(work))))
        },
    };
    let (moments, last) = (events.clone(), Arc::clone(&goodbye));
    let told = Rc::new(move |moment| {
        last.hear(moment);
        drop(moments.unbounded_send(Event::Moment(moment)));
    });
    let queued = ring::Queued::default();
    let open = async {
        let signals = Signals::listen(told.clone()).map_err(|error| format!("system messages: {error}"))?;
        let host = Rc::new(Desktop { notices: settings.desk(), plugins: bridge.clone(), engine: Arc::clone(&engine), events: events.clone(), card_keys, last_page, position: tastes.position(), slips: Arc::clone(&slips), queued: queued.clone() });
        let asked = OpenIsland { host, settings: tastes.island(), desk: Default::default(), signals, told };
        let island = app_shell_ui::open(asked, cx).await.map_err(|error| format!("the island window: {error:#}"))?;
        let ready = island.update(cx, |island, window, cx| {
            if off { island.show(false, window, cx); }
            island.configure_notices(settings.desk().notices().0, settings.desk().notice_demotions(), window, cx);
            island.has_panel()
        }).unwrap_or(false);
        if !ready {
            drop(island.update(cx, |_, window, _| window.remove_window()));
            return Err("the system could not attach the island".to_owned());
        }
        Ok(island)
    };
    let island = match open.await {
        Ok(island) => island,
        Err(why) => {
            drop(bridge);
            drop(start_engine(&engine, setup, settings.desk()));
            let rescue = rescue::Rescue { settings, lang, events, inbox, engine, goodbye, restart };
            return rescue.run(why, cx).await;
        }
    };
    let first = first::First::start(tastes.kept(), Arc::clone(&engine), returning, mood.level().is_some(), lang, events.clone(), cx);
    let seen = see_through(&tastes.look(), comfort().less_see_through);
    drop(island.update(cx, |island, window, cx| island.set_see_through(seen, window, cx)));
    #[cfg(target_os = "macos")]
    let initial_mac = tastes.mac();
    #[cfg(target_os = "macos")]
    mac::apply(island, initial_mac, cx);
    let (gone, shaded) = (events.clone(), events.clone());
    cx.update(|cx| {
        cx.on_window_closed(move |_, id| {
            if id == island.window_id() {
                drop(gone.unbounded_send(Event::WindowGone));
            }
        }).detach();
        #[cfg(target_os = "macos")]
        crate::menu::install(crate::menu::Reach { settings: settings.clone(), island, events: events.clone() }, lang, cx);
        let (cards, later) = (tastes.desktop_cards(), cx.background_executor().clone());
        let save = move |saved| {
            cards.note(saved);
            let cards = cards.clone();
            later.spawn(async move { cards.save() }).detach();
        };
        bridge.keeps_desktop(app_shell_ui::desktop::Eyes::default(), save, cx);
        bridge.set_desktop(tastes.desktop(), cx);
        let guide = events.clone();
        drop(island.update(cx, |island, window, cx| {
            bridge.begin_home(move |action| drop(guide.unbounded_send(Event::Guide(action))), island, window, cx);
            window.observe_window_appearance(move |_, _| drop(shaded.unbounded_send(Event::Look))).detach();
            island.remember_last_page(begins_at.map(Into::into));
        }));
        bridge.feed(island, cx);
    });
    let login = autostart::offered(places::BESIDE_THE_INSTALLED);
    if let Some(item) = &login {
        settings.desk().login_ready(Arc::clone(item));
    }
    tray::ask_login(login.as_ref(), &events, cx);
    let started = start_engine(&engine, setup, settings.desk());
    let now = app_system_base::clock::wall_ms() as f64;
    let backed_up = backed_up.into_iter().map(|said| about_backup(said, lang, now));
    for notice in greeting(mood, lang, now).into_iter().chain(backed_up) {
        drop(island.update(cx, |island, window, cx| island.notify_user(notice, window, cx)));
    }
    let initial_island = tastes.island();
    let initial_tray = tastes.tray();
    let icon_on = icon_shown(initial_tray.visible, !off);
    let tray_card = cx.update(|cx| {
        bridge.set_tray_layout(initial_island.layout, cx);
        let host = bridge.clone();
        let card = cx.new(|cx| {
            let mut card = TrayCard::new(host, cx);
            card.set_settings(initial_tray, cx);
            card.update_state(|state| {
                state.version = env!("CARGO_PKG_VERSION").into();
                state.island = IslandNow::at_start(off);
                state.quiet = Some(initial_island.scenes.quiet_in_fullscreen);
            }, cx);
            if icon_on { card.warm(cx); }
            card
        });
        bridge.set_tray(card.clone(), cx);
        card
    });
    let picks = events.clone();
    let mark = cx.background_executor().spawn(async { crate::tray::kept_mark() }).await;
    let tray = cx.update(|_| Menu::show(lang, mark, icon_on, Arc::new(move |told| drop(picks.unbounded_send(Event::Tray(told))))));
    let tray = tray.inspect_err(|error| log::error!("there is no tray icon: {error}")).ok();
    log::info!("the island is up after {} ms", begun.elapsed().as_millis());
    let updates = update::start(&data, Arc::clone(&engine), started, events.clone(), sandbox);
    if let Some(updates) = &updates {
        settings.desk().updates_ready(Arc::new(updates.clone()));
    }
    let covers = Arc::clone(&slips);
    let wings = Rc::clone(&bridge);
    let handed = Hander::new(events.clone(), begun);
    let front = Front {
        begun, island, goodbye, restart, engine, tastes,
        lang: Cell::new(lang), leaving: Cell::new(false),
        #[cfg(target_os = "macos")]
        mac: Cell::new(initial_mac),
        #[cfg(target_os = "macos")]
        spaces: app_shell_native::space::Spaces::now(),
        settings, plugins: bridge, offers: RefCell::default(),
        handed: RefCell::new(handed), handed_armed: Cell::new(None),
        picking: Picking::default(), pins, events,
        tray: RefCell::new(tray), tray_card, login,
        shown: Cell::new(IslandNow::at_start(off)),
        off: Rc::new(Cell::new(off)), saving_off: Cell::new(false),
        first, said_who: Cell::new(false), slips, queued, updates,
    };
    front.tray_actions(cx);
    front.list_in_tray();
    if off && front.tray.borrow().is_none() {
        front.island_off(false, cx);
    }
    front.wanted(asks, cx);
    let folded = front.events.clone();
    let background = Rc::clone(&front.off);
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(LOOK_AROUND).await;
            if look_above(island, begun, cx).is_err() {
                return;
            }
            beside::look(&wings, island, begun, cx);
            let (is_quiet, closed) = island.update(cx, |island, _, _| (island.desk().is_quiet(), !island.is_open() && !island.is_hidden())).unwrap_or((true, false));
            if closed && background.get() {
                drop(folded.unbounded_send(Event::Folded));
            }
            covers.look(is_quiet, Instant::now());
        }
    }).detach();
    while let Some(event) = inbox.next().await {
        front.hear(event, cx);
    }
}

pub fn run(mut boot: Boot) {
    let application = gpui_platform::application().with_assets(Assets).with_quit_mode(QuitMode::Explicit);
    #[cfg(target_os = "macos")]
    let application = application.with_windowing(WindowingRequest::Headless);
    #[cfg(target_os = "macos")]
    mac::hear_the_system(&application, &boot.events);
    application.run(move |cx: &mut App| {
        app_kit::install(Theme::new(&Spec { lang: boot.lang.kit(), ..Spec::default() }), cx);
        #[cfg(target_os = "macos")]
        app_kit::hold_while_pasting(app_system_input::clipboard::take_turn, cx);
        let sandbox = Arc::clone(&boot.sandbox);
        guard(&sandbox);
        let engine = Running::default();
        let restart = Arc::new(Again::default());
        let slips = Arc::new(Slips::open(Arc::clone(&engine), boot.lang, boot.places.picture(), boot.events.clone()));
        let goodbye = goodbye(boot.shut.take(), &engine, &sandbox, &restart, &slips);
        say_goodbye(cx, &goodbye, &restart);
        cx.spawn(async move |cx| run_desk(boot, engine, goodbye, restart, slips, cx).await).detach();
    });
}
