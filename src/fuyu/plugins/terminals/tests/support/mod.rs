#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::pin::pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll, Waker};

use fuyu_contracts_agents::jump::{Goto, Host, Landed, Proc};
use fuyu_plugin::Failure;
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_system_data::fs::{FakeFs, KnownDirs};
use fuyu_system_desktop::apps::App;
use fuyu_system_desktop::windows::{Bounds, Focus, Window, Windows};
use fuyu_system_integration::shell::{HideOsd, Open, Reveal, ShellIntegration};
use fuyu_system_machine::process::{Entry, Info, Named, Output, Pid, Process, Run, Which};
use terminals::missing::{ConsoleTab, Element, Pids, Press, Reach, Wake, Within};
use terminals::serve::Jumper;

pub type Journal = Arc<Mutex<Vec<String>>>;
type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

pub fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub fn wait<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(done) => done,
        Poll::Pending => panic!("a fake did not answer at once"),
    }
}

fn now<'a, T: Send + 'a>(value: Result<T, Failure>) -> Answer<'a, T> {
    Box::pin(async move { value })
}

fn no(code: &str) -> Failure {
    Failure::new(code, "fake")
}

pub fn window(id: u64, pid: u32, app: &str, title: &str) -> Window {
    let path = format!("C:/apps/{app}/{app}.exe");
    Window {
        id,
        title: title.to_string(),
        app: Some(App { name: app.to_string(), file: format!("{app}.exe"), path, own: false }),
        pid,
        bounds: Bounds::default(),
        minimized: false,
        maximized: false,
    }
}

pub struct Desk {
    pub open: Mutex<Vec<Window>>,
    pub refuses: Mutex<bool>,
    journal: Journal,
}

impl Windows for Desk {
    fn list(&self, _: Caller, (): ()) -> Answer<'_, Vec<Window>> {
        now(Ok(lock(&self.open).clone()))
    }

    fn front(&self, _: Caller, (): ()) -> Answer<'_, Option<Window>> {
        now(Ok(lock(&self.open).first().cloned()))
    }

    fn focus(&self, _: Caller, request: Focus) -> Answer<'_, ()> {
        lock(&self.journal).push(format!("focus {}", request.id));
        if *lock(&self.refuses) {
            return now(Err(no("failed")));
        }
        let mut open = lock(&self.open);
        let Some(at) = open.iter().position(|one| one.id == request.id) else { return now(Err(no("gone"))) };
        let found = open.remove(at);
        open.insert(0, found);
        now(Ok(()))
    }

    fn covered(&self, _: Caller, (): ()) -> Answer<'_, Vec<Bounds>> {
        now(Ok(Vec::new()))
    }
}

#[derive(Default)]
pub struct Machine {
    pub alive: Mutex<BTreeMap<u32, Info>>,
    pub says: Mutex<Vec<(String, i32, String)>>,
    pub found: Mutex<BTreeMap<String, String>>,
    pub ran: Mutex<Vec<String>>,
}

impl Process for Machine {
    fn run(&self, _: Caller, request: Run) -> Answer<'_, Output> {
        let line = format!("{} {}", request.program, request.args.join(" "));
        lock(&self.ran).push(line.clone());
        let found = lock(&self.says).iter().find(|(start, _, _)| line.starts_with(start.as_str())).cloned();
        now(found
            .map(|(_, code, stdout)| Output { code: Some(code), stdout, ..Output::default() })
            .ok_or_else(|| no(Failure::NOT_FOUND)))
    }

    fn which(&self, _: Caller, request: Which) -> Answer<'_, Option<String>> {
        now(Ok(lock(&self.found).get(&request.name).cloned()))
    }

    fn login_env(&self, _: Caller, (): ()) -> Answer<'_, BTreeMap<String, String>> {
        now(Ok(BTreeMap::new()))
    }

    fn list(&self, _: Caller, (): ()) -> Answer<'_, Vec<Entry>> {
        let entry = |info: &Info| Entry { pid: info.pid, parent: info.parent, name: info.name.clone() };
        now(Ok(lock(&self.alive).values().map(entry).collect()))
    }

    fn info(&self, _: Caller, request: Pid) -> Answer<'_, Info> {
        now(lock(&self.alive).get(&request.pid).cloned().ok_or_else(|| no(Failure::NOT_FOUND)))
    }

    fn info_env(&self, _: Caller, request: Named) -> Answer<'_, Info> {
        now(lock(&self.alive).get(&request.pid).cloned().ok_or_else(|| no(Failure::NOT_FOUND)))
    }
}

#[derive(Default)]
pub struct Hands {
    pub there: Mutex<bool>,
    pub console: Mutex<Option<u64>>,
    pub console_tabs: Mutex<BTreeSet<u64>>,
    pub shown: Mutex<BTreeMap<u64, Vec<Element>>>,
    pub unfolds: Mutex<BTreeMap<u64, Vec<Element>>>,
    pub wakes: Mutex<Vec<Window>>,
    pub asked: Mutex<Vec<String>>,
    desk: Mutex<Option<Arc<Desk>>>,
}

impl Hands {
    fn ready(&self, what: String) -> Result<(), Failure> {
        lock(&self.asked).push(what);
        if *lock(&self.there) { Ok(()) } else { Err(no(Failure::NOT_READY)) }
    }
}

impl Reach for Hands {
    fn console_window(&self, _: Caller, _: Pids) -> Answer<'_, Option<u64>> {
        let ready = self.ready("console_window".to_string());
        now(ready.map(|()| *lock(&self.console)))
    }

    fn console_tab(&self, _: Caller, request: ConsoleTab) -> Answer<'_, bool> {
        let ready = self.ready(format!("console_tab {}", request.window));
        now(ready.map(|()| lock(&self.console_tabs).contains(&request.window)))
    }

    fn elements(&self, _: Caller, request: Within) -> Answer<'_, Vec<Element>> {
        let ready = self.ready(format!("elements {}", request.window));
        now(ready.map(|()| lock(&self.shown).get(&request.window).cloned().unwrap_or_default()))
    }

    fn press(&self, _: Caller, request: Press) -> Answer<'_, ()> {
        let ready = self.ready(format!("press {}", request.element));
        if let Some(next) = lock(&self.unfolds).remove(&request.element) {
            lock(&self.shown).insert(request.window, next);
        }
        now(ready)
    }

    fn wake(&self, _: Caller, _: Wake) -> Answer<'_, bool> {
        let ready = self.ready("wake".to_string());
        let windows = lock(&self.wakes).clone();
        let desk = lock(&self.desk).clone();
        if let (Ok(()), Some(desk)) = (&ready, &desk) {
            lock(&desk.open).extend(windows.clone());
        }
        now(ready.map(|()| !windows.is_empty()))
    }
}

pub struct Shell {
    journal: Journal,
}

impl ShellIntegration for Shell {
    fn open(&self, _: Caller, request: Open) -> Answer<'_, ()> {
        lock(&self.journal).push(format!("open {}", request.target));
        now(Ok(()))
    }

    fn reveal(&self, _: Caller, _: Reveal) -> Answer<'_, ()> {
        now(Ok(()))
    }

    fn hide_system_osd(&self, _: Caller, _: HideOsd) -> Answer<'_, ()> {
        now(Ok(()))
    }
}

pub struct World {
    pub desk: Arc<Desk>,
    pub machine: Arc<Machine>,
    pub hands: Arc<Hands>,
    pub fs: Arc<FakeFs>,
    pub journal: Journal,
    pub jumper: Jumper,
}

impl World {
    pub fn new(system: &str) -> Self {
        let journal = Journal::default();
        let desk =
            Arc::new(Desk { open: Mutex::default(), refuses: Mutex::default(), journal: journal.clone() });
        let machine = Arc::new(Machine::default());
        let hands = Arc::new(Hands::default());
        *lock(&hands.desk) = Some(desk.clone());
        let fs = Arc::new(FakeFs::default());
        fs.set_known(KnownDirs { home: Some("C:\\home".to_owned()), ..KnownDirs::default() });
        let jumper = Jumper {
            windows: desk.clone(),
            process: machine.clone(),
            fs: fs.clone(),
            shell: Arc::new(Shell { journal: journal.clone() }),
            reach: hands.clone(),
            system: system.to_string(),
        };
        Self { desk, machine, hands, fs, journal, jumper }
    }

    pub fn windows() -> Self {
        Self::new("windows")
    }

    pub fn shows(&self, windows: impl IntoIterator<Item = Window>) {
        lock(&self.desk.open).extend(windows);
    }

    pub fn runs(&self, chain: &[(u32, &str)]) {
        for (at, &(pid, name)) in chain.iter().enumerate() {
            let parent = chain.get(at + 1).map_or(0, |above| above.0);
            let info = Info {
                pid,
                parent,
                name: format!("{name}.exe"),
                path: Some(format!("C:/apps/{name}.exe")),
                args: Vec::new(),
                env: BTreeMap::new(),
                tty: None,
                started: Some(u64::from(pid) * 100),
            };
            lock(&self.machine.alive).insert(pid, info);
        }
    }

    pub fn set_tty(&self, pid: u32, tty: &str) {
        if let Some(info) = lock(&self.machine.alive).get_mut(&pid) {
            info.tty = Some(tty.to_string());
        }
    }

    pub fn says(&self, start: &str, stdout: &str) {
        lock(&self.machine.says).push((start.to_string(), 0, stdout.to_string()));
    }

    pub fn jump(&self, goto: Goto) -> Landed {
        wait(self.jumper.jump(goto))
    }

    pub fn done(&self) -> Vec<String> {
        lock(&self.journal).clone()
    }

    pub fn ran(&self) -> Vec<String> {
        lock(&self.machine.ran).clone()
    }

    pub fn asked(&self) -> Vec<String> {
        lock(&self.hands.asked).clone()
    }

    pub fn reach_is_there(&self) {
        *lock(&self.hands.there) = true;
    }

    pub fn file(&self, name: &str) -> String {
        let bytes = self.fs.file(&format!("data//{name}")).unwrap_or_default();
        String::from_utf8(bytes).unwrap_or_default()
    }
}

pub fn host(pids: &[u32], env: &[(&str, &str)]) -> Host {
    Host {
        processes: pids.iter().map(|&pid| Proc { pid, name: String::new(), started: None }).collect(),
        env: env.iter().map(|(name, value)| ((*name).to_string(), (*value).to_string())).collect(),
    }
}

pub fn goto(agent: &str, session: &str, folder: &str, title: &str) -> Goto {
    Goto {
        agent: agent.to_string(),
        session: session.to_string(),
        folder: folder.to_string(),
        title: title.to_string(),
        ..Goto::default()
    }
}

pub fn element(id: u64, role: terminals::missing::Role, name: &str) -> Element {
    Element { id, role, name: name.to_string(), ..Element::default() }
}
