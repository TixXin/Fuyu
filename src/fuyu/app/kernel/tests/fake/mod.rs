#![allow(dead_code)]

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, Weak,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use app_kernel::{
    Ending, Fault, Hears, Kernel, Launch, Launching, Limits, News, Options, Patience, Refusal,
    Runner, Running, Status, Which,
};
use fuyu_api::{Failure, Inbound, Outbound, Ready, SignalKind, raw, read_batch};
use serde_json::{Value, json};
use tokio::sync::{Notify, mpsc};

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

const USES: [&str; 38] = [
    "added/v1",
    "af/v1",
    "ask/v1",
    "bells/v1",
    "busy/v1",
    "check/v1",
    "clock/v1",
    "commands/v1",
    "count/v1",
    "dialog/v1",
    "echo/v1",
    "feed/v1",
    "giver/v1",
    "hoard/v1",
    "hold/v1",
    "island/v1",
    "keep/v1",
    "middle/v1",
    "no-such-thing/v1",
    "one/v1",
    "other/v1",
    "ping/v1",
    "plugin-window/v1",
    "pong/v1",
    "relay/v1",
    "rem/v1",
    "same/v1",
    "slow/v1",
    "spare/v1",
    "speak/v1",
    "todos/v1",
    "two/v1",
    "unknown/v1",
    "echo/v2",
    "same/v2",
    "probe/v1",
    "relay/v1",
    "target/v1",
];

pub type Heard = Result<(), Ending>;
pub type Act = Box<dyn FnMut(&Inbound, &mut Out) -> Heard + Send>;

pub fn crash() -> Heard {
    Err(Ending::Fault {
        fault: Fault::Code,
        detail: "boom".into(),
    })
}

pub struct Out {
    pub said: Vec<Outbound>,
    pub state: Value,
    next: u64,
}

impl Out {
    pub fn done(&mut self, id: u64, value: Value) {
        self.said.push(Outbound::Done {
            id,
            body: raw(&value).unwrap(),
        });
    }

    pub fn number(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    pub fn call(&mut self, service: &str, method: &str, body: Value, during: Option<u64>) -> u64 {
        let id = self.number();
        let body = raw(&body).unwrap();
        self.said.push(Outbound::Call {
            id,
            service: service.into(),
            method: method.into(),
            body,
            budget_ms: 20_000,
            during,
        });
        id
    }

    pub fn watch(&mut self, service: &str, signal: &str, kind: SignalKind) -> u64 {
        let id = self.number();
        self.said.push(Outbound::Watch {
            id,
            service: service.into(),
            signal: signal.into(),
            kind,
            body: raw(&()).unwrap(),
        });
        id
    }

    pub fn publish(
        &mut self,
        service: &str,
        signal: &str,
        kind: SignalKind,
        body: Value,
        during: Option<u64>,
    ) {
        let body = raw(&body).unwrap();
        self.said.push(Outbound::Publish {
            service: service.into(),
            signal: signal.into(),
            kind,
            param: None,
            full: true,
            body,
            during,
        });
    }

    pub fn keep(&mut self, state: Value) {
        self.said.push(Outbound::State {
            body: raw(&state).unwrap(),
        });
        self.state = state;
    }
}

type Makes = Arc<dyn Fn() -> Act + Send + Sync>;

#[derive(Default)]
pub struct Fakes {
    scripts: Mutex<HashMap<String, Makes>>,
    copies: Mutex<Vec<(Arc<str>, Weak<Copy>)>>,
    pub launches: AtomicUsize,
    pub official: Mutex<Vec<bool>>,
    pub node: AtomicBool,
    pub refuse: Mutex<Vec<Refusal>>,
    pub leaving: Mutex<Option<fuyu_api::BoxFuture<'static, ()>>>,
    pub stopping: Mutex<Option<fuyu_api::BoxFuture<'static, ()>>>,
    pub heard: Mutex<Vec<(Arc<str>, String)>>,
}

pub struct Copy {
    turns: mpsc::UnboundedSender<Vec<u8>>,
    hears: Arc<dyn Hears>,
    stopped: AtomicBool,
    pub gone: Notify,
    leaving: Mutex<Option<fuyu_api::BoxFuture<'static, ()>>>,
}

impl Running for Copy {
    fn turn(&self, _messages: u32, batch: Vec<u8>) {
        assert!(batch.len() <= app_kernel::BATCH_LIMIT, "{}", batch.len());
        let _ = self.turns.send(batch);
    }

    fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        self.gone.notify_one();
    }

    fn stopped(&self) -> fuyu_api::BoxFuture<'_, ()> {
        lock(&self.leaving).take().unwrap_or_else(|| Box::pin(std::future::ready(())))
    }
}

impl Fakes {
    pub fn script(&self, name: &str, make: impl Fn() -> Act + Send + Sync + 'static) {
        lock(&self.scripts).insert(name.to_owned(), Arc::new(make));
    }

    pub fn running(&self, plugin: &str) -> usize {
        let copies = lock(&self.copies);
        let up = copies
            .iter()
            .filter_map(|(id, copy)| copy.upgrade().filter(|_| &**id == plugin));
        up.filter(|copy| !copy.stopped.load(Ordering::SeqCst))
            .count()
    }

    pub fn opened(&self, plugin: &str, path: &str) {
        let copies = lock(&self.copies);
        let of = copies.iter().filter(|(id, _)| &**id == plugin);
        for copy in of.filter_map(|(_, copy)| copy.upgrade()) {
            copy.hears.opened(path.to_owned());
        }
    }

    pub fn end(&self, plugin: &str, ending: &Ending) {
        let copies: Vec<Arc<Copy>> = lock(&self.copies)
            .iter()
            .filter(|(id, _)| &**id == plugin)
            .filter_map(|(_, copy)| copy.upgrade())
            .collect();
        for copy in copies {
            if !copy.stopped.swap(true, Ordering::SeqCst) {
                copy.hears.ended(ending.clone());
            }
        }
    }
}

pub struct FakeRunner(pub Arc<Fakes>);

impl Runner for FakeRunner {
    fn available(&self, runtime: fuyu_api::PluginRuntime) -> bool {
        runtime == fuyu_api::PluginRuntime::Rust || self.0.node.load(Ordering::SeqCst)
    }

    fn wait_stopped<'a>(&'a self, _plugin: &'a str) -> fuyu_api::BoxFuture<'a, ()> {
        lock(&self.0.stopping)
            .take()
            .unwrap_or_else(|| Box::pin(std::future::ready(())))
    }

    fn launch(&self, launch: Launch, hears: Arc<dyn Hears>) -> Launching<'_> {
        let fakes = Arc::clone(&self.0);
        Box::pin(async move {
            fakes.launches.fetch_add(1, Ordering::SeqCst);
            lock(&fakes.official).push(launch.official);
            if let Some(refusal) = lock(&fakes.refuse).pop() {
                return Err(refusal);
            }
            let name = std::fs::read_to_string(&launch.code)
                .map_err(|error| Refusal::Failed(error.to_string()))?;
            let make = lock(&fakes.scripts)
                .get(&name)
                .cloned()
                .ok_or_else(|| Refusal::Failed(format!("no script {name}")))?;
            let tape = launch.tape.clone();
            if let Some(tape) = &tape {
                std::fs::create_dir_all(tape.parent().unwrap()).unwrap();
                std::fs::write(tape, &name).unwrap();
            }
            let (turns, mut batches) = mpsc::unbounded_channel::<Vec<u8>>();
            let copy = Arc::new(Copy {
                turns,
                hears: Arc::clone(&hears),
                stopped: AtomicBool::new(false),
                gone: Notify::new(),
                leaving: Mutex::new(lock(&fakes.leaving).take()),
            });
            lock(&fakes.copies).push((Arc::clone(&launch.plugin), Arc::downgrade(&copy)));
            let (mut act, me, plugin) = (make(), Arc::clone(&copy), launch.plugin);
            let mut out = Out {
                said: Vec::new(),
                state: Value::Null,
                next: 0,
            };
            tokio::spawn(async move {
                loop {
                    let batch = tokio::select! {
                        () = me.gone.notified() => {
                            tape.map(std::fs::remove_file);
                            return;
                        }
                        batch = batches.recv() => batch,
                    };
                    let Some(batch) = batch else { return };
                    for message in read_batch::<Inbound>(&batch) {
                        let message = message.expect("the kernel only sends known messages");
                        lock(&fakes.heard).push((
                            Arc::clone(&plugin),
                            serde_json::to_string(&message).unwrap(),
                        ));
                        if me.stopped.load(Ordering::SeqCst) {
                            return;
                        }
                        if let Err(ending) = act(&message, &mut out) {
                            me.stopped.store(true, Ordering::SeqCst);
                            hears.ended(ending);
                            return;
                        }
                    }
                    hears.answer(
                        serde_json::to_vec(&std::mem::take(&mut out.said)).unwrap(),
                        true,
                    );
                }
            });
            Ok(copy as Arc<dyn Running>)
        })
    }
}

pub fn plain(
    serves: &'static [&'static str],
    mut extra: impl FnMut(&Inbound, &mut Out) -> Heard + Send + 'static,
) -> Act {
    Box::new(move |message, out| {
        match message {
            Inbound::Start(start) => {
                if let Some(state) = &start.state {
                    out.state = serde_json::from_str(state.get()).unwrap();
                }
                extra(message, out)?;
                let serves = serves.iter().map(|name| (*name).to_owned()).collect();
                out.done(start.id, serde_json::to_value(Ready::new(serves)).unwrap());
                return Ok(());
            }
            Inbound::Stop { id } => {
                let state = out.state.clone();
                out.done(*id, state);
            }
            Inbound::Render { id, .. } => out.done(*id, page()),
            _ => {}
        }
        extra(message, out)
    })
}

pub fn page() -> Value {
    json!(fuyu_api::view::Node::Text(fuyu_api::view::text("page")))
}

pub fn quiet() -> Act {
    plain(&[], |_, _| Ok(()))
}

pub fn echo() -> Act {
    plain(&["echo/v1"], |message, out| {
        if let Inbound::Call {
            id,
            method,
            body,
            caller,
            ..
        } = message
        {
            match method.as_str() {
                "say" => out.done(*id, json!({ "body": body, "caller": caller })),
                "crash" => return crash(),
                "never" => {}
                other => out.said.push(Outbound::Failed {
                    id: *id,
                    failure: Failure::new(Failure::NO_METHOD, other),
                }),
            }
        }
        Ok(())
    })
}

pub struct World {
    pub home: Arc<tempfile::TempDir>,
    pub fakes: Arc<Fakes>,
    pub news: Arc<Mutex<Vec<News>>>,
    pub kernel: Arc<Kernel>,
}

pub fn quick() -> Limits {
    Limits {
        idle: Duration::from_secs(60),
        save_after: Duration::from_millis(50),
        ..Limits::default()
    }
}

impl World {
    pub fn new() -> Self {
        Self::with(quick())
    }

    pub fn with(limits: Limits) -> Self {
        Self::at(
            Arc::new(tempfile::tempdir().unwrap()),
            Arc::default(),
            limits,
        )
    }

    pub fn at(home: Arc<tempfile::TempDir>, fakes: Arc<Fakes>, limits: Limits) -> Self {
        let news: Arc<Mutex<Vec<News>>> = Arc::default();
        let hears = Arc::clone(&news);
        let kernel = Arc::new(Kernel::new(Options {
            home: home.path().join("plugins"),
            runner: Arc::new(FakeRunner(Arc::clone(&fakes))),
            tells: Arc::new(move |news| lock(&hears).push(news)),
            locale: "zh-CN".into(),
            utc_offset_min: Box::new(|| 480),
            fallback: BTreeSet::from(["spare".to_owned()]),
            limits,
            runtime: tokio::runtime::Handle::current(),
        }));
        Self {
            home,
            fakes,
            news,
            kernel,
        }
    }

    pub async fn again(self) -> Self {
        self.again_with(Which::All).await
    }

    pub async fn again_with(self, which: Which) -> Self {
        self.kernel.close().await;
        let next = Self::at(Arc::clone(&self.home), Arc::clone(&self.fakes), quick());
        next.kernel.start(which).await;
        next
    }

    pub fn package(&self, id: &str, version: &str, script: &str, more: &str) -> PathBuf {
        let folder = self
            .home
            .path()
            .join("made")
            .join(format!("{}-{version}-{script}", id.replace('/', "_")));
        std::fs::create_dir_all(&folder).unwrap();
        let uses = if more.contains("uses =") {
            String::new()
        } else {
            format!("uses = {USES:?}")
        };
        let text = format!(
            "id = \"{id}\"\nversion = \"{version}\"\nlicense = \"MIT\"\nicon = \"i.svg\"\n{uses}\n{more}\n[title]\nzh = \"甲\"\nen = \"A\"\n[summary]\nzh = \"甲\"\nen = \"A\"\n"
        );
        std::fs::write(folder.join("plugin.toml"), text).unwrap();
        std::fs::write(folder.join("plugin.wasm"), script).unwrap();
        folder
    }

    pub async fn install(&self, id: &str, script: &str, more: &str) {
        let folder = self.package(id, "1.0.0", script, more);
        self.kernel
            .install(folder, id.starts_with("@fuyu/"), Patience::User)
            .await
            .unwrap();
    }

    pub async fn up(&self, id: &str) {
        self.until(|world| world.kernel.status(id) == Some(Status::Running))
            .await;
    }

    pub async fn until(&self, ready: impl Fn(&Self) -> bool) {
        for _ in 0..20_000 {
            if ready(self) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let statuses: BTreeMap<_, _> = self
            .kernel
            .plugins()
            .into_iter()
            .map(|plugin| (plugin.id, plugin.status))
            .collect();
        panic!("it never happened; {statuses:?}; {:?}", lock(&self.news));
    }

    pub async fn call(&self, service: &str, method: &str, body: Value) -> Result<Value, Failure> {
        let answer = self
            .kernel
            .call(
                service,
                method,
                serde_json::to_vec(&body).unwrap(),
                Duration::from_secs(20),
            )
            .await?;
        Ok(serde_json::from_slice(&answer).unwrap())
    }

    pub fn heard(&self, id: &str, part: &str) -> usize {
        lock(&self.fakes.heard)
            .iter()
            .filter(|(plugin, text)| &**plugin == id && text.contains(part))
            .count()
    }

    pub fn trouble(&self, part: &str) -> bool {
        lock(&self.news)
            .iter()
            .any(|news| format!("{news:?}").contains(part))
    }

    pub fn inside(&self, path: &str) -> PathBuf {
        self.home.path().join("plugins").join(path)
    }
}

pub fn files_below(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(folder) else {
        return found;
    };
    for entry in entries.flatten() {
        if entry.path().is_dir() {
            found.extend(files_below(&entry.path()));
        } else {
            found.push(entry.path());
        }
    }
    found
}
