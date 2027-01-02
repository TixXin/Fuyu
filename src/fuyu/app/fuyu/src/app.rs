use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{Arc, OnceLock, mpsc},
    time::{Duration, Instant},
};

use app_kit::{Assets, Spec, Theme, toast::Toast};
use app_sandbox::Sandbox;
use app_shell_core::{
    arbiter::desk::Desk,
    tray::{Deed, IslandNow, IslandStep, MenuPick, icon_shown, reopened},
};
use app_shell_native::{Moment, TrayTold, comfort};
use app_shell_settings::{Desk as SettingsDesk, GENERAL, Reopen, Source, TRAY, TROUBLE, Target, WINGS};
use app_shell_ui::{IslandRoute, IslandWindows, board::welcome::{Action, Welcome}, tray::TrayCard};
use futures::{StreamExt, channel::{mpsc::{UnboundedReceiver, UnboundedSender}, oneshot}};
#[cfg(target_os = "macos")]
use gpui::WindowingRequest;
use gpui::{App, AppContext, AsyncApp, Entity, QuitMode, Task};

use crate::{
    again::Again, autostart, backup::Said, beside, card_keys::CardKeys, chime::Chime,
    dress::{calm, carry_out, dress, see_through, side_themes},
    engine::{Engine, Setup},
    goodbye::{Ending, Goodbye, Step, ending},
    greeting::{about_backup, greeting},
    handed::{self, Hander},
    helper::Help,
    offer::{self, Offers, Told},
    old, old_desktop, permissions::Grants, phones::Allowed, pick::{self, Picking}, pins,
    places::{self, Places},
    plugin_secrets::Keychain,
    plugins::Bridge,
    proxy::Password,
    revival::Mood,
    ring::{self, Bells, Desktop, Ring},
    settings::Settings,
    start::Asks,
    tastes::Tastes,
    toasts::{Slip, Slips},
    tray::Menu,
    update::{self, Said as Updated, Updates},
    words::{Lang, Word},
};

mod files;
mod first;
mod island;
mod leaving;
#[cfg(debug_assertions)]
mod live;
#[cfg(target_os = "macos")]
mod mac;
mod moments;
mod rescue;
mod slips;
mod tray;
#[path = "plugins/widget_target/host.rs"]
mod widget_settings;
use leaving::{goodbye, say_goodbye};

const SAYS_WHO: Duration = Duration::from_secs(8);
const SETTLED: Duration = Duration::from_millis(400);

pub enum Event {
    #[cfg(debug_assertions)]
    Live(Box<live::Change>),
    Moment(Moment),
    Tray(TrayTold),
    Update(Updated),
    UpdatePicked(String),
    OpenUpdateDialog,
    UpdateProbe(mpsc::Sender<()>),
    TrayDeed(Deed),
    WingPressed { plugin: String, command: String, input: Option<serde_json::Value> },
    TrayMenu,
    TraySettings,
    Desktop,
    Autostart(tray::LoginEvent),
    Handed(Asks),
    OldCalled(Asks),
    Migration(String),
    Ring(Ring),
    WindowGone,
    IslandLost,
    Wings,
    ChooseWings,
    Tastes,
    IslandRead(Box<tray::IslandRead>),
    Notices,
    Look,
    PlainPlugins,
    PagePlugins,
    PageProgram,
    Language,
    #[cfg(target_os = "macos")]
    Mac,
    Proxy,
    Offer(Told),
    HandedFailed(Vec<handed::Failed>),
    HandedTick,
    FileChoice(u64, Option<usize>),
    MayNotify(String, oneshot::Sender<bool>),
    Slip(Slip),
    Wanted,
    Pick(app_system_all::Order),
    FileDialog(crate::dialog::files::Request),
    Plugins,
    PluginsFailed,
    Guide(Action),
    Welcome(Welcome),
    IslandOff(Result<bool, String>),
    Folded,
    IslandPreference,
    Market,
    Settings(String),
    WidgetSettings(Box<widget_settings::Delivery>),
    Overview,
    FreshSettings,
    PageOrder,
    ArrangeGlance,
    Trouble,
    Reopen(Reopen),
    CardKey(app_shell_ui::CardKeyTarget, Instant),
    IslandKey(String),
    Popup { plugin: String, id: String },
    GesturePopup { plugin: String, target: app_kernel::OpenTarget },
    Leave { plugin: String, by_user: bool, answer: oneshot::Sender<bool> },
    Drag { files: Vec<std::path::PathBuf>, answer: oneshot::Sender<fuyu_system_input::drag::DragOutcome> },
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
    island: IslandRoute,
    windows: IslandWindows,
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
    settings: widget_settings::Host,
    plugins: Rc<Bridge>,
    wing_saves: beside::WingSaves,
    offers: RefCell<Offers>,
    handed: RefCell<Hander>,
    pending_notices: RefCell<files::StagedNotices>,
    handed_armed: Cell<Option<Instant>>,
    picking: Picking,
    dialogs: crate::dialog::files::Dialogs,
    pins: pins::Pins,
    events: UnboundedSender<Event>,
    tray: RefCell<Option<Menu>>,
    tray_card: Entity<TrayCard>,
    quiet: tray::Quiet,
    login: Rc<tray::Login>,
    shown: Cell<IslandNow>,
    off: Cell<bool>,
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
        drop(self.island().update(cx, |island, window, cx| island.say(toast, window, cx)));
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
        cx.update(|cx| dress(self.tastes.look(), &self.tastes.island(), lang, cx));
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
        self.sync_update_lang(lang, cx);
    }

    fn leave(&self, cx: &mut AsyncApp) {
        if self.leaving.replace(true) {
            return;
        }
        self.login.stop();
        self.plugins.stop_recording();
        drop(self.tray.take());
        self.offers.borrow_mut().stop();
        self.drop_pending_notices();
        self.queued.hush_all(&self.slips);
        self.dialogs.disconnect();
        self.slips.stop();
        drop(self.island().update(cx, |island, window, cx| island.close_up(window, cx)));
        let flush = cx.update(|cx| leaving::join(self.settings.flush_for_quit(cx), self.plugins.flush_for_quit(cx), cx));
        leaving::leave(flush, Arc::clone(&self.goodbye), Arc::clone(&self.restart), cx);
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
            #[cfg(debug_assertions)]
            Event::Live(change) => cx.update(|cx| change.apply(&self.settings, cx)),
            Event::Moment(moment) => self.moment(moment, cx),
            Event::Migration(text) => {
                let toast = Toast::new("migration", text).icon("info").stay(SAYS_WHO);
                drop(self.island().update(cx, |island, window, cx| island.say(toast, window, cx)));
            }
            Event::Tray(TrayTold::Clicked(icon)) => self.tray_clicked(icon, cx),
            #[cfg(target_os = "macos")]
            Event::Tray(TrayTold::StatusItem { id, primary, rect }) => {
                let Some(engine) = self.engine.get() else { return };
                let popup = self.tray.borrow().as_ref().and_then(|menu| menu.press_item(&id, primary, engine));
                if let Some((owner, window)) = popup {
                    cx.update(|cx| self.plugins.press_menu_popup(&owner, &window, rect, cx));
                }
            }
            Event::Tray(TrayTold::Picked(id)) if id == crate::tray::UPDATE => self.pick_update(None),
            Event::Tray(TrayTold::Picked(id)) => match (id.strip_prefix(crate::tray::UPDATE_VERSION), MenuPick::read(&id)) {
                (Some(version), _) => self.pick_update(Some(version.to_owned())),
                (_, Some(pick)) => self.tray_deed(pick.deed(self.shown.get()), cx),
                _ if cx.update(|cx| self.plugins.desktop_picked(&id, cx)) => {}
                _ if self.island().update(cx, |island, _, cx| island.menu_picked(&id, cx)).unwrap_or(false) => {}
                _ => log::warn!("no menu has a row called {id}"),
            },
            Event::TrayDeed(deed) => self.tray_deed(deed, cx),
            Event::WingPressed { plugin, command, input } => {
                if let Some(engine) = self.engine.get() {
                    engine.press_with(&plugin, &command, input);
                }
            }
            Event::Update(said) => self.updated(said, cx),
            Event::UpdatePicked(version) => self.pick_update(Some(version)),
            Event::OpenUpdateDialog => cx.update(|cx| self.settings.show_update_dialog(cx)),
            Event::UpdateProbe(reply) => {
                if !self.leaving.get() && self.engine.get().is_some() && self.island().update(cx, |_, _, _| ()).is_ok() {
                    let _ = reply.send(());
                }
            }
            Event::TrayMenu => self.tray_menu(cx),
            Event::TraySettings => self.apply_tray_settings(cx),
            Event::Desktop => cx.update(|cx| {
                self.plugins.set_desktop(self.tastes.desktop(), cx);
                self.settings.reload(cx);
            }),
            Event::Autostart(event) => self.login_told(event, cx),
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
                        cx.update(|cx| {
                            let target = if self.off.get() {
                                Target::Field { page: GENERAL, plugin: None, key: "show-island".to_owned() }
                            } else {
                                Target::Page(TRAY)
                            };
                            self.settings.show(target, cx);
                        });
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
            Event::Notices if self.quiet.pending() => self.read_island(true, cx),
            Event::Notices => {
                let desk = self.settings.desk();
                drop(self.island().update(cx, |island, window, cx| {
                    self.offers.borrow_mut().refresh_notices(island, |island| island.configure_notices(desk.notices().0, desk.notice_demotions(), window, cx));
                    ring::refresh_notices(&self.queued, &self.slips, island, window, cx);
                }));
                cx.update(|cx| self.settings.reload(cx));
            }
            Event::Tastes => self.read_island(false, cx),
            Event::IslandRead(read) => {
                let Some((settings, quiet, notices, demotions)) = self.quiet.accept(*read) else { return };
                let layout = settings.layout.clone();
                cx.update(|cx| calm(&settings, cx));
                drop(self.island().update(cx, |island, window, cx| {
                    island.set_settings(settings, cx);
                    self.offers.borrow_mut().refresh_notices(island, |island| island.configure_notices(notices, demotions, window, cx));
                    ring::refresh_notices(&self.queued, &self.slips, island, window, cx);
                }));
                cx.update(|cx| {
                    self.plugins.set_tray_layout(layout, cx);
                    self.tray_card.update(cx, |card, cx| card.update_state(|state| state.quiet = Some(quiet), cx));
                });
                beside::follow(&self.plugins, self.island(), cx);
                self.quiet_finished(quiet, cx);
            }
            Event::Wings => {
                let settings = self.tastes.wings();
                let changed = cx.update(|cx| {
                    let changed = self.wing_saves.heard(settings, &self.plugins, cx);
                    if changed {
                        self.settings.reload(cx);
                    }
                    changed
                });
                if changed {
                    beside::follow(&self.plugins, self.island(), cx);
                }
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
            Event::FileChoice(index, at) => {
                self.handed.borrow_mut().choose(index, at);
                self.show_handed_failures(Vec::new(), cx);
            }
            Event::HandedTick => {
                self.handed_armed.set(None);
                let kernel = self.engine.get().map(Engine::kernel);
                let failed = self.handed.borrow_mut().expire(kernel);
                self.show_handed_failures(failed, cx);
                self.arm_handed_timer(cx);
            }
            Event::MayNotify(plugin, answer) => {
                let allowed = self.island().update(cx, |island, _, _| {
                    !island.desk().is_quiet() && island.desk().switches(&plugin).interrupts
                }).unwrap_or(false);
                let _ = answer.send(allowed);
            }
            Event::Slip(slip) => self.slip(slip, cx),
            Event::Wanted => self.step(IslandStep::Show { focused: false }, cx),
            Event::Pick(order) => self.picking.hear(order, cx),
            Event::FileDialog(request) => if !self.leaving.get() { self.dialogs.show(request, self.island.relay().window_id(), cx); },
            Event::PluginsFailed => cx.update(|cx| self.plugins.welcome(Welcome::Failed, cx)),
            Event::Welcome(card) => {
                let shown = self.shown.get() == IslandNow::Shown && !self.off.get() && self.windows.attached();
                cx.update(|cx| self.plugins.receive_welcome(card, shown.then(|| self.island()), cx));
            }
            Event::Guide(action) => self.guide(action, cx),
            Event::IslandOff(result) => {
                self.saving_off.set(false);
                match result {
                    Ok(off) if off != self.off.get() => self.island_off(off, cx),
                    Ok(_) => {}
                    Err(error) => {
                        log::error!("island visibility: {error}");
                        self.tray_actions(cx);
                        cx.update(|cx| self.settings.show(Target::Page(TROUBLE), cx));
                    }
                }
            }
            Event::Folded => self.after_fold(cx),
            Event::IslandPreference => self.read_off(cx),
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
                cx.update(|cx| self.settings.market_moved(cx));
            }
            Event::Settings(plugin) => cx.update(|cx| self.settings.show(Target::Plugin(plugin), cx)),
            Event::WidgetSettings(request) => cx.update(|cx| self.settings.widget(&self.plugins, request, cx)),
            Event::Overview => cx.update(|cx| self.settings.show(Target::Overview, cx)),
            Event::FreshSettings => cx.update(|cx| self.settings.show_fresh(self.island().entity(cx).ok(), cx)),
            Event::ArrangeGlance => self.plugins.arrange_glance(),
            Event::PageOrder => cx.update(|cx| self.settings.show(Target::page_order(), cx)),
            Event::CardKey(target, pressed_at) => {
                drop(self.island().update(cx, |island, window, cx| island.press_card_hit(&target, pressed_at, window, cx)));
            }
            Event::IslandKey(command) => self.island_key(&command, cx),
            Event::Popup { plugin, id } => cx.update(|cx| self.plugins.press_popup(&plugin, &id, cx)),
            Event::GesturePopup { plugin, target } => cx.update(|cx| self.plugins.gesture_popup(&plugin, target, cx)),
            Event::Drag { files, answer } => cx.update(|cx| carry_out(files, answer, cx)),
            Event::Leave { plugin, by_user, answer } => {
                let island = |cx: &mut App| {
                    self.island().update(cx, |island, window, cx| island.hand_back(window, cx)).unwrap_or_else(|_| Task::ready(Ok(())))
                };
                let left = cx.update(|cx| self.plugins.leave(&plugin, by_user, island, cx));
                cx.spawn(async move |_| _ = answer.send(left.await)).detach();
            }
            Event::Trouble => cx.update(|cx| self.settings.show(Target::Page(TROUBLE), cx)),
            Event::IslandLost => {
                log::warn!(target: "app_island_visibility", "window lost");
                self.drop_pending_notices();
                self.windows.lost(cx);
                self.offers.borrow_mut().lost(self.island(), cx);
                self.turn_to(if self.off.get() { IslandNow::Off } else { IslandNow::Hidden }, cx);
            }
            Event::PlainPlugins => cx.update(|cx| self.plugins.set_plain(self.tastes.plain_plugins(), cx)),
            Event::PagePlugins => cx.update(|cx| { self.plugins.set_paged(self.tastes.page_plugins(), cx); self.settings.reload(cx); }),
            Event::PageProgram => cx.update(|cx| self.settings.refresh_page_files(cx)),
            Event::WindowGone | Event::Reopen(_) => {}
            Event::Work(work) => work(),
        }
    }

    fn redress(&self, cx: &mut App) {
        let before = Theme::of(cx).look;
        let look = self.tastes.look();
        let seen = see_through(&look, comfort().less_see_through);
        let (closed, peek) = side_themes(&look, self.lang.get(), cx);
        dress(look, &self.tastes.island(), self.lang.get(), cx);
        drop(self.island().update(cx, |island, window, cx| {
            island.set_side_themes(closed, peek, cx);
            island.set_see_through(seen, window, cx);
        }));
        if Theme::of(cx).look != before {
            self.plugins.look_changed(cx);
        }
    }

    fn offer(&self, told: Told, cx: &mut AsyncApp) {
        if self.leaving.get() {
            return;
        }
        match told {
            Told::Files { files, lang, engine } => self.offers.borrow_mut().read_files(files, lang, engine, self.events.clone(), cx),
            Told::Read(offer) => self.present_offer(offer, cx),
            Told::Unread { file, why } => {
                log::warn!("{file} cannot be installed: {}", why.detail);
                self.show_host_notice(offer::unread(&file, &why, self.lang.get()), cx);
            }
            Told::Pressed { key, action } => {
                let wanted = self.offers.borrow_mut().answered(&key, &action);
                if let (Some(offer), Some(engine)) = (wanted, self.engine.get()) {
                    engine.put_in(offer, self.events.clone());
                }
            }
            Told::NotDeveloping => self.show_host_notice(offer::not_developing(self.lang.get()), cx),
            Told::Clashes { title } => self.show_host_notice(offer::clashes(&title, self.lang.get()), cx),
            Told::Installed { title, well, off } => {
                if well {
                    self.first.plugins();
                }
                self.show_host_notice(offer::installed(&title, well, off, self.lang.get()), cx);
            }
        }
    }

    fn ring(&self, ring: Ring, cx: &mut AsyncApp) {
        drop(self.island().update(cx, |island, window, cx| {
            ring::deliver(&self.queued, &self.slips, ring, self.lang.get(), island, window, cx);
        }));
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
                settings.secrets_ready(Arc::new(Keychain(secrets.clone())));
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

async fn run_desk(boot: Boot, engine: Running, (goodbye, restart): (Arc<Goodbye>, Arc<Again>), slips: Arc<Slips>, recording: crate::plugins::recovery::Recording, settings_slot: Rc<std::cell::OnceCell<Settings>>, cx: &mut AsyncApp) {
    let Boot { begun, mood, backed_up, lang, asks, places, sandbox, events, mut inbox, .. } = boot;
    let (bridge, teller) = Bridge::new(lang == Lang::Zh);
    bridge.protect(recording).await;
    let data = places.data.clone();
    bridge.keeps_board(places.engine().join("board.json"), old::board);
    let wanted_by = events.clone();
    bridge.on_wanted(move || drop(wanted_by.unbounded_send(Event::Wanted)));
    let quiet = tray::Quiet::listen(&bridge, events.clone());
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
        let off = std::env::var_os("FUYU_START_WITHOUT_ISLAND").as_deref() == Some(std::ffi::OsStr::new("1"))
            || tastes.kept().get::<bool>(tray::OFF).ok().flatten().unwrap_or(false);
        (tastes, returning, off)
    }).await;
    cx.update(|cx| dress(tastes.look(), &tastes.island(), lang, cx));
    let settings = cx.update(|cx| Settings::new(tastes.kept(), cx));
    let _ = settings_slot.set(settings.clone());
    settings.use_plugins(&bridge);
    settings.desk().helper_ready(Arc::new(Help { mood, log: places.log(), engine: Arc::clone(&engine), events: events.clone() }));
    let changes = events.clone();
    let card_keys = Arc::new(CardKeys::new(events.clone()));
    let pages = beside::windows(&bridge, &tastes, &settings.desk());
    beside::picks(&bridge, &tastes, cx);
    let reload_wings = settings.clone();
    let wing_saves = beside::wings(&bridge, &tastes, events.clone(), move |cx| reload_wings.reload(cx), cx);
    let last_page = tastes.last_page();
    let begins_at = last_page.read();
    let (pins, pinned) = pins::wire();
    cx.update(|cx| pins::run(pinned, cx));
    let queued = ring::Queued::with_chime(Arc::clone(&chime));
    let setup = Setup {
        places, lang, safe: mood.level(), asks: asks.clone(),
        sandbox: Arc::clone(&sandbox), teller, slips: Some(Arc::clone(&slips)),
        bells: Arc::new(Bells { events: events.clone(), chime: Arc::clone(&chime) }),
        chime, card_keys: Arc::clone(&card_keys), stage: pick::stage(events.clone()),
        pins: pins.clone(), kept: tastes.kept(), notes: settings.desk().developer_notes(), pages,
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
    let notices = settings.desk().notices().0;
    let demotions = settings.desk().notice_demotions();
    let open = async {
        let host = Rc::new(Desktop {
            notices: settings.desk(), plugins: bridge.clone(), engine: Arc::clone(&engine),
            events: events.clone(), card_keys, last_page, position: tastes.position(),
            sizes: island::sizes(tastes.kept(), events.clone(), cx), slips: Arc::clone(&slips), queued: queued.clone(),
        });
        let desk = Desk::new(notices.wishes.clone(), demotions.clone());
        IslandWindows::start(host, tastes.island(), desk, told, cx).await
            .map_err(|error| format!("the UI dispatcher: {error:#}"))
    };
    let windows = match open.await {
        Ok(windows) => windows,
        Err(why) => {
            cx.update(|cx| bridge.feed_settings(cx));
            drop(start_engine(&engine, setup, settings.desk()));
            let rescue = rescue::Rescue { settings, lang, events, inbox, engine, goodbye, restart };
            return rescue.run(why, cx).await;
        }
    };
    settings.use_island(mood.level().is_none().then(|| windows.route.clone()));
    let settings = widget_settings::Host::new(settings, &bridge, events.clone());
    let island = windows.route.relay();
    let route = windows.route.clone();
    let first = first::First::start(tastes.kept(), Arc::clone(&engine), returning, mood.level().is_some(), lang, events.clone(), cx);
    let seen = see_through(&tastes.look(), comfort().less_see_through);
    let (closed, peek) = cx.update(|cx| side_themes(&tastes.look(), lang, cx));
    drop(island.update(cx, |island, window, cx| {
        island.set_side_themes(closed, peek, cx);
        island.configure_notices(notices, demotions, window, cx);
        island.set_see_through(seen, window, cx);
    }));
    #[cfg(target_os = "macos")]
    let initial_mac = tastes.mac();
    #[cfg(target_os = "macos")]
    mac::apply(island, initial_mac, cx);
    beside::interrupting(&bridge, windows.route.clone());
    let (gone, shaded) = (events.clone(), events.clone());
    cx.update(|cx| {
        cx.on_window_closed(move |_, id| {
            if id == route.relay().window_id() {
                drop(gone.unbounded_send(Event::WindowGone));
            } else if id == route.handle().window_id() {
                drop(gone.unbounded_send(Event::IslandLost));
            }
        }).detach();
        #[cfg(target_os = "macos")]
        crate::menu::install(crate::menu::Reach { settings: settings.clone(), island, events: events.clone() }, lang, cx);
        bridge.attach_settings_desktop(app_shell_ui::desktop::Eyes::default(), settings.desk(), cx);
        bridge.set_desktop(tastes.desktop(), cx);
        first.begin_home(&settings.desk(), &bridge, island, begins_at, shaded, cx);
        bridge.feed(windows.route.clone(), cx);
    });
    let item = cx.background_executor().spawn(async { autostart::offered(places::BESIDE_THE_INSTALLED) }).await;
    let login = tray::Login::new(settings.desk(), item, events.clone());
    let started = start_engine(&engine, setup, settings.desk());
    let initial_island = quiet.initial(tastes.kept(), settings.desk(), cx).await;
    let initial_tray = tastes.tray();
    let icon_on = icon_shown(initial_tray.visible, !off);
    let tray_card = cx.update(|cx| {
        bridge.set_tray_layout(initial_island.layout, cx);
        let host = bridge.clone();
        let card = cx.new(|cx| {
            let mut card = TrayCard::new(login.host(host, cx.weak_entity()), cx);
            login.layout(initial_tray.style, &mut card, cx);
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
    log::info!(target: "app_island_visibility", "start off={off}");
    log::info!("the UI is ready after {} ms", begun.elapsed().as_millis());
    let updates = update::start(&data, Arc::clone(&engine), started, events.clone(), sandbox);
    if let Some(updates) = &updates {
        updates.speak(lang == Lang::Zh);
        settings.desk().updates_ready(Arc::new(updates.clone()));
    }
    let open_dialog = events.clone();
    settings.desk().update_dialog_ready(move || drop(open_dialog.unbounded_send(Event::OpenUpdateDialog)));
    let handed = Hander::new(events.clone(), begun);
    let front = Front {
        island: windows.route.clone(),
        begun, windows, goodbye, restart, engine, tastes,
        lang: Cell::new(lang), leaving: Cell::new(false),
        #[cfg(target_os = "macos")]
        mac: Cell::new(initial_mac),
        #[cfg(target_os = "macos")]
        spaces: app_shell_native::space::Spaces::now(),
        settings, plugins: bridge, wing_saves, offers: RefCell::default(),
        handed: RefCell::new(handed), pending_notices: RefCell::default(),
        handed_armed: Cell::new(None),
        picking: Picking::default(), pins, events,
        dialogs: Default::default(),
        tray: RefCell::new(tray), tray_card, login, quiet,
        shown: Cell::new(IslandNow::at_start(off)),
        off: Cell::new(off), saving_off: Cell::new(false),
        first, said_who: Cell::new(false), slips, queued, updates,
    };
    front.tray_actions(cx);
    front.list_in_tray();
    if off && front.tray.borrow().is_none() {
        front.island_off(false, cx);
    }
    front.sync_island(cx).await;
    front.sync_update_ui(cx);
    let now = app_system_base::clock::wall_ms() as f64;
    let backed_up = backed_up.into_iter().map(|said| about_backup(said, lang, now));
    for notice in greeting(mood, lang, now).into_iter().chain(backed_up) {
        drop(front.island.update(cx, |island, window, cx| island.notify_user(notice, window, cx)));
    }
    #[cfg(debug_assertions)]
    live::listen(front.events.clone(), Arc::clone(&front.engine));
    front.wanted(asks, cx);
    if front.shown.get().is_shown() && !front.windows.attached() {
        front.sync_island(cx).await;
    }
    front.watch_island(cx);
    while let Some(event) = inbox.next().await {
        if tray::ask_quit(&event, &front.settings, cx) {
            continue;
        }
        front.hear(event, cx);
        if !front.leaving.get() {
            let showing = front.shown.get().is_shown();
            front.sync_island(cx).await;
            if showing && !front.windows.attached() {
                front.offers.borrow_mut().lost(front.island(), cx);
            }
        }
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
        let (recording, drained) = crate::crash::view::start(boot.places.data.clone(), cx);
        let goodbye = goodbye(boot.shut.take(), &engine, &sandbox, &restart, &slips, recording.clone());
        let settings_slot = Rc::new(std::cell::OnceCell::new());
        say_goodbye(cx, &goodbye, &restart, drained, &settings_slot);
        cx.spawn(async move |cx| run_desk(boot, engine, (goodbye, restart), slips, recording, settings_slot, cx).await).detach();
    });
}
