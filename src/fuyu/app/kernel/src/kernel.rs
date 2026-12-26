use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use fuyu_api::{
    BoxFuture, Caller, Command, Contract, Failure, Frame, Manifest, Parts, PluginRuntime, Point,
    Signal, Surface, UserAct, Wire, decode, encode, method_budget_ms,
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, value::RawValue};
use tokio::{
    runtime::Handle,
    sync::oneshot::{self, error::TryRecvError},
    time::Instant,
};

use crate::{
    ahead::Ahead,
    board::{Board, Placed},
    cause::Cause,
    hub::{Hub, Key},
    hunt::Hunting,
    install::Snapshot,
    keys::{Brought, Keys, Listed, same_key},
    ledger::{Ledger, Undo},
    limits::Limits,
    lock,
    news::{News, Tells},
    package::Package,
    roster::{Holder, Roster, Why},
    runner::Runner,
    shared::{Book, CancelOnDrop, Shared},
    source::Source,
    store::Store,
    system::{Ctx, Systems},
    trail::{Trace, Trail},
    unit::{Ask, Msg, Question, Status},
    within::within,
};

const WIN_V_SETTING: &str = "win_v_setting";
const SLOW: Duration = Duration::from_millis(500);

fn slow(what: &str) -> String {
    format!(
        "Fuyu is closing and {what} takes longer than {} ms",
        SLOW.as_millis()
    )
}

async fn all_of<T>(resting: &mut Vec<(Arc<str>, oneshot::Receiver<T>)>) {
    while let Some((_, rested)) = resting.last_mut() {
        let _ = rested.await;
        resting.pop();
    }
}

pub struct Options {
    pub home: PathBuf,
    pub runner: Arc<dyn Runner>,
    pub tells: Tells,
    pub locale: String,
    pub utc_offset_min: Box<dyn Fn() -> i32 + Send + Sync>,
    pub fallback: BTreeSet<String>,
    pub limits: Limits,
    pub runtime: Handle,
}

#[derive(Debug, Clone)]
pub struct Plugin {
    pub runtime: PluginRuntime,
    pub id: Arc<str>,
    pub version: String,
    pub official: bool,
    pub source: Source,
    pub since: u64,
    pub manifest: Option<Arc<Manifest>>,
    pub folder: PathBuf,
    pub status: Status,
    pub slowed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    All,
    Official,
    OfficialBefore,
    Nothing,
}

const SETTINGS_LIMIT: usize = 512 << 10;

pub struct Kernel(pub(crate) Arc<Shared>);

struct Wired {
    shared: Arc<Shared>,
    service: &'static str,
    within: &'static [(&'static str, u32)],
}

impl Wire for Wired {
    fn call<'a>(
        &'a self,
        caller: Caller,
        method: &'a str,
        body: Vec<u8>,
        parts: Parts,
    ) -> BoxFuture<'a, Result<Vec<u8>, Failure>> {
        let runtime = self.shared.runtime.clone();
        let _here = runtime.enter();
        let budget = method_budget_ms(self.within, method)
            .map_or(self.shared.limits.call, |ms| Duration::from_millis(ms.into()));
        let cause = Cause {
            path: caller.path,
            deadline: Some(Instant::now() + budget),
            by_user: caller.by_user.then(Instant::now),
            click: caller.click,
        };
        let call = self.shared.call(cause, self.service, method, body, parts);
        Box::pin(within(&runtime, call))
    }
}

pub struct Listening {
    shared: Arc<Shared>,
    key: Key,
    number: u64,
}

impl Drop for Listening {
    fn drop(&mut self) {
        self.shared.hub.stop_listening(&self.key, self.number);
    }
}

impl Kernel {
    pub fn new(options: Options) -> Self {
        let _here = options.runtime.enter();
        let (roster, loaded) = Roster::load(options.home.join("roster.json"));
        let (keys, keys_loaded) = Keys::load(options.home.join("keys.json"));
        let (hunting, hunt_loaded) = Hunting::load(options.home.join("hunt.json"));
        let (ledger, ledger_loaded) = Ledger::load(options.home.join("undo.json"));
        let tells = Arc::clone(&options.tells);
        let complains = Arc::clone(&tells);
        let (later, turns) = Shared::hears_of_writes();
        let store = Arc::new(Store::new(
            options.limits.save_after,
            Arc::new(move |path, error| {
                complains(News::Trouble {
                    plugin: None,
                    detail: format!("{} could not be written: {error}", path.display()),
                })
            }),
            turns,
        ));
        let trail = Trail::new(options.home.join("trail"), Arc::clone(&store));
        let shared = Arc::new_cyclic(|me| Shared {
            hub: Hub::new(options.limits.clone()),
            home: options.home,
            runner: options.runner,
            tells: options.tells,
            limits: options.limits,
            locale: Mutex::new(options.locale),
            utc_offset_min: options.utc_offset_min,
            fallback: options.fallback,
            board: Board::default(),
            store,
            changes: Arc::default(),
            trail,
            ledger,
            records: AtomicBool::new(false),
            started: Mutex::new(Which::All),
            hunting: tokio::sync::Mutex::default(),
            systems: Mutex::new(Systems::default()),
            ahead: Ahead::default(),
            book: Mutex::new(Book {
                roster,
                keys,
                hunting,
                ..Book::default()
            }),
            runtime: options.runtime.clone(),
            setting: Mutex::new(()),
            launched: Mutex::default(),
            tickets: AtomicU64::new(1),
            me: me.clone(),
        });
        let _ = later.set(Arc::downgrade(&shared));
        let troubles = [
            loaded.trouble("the list of plugins"),
            keys_loaded.trouble("the list of shortcuts"),
            hunt_loaded.trouble("the search for a bad plugin"),
            ledger_loaded.trouble("the list of what is to be put back"),
        ];
        for detail in troubles.into_iter().flatten() {
            shared.trouble(None, detail);
        }
        Self(shared)
    }

    pub fn system(
        &self,
        name: &str,
        release: impl Fn(&str) + Send + Sync + 'static,
        start: impl FnOnce(&mut Ctx) -> Result<(), String>,
    ) -> Result<(), String> {
        let release = move |plugin: &str| {
            release(plugin);
            Ok(())
        };
        self.system_with_result(name, release, start)
    }

    pub async fn start(&self, which: Which) {
        within(&self.0.runtime, self.start_all(which)).await;
    }

    async fn start_all(&self, which: Which) {
        *lock(&self.0.started) = which;
        self.0.finish_interrupted().await;
        self.0.put_back(None, Undo::UntilStopped).await;
        let trash = self.0.trash();
        let staging = self.0.packages().join(".staging");
        let trail = self.0.home.join("trail");
        let tapes = self.0.home.join("tapes");
        let _ = tokio::task::spawn_blocking(move || {
            Trail::forget_old(&trail);
            crate::tapes::tidy_all(&tapes);
            (
                std::fs::remove_dir_all(trash),
                std::fs::remove_dir_all(staging),
            )
        })
        .await;
        let entries: Vec<(Arc<str>, crate::roster::Entry)> = lock(&self.0.book)
            .roster
            .plugins
            .iter()
            .map(|(id, entry)| (Arc::from(id.as_str()), entry.clone()))
            .collect();
        let mut on = Vec::new();
        let hunted = {
            let book = lock(&self.0.book);
            book.hunting
                .now()
                .map_or_else(Vec::new, |hunt| hunt.paused.clone())
        };
        for (id, entry) in entries {
            if entry.updating.is_some() {
                continue;
            }
            let read = Package::installed(&self.0.packages().join(&entry.folder), &id, entry.runtime);
            let Some(unit) = self.0.unit(&id) else { return };
            match read {
                Ok(package) => {
                    lock(&self.0.book)
                        .packages
                        .insert(Arc::clone(&id), Arc::new(package));
                    let wanted = match which {
                        Which::All => true,
                        Which::Official | Which::OfficialBefore => entry.official,
                        Which::Nothing => false,
                    };
                    match entry.off {
                        None if wanted && !hunted.iter().any(|hunted| **hunted == *id) => {
                            on.push(id)
                        }
                        None => {
                            lock(&self.0.book).roster.paused.insert(id.to_string());
                            *lock(&unit.status) = Status::Off {
                                why: Some(Why::Paused),
                            };
                        }
                        off => {
                            let status = Status::Off { why: off };
                            lock(&unit.status).clone_from(&status);
                            self.0.tell(News::Status { plugin: id, status });
                        }
                    }
                }
                Err(why) => {
                    *lock(&unit.status) = Status::Broken { why: why.clone() };
                    self.0
                        .trouble(Some(&id), format!("it cannot be read: {why}"));
                }
            }
        }
        if which == Which::OfficialBefore {
            for id in &on {
                self.0.go_before(id).await;
            }
        }
        for id in on {
            self.0.wake(&id);
        }
        self.0.tell(News::Plugins);
    }

    pub async fn close(&self) {
        within(&self.0.runtime, self.close_all()).await;
    }

    async fn close_all(&self) {
        let units = lock(&self.0.book).units.clone();
        let mut resting = Vec::new();
        for (id, unit) in &units {
            let (done, rested) = oneshot::channel();
            if unit.tx.send(Msg::Close { done }).is_ok() {
                resting.push((Arc::clone(id), rested));
            }
        }
        if tokio::time::timeout(SLOW, all_of(&mut resting))
            .await
            .is_err()
        {
            resting.retain_mut(|(_, rested)| matches!(rested.try_recv(), Err(TryRecvError::Empty)));
            for (id, _) in &resting {
                self.0.trouble(Some(id), slow("its stop"));
            }
            let _ = tokio::time::timeout(self.0.limits.stop, all_of(&mut resting)).await;
        }
        for unit in units.values() {
            let _ = unit.tx.send(Msg::Quit);
        }
        for id in units.keys() {
            self.0.runner.wait_stopped(id).await;
        }
        let kept = "writing down what plugins keep";
        self.watched(kept, self.0.store.flush()).await;
        let put_back = self.0.put_back(None, Undo::UntilStopped);
        self.watched("putting back what plugins changed", put_back)
            .await;
        self.watched(kept, self.0.store.flush()).await;
    }

    async fn watched(&self, what: &str, work: impl Future<Output = ()>) {
        let mut work = std::pin::pin!(work);
        if tokio::time::timeout(SLOW, &mut work).await.is_err() {
            self.0.trouble(None, slow(what));
            work.await;
        }
    }

    pub async fn prepare_backup(&self) -> Result<Option<tokio::sync::OwnedRwLockWriteGuard<()>>, String> {
        let Ok(held) = Arc::clone(&self.0.changes).try_write_owned() else {
            return Ok(None);
        };
        within(&self.0.runtime, self.0.store.flush_checked()).await?;
        Ok(Some(held))
    }

    pub fn plugins(&self) -> Vec<Plugin> {
        let book = lock(&self.0.book);
        let mut all: Vec<Plugin> = book
            .roster
            .plugins
            .iter()
            .map(|(id, entry)| Plugin {
                id: Arc::from(id.as_str()),
                runtime: entry.runtime,
                version: entry.version.clone(),
                official: entry.official,
                source: entry.source(),
                since: entry.since,
                manifest: book
                    .packages
                    .get(id.as_str())
                    .map(|package| Arc::clone(&package.manifest)),
                folder: self.0.packages().join(&entry.folder),
                status: book
                    .units
                    .get(id.as_str())
                    .map_or(Status::Off { why: None }, |unit| lock(&unit.status).clone()),
                slowed: book
                    .units
                    .get(id.as_str())
                    .is_some_and(|unit| unit.slowed.load(Ordering::Relaxed)),
            })
            .collect();
        all.sort_by(|a, b| (a.since, &a.id).cmp(&(b.since, &b.id)));
        all
    }

    pub fn disabled_plugins(&self) -> BTreeSet<String> {
        let book = lock(&self.0.book);
        book.roster
            .plugins
            .iter()
            .filter(|(_, entry)| entry.off.is_some())
            .map(|(id, _)| id.clone())
            .collect()
    }

    pub fn status(&self, plugin: &str) -> Option<Status> {
        self.0.status(plugin)
    }

    pub async fn uninstall(&self, plugin: &str, keep_data: bool) -> Result<(), String> {
        let id: Arc<str> = plugin.into();
        self.steadily(move |shared| async move { shared.uninstall(&id, keep_data).await })
            .await
    }

    pub async fn go_back_to(&self, plugin: &str, snapshot: &str) -> Result<(), String> {
        let (id, name): (Arc<str>, _) = (plugin.into(), snapshot.to_owned());
        self.steadily(move |shared| async move { shared.go_back_to(&id, &name).await })
            .await
    }

    pub fn record(&self, always: bool) {
        self.0.records.store(always, Ordering::Relaxed);
    }

    pub fn tapes(&self, plugin: &str) -> Vec<PathBuf> {
        if !crate::is_plugin_id(plugin) {
            return Vec::new();
        }
        crate::tapes::kept(&self.0.tapes(plugin))
    }

    pub fn trail(&self) -> Trail {
        self.0.trail.clone()
    }

    pub fn ledger(&self) -> Ledger {
        self.0.ledger.clone()
    }

    pub async fn put_everything_back(&self) {
        within(&self.0.runtime, self.0.put_back(None, Undo::Everything)).await;
    }

    pub fn traces(&self, plugin: &str) -> Vec<Trace> {
        self.0.trail.of(plugin)
    }

    pub async fn log(&self, plugin: &str) -> String {
        if !crate::is_plugin_id(plugin) {
            return String::new();
        }
        within(&self.0.runtime, self.0.store.flush()).await;
        let path = self.0.log_of(plugin);
        [path.with_extension("old.log"), path]
            .iter()
            .filter_map(|path| std::fs::read(path).ok())
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .collect()
    }

    pub fn snapshots(&self, plugin: &str) -> Vec<Snapshot> {
        self.0.list_snapshots(plugin)
    }

    pub(crate) async fn steadily<T, F>(
        &self,
        work: impl FnOnce(Arc<Shared>) -> F,
    ) -> Result<T, String>
    where
        T: Send + 'static,
        F: Future<Output = Result<T, String>> + Send + 'static,
    {
        let runtime = &self.0.runtime;
        runtime
            .spawn(work(Arc::clone(&self.0)))
            .await
            .map_err(|error| error.to_string())?
    }

    pub fn offers(&self, contract: &str) -> bool {
        Point::ALL.iter().any(|point| point.name() == contract)
            || lock(&self.0.systems).wires.contains_key(contract)
    }

    pub async fn turn_off(&self, plugin: &str, why: Why) -> Result<(), String> {
        let id: Arc<str> = plugin.into();
        self.steadily(move |shared| async move {
            let unit = shared.unit(&id).ok_or("Fuyu is closing")?;
            let _one_at_a_time = unit.gate.lock_owned().await;
            let undo = Undo::after(Some(&why));
            let there = lock(&shared.book)
                .roster
                .change(|roster| roster.turn_off(&id, why.clone()));
            if !there.map_err(|error| error.to_string())? {
                return Err(format!("{id} is not installed"));
            }
            let released = shared
                .ask_unit(&id, |done| Msg::Off {
                    why: Some(why),
                    done,
                })
                .await?;
            shared.put_back(Some(&id), undo).await;
            shared.holder_changed();
            released
        })
        .await
    }

    pub fn holder(&self, thing: &str) -> Holder {
        self.0.holder(thing)
    }

    pub fn holders(&self, thing: &str) -> Vec<String> {
        lock(&self.0.book).roster.holders(thing).to_vec()
    }

    pub fn choose(&self, thing: &str, plugin: &str) -> Result<(), String> {
        let chosen = lock(&self.0.book)
            .roster
            .change(|roster| roster.choose(thing, plugin));
        if !chosen.map_err(|error| error.to_string())? {
            return Err(format!("{plugin} cannot stand in for {thing}"));
        }
        self.0.holder_changed();
        self.0.tell(News::Plugins);
        Ok(())
    }

    pub fn service<C: Contract>(&self) -> Arc<C::Api> {
        C::proxy(Arc::new(Wired {
            shared: Arc::clone(&self.0),
            service: C::NAME,
            within: C::WITHIN,
        }))
    }

    pub fn call(
        &self,
        service: &str,
        method: &str,
        body: Vec<u8>,
        limit: Duration,
    ) -> BoxFuture<'static, Result<Vec<u8>, Failure>> {
        let _here = self.0.runtime.enter();
        let cause = Cause::default().until(Instant::now() + limit);
        let call = self.0.call(cause, service, method, body, Parts::default());
        Box::pin(within(&self.0.runtime, call))
    }

    pub fn listen<P: Serialize, T: DeserializeOwned + 'static>(
        &self,
        signal: Signal<P, T>,
        param: &P,
        hears: impl Fn(T) + Send + Sync + 'static,
    ) -> Result<Listening, Failure> {
        let _here = self.0.runtime.enter();
        let param = String::from_utf8_lossy(&encode(param)?).into_owned();
        let (key, sourced) = self.0.key(None, signal.service, signal.name, &param)?;
        let hears = Arc::new(move |body: &RawValue| {
            if let Ok(value) = decode(body.get().as_bytes()) {
                hears(value);
            }
        });
        let now = self.0.publisher(signal.service);
        let (number, first) = self.0.hub.listen(&key, signal.kind, now.as_deref(), hears);
        if let Some(sourced) = sourced.filter(|_| first) {
            self.0.begin(&key, &sourced);
        }
        Ok(Listening {
            shared: Arc::clone(&self.0),
            key,
            number,
        })
    }

    pub fn commands(&self) -> Vec<Listed> {
        let book = lock(&self.0.book);
        let mut on: Vec<_> = book
            .roster
            .plugins
            .iter()
            .filter(|(id, _)| book.roster.on(id))
            .filter_map(|(id, entry)| Some((entry.since, book.packages.get_key_value(&**id)?)))
            .filter(|(_, (id, _))| {
                let unit = book.units.get(*id);
                !unit.is_some_and(|unit| matches!(*lock(&unit.status), Status::NotNeeded))
            })
            .collect();
        on.sort_by_key(|(since, (id, _))| (*since, Arc::clone(id)));
        let commands = on.into_iter().flat_map(|(_, (id, package))| {
            let commands = package.manifest.commands.iter().cloned();
            commands.map(|command| (Arc::clone(id), command))
        });
        let own = book.own_commands.iter().cloned();
        let mut all = book.keys.list(own.chain(commands));
        drop(book);
        for listed in &mut all {
            listed.on_win_v = cfg!(windows) && self.takes_win_v(listed);
        }
        all
    }

    fn takes_win_v(&self, listed: &Listed) -> bool {
        let wanted = listed.command.extra.get(WIN_V_SETTING).and_then(Value::as_str);
        let on = wanted.and_then(|key| self.settings(&listed.plugin).ok()?.get(key)?.as_bool());
        on.unwrap_or(false)
    }

    pub fn set_own_commands(&self, owner: &str, commands: Vec<Command>) {
        let owner: Arc<str> = owner.into();
        let own = commands.into_iter();
        let own = own.map(|command| (Arc::clone(&owner), command));
        lock(&self.0.book).own_commands = own.collect();
        self.0.commands_changed();
    }

    pub fn set_usual_keys(&self, usual: fn(&str) -> String) {
        lock(&self.0.book).keys.usual(usual);
        self.0.commands_changed();
    }

    pub fn set_key(&self, plugin: &str, command: &str, key: Option<&str>) -> Result<(), String> {
        if let Some(key) = key.filter(|key| !key.is_empty())
            && same_key(key).is_none()
        {
            return Err(format!("{key} is not a shortcut"));
        }
        let set = lock(&self.0.book).keys.set(plugin, command, key);
        set.map_err(|error| error.to_string())?;
        self.0.commands_changed();
        Ok(())
    }

    pub fn key_brought(&self, plugin: &str, command: &str) -> bool {
        lock(&self.0.book).keys.brought(plugin, command)
    }

    pub fn bring_keys(&self, old: &[Brought]) -> Result<usize, String> {
        let moved = lock(&self.0.book).keys.bring(old);
        let moved = moved.map_err(|error| error.to_string())?;
        self.0.commands_changed();
        Ok(moved)
    }

    pub fn prefer_key(&self, plugin: &str, command: &str) -> Result<(), String> {
        let all = self.commands();
        let of = |listed: &&Listed| &*listed.plugin == plugin && listed.command.id == command;
        let key = all.iter().find(of).and_then(|listed| listed.key.as_deref());
        let key = key
            .and_then(same_key)
            .ok_or_else(|| format!("{plugin} {command} has no shortcut"))?;
        let chosen = lock(&self.0.book).keys.choose(key, plugin, command);
        chosen.map_err(|error| error.to_string())?;
        self.0.commands_changed();
        Ok(())
    }

    pub fn placed(&self, point: Point) -> Vec<Placed> {
        self.0.board.at(point)
    }

    async fn question(&self, plugin: &str, question: Question) -> Result<Vec<u8>, Failure> {
        let (reply, answer) = oneshot::channel();
        let ticket = self.0.tickets.fetch_add(1, Ordering::Relaxed);
        let unit = lock(&self.0.book).units.get(plugin).map(|unit| unit.tx.clone());
        let missing = || Failure::new(Failure::NOT_READY, format!("{plugin} is not installed"));
        let unit = unit.ok_or_else(missing)?;
        unit.send(Msg::Ask(Ask {
            ticket,
            question,
            reply,
            since: Instant::now(),
        }))
        .map_err(|_| missing())?;
        let mut cancel = CancelOnDrop::new(unit, ticket);
        let limit = self.0.limits.ask;
        let answer = async { tokio::time::timeout(limit, answer).await };
        match within(&self.0.runtime, answer).await {
            Ok(answer) => {
                cancel.answered();
                answer.unwrap_or_else(|_| {
                    Err(Failure::new(
                        Failure::PEER_GONE,
                        format!("{plugin} went away"),
                    ))
                })
            }
            Err(_) => Err(Failure::new(
                Failure::TIMEOUT,
                format!("{plugin} did not answer in time"),
            )),
        }
    }

    pub async fn render(
        &self,
        plugin: &str,
        surface: Surface,
        frame: Frame,
    ) -> Result<Vec<u8>, Failure> {
        self.question(plugin, Question::Render { surface, frame, widget: None })
            .await
    }

    pub async fn render_widget(&self, plugin: &str, surface: Surface, frame: Frame, widget: Box<fuyu_api::WidgetContext>) -> Result<Vec<u8>, Failure> {
        self.question(plugin, Question::Render { surface, frame, widget: Some(widget) }).await
    }

    pub fn drive(&self, plugin: &str, name: String, value: f64, final_value: bool) {
        self.0.send(plugin, Msg::Drive { name, value, final_value });
    }

    pub async fn rows(
        &self,
        plugin: &str,
        surface: Surface,
        list: String,
        from: u32,
        to: u32,
    ) -> Result<Vec<u8>, Failure> {
        self.question(
            plugin,
            Question::Rows {
                surface,
                list,
                from,
                to,
            },
        )
        .await
    }

    pub async fn command(
        &self,
        plugin: &str,
        command: &str,
        input: Option<Value>,
    ) -> Result<Vec<u8>, Failure> {
        self.open_for(plugin, command);
        self.question(
            plugin,
            Question::Command {
                command: command.to_owned(),
                input,
            },
        )
        .await
    }

    pub fn act(&self, plugin: &str, surface: Surface, act: UserAct) {
        self.press(plugin, surface, act, String::new());
    }

    pub fn press(&self, plugin: &str, surface: Surface, act: UserAct, seal: String) {
        self.0.send(plugin, Msg::Act { surface, act, seal });
    }

    pub fn closed(&self, plugin: &str, surface: Surface, why: fuyu_api::Closed) {
        self.0.send(plugin, Msg::Closed { surface, why });
    }

    pub fn visible(&self, plugin: &str, surface: Surface, visible: bool) {
        self.0.send(plugin, Msg::Visible { surface, visible });
    }

    pub fn settings(&self, plugin: &str) -> Result<BTreeMap<String, Value>, String> {
        let package = lock(&self.0.book).packages.get(plugin).cloned();
        let package = package.ok_or_else(|| format!("{plugin} is not installed"))?;
        let set = self
            .0
            .settings_of(plugin)
            .map_err(|error| error.to_string())?;
        Ok(package.settings(&set))
    }

    pub fn set(&self, plugin: &str, key: &str, value: Option<Value>) -> Result<(), String> {
        self.change(plugin, key, value, false).map(drop)
    }

    pub fn adopt(&self, plugin: &str, key: &str, value: Value) -> Result<bool, String> {
        self.change(plugin, key, Some(value), true)
    }

    fn change(&self, plugin: &str, key: &str, value: Option<Value>, adopting: bool) -> Result<bool, String> {
        let package = lock(&self.0.book).packages.get(plugin).cloned();
        let package = package.ok_or_else(|| format!("{plugin} is not installed"))?;
        let declared = package.manifest.settings.iter().find(|setting| setting.key == key);
        let Some(declared) = declared else {
            return if adopting { Ok(false) } else { Err(format!("{plugin} has no setting {key}")) };
        };
        let now = {
            let _one_at_a_time = lock(&self.0.setting);
            let (paper, mut set) = self.0.settings_paper(plugin).map_err(|error| {
                format!("its settings cannot be read, so they are not overwritten: {error}")
            })?;
            let fits = |value: &Value| std::mem::discriminant(value) == std::mem::discriminant(&declared.default);
            if adopting && (set.contains_key(key) || !value.as_ref().is_some_and(fits)) {
                return Ok(false);
            }
            match value {
                Some(value) => drop(set.insert(key.to_owned(), value)),
                None => drop(set.remove(key)),
            }
            let bytes = serde_json::to_vec_pretty(&set).map_err(|error| error.to_string())?;
            if bytes.len() > SETTINGS_LIMIT {
                return Err(format!(
                    "its settings would be {} bytes, the limit is {SETTINGS_LIMIT}",
                    bytes.len()
                ));
            }
            paper.save(&bytes).map_err(|error| error.to_string())?;
            package.settings(&set)
        };
        if matches!(self.status(plugin), Some(Status::NotNeeded)) {
            self.look_for_needed();
        }
        self.0.send(plugin, Msg::Settings(now));
        let mut commands = package.manifest.commands.iter();
        if commands.any(|command| command.extra.get(WIN_V_SETTING).and_then(Value::as_str) == Some(key)) {
            self.0.commands_changed();
        }
        Ok(true)
    }
}
