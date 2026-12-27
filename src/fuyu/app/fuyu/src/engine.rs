use std::{
    collections::BTreeSet,
    io,
    path::PathBuf,
    sync::{
        Arc, Mutex, PoisonError, Weak,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    time::Duration,
};

use app_kernel::{Kernel, Limits, News, Options, Package, Patience, Preferences, Status, Which};
use app_market::market::{Key, Market, Stuck};
use app_sandbox::Sandbox;
use app_shell_native::{Pixels, covered};
use app_shell_settings::{Level, NoKeys, NotFree, Proxy, Reopen, island_keys};
use app_system_all::{self as system, Phones, Relay, RelaySetup};
use app_system_base::Code;
use app_system_base::main_thread::MainThread;
use app_system_base::timer::{DueSink, Timer};
use app_system_input::hotkey::{OnShortcut, Shortcut, Shortcuts, Unheld};
use app_system_input::{clipboard::Clipboard, paste::Leave};
use app_system_integration::Shell;
use app_system_machine::secrets::Secrets;
use app_system_net::Net;
use fuyu_system_desktop::windows::Bounds;
use futures::channel::{mpsc::UnboundedSender, oneshot};
use tokio::runtime::{Handle, Runtime};

use crate::{
    app::Event,
    backup,
    bundled,
    card_keys::{CardKeys, registered},
    chime::Chime,
    dialog,
    market::{self, Stall},
    offer::{Offer, Told, Unfit},
    old,
    pins,
    places::{self, Places},
    plugins::Teller,
    proxy,
    start::Asks,
    words::{Lang, Word},
};

const WORKERS: usize = 2;
const LOOK_FOR_PROGRAMS: Duration = Duration::from_secs(60);
const APPROVAL: Duration = Duration::from_secs(120);
const UNCLAIMED: Duration = Duration::from_secs(20);
const HANDING_BACK: Duration = Duration::from_secs(1);
const SERVER_PORT: u16 = if cfg!(debug_assertions) { 47_841 } else { 47_840 };
const PARTING: Duration = Duration::from_secs(3);
const AGENT: &str = concat!("fuyu/", env!("CARGO_PKG_VERSION"));

pub struct Setup {
    pub places: Places,
    pub lang: Lang,
    pub safe: Option<Level>,
    pub asks: Asks,
    pub sandbox: Arc<Sandbox>,
    pub teller: Teller,
    pub slips: Option<Arc<crate::toasts::Slips>>,
    pub bells: Arc<dyn DueSink>,
    pub chime: Arc<Chime>,
    pub card_keys: Arc<CardKeys>,
    pub stage: Arc<dyn system::Stage>,
    pub pins: pins::Pins,
    pub kept: Preferences,
    pub changed: Arc<dyn Fn() + Send + Sync>,
    pub not_free: Arc<dyn Fn(Vec<NotFree>) + Send + Sync>,
    pub events: UnboundedSender<Event>,
    pub main: MainThread,
}

pub struct Engine {
    kernel: Arc<Kernel>,
    market: Option<Arc<Market>>,
    rollback: Option<Arc<backup::Return>>,
    speaks: Arc<Mutex<Lang>>,
    shell: Option<Shell>,
    timer: Option<Arc<Timer>>,
    relay: Option<Relay>,
    phones: Phones,
    clipboard: Option<Clipboard>,
    net: Option<Net>,
    secrets: Option<Secrets>,
    permissions: Arc<system::Permissions>,
    passing: PathBuf,
    press: OnShortcut,
    runtime: Mutex<Option<Runtime>>,
    closed: AtomicBool,
    teller: Teller,
    safe: bool,
}

fn utc_offset() -> i32 {
    jiff::ZonedDateTime::now().offset().seconds() / 60
}

fn usable<T>(name: &str, made: Result<T, String>) -> Option<T> {
    made.inspect_err(|error| log::error!("plugins have to do without {name}: {error}")).ok()
}

const ROLES: &str = include_str!("../../packaging/phone-approvals.json");

fn phones_that_may_allow(kernel: &Kernel, secrets: Option<Secrets>) -> std::io::Result<Phones> {
    let roles = serde_json::from_str(ROLES)?;
    let trusted = app_market::market::Place::default().trust.index;
    kernel.verify_market_packages(move |package| app_market::Vouched::installed_digest(package, &trusted));
    Ok(system::phones(kernel, secrets, roles, None))
}

fn relay_setup(places: &Places, safe: Option<Level>, phones: Phones) -> Result<RelaySetup, String> {
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    let bundled = bundled::shipped(&program).map(|shipped| shipped.command).filter(|command| command.is_file());
    let grace = if safe == Some(Level::Nothing) { Duration::ZERO } else { UNCLAIMED };
    Ok(RelaySetup { home: places.data.clone(), program, bundled, patience: APPROVAL, grace, phones })
}

fn started_with(safe: Option<Level>) -> Which {
    match safe {
        None => Which::All,
        Some(Level::Official) => Which::Official,
        Some(Level::Nothing) => Which::Nothing,
    }
}

fn covered_screens() -> Vec<Bounds> {
    let read = |area: Pixels| Bounds::new(area.left, area.top, area.width(), area.height());
    covered().into_iter().map(read).collect()
}

#[cfg(target_os = "macos")]
fn asked_on(main: MainThread) -> system::Covering {
    Arc::new(move || {
        let (answer, answered) = mpsc::channel();
        main(Box::new(move || drop(answer.send(covered_screens()))));
        answered.recv_timeout(HANDING_BACK).unwrap_or_default()
    })
}

fn leaves(events: UnboundedSender<Event>) -> Leave {
    Arc::new(move |plugin| {
        let (answer, left) = oneshot::channel();
        drop(events.unbounded_send(Event::Leave { plugin: plugin.to_owned(), answer }));
        Box::pin(async move { left.await.unwrap_or(false) })
    })
}

fn moved(key: &str) -> String {
    if key.contains("Alt") { key.to_owned() } else { format!("Alt+{key}") }
}

fn pressed(kernel: Weak<Kernel>, runtime: Handle, events: UnboundedSender<Event>) -> OnShortcut {
    Arc::new(move |plugin, command, input| {
        if plugin == island_keys::OWNER {
            return drop(events.unbounded_send(Event::IslandKey(command.to_owned())));
        }
        if let Some(id) = kernel.upgrade().and_then(|kernel| kernel.window_for(plugin, command)) {
            return drop(events.unbounded_send(Event::Popup { plugin: plugin.to_owned(), id }));
        }
        let (kernel, plugin, command) = (kernel.clone(), plugin.to_owned(), command.to_owned());
        runtime.spawn(async move {
            if let Some(kernel) = kernel.upgrade()
                && let Err(error) = kernel.command(&plugin, &command, input).await
            {
                log::warn!("the shortcut for {command} of {plugin} did nothing: {error:?}");
            }
        });
    })
}

fn write_down(news: &News) {
    match news {
        News::Status { plugin, status: Status::Broken { why } } => log::warn!("{plugin} is broken: {why}"),
        News::Status { plugin, status } => log::info!("{plugin}: {status:?}"),
        News::Trouble { plugin, detail } => log::warn!("plugins: {}: {detail}", plugin.as_deref().unwrap_or("kernel")),
        News::Live { .. } | News::WidgetUpdate { .. } | News::Plugins | News::Commands | News::Open { .. } | News::Fold | News::FoldRequested { .. } | News::Settings { .. } | News::OpenWindow { .. } | News::CloseWindow { .. } | News::Hold { .. } | News::Stay { .. } | News::Changed { .. } | News::Placed { .. } | News::Edit { .. } | News::Log { .. } => {}
    }
}

fn wanted(shortcut: Shortcut) -> Shortcut {
    if shortcut.win_v {
        return shortcut;
    }
    Shortcut { key: registered(&shortcut.key), ..shortcut }
}

fn refusal(unheld: &Unheld) -> NotFree {
    let Unheld { shortcut, error } = unheld;
    let why = if error.code == Code::Busy { NoKeys::Taken } else { NoKeys::NotAllowed };
    NotFree { plugin: shortcut.plugin.clone(), command: shortcut.command.clone(), key: shortcut.key.clone(), why }
}

fn follow(news: &Receiver<News>, teller: &Teller, kernel: &Weak<Kernel>, shortcuts: Option<&Shortcuts>, changed: &dyn Fn(), not_free: &dyn Fn(Vec<NotFree>), events: &UnboundedSender<Event>) {
    let mut taken = Vec::new();
    for news in news {
        write_down(&news);
        let is_change = matches!(news, News::Plugins | News::Commands | News::Status { .. });
        if let Some(shortcuts) = shortcuts.filter(|_| is_change) {
            let Some(commands) = kernel.upgrade().map(|kernel| kernel.commands()) else { return };
            let unheld = shortcuts.sync(&system::shortcuts(commands).into_iter().map(wanted).collect::<Vec<_>>());
            for unheld in unheld.iter().filter(|unheld| !taken.contains(*unheld)) {
                let Unheld { shortcut, error } = unheld;
                log::warn!("{} for {} of {} is not free: {}", shortcut.key, shortcut.command, shortcut.plugin, error.message);
            }
            not_free(unheld.iter().map(refusal).collect());
            taken = unheld;
        }
        if let News::Settings { plugin } = &news {
            drop(events.unbounded_send(Event::Settings(plugin.to_string())));
        }
        teller.news(news);
        if is_change {
            changed();
        }
    }
}

pub(crate) async fn connect_node(market: &Arc<Market>, sandbox: &Arc<Sandbox>) {
    let host = Arc::downgrade(sandbox);
    let running = move || host.upgrade().is_none_or(|sandbox| !sandbox.node_usage().is_empty());
    if let Err(why) = market.connect_node(running).await {
        log::warn!("Node: {why}");
        return;
    }
    let provider = Arc::downgrade(market);
    let verifier = provider.clone();
    sandbox.set_checked_node_provider(
        move || Some(provider.upgrade()?.node_program()?.path),
        move |path| {
            let market = verifier.upgrade().ok_or("Fuyu is closing")?;
            let program = market.verify_node(path).map_err(|why| why.to_string())?;
            Ok((program.version, program.protocol))
        },
    );
}

impl Engine {
    pub fn start(setup: Setup) -> io::Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(WORKERS).thread_name("engine").enable_time().build()?;
        let (tell, news) = mpsc::channel();
        let tell = Mutex::new(tell);
        let home = setup.places.engine();
        let kernel = Arc::new(Kernel::new(Options {
            home: home.clone(),
            runner: setup.sandbox.clone(),
            tells: Arc::new(move |news| drop(tell.lock().unwrap_or_else(PoisonError::into_inner).send(news))),
            locale: setup.lang.locale().to_owned(),
            utc_offset_min: Box::new(utc_offset),
            fallback: BTreeSet::new(),
            limits: Limits::default(),
            runtime: runtime.handle().clone(),
        }));
        if places::BESIDE_THE_INSTALLED {
            kernel.set_usual_keys(moved);
        }
        kernel.set_own_commands(island_keys::OWNER, island_keys::commands());
        let me = Arc::downgrade(&kernel);
        let root = home.join("data");
        let folder = {
            let root = root.clone();
            Arc::new(move |plugin: &str| root.join(plugin))
        };
        if let Some(slips) = setup.slips {
            usable("plugin notifications", slips.register(&kernel, home.join("notification-actions.json"), setup.events.clone()));
        }
        let timer = usable("timers", system::timer(&kernel, home.join("timers.json"), setup.bells));
        usable("archives", system::archive(&kernel, folder.clone()));
        usable("notifications", system::notify(&kernel, Arc::clone(&setup.main)));
        usable("file dialogs", dialog::files::register(&kernel, setup.events.clone()));
        let permissions = system::permissions(Arc::clone(&setup.main));
        usable("system permissions", system::permission(&kernel, Arc::clone(&permissions)));
        usable("databases", system::data(&kernel, folder.clone()));
        let passing = home.join("blobs");
        let blobs = usable("blobs", system::blob(&kernel, passing.clone(), folder.clone()));
        if let Some(blobs) = &blobs {
            setup.teller.stores(blobs.clone(), root.clone());
        }
        usable("text", system::text(&kernel));
        usable("pin windows", pins::serve(&kernel, setup.pins, folder.clone()));
        if let Some(blobs) = &blobs {
            usable("files", system::fs(&kernel, folder.clone(), blobs.clone()));
            usable("looking through folders", system::scan(&kernel, folder.clone(), blobs.clone()));
            usable("pictures", system::image(&kernel, folder.clone(), blobs.clone()));
            usable("what is playing", system::media(&kernel, blobs.clone(), bundled::frameworks()));
            usable("the local server", system::http_server(&kernel, blobs.clone(), SERVER_PORT));
        }
        let secrets = usable("passwords", system::secrets(&kernel, &home, &places::passwords()));
        let phones = phones_that_may_allow(&kernel, secrets.clone())?;
        if let Some(secrets) = &secrets {
            usable("keys", system::crypto(&kernel, secrets.clone(), phones.clone()));
        }
        let (lang, reopens) = (setup.lang, setup.events.clone());
        let doors = backup::Doors {
            ask: Box::new(move |found| dialog::ask(Word::Name.text(lang), &backup::question(found, lang), lang)),
            reopen: Box::new(move || drop(reopens.unbounded_send(Event::Reopen(Reopen::Usual)))),
        };
        usable("backups", backup::serve(&kernel, setup.places.data.clone(), doors));
        usable("the data of the old version", old::serve(&kernel, secrets.as_ref()));
        let relay = usable("agent hooks", relay_setup(&setup.places, setup.safe, phones.clone()).and_then(|setup| system::relay(&kernel, setup)));
        let clipboard = blobs.clone().and_then(|blobs| usable("the clipboard", system::clipboard(&kernel, home.join("clipboard"), blobs)));
        usable("commands", system::plugins_with_windows(&kernel, blobs.clone(), setup.teller.windows.get().cloned()));
        let net = usable("the network", system::net(&kernel, AGENT, folder, blobs.clone(), secrets.clone()));
        if let Some(net) = &net {
            usable("links to phones", system::links(&kernel, net, places::phones()));
            net.set_proxy(proxy::route(
                &old::proxy(&setup.kept, secrets.as_ref()),
                secrets.as_ref(),
            ));
        }
        usable("the machine", system::machine(&kernel));
        let levels = system::Levels::default();
        if let Some(audio) = usable("sound", system::sound(&kernel, &levels)) {
            let library = setup.chime.library();
            audio.set_library(move |name: &str| library.resolve(name));
            setup.chime.plays_on(audio);
        }
        let screens = usable("screens", system::screen_keeping(&kernel, blobs.clone(), &levels));
        usable("pasting", system::paste(&kernel, leaves(setup.events.clone())));
        #[cfg(windows)]
        let covering: system::Covering = Arc::new(covered_screens);
        #[cfg(target_os = "macos")]
        let covering = asked_on(Arc::clone(&setup.main));
        usable("windows and programs", system::desktop_with(&kernel, Some(covering)));
        let shell = usable("the desktop shell", system::integration(&kernel, root));
        if let Some(shell) = shell.clone().filter(|_| cfg!(windows)) {
            usable("hiding the volume flyout again", levels.hide_with(shell).map_err(|error| error.to_string()));
        }
        let pressed = pressed(me.clone(), runtime.handle().clone(), setup.events.clone());
        let press = Arc::clone(&pressed);
        #[cfg(windows)]
        let shortcuts = system::input(&kernel, pressed, clipboard.clone());
        #[cfg(target_os = "macos")]
        let shortcuts = system::input(&kernel, setup.main, pressed, clipboard.clone());
        let shortcuts = usable("shortcuts", shortcuts);
        if let Some(shortcuts) = &shortcuts {
            setup.card_keys.held_by(shortcuts.hotkeys());
        }
        if let (Some(screens), Some(blobs)) = (screens, blobs) {
            let hotkeys = shortcuts.as_ref().map(Shortcuts::hotkeys);
            usable("picking on the screen", system::screen_pick(&kernel, screens, blobs, setup.stage, hotkeys));
        }
        if let Some(net) = net.clone() {
            runtime.spawn_blocking(move || {
                if let Err(error) = net.follow_network() {
                    log::warn!("changes of the network are not followed: {error}");
                }
            });
        }
        let market_events = setup.events.clone();
        let teller = setup.teller.clone();
        let developing = setup.teller.clone();
        std::thread::Builder::new().name("news".into()).spawn({
            let (teller, changed, not_free, events) = (setup.teller, setup.changed, setup.not_free, setup.events);
            move || follow(&news, &teller, &me, shortcuts.as_ref(), &*changed, &*not_free, &events)
        })?;
        let speaks = Arc::new(Mutex::new(setup.lang));
        let market = net.clone().filter(|_| setup.safe.is_none()).and_then(|net| {
            let speaks = Arc::clone(&speaks);
            let locale = Box::new(move || speaks.lock().unwrap_or_else(PoisonError::into_inner).locale().to_owned());
            usable("the market", market::open(Arc::clone(&kernel), net, &setup.places.data, locale, market_events))
        });
        if let Some(market) = &market {
            runtime.block_on(connect_node(market, &setup.sandbox));
        }
        let which = started_with(setup.safe);
        runtime.block_on(kernel.start(which));
        log::info!("{} plugins are installed, starting {which:?}", kernel.plugins().len());
        teller.ready(Arc::clone(&kernel));
        if let Some(market) = &market {
            runtime.spawn(Arc::clone(market).run());
        }
        let looking = Arc::downgrade(&kernel);
        runtime.spawn(async move {
            loop {
                tokio::time::sleep(LOOK_FOR_PROGRAMS).await;
                let Some(kernel) = looking.upgrade() else { return };
                kernel.look_for_needed();
            }
        });
        let rollback = backup::Return::start(&setup.places, runtime.handle());
        let engine = Self { rollback, market, speaks, kernel, shell, timer, relay, phones, clipboard, net, secrets, permissions, passing, press, runtime: Mutex::new(Some(runtime)), closed: AtomicBool::new(false), teller: developing, safe: setup.safe.is_some() };
        if !engine.safe
            && let Some(folder) = setup.places.fresh_plugins()
        {
            engine.take_in(&folder);
        }
        if !engine.safe {
            engine.unpack(&setup.places);
        }
        engine.develop(&setup.asks);
        Ok(engine)
    }

    fn unpack(&self, places: &Places) {
        let Some(folder) = bundled::plugins() else { return };
        let (kernel, record) = (Arc::clone(&self.kernel), places.data.join(bundled::RECORD));
        if let Some(runtime) = &*self.runtime.lock().unwrap_or_else(PoisonError::into_inner) {
            runtime.spawn(async move { bundled::install(&kernel, &folder, &record, old::switches().as_ref()).await });
        }
    }

    fn take_in(&self, folder: &std::path::Path) {
        let Ok(found) = std::fs::read_dir(folder) else { return log::error!("there are no plugins in {}", folder.display()) };
        let packages = found.flatten().map(|entry| entry.path()).filter(|path| path.join(app_kernel::MANIFEST).is_file()).collect::<Vec<PathBuf>>();
        let kernel = Arc::clone(&self.kernel);
        let work = async move {
            for package in packages {
                match kernel.install(package.clone(), true, Patience::Background).await {
                    Ok(id) => log::info!("{id} is installed"),
                    Err(error) => log::warn!("{} was not installed: {error}", package.display()),
                }
            }
        };
        if let Some(runtime) = &*self.runtime.lock().unwrap_or_else(PoisonError::into_inner) {
            runtime.spawn(work);
        }
    }

    pub fn phones(&self) -> Phones {
        self.phones.clone()
    }

    pub fn kernel(&self) -> Arc<Kernel> {
        Arc::clone(&self.kernel)
    }

    pub(crate) fn in_safe_mode(&self) -> bool {
        self.safe
    }

    pub fn stall(&self) -> Option<Stall> {
        let runtime = self.runtime.lock().unwrap_or_else(PoisonError::into_inner);
        Some(Stall { market: Arc::clone(self.market.as_ref()?), runtime: runtime.as_ref()?.handle().clone() })
    }

    pub fn trusted(&self) -> &[Key] {
        self.market.as_ref().map(|market| market.trusted()).unwrap_or_default()
    }

    pub fn fits(&self, offer: &Offer) -> Result<(), Unfit> {
        let allowed = || self.market.as_ref().map_or(Err(Stuck::Expired), |market| market.allows(&offer.id, &offer.version));
        offer.fits(self.version_of(&offer.id).as_deref(), allowed)
    }

    pub fn clipboard(&self) -> Option<&Clipboard> {
        self.clipboard.as_ref()
    }

    pub fn timer(&self) -> Option<&Timer> {
        self.timer.as_deref()
    }

    #[cfg(debug_assertions)]
    pub fn replace_local(&self, folder: PathBuf, bundled: bool) -> Result<(), String> {
        if self.safe {
            return Err("Plugin reload is off in safe mode".into());
        }
        let handle = self.runtime.lock().unwrap_or_else(PoisonError::into_inner)
            .as_ref().map(|runtime| runtime.handle().clone()).ok_or("Runtime has stopped")?;
        let package = Package::read(&folder)?;
        let result = if bundled {
            handle.block_on(self.kernel.install(folder, true, Patience::User))
        } else {
            handle.block_on(self.kernel.develop(folder))
        };
        self.teller.built(&package.id, result.as_ref().err().cloned());
        result.map(|_| ())
    }

    pub fn develop(&self, asks: &Asks) {
        if !cfg!(debug_assertions) || self.safe {
            return;
        }
        for note in &asks.dev_failed {
            match std::fs::read_to_string(note) {
                Ok(said) => {
                    if let Some((plugin, said)) = said.split_once('\n') {
                        self.teller.built(plugin.trim(), Some(said.to_owned()));
                    }
                }
                Err(error) => log::warn!("the build failure at {note} could not be read: {error}"),
            }
        }
        let runtime = self.runtime.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(runtime) = &*runtime else { return };
        for folder in &asks.dev {
            let (kernel, teller, folder) = (Arc::clone(&self.kernel), self.teller.clone(), PathBuf::from(folder));
            runtime.spawn(async move {
                let named = Package::read(&folder).map(|package| package.id);
                match kernel.develop(folder.clone()).await {
                    Ok(id) => teller.built(&id, None),
                    Err(error) => {
                        log::warn!("{} was not installed: {error}", folder.display());
                        if let Ok(id) = named {
                            teller.built(&id, Some(error));
                        }
                    }
                }
            });
        }
    }

    pub fn network(&self) -> Option<Net> {
        self.net.clone()
    }

    pub fn speak(&self, lang: Lang) {
        self.kernel.set_locale(lang.locale());
        *self.speaks.lock().unwrap_or_else(PoisonError::into_inner) = lang;
    }

    pub fn version_of(&self, id: &str) -> Option<String> {
        self.kernel.plugins().into_iter().find(|plugin| &*plugin.id == id).map(|plugin| plugin.version)
    }

    pub fn title_of(&self, id: &str, lang: Lang) -> Option<String> {
        let plugin = self.kernel.plugins().into_iter().find(|plugin| &*plugin.id == id)?;
        Some(plugin.manifest?.title.get(lang.locale()).to_owned())
    }

    pub fn put_in(&self, offer: Offer, events: UnboundedSender<Event>) {
        let (kernel, market) = (Arc::clone(&self.kernel), self.market.clone());
        if let Err(why) = self.fits(&offer) {
            drop(events.unbounded_send(Event::Offer(offer.refused(why))));
            return;
        }
        let safe = self.safe;
        let work = async move {
            let result = if let Some(market) = market {
                let result = market.install_file(offer.folder(), offer.official).await.map_err(|why| why.to_string());
                market.apply_revoked().await;
                result
            } else {
                offer.install(&kernel, safe).await
            };
            log::info!("{} from a file: {}", offer.id, result.as_ref().err().map_or("installed", String::as_str));
            let told = Told::Installed { title: offer.title, well: result.is_ok(), off: result.unwrap_or(false) };
            drop(events.unbounded_send(Event::Offer(told)));
        };
        if let Some(runtime) = &*self.runtime.lock().unwrap_or_else(PoisonError::into_inner) {
            runtime.spawn(work);
        }
    }

    pub fn secrets(&self) -> Option<Secrets> {
        self.secrets.clone()
    }

    pub fn permissions(&self) -> Arc<system::Permissions> {
        Arc::clone(&self.permissions)
    }

    pub fn go_through(&self, proxy: &Proxy) {
        if let Some(net) = &self.net {
            net.set_proxy(proxy::route(proxy, self.secrets.as_ref()));
        }
    }

    pub fn network_changed(&self) {
        if let Some(net) = &self.net {
            net.network_changed();
        }
        if let Some(market) = &self.market {
            market.look_again();
        }
    }

    pub fn press(&self, plugin: &str, command: &str) {
        (self.press)(plugin, command, None);
    }

    pub fn hand_back(&self) {
        if let Some(relay) = &self.relay {
            relay.hand_back_all(HANDING_BACK);
        }
    }

    pub fn close(&self) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Some(relay) = &self.relay {
            relay.shutdown();
        }
        if let Some(runtime) = self.runtime.lock().unwrap_or_else(PoisonError::into_inner).take() {
            let parted = runtime.block_on(async { tokio::time::timeout(PARTING, self.kernel.close()).await });
            if parted.is_err() {
                log::warn!("plugins took too long to stop");
            }
            if let Some(rollback) = &self.rollback {
                let _ = rollback.save(true);
            }
            runtime.shutdown_background();
        }
        if let Some(shell) = &self.shell {
            shell.restore_all();
        }
        if let Some(clipboard) = &self.clipboard {
            clipboard.close();
        }
        drop(std::fs::remove_dir_all(&self.passing));
    }
}

#[cfg(test)]
mod tests {
    use app_sandbox::Options as Room;
    use app_system_base::{poll::Poller, subscription::Subscription};
    use app_system_input::hotkey::{Accelerator, Hotkeys, Keyboard, OnCommandPress, OnPress, OnRecorded};

    use super::*;
    use crate::ring::Bells;

    fn setup(folder: &std::path::Path, safe: Option<Level>) -> Setup {
        let sandbox = Sandbox::new(Room { program: PathBuf::from("no-such-program"), args: Vec::new(), reopen: None, note: Arc::new(|_| {}) });
        let chime = Arc::new(Chime::new(folder.join("sounds")));
        Setup {
            places: Places { data: folder.to_owned(), plugins: None },
            lang: Lang::En,
            safe,
            asks: Asks::default(),
            sandbox: Arc::new(sandbox),
            teller: crate::plugins::Bridge::new(false).1,
            slips: None,
            bells: Arc::new(Bells { events: futures::channel::mpsc::unbounded().0, chime: Arc::clone(&chime) }),
            chime,
            card_keys: Arc::new(CardKeys::new(futures::channel::mpsc::unbounded().0)),
            stage: crate::pick::stage(futures::channel::mpsc::unbounded().0),
            pins: crate::pins::wire().0,
            kept: Preferences::open(folder.join("settings.json")).0,
            changed: Arc::new(|| {}),
            not_free: Arc::new(|_| {}),
            events: futures::channel::mpsc::unbounded().0,
            main: Arc::new(|work| work()),
        }
    }

    #[test]
    fn a_test_copy_moves_the_keys_the_installed_one_uses() {
        assert_eq!(moved("Ctrl+Shift+W"), "Alt+Ctrl+Shift+W");
        assert_eq!(moved("Ctrl+Alt+W"), "Ctrl+Alt+W");
    }

    struct NoKeyIsFree;

    impl Keyboard for NoKeyIsFree {
        fn claim(&self, _: Accelerator, _: bool, _: OnPress) -> app_system_base::Result<Subscription> {
            Err(app_system_base::Error::busy("another program holds that shortcut"))
        }

        fn record(&self, _: OnRecorded) -> app_system_base::Result<Subscription> {
            Ok(Subscription::new(|| {}))
        }
    }

    #[test]
    fn a_key_another_program_holds_is_told_apart_from_one_the_system_refuses() {
        let hotkeys = Arc::new(Hotkeys::new(Arc::new(NoKeyIsFree), Poller::default()));
        let press = OnCommandPress { front: Arc::new(|| None), select: Arc::new(|| unreachable!()), then: Arc::new(|_, _, _| {}) };
        let wanted = |command: &str, key: &str| super::wanted(Shortcut { plugin: "@a/x".into(), command: command.into(), key: key.into(), only_in: Vec::new(), takes_selection: false, win_v: false });
        let unheld = Shortcuts::new(hotkeys, press).sync(&[wanted("one", "Ctrl+Alt+K"), wanted("two", "K")]);
        let told: Vec<_> = unheld.iter().map(refusal).map(|one| (one.plugin, one.command, one.key, one.why)).collect();
        let told_of = |command: &str, key: &str, why| ("@a/x".to_owned(), command.to_owned(), key.to_owned(), why);
        assert_eq!(told, [told_of("one", "Ctrl+Alt+K", NoKeys::Taken), told_of("two", "K", NoKeys::NotAllowed)]);
    }

    #[test]
    fn the_keys_of_the_island_go_to_the_island_and_not_to_a_plugin() {
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let (events, mut inbox) = futures::channel::mpsc::unbounded();
        let press = pressed(Weak::new(), runtime.handle().clone(), events);
        press(island_keys::OWNER, island_keys::LAYER, None);
        assert!(matches!(inbox.try_recv(), Ok(Event::IslandKey(command)) if command == island_keys::LAYER));
        press("@a/x", island_keys::LAYER, None);
        assert!(inbox.try_recv().is_err());
    }

    #[derive(Clone, Default)]
    struct EveryKeyIsFree(Arc<Mutex<Vec<Accelerator>>>);

    impl Keyboard for EveryKeyIsFree {
        fn claim(&self, accelerator: Accelerator, _: bool, _: OnPress) -> app_system_base::Result<Subscription> {
            self.0.lock().unwrap().push(accelerator);
            Ok(Subscription::new(|| {}))
        }

        fn record(&self, _: OnRecorded) -> app_system_base::Result<Subscription> {
            Ok(Subscription::new(|| {}))
        }
    }

    #[test]
    fn a_command_is_registered_with_the_keys_that_are_drawn_for_it() {
        use app_kit::badge::Keys;
        let keyboard = EveryKeyIsFree::default();
        let press = OnCommandPress { front: Arc::new(|| None), select: Arc::new(|| unreachable!()), then: Arc::new(|_, _, _| {}) };
        let shortcuts = Shortcuts::new(Arc::new(Hotkeys::new(Arc::new(keyboard.clone()), Poller::default())), press);
        for key in ["Ctrl+Shift+W", "shift + control + e", "Cmd+Shift+V", "Ctrl+Alt+Cmd+Space", "F8"] {
            let command = Shortcut { plugin: "@a/x".into(), command: "open".into(), key: key.into(), only_in: Vec::new(), takes_selection: false, win_v: false };
            assert!(shortcuts.sync(&[super::wanted(command)]).is_empty());
            let claimed = keyboard.0.lock().unwrap().pop().unwrap();
            assert_eq!(Some(claimed), Accelerator::parse(key));
            assert_eq!(Keys::system_wide(&claimed.label()), Keys::system_wide(key));
        }
    }

    #[test]
    fn each_level_of_safe_mode_starts_what_it_says() {
        assert_eq!(started_with(None), Which::All);
        assert_eq!(started_with(Some(Level::Official)), Which::Official);
        assert_eq!(started_with(Some(Level::Nothing)), Which::Nothing);
    }

    #[test]
    fn it_opens_in_an_empty_folder_and_closes_twice() {
        let folder = tempfile::tempdir().unwrap();
        for safe in [None, Some(Level::Official), Some(Level::Nothing)] {
            let engine = Engine::start(setup(folder.path(), safe)).unwrap();
            assert!(engine.kernel.plugins().is_empty());
            engine.close();
            engine.close();
        }
    }
}
