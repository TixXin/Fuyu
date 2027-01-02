use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock, Weak,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

use fuyu_api::{BoxFuture, Caller, Command, Failure, Parts, SignalKind, Surface, UserAct, Wire};
use serde_json::{Value, value::RawValue};
use tokio::{
    runtime::Handle,
    sync::{mpsc, oneshot},
    time::{Duration, Instant},
};

use crate::{
    Status, Tells,
    ahead::Ahead,
    board::Board,
    caught::caught,
    cause::Cause,
    hub::{Hub, Key, Publish},
    hunt::Hunting,
    kernel::Which,
    keys::Keys,
    ledger::Ledger,
    limits::Limits,
    lock, names,
    news::News,
    package::Package,
    paper::{Loaded, Paper},
    roster::{Holder, Roster},
    runner::Runner,
    store::{Store, Turns},
    system::{Sourced, Systems},
    trail::Trail,
    unit::{ActOrigin, Incoming, Msg},
};

pub(crate) const SYSTEM: &str = "";
pub(crate) const STATE: &str = "state.json";

#[derive(Default)]
pub(crate) struct Book {
    pub roster: Roster,
    pub keys: Keys,
    pub own_commands: Vec<(Arc<str>, Command)>,
    pub hunting: Hunting,
    pub packages: HashMap<Arc<str>, Arc<Package>>,
    pub units: HashMap<Arc<str>, UnitHandle>,
}

#[derive(Clone)]
pub(crate) struct UnitHandle {
    pub tx: mpsc::UnboundedSender<Msg>,
    pub status: Arc<Mutex<Status>>,
    pub slowed: Arc<AtomicBool>,
    pub gate: Arc<crate::install::Gate>,
    pub task: Arc<Mutex<Option<tokio::task::JoinHandle<()>>>>,
}

pub(crate) struct Shared {
    pub home: PathBuf,
    pub runner: Arc<dyn Runner>,
    pub tells: Tells,
    pub limits: Limits,
    pub locale: Mutex<String>,
    pub utc_offset_min: Box<dyn Fn() -> i32 + Send + Sync>,
    pub fallback: BTreeSet<String>,
    pub hub: Hub,
    pub board: Board,
    pub store: Arc<Store>,
    pub changes: Arc<tokio::sync::RwLock<()>>,
    pub closing: AtomicBool,
    pub trail: Trail,
    pub ledger: Ledger,
    pub records: AtomicBool,
    pub started: Mutex<Which>,
    pub hunting: tokio::sync::Mutex<()>,
    pub systems: Mutex<Systems>,
    pub ahead: Ahead,
    pub book: Mutex<Book>,
    pub runtime: Handle,
    pub setting: Mutex<()>,
    pub launched: Mutex<HashMap<Arc<str>, Arc<crate::copy::Run>>>,
    pub verify_market: OnceLock<crate::copy::Verify>,
    pub tickets: AtomicU64,
    pub me: Weak<Shared>,
}

pub(crate) struct CancelOnDrop {
    unit: mpsc::UnboundedSender<Msg>,
    ticket: u64,
    done: bool,
}

impl CancelOnDrop {
    pub fn new(unit: mpsc::UnboundedSender<Msg>, ticket: u64) -> Self {
        Self { unit, ticket, done: false }
    }

    pub fn answered(&mut self) {
        self.done = true;
    }
}

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        if !self.done {
            let _ = self.unit.send(Msg::CancelCall(self.ticket));
        }
    }
}

enum Provider {
    System(Arc<dyn Wire>),
    Plugin(mpsc::UnboundedSender<Msg>),
}

impl Shared {
    pub fn log_of(&self, plugin: &str) -> PathBuf {
        self.home.join("logs").join(format!("{plugin}.log"))
    }

    pub fn tell(&self, news: News) {
        let line = match &news {
            News::Log { plugin, line } => Some((plugin, line)),
            News::Trouble {
                plugin: Some(plugin),
                detail,
            } => Some((plugin, detail)),
            _ => None,
        };
        if let Some((plugin, line)) = line {
            let now = jiff::ZonedDateTime::now().strftime("%Y-%m-%d %H:%M:%S%.3f");
            self.store
                .append(self.log_of(plugin), &format!("{now} {line}"));
        }
        (self.tells)(news);
    }

    pub fn trouble(&self, plugin: Option<&Arc<str>>, detail: impl Into<String>) {
        self.tell(News::Trouble {
            plugin: plugin.cloned(),
            detail: detail.into(),
        });
    }

    pub fn kept(&self, plugin: &str, file: &str) -> PathBuf {
        self.home.join("kept").join(plugin).join(file)
    }

    pub fn hears_of_writes() -> (Arc<OnceLock<Weak<Self>>>, Turns) {
        let later: Arc<OnceLock<Weak<Self>>> = Arc::default();
        let hears = Arc::clone(&later);
        let turns = move |path: &Path, saved| {
            if let Some(shared) = hears.get().and_then(Weak::upgrade) {
                shared.state_saved(path, saved);
            }
        };
        (later, Arc::new(turns))
    }

    fn state_saved(&self, path: &Path, saved: bool) {
        let book = lock(&self.book);
        let unit = book
            .units
            .iter()
            .find(|(id, _)| self.kept(id, STATE) == path);
        if let Some((_, unit)) = unit {
            let _ = unit.tx.send(Msg::Saved(saved));
        }
    }

    pub fn data(&self, plugin: &str) -> PathBuf {
        self.home.join("data").join(plugin)
    }

    pub fn packages(&self) -> PathBuf {
        self.home.join("packages")
    }

    pub fn tapes(&self, plugin: &str) -> PathBuf {
        self.home.join("tapes").join(plugin)
    }

    pub fn trash(&self) -> PathBuf {
        self.home.join("trash")
    }

    pub fn snapshots(&self, plugin: &str) -> PathBuf {
        self.home.join("snapshots").join(plugin)
    }

    pub fn falls_back(&self, thing: &str) -> bool {
        self.fallback.contains(names::family(thing))
    }

    pub fn is_system(&self, service: &str) -> bool {
        lock(&self.systems).wires.contains_key(service)
    }

    fn provider(&self, service: &str) -> Result<Provider, Failure> {
        if let Some(wire) = lock(&self.systems).wires.get(service) {
            return Ok(Provider::System(Arc::clone(wire)));
        }
        let book = lock(&self.book);
        let off = |name: &str| {
            Failure::new(
                Failure::NOT_READY,
                format!("{service} needs {name}, which is off"),
            )
        };
        match book.roster.holder(service, self.falls_back(service)) {
            Holder::Nobody => Err(Failure::new(
                Failure::NOT_READY,
                format!("nothing provides {service}"),
            )),
            Holder::Vacant { was } => Err(off(&was)),
            Holder::Plugin(id) => {
                let package = book.packages.get(id.as_str()).ok_or_else(|| off(&id))?;
                if !package.manifest.provides.iter().any(|name| name == service) {
                    return Err(Failure::new(
                        Failure::NOT_READY,
                        format!("{id} does not provide {service}"),
                    ));
                }
                let unit = book.units.get(id.as_str()).ok_or_else(|| off(&id))?;
                if matches!(*lock(&unit.status), Status::Broken { .. } | Status::Waiting { .. } | Status::NotNeeded) {
                    return Err(off(&id));
                }
                Ok(Provider::Plugin(unit.tx.clone()))
            }
        }
    }

    pub fn holder(&self, thing: &str) -> Holder {
        lock(&self.book)
            .roster
            .holder(thing, self.falls_back(thing))
    }

    pub fn publisher(&self, service: &str) -> Option<Arc<str>> {
        if self.is_system(service) {
            return Some(Arc::from(SYSTEM));
        }
        match self.holder(service) {
            Holder::Plugin(id) => Some(Arc::from(id)),
            _ => None,
        }
    }

    pub fn call(
        &self,
        cause: Cause,
        service: &str,
        method: &str,
        body: Vec<u8>,
        parts: Parts,
    ) -> BoxFuture<'static, Result<Vec<u8>, Failure>> {
        let provider = match self.provider(service) {
            Ok(provider) => provider,
            Err(failure) => return Box::pin(std::future::ready(Err(failure))),
        };
        let (service, method) = (service.to_owned(), method.to_owned());
        let deadline = cause
            .deadline
            .unwrap_or_else(|| Instant::now() + self.limits.call);
        let ticket = self.tickets.fetch_add(1, Ordering::Relaxed);
        Box::pin(async move {
            let work: BoxFuture<'static, Result<Vec<u8>, Failure>> = match provider {
                Provider::System(wire) => {
                    let named = service.clone();
                    let work = cause.in_system(move |caller| async move {
                        wire.call(caller, &method, body, parts).await
                    });
                    Box::pin(async move {
                        caught(work).await.unwrap_or_else(|panic| {
                            Err(Failure::new("broken", format!("{named}: {panic}")))
                        })
                    })
                }
                Provider::Plugin(unit) => {
                    let (reply, answer) = oneshot::channel();
                    let incoming = Incoming {
                        ticket,
                        service: service.clone(),
                        method,
                        body,
                        cause: Cause { window: None, ..cause },
                        parts,
                        reply,
                        since: Instant::now(),
                    };
                    let gone = || Failure::new(Failure::PEER_GONE, "the provider went away");
                    let cancel = CancelOnDrop::new(unit.clone(), ticket);
                    let sent = unit.send(Msg::Call(incoming)).is_ok();
                    Box::pin(async move {
                        let mut cancel = cancel;
                        let answer = if sent {
                            answer.await.unwrap_or_else(|_| Err(gone()))
                        } else {
                            Err(gone())
                        };
                        cancel.answered();
                        answer
                    })
                }
            };
            tokio::time::timeout_at(deadline, work)
                .await
                .unwrap_or_else(|_| {
                    Err(Failure::new(
                        Failure::TIMEOUT,
                        format!("{service} did not answer in time"),
                    ))
                })
        })
    }

    pub fn nudge(&self, plugins: Vec<Arc<str>>) {
        let book = lock(&self.book);
        for plugin in plugins {
            if let Some(unit) = book.units.get(&plugin) {
                let _ = unit.tx.send(Msg::Nudge);
            }
        }
    }

    pub fn send(&self, plugin: &str, msg: Msg) -> bool {
        lock(&self.book)
            .units
            .get(plugin)
            .is_some_and(|unit| unit.tx.send(msg).is_ok())
    }

    pub fn press_from(
        &self, plugin: &str, surface: Surface, act: UserAct, seal: String, source: crate::WindowSource,
    ) {
        let book = lock(&self.book);
        let Some(unit) = book.units.get(plugin) else { return };
        let Some(package) = book.packages.get(plugin) else { return };
        if !book.roster.on(plugin) {
            return;
        }
        let origin = ActOrigin::window(package, source);
        let _ = unit.tx.send(Msg::Act { surface, act, seal, origin: Some(origin) });
    }

    pub fn send_answer(self: &Arc<Self>, plugin: &str, pending: crate::board::PendingAnswer) {
        let Ok(book) = self.book.try_lock() else {
            let (shared, plugin) = (self.clone(), plugin.to_owned());
            self.runtime.spawn(async move {
                shared.send(&plugin, Msg::BannerAnswer(pending));
            });
            return;
        };
        if let Some(unit) = book.units.get(plugin) {
            let _ = unit.tx.send(Msg::BannerAnswer(pending));
        }
    }

    pub fn publish(&self, key: &Key, publish: Publish) {
        let provider = Arc::clone(publish.provider);
        match self.hub.publish(key, publish) {
            Ok(nudged) => self.nudge(nudged),
            Err(Some(refusal)) => self.trouble(Some(&provider), refusal),
            Err(None) => {}
        }
    }

    pub fn key(
        &self,
        plugin: Option<&Arc<str>>,
        service: &str,
        signal: &str,
        param: &str,
    ) -> Result<(Key, Option<Sourced>), Failure> {
        let (known, sourced) = {
            let systems = lock(&self.systems);
            let sourced = systems
                .sources
                .iter()
                .find(|((name, other), _)| *name == service && *other == signal);
            (
                systems.wires.contains_key(service),
                sourced.map(|(_, sourced)| sourced.clone()),
            )
        };
        if known && sourced.is_none() {
            return Err(Failure::new(
                Failure::NO_METHOD,
                format!("{service} has no signal {signal}"),
            ));
        }
        let mut param: Value = serde_json::from_str(param)
            .map_err(|error| Failure::new(Failure::BAD_PARAMS, error.to_string()))?;
        param.sort_all_objects();
        let key = Key {
            service: service.into(),
            signal: signal.into(),
            param: param.to_string().into(),
            owner: sourced
                .as_ref()
                .filter(|sourced| sourced.own)
                .and(plugin.cloned()),
        };
        Ok((key, sourced))
    }

    pub fn begin(&self, key: &Key, sourced: &Sourced) {
        let (me, to, sourced) = (self.me.clone(), key.clone(), sourced.clone());
        self.hub.start_source(key, move |generation| {
            tokio::spawn(Self::follow(me, to, sourced, generation)).abort_handle()
        });
    }

    async fn follow(me: Weak<Self>, key: Key, sourced: Sourced, mut generation: u64) {
        let mut delay = Duration::from_secs(1);
        loop {
            let caller = key.owner.as_ref().map(Caller::of).unwrap_or_default();
            let parts = Self::parts(&me, &key, &sourced, generation);
            let started = Instant::now();
            let work = async { (sourced.start)(caller, key.param.as_bytes(), parts)?.await };
            let failure = match caught(work).await {
                Ok(Ok(())) => Failure::new(Failure::PEER_GONE, "the subscription ended"),
                Ok(Err(failure)) => failure,
                Err(panic) => Failure::new("broken", panic),
            };
            let retrying = !matches!(
                failure.code.as_str(),
                Failure::BAD_PARAMS
                    | Failure::NO_METHOD
                    | Failure::UNSUPPORTED
                    | Failure::NOT_FOUND
                    | "gone"
            );
            {
                let Some(shared) = me.upgrade() else { return };
                let Some(plugins) = shared.hub.source_ended(&key, generation, failure, retrying) else {
                    return;
                };
                shared.nudge(plugins);
            }
            if !retrying {
                return;
            }
            if started.elapsed() >= Duration::from_secs(30) {
                delay = Duration::from_secs(1);
            }
            tokio::time::sleep(delay).await;
            delay = (delay * 2).min(Duration::from_secs(30));
            let Some(next) = me.upgrade().and_then(|shared| shared.hub.reconnect(&key, generation)) else {
                return;
            };
            generation = next;
        }
    }

    fn parts(me: &Weak<Self>, key: &Key, sourced: &Sourced, generation: u64) -> Parts {
        let (kind, by_user) = (sourced.kind, sourced.by_user);
        let (me, to) = (me.clone(), key.clone());
        Parts::confirming(move |body, confirm| {
            let Some(shared) = me.upgrade() else { return };
            match String::from_utf8(body).map(RawValue::from_string) {
                Ok(Ok(body)) => {
                    let provider = Arc::from(SYSTEM);
                    shared.publish(
                        &to,
                        Publish {
                            provider: &provider,
                            source: Some(generation),
                            confirm,
                            active: true,
                            kind,
                            path: Vec::new(),
                            body: body.into(),
                            by_user,
                        },
                    );
                }
                _ => shared.trouble(
                    None,
                    format!("{} sent something that is not JSON", to.service),
                ),
            }
        })
    }

    pub fn wake(&self, id: &Arc<str>) {
        let package = lock(&self.book).packages.get(id).cloned();
        let (Some(package), Some(unit)) = (package, self.unit(id)) else {
            return;
        };
        if package.code.is_some() && !self.runner.available(package.manifest.runtime) {
            {
                let mut book = lock(&self.book);
                book.roster.suspended.remove(&**id);
                book.roster.missing_runtime.insert(id.to_string());
            }
            let status = Status::Broken { why: Status::NODE_UNAVAILABLE.into() };
            lock(&unit.status).clone_from(&status);
            self.tell(News::Status { plugin: Arc::clone(id), status });
            self.holder_changed();
            return;
        }
        {
            let mut book = lock(&self.book);
            book.roster.missing_runtime.remove(&**id);
            book.roster.suspended.remove(&**id);
        }
        if !self.is_needed(&package) {
            *lock(&unit.status) = Status::NotNeeded;
            self.holder_changed();
            return;
        }
        self.listen_ahead();
        let _ = unit.tx.send(Msg::On {
            package,
            start: true,
        });
        self.holder_changed();
    }

    pub fn settings_of(&self, plugin: &str) -> io::Result<BTreeMap<String, Value>> {
        let _one_at_a_time = lock(&self.setting);
        self.settings_paper(plugin).map(|(_, set)| set)
    }

    pub fn settings_paper(&self, plugin: &str) -> io::Result<(Paper, BTreeMap<String, Value>)> {
        let path = self.kept(plugin, "settings.json");
        let (paper, set, loaded) = Paper::open::<BTreeMap<String, Value>>(path);
        match loaded {
            Loaded::Unreadable { error } => return Err(io::Error::other(error)),
            Loaded::Remembered { broken } => {
                self.trouble(
                    Some(&Arc::from(plugin)),
                    format!("its settings were damaged ({broken}), so the last good ones are used"),
                );
                paper.save(&serde_json::to_vec_pretty(&set)?)?;
            }
            Loaded::Fresh | Loaded::Whole | Loaded::Partly { .. } => {}
        }
        Ok((paper, set))
    }

    pub fn signal_kind(sourced: Option<&Sourced>, asked: SignalKind) -> SignalKind {
        sourced.map_or(asked, |sourced| sourced.kind)
    }

    pub fn same_unit(&self, id: &str, unit: &UnitHandle) -> bool {
        lock(&self.book)
            .units
            .get(id)
            .is_some_and(|now| now.tx.same_channel(&unit.tx))
    }

    pub fn should_try(&self, id: &str, target: &Package, was_updating: bool, keep_off: bool) -> bool {
        if keep_off {
            return false;
        }
        if was_updating {
            return true;
        }
        let can_enable = {
            let book = lock(&self.book);
            !book.roster.paused.contains(id)
                && book.roster.plugins.get(id).is_some_and(|entry| {
                    entry.off.is_none() || matches!(entry.off, Some(crate::roster::Why::Faults { .. }))
                })
                && !(book.roster.missing_runtime.contains(id)
                    && target.code.is_some()
                    && !self.runner.available(target.manifest.runtime))
        };
        can_enable && self.is_needed(target)
    }
}

#[cfg(test)]
mod window_tests {
    use super::*;
    use crate::{KernelRef, Patience, WindowIdentity, WindowSource, fake::{World, plain, quiet}};
    use fuyu_api::{Frame, Inbound, service, view::Action};
    use tokio::time::timeout;

    const FROM: &str = "@sample/source";
    const TO: &str = "@sample/target";
    const LIMIT: Duration = Duration::from_secs(5);

    #[tokio::test]
    async fn a_queued_action_cannot_cross_packages_but_a_closed_window_still_delivers_its_action() {
        let world = World::new();
        world.fakes.script("quiet", quiet);
        world.install(FROM, "quiet", "").await;
        world.up(FROM).await;
        let (stopping, stopped) = oneshot::channel();
        let (resume, wait) = oneshot::channel();
        *lock(&world.fakes.stopping) = Some(Box::pin(async move {
            stopping.send(()).unwrap();
            wait.await.unwrap();
        }));
        let folder = world.package(FROM, "2.0.0", "quiet", "");
        let window = WindowIdentity::new();
        let press = |name: &str| world.kernel.act_from(
            FROM, Surface::page("p"), UserAct::new(Action::of(&name)), window.source(),
        );
        let update = world.kernel.install(folder, false, Patience::User);
        let during = async {
            timeout(LIMIT, stopped).await.unwrap().unwrap();
            press("previous");
            resume.send(()).unwrap();
        };
        let (updated, ()) = tokio::join!(update, during);
        updated.unwrap();
        world.up(FROM).await;
        press("current");
        drop(window);
        world.kernel.render(FROM, Surface::page("p"), Frame::default()).await.unwrap();
        assert_eq!(world.heard(FROM, "previous"), 0);
        assert_eq!(world.heard(FROM, "current"), 1);
        world.kernel.close().await;
    }

    service! {
        trait Relay as RelayV1 = "relay/v1" {
            async fn forward(()) -> ();
            async fn record(()) -> ();
        }
    }

    struct RelayHost(KernelRef, mpsc::UnboundedSender<(Caller, Option<WindowSource>)>);

    impl Relay for RelayHost {
        fn forward(&self, caller: Caller, (): ()) -> BoxFuture<'_, Result<(), Failure>> {
            Box::pin(async move {
                self.0.upgrade().unwrap().command_from(TO, "accept", caller).await
            })
        }

        fn record(&self, caller: Caller, (): ()) -> BoxFuture<'_, Result<(), Failure>> {
            self.1.send((caller, WindowSource::current())).unwrap();
            Box::pin(async { Ok(()) })
        }
    }

    #[tokio::test(start_paused = true)]
    async fn forwarded_services_commands_and_menu_items_have_no_direct_window() {
        let world = World::new();
        let (tx, mut rx) = mpsc::unbounded_channel();
        world.kernel.system("relay", |_| {}, |ctx| {
            ctx.provide::<RelayV1>(Arc::new(RelayHost(world.kernel.downgrade(), tx)));
            Ok(())
        }).unwrap();
        world.fakes.script("source", || plain(&[], |message, out| {
            if let Inbound::Act { seq, .. } = message {
                out.call("target/v1", "accept", Value::Null, Some(*seq));
                out.call("relay/v1", "forward", Value::Null, Some(*seq));
            }
            Ok(())
        }));
        world.fakes.script("target", || plain(&["target/v1"], |message, out| {
            if let Inbound::Command { id, .. } | Inbound::Call { id, .. } = message {
                out.call("relay/v1", "record", Value::Null, Some(*id));
                out.done(*id, Value::Null);
            }
            Ok(())
        }));
        let target = r#"provides = ["target/v1"]
commands = [{ id = "accept", title = { zh = "接收", en = "Accept" } }]"#;
        world.install(TO, "target", target).await;
        world.install(FROM, "source", "").await;
        world.up(FROM).await;
        world.up(TO).await;
        let window = WindowIdentity::new();
        world.kernel.press_from(FROM, Surface::page("p"), UserAct::default(), "pick".into(), window.source());
        for _ in 0..2 {
            let (caller, source) = timeout(LIMIT, rx.recv()).await.unwrap().unwrap();
            assert_eq!(caller.path, [Arc::<str>::from(FROM), Arc::from(TO)]);
            assert!(caller.by_user && caller.click.is_none() && source.is_none());
        }
        world.kernel.command(TO, "accept", None).await.unwrap();
        let (caller, source) = timeout(LIMIT, rx.recv()).await.unwrap().unwrap();
        assert_eq!(caller.path, [Arc::<str>::from(TO)]);
        assert!(caller.by_user && caller.click.is_none() && source.is_none());
        world.kernel.close().await;
    }
}
