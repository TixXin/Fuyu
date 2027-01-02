mod gesture;

use std::{
    collections::BTreeSet,
    io::{self, Read},
    path::{Path, PathBuf},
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
use app_shell_settings::developer::{Developer, Notes, Taken};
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
    page_program::PageProgram,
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
const LONGEST_FAILURE: u64 = 256 * 1024;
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
    pub notes: Notes,
    pub pages: crate::page_program::Slot,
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
    developer: Developer,
    changed: Arc<dyn Fn() + Send + Sync>,
    events: UnboundedSender<Event>,
    refused: AtomicBool,
    safe: bool,
}

fn takes_local(for_development: bool, developer: &Developer) -> bool {
    for_development || developer.is_on()
}

fn failure_in(note: &Path) -> io::Result<Option<(String, String)>> {
    let mut said = String::new();
    std::fs::File::open(note)?.take(LONGEST_FAILURE).read_to_string(&mut said)?;
    Ok(said.split_once('\n').map(|(plugin, said)| (plugin.trim().to_owned(), said.to_owned())))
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
    Arc::new(move |plugin, by_user| {
        let (answer, left) = oneshot::channel();
        drop(events.unbounded_send(Event::Leave { plugin: plugin.to_owned(), by_user, answer }));
        Box::pin(async move { left.await.unwrap_or(false) })
    })
}

fn drags(events: UnboundedSender<Event>) -> system::Carry {
    Arc::new(move |files| {
        let (answer, ended) = oneshot::channel();
        drop(events.unbounded_send(Event::Drag { files, answer }));
        Box::pin(async move { ended.await.ok() })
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
        News::FoldByUser { .. } => {}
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

enum Signal {
    News(News),
    CardKeysReleased,
}

fn sync_shortcuts(
    kernel: &Weak<Kernel>,
    shortcuts: &Shortcuts,
    card_keys: &CardKeys,
    not_free: &dyn Fn(Vec<NotFree>),
    taken: &mut Vec<Unheld>,
    always_report: bool,
) -> Option<bool> {
    let commands = kernel.upgrade()?.commands();
    let external: Vec<_> = shortcuts
        .sync(&system::shortcuts(commands).into_iter().map(wanted).collect::<Vec<_>>())
        .into_iter()
        .filter(|unheld| !(unheld.error.code == Code::Busy && card_keys.holds(&unheld.shortcut.key)))
        .collect();
    for unheld in external.iter().filter(|unheld| !taken.contains(*unheld)) {
        let Unheld { shortcut, error } = unheld;
        log::warn!("{} for {} of {} is not free: {}", shortcut.key, shortcut.command, shortcut.plugin, error.message);
    }
    let changed = external != *taken;
    if always_report || changed {
        not_free(external.iter().map(refusal).collect());
    }
    *taken = external;
    Some(changed)
}

fn follow(news: &Receiver<Signal>, teller: &Teller, kernel: &Weak<Kernel>, shortcuts: Option<&Shortcuts>, card_keys: &CardKeys, (changed, not_free): (&dyn Fn(), &dyn Fn(Vec<NotFree>)), events: &UnboundedSender<Event>) {
    let mut taken = Vec::new();
    for signal in news {
        let news = match signal {
            Signal::News(news) => news,
            Signal::CardKeysReleased => {
                if let Some(shortcuts) = shortcuts {
                    let Some(updated) = sync_shortcuts(kernel, shortcuts, card_keys, not_free, &mut taken, false) else { return };
                    if updated {
                        changed();
                    }
                }
                continue;
            }
        };
        write_down(&news);
        let is_change = matches!(news, News::Plugins | News::Commands | News::Status { .. });
        if let Some(shortcuts) = shortcuts.filter(|_| is_change)
            && sync_shortcuts(kernel, shortcuts, card_keys, not_free, &mut taken, true).is_none()
        {
            return;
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
        let card_released = tell.clone();
        let tell = Mutex::new(tell);
        let home = setup.places.engine();
        let kernel = Arc::new(Kernel::new(Options {
            home: home.clone(),
            runner: setup.sandbox.clone(),
            tells: Arc::new(move |news| drop(tell.lock().unwrap_or_else(PoisonError::into_inner).send(Signal::News(news)))),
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
            ask: Box::new(move |found| dialog::ask_overwrite(Word::Name.text(lang), &backup::question(found, lang), lang)),
            reopen: Box::new(move || drop(reopens.unbounded_send(Event::Reopen(Reopen::Usual)))),
        };
        usable("backups", backup::serve(&kernel, setup.places.data.clone(), doors));
        usable("the data of the old version", old::serve(&kernel, secrets.as_ref()));
        let relay = usable("agent hooks", relay_setup(&setup.places, setup.safe, phones.clone()).and_then(|setup| system::relay(&kernel, setup)));
        let clipboard = blobs.clone().and_then(|blobs| usable("the clipboard", system::clipboard(&kernel, home.join("clipboard"), blobs)));
        usable("commands", system::plugins_with_windows(&kernel, blobs.clone(), setup.teller.windows.get().cloned()));
        let net = usable("the network", system::net(&kernel, AGENT, folder.clone(), blobs.clone(), secrets.clone()));
        if let Some(net) = &net {
            usable("links to phones", system::links(&kernel, net, places::phones()));
            net.set_proxy(proxy::route(
                &old::proxy(&setup.kept, secrets.as_ref()),
                secrets.as_ref(),
            ));
        }
        usable("the machine", system::machine(&kernel));
        let levels = system::Levels::default();
        if let Some(audio) = usable("sound", system::sound_in(&kernel, &levels, folder)) {
            let library = setup.chime.library();
            audio.set_library(move |name: &str| library.resolve(name));
            setup.chime.plays_on(audio);
        }
        if let Some(blobs) = &blobs {
            usable("microphone recording", system::record(&kernel, blobs.clone()));
            usable(
                "screen recording",
                system::screen_record(&kernel, home.join("recordings"), blobs.clone()),
            );
        }
        let screens = usable("screens", system::screen_keeping(&kernel, blobs.clone(), &levels));
        usable("pasting", system::paste(&kernel, leaves(setup.events.clone()), clipboard.clone()));
        usable("dragging", system::drag(&kernel, drags(setup.events.clone())));
        #[cfg(windows)]
        let covering: system::Covering = Arc::new(covered_screens);
        #[cfg(target_os = "macos")]
        let covering = asked_on(Arc::clone(&setup.main));
        usable("windows and programs", system::desktop_with(&kernel, Some(covering.clone())));
        let shell = usable("the desktop shell", system::integration(&kernel, root));
        if let Some(shell) = &shell {
            usable("checking file types again", system::withdraw_unfit_associations(&kernel, shell));
        }
        if let Some(shell) = shell.clone().filter(|_| cfg!(windows)) {
            usable("hiding the volume flyout again", levels.hide_with(shell).map_err(|error| error.to_string()));
        }
        let pressed = pressed(me.clone(), runtime.handle().clone(), setup.events.clone());
        let press = Arc::clone(&pressed);
        #[cfg(windows)]
        let shortcuts = system::input(&kernel, pressed, clipboard.clone(), Some(covering));
        #[cfg(target_os = "macos")]
        let shortcuts = system::input(&kernel, setup.main, pressed, clipboard.clone(), Some(covering));
        let shortcuts = usable("shortcuts", shortcuts);
        if let Some(shortcuts) = &shortcuts {
            setup.card_keys.on_release(move || drop(card_released.send(Signal::CardKeysReleased)));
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
        let developer = Developer::new(Some(Arc::clone(&kernel)), setup.kept.clone(), setup.notes);
        let (told_changes, told_events) = (Arc::clone(&setup.changed), setup.events.clone());
        std::thread::Builder::new().name("news".into()).spawn({
            let (teller, card_keys, changed, not_free, events) = (setup.teller, setup.card_keys, setup.changed, setup.not_free, setup.events);
            move || follow(&news, &teller, &me, shortcuts.as_ref(), &card_keys, (&*changed, &*not_free), &events)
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
        let page_events = told_events.clone();
        let page_changed: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            drop(page_events.unbounded_send(Event::PageProgram));
        });
        if setup.safe.is_none()
            && let Some(pages) = usable("native pages", PageProgram::open(&kernel, net.clone(), &setup.places.data, &setup.kept, runtime.handle(), page_changed)).flatten()
        {
            _ = setup.pages.set(pages);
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
        let engine = Self { rollback, market, speaks, kernel, shell, timer, relay, phones, clipboard, net, secrets, permissions, passing, press, runtime: Mutex::new(Some(runtime)), closed: AtomicBool::new(false), teller: developing, developer, changed: told_changes, events: told_events, refused: AtomicBool::new(false), safe: setup.safe.is_some() };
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
        if self.safe || asks.dev.is_empty() && asks.dev_failed.is_empty() {
            return;
        }
        if !takes_local(cfg!(debug_assertions), &self.developer) {
            if !self.refused.swap(true, Ordering::SeqCst) {
                drop(self.events.unbounded_send(Event::Offer(Told::NotDeveloping)));
            }
            return;
        }
        for note in &asks.dev_failed {
            match failure_in(Path::new(note)) {
                Ok(Some((plugin, said))) => {
                    self.developer.built(&plugin, &said);
                    self.teller.built(&plugin, Some(said));
                }
                Ok(None) => {}
                Err(error) => log::warn!("the build failure at {note} could not be read: {error}"),
            }
        }
        (self.changed)();
        let runtime = self.runtime.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(runtime) = &*runtime else { return };
        for folder in &asks.dev {
            let (developer, teller, folder) = (self.developer.clone(), self.teller.clone(), PathBuf::from(folder));
            let (changed, events) = (Arc::clone(&self.changed), self.events.clone());
            runtime.spawn(async move {
                let package = match Package::read(&folder) {
                    Ok(package) => package,
                    Err(error) => return log::warn!("{} was not installed: {error}", folder.display()),
                };
                match developer.take(&package, cfg!(debug_assertions)).await {
                    Ok(Taken::Loaded) => teller.built(&package.id, None),
                    Ok(Taken::Clashes { is_new: true }) => {
                        let title = package.manifest.title.clone();
                        drop(events.unbounded_send(Event::Offer(Told::Clashes { title })));
                    }
                    Ok(Taken::Clashes { is_new: false }) => {}
                    Err(error) => {
                        log::warn!("{} was not installed: {error}", folder.display());
                        teller.built(&package.id, Some(error));
                    }
                }
                changed();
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

    pub fn press_with(&self, plugin: &str, command: &str, input: Option<serde_json::Value>) {
        (self.press)(plugin, command, input);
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
mod tests;
