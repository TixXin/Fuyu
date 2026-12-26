#![allow(dead_code)]

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

use fuyu_plugin::api::{
    BoxFuture, Caller, Failure, Frame, Inbound, Outbound, PROTOCOL, Point, Start, Surface, raw,
    read_batch,
};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{BYTE_LIMIT, Node, check};
use fuyu_plugin::Runtime;
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
use fuyu_system_input::clipboard::{
    Borrow, Borrowed, Clipboard, ClipboardV1, Current, FakeClipboard, Formats, GiveBack, Owner,
    Read as ClipRead, Write as ClipWrite,
};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_machine::process::{
    Ended, Entry, FakeProcess, Follow, Info, Keep, Kept, KeptId, Named, Output, Pid, Process,
    ProcessV1, Run, Said, Which,
};
use fuyu_system_net::net::{FakeNet, NetV1};
use serde_json::Value;
use ssh_hosts::{MAIN_PAGE, SETTINGS_PAGE, SshHosts};

pub const MANIFEST: &str = include_str!("../../Cargo.toml");
pub const HOME_DIR: &str = "C:/Users/ada";
pub const CONFIG_DIR: &str = "C:/Users/ada/AppData/Roaming";
pub const LOCAL_DATA_DIR: &str = "C:/Users/ada/AppData/Local";
pub const LEGACY_DIR: &str = "C:/Users/ada/.fuyu";
pub const SSH_CONFIG_PATH: &str = "C:/Users/ada/.ssh/config";

pub fn main_surface() -> Surface {
    Surface::page(MAIN_PAGE)
}

pub fn settings_surface() -> Surface {
    Surface::new(Point::Settings, SETTINGS_PAGE)
}

pub fn ok_output(stdout: impl Into<String>, stderr: impl Into<String>) -> Output {
    Output {
        code: Some(0),
        stdout: stdout.into(),
        stderr: stderr.into(),
        truncated: false,
    }
}

pub fn fail_output(code: i32, stderr: impl Into<String>) -> Output {
    Output {
        code: Some(code),
        stdout: String::new(),
        stderr: stderr.into(),
        truncated: false,
    }
}

#[derive(Default)]
struct ProcessState {
    runs: Vec<Run>,
    running: BTreeMap<u32, Info>,
    scutil_output: Option<Output>,
    default_ssh_g: Option<Result<Output, Failure>>,
    ssh_g_by_dest: BTreeMap<String, Result<Output, Failure>>,
    default_port_check: Option<Result<Output, Failure>>,
    port_check_by_dest: BTreeMap<String, Result<Output, Failure>>,
    tunnel_by_dest: BTreeMap<String, VecDeque<Result<Output, Failure>>>,
    started_ms: Option<u64>,
}

#[derive(Default)]
pub struct MockProcess {
    state: Mutex<ProcessState>,
    pub kept: FakeProcess,
}

impl MockProcess {
    pub fn runs(&self) -> Vec<Run> {
        self.lock().runs.clone()
    }

    pub fn clear_runs(&self) {
        self.lock().runs.clear();
    }

    pub fn add_running(&self, pid: u32, name: &str, path: Option<&str>) {
        self.lock().running.insert(
            pid,
            Info {
                pid,
                parent: 1,
                name: name.to_owned(),
                path: path.map(str::to_owned),
                args: vec![name.to_owned()],
                env: BTreeMap::new(),
                tty: None,
                started: Some(1),
            },
        );
    }

    pub fn set_scutil(&self, stdout: &str) {
        self.lock().scutil_output = Some(ok_output(stdout, ""));
    }

    pub fn set_ssh_g(&self, destination: &str, result: Result<Output, Failure>) {
        self.lock()
            .ssh_g_by_dest
            .insert(destination.to_owned(), result);
    }

    pub fn set_default_ssh_g(&self, result: Result<Output, Failure>) {
        self.lock().default_ssh_g = Some(result);
    }

    pub fn set_port_check(&self, destination: &str, result: Result<Output, Failure>) {
        self.lock()
            .port_check_by_dest
            .insert(destination.to_owned(), result);
    }

    pub fn set_started(&self, ms: u64) {
        self.lock().started_ms = Some(ms);
    }

    pub fn print(&self, run: u64, seq: u64, line: &str) -> Said {
        let said = Said { seq, line: line.to_owned(), error: true, ended: None };
        self.kept.say(run, said.clone());
        said
    }

    pub fn finish(&self, run: u64, seq: u64, code: i32) -> Said {
        let ended = Some(Ended { code: Some(code), ..Ended::default() });
        let said = Said { seq, line: String::new(), error: false, ended };
        self.kept.say(run, said.clone());
        said
    }

    pub fn queue_tunnel(&self, destination: &str, result: Result<Output, Failure>) {
        self.lock()
            .tunnel_by_dest
            .entry(destination.to_owned())
            .or_default()
            .push_back(result);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, ProcessState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn ready<'a, T: Send + 'a>(value: Result<T, Failure>) -> BoxFuture<'a, Result<T, Failure>> {
    Box::pin(std::future::ready(value))
}

impl Process for MockProcess {
    fn run(&self, _caller: Caller, request: Run) -> BoxFuture<'_, Result<Output, Failure>> {
        let mut state = self.lock();
        state.runs.push(request.clone());
        if request.program == "/usr/sbin/scutil" {
            let out = state
                .scutil_output
                .clone()
                .ok_or_else(|| Failure::new(Failure::NOT_FOUND, "no scutil"));
            return ready(out);
        }
        if request.program != "ssh" {
            return ready(Err(Failure::new(Failure::NOT_FOUND, "no such program")));
        }

        if request.args.first().map(String::as_str) == Some("-G") {
            let dest = request.args.last().cloned().unwrap_or_default();
            let out = state
                .ssh_g_by_dest
                .get(&dest)
                .cloned()
                .or_else(|| state.default_ssh_g.clone())
                .unwrap_or_else(|| {
                    Ok(ok_output(
                        format!("user dev\nhostname {dest}\nport 22\nidentityfile ~/.ssh/id_ed25519\n"),
                        "",
                    ))
                });
            return ready(out);
        }

        if request.args.last().map(String::as_str) == Some("sh -s") {
            let dest = request
                .args
                .iter()
                .rev()
                .nth(1)
                .cloned()
                .unwrap_or_default();
            let out = state
                .port_check_by_dest
                .get(&dest)
                .cloned()
                .or_else(|| state.default_port_check.clone())
                .unwrap_or_else(|| {
                    Ok(ok_output(
                        "State Recv-Q Send-Q Local Address:Port Peer Address:Port\n",
                        "",
                    ))
                });
            return ready(out);
        }

        ready(Err(Failure::new(Failure::NOT_FOUND, "a tunnel is not a run")))
    }

    fn keep(&self, caller: Caller, request: Keep) -> BoxFuture<'_, Result<Kept, Failure>> {
        Box::pin(async move {
            let destination = request.args.last().cloned().unwrap_or_default();
            let mut kept = self.kept.keep(caller, request).await?;
            let mut state = self.lock();
            kept.started_ms = state.started_ms.unwrap_or(u64::MAX);
            let queued = state.tunnel_by_dest.get_mut(&destination).and_then(VecDeque::pop_front);
            drop(state);
            if let Some(output) = queued {
                let output = output?;
                let mut seq = 0;
                for line in output.stderr.lines() {
                    seq += 1;
                    self.print(kept.run, seq, line);
                }
                self.finish(kept.run, seq + 1, output.code.unwrap_or(-1));
                self.kept.end_kept(&kept.id, output.code);
            }
            Ok(kept)
        })
    }

    fn kept(&self, caller: Caller, request: ()) -> BoxFuture<'_, Result<Vec<Kept>, Failure>> {
        self.kept.kept(caller, request)
    }

    fn let_go(&self, caller: Caller, request: KeptId) -> BoxFuture<'_, Result<bool, Failure>> {
        self.kept.let_go(caller, request)
    }

    fn lines(&self, caller: Caller, request: Follow) -> BoxFuture<'_, Result<Vec<Said>, Failure>> {
        self.kept.lines(caller, request)
    }

    fn which(
        &self,
        _caller: Caller,
        request: Which,
    ) -> BoxFuture<'_, Result<Option<String>, Failure>> {
        ready(Ok((request.name == "ssh").then(|| "/usr/bin/ssh".to_owned())))
    }

    fn login_env(
        &self,
        _caller: Caller,
        _request: (),
    ) -> BoxFuture<'_, Result<BTreeMap<String, String>, Failure>> {
        ready(Err(Failure::new(Failure::UNSUPPORTED, "unsupported")))
    }

    fn list(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Vec<Entry>, Failure>> {
        let entries = self
            .lock()
            .running
            .values()
            .map(|info| Entry {
                pid: info.pid,
                parent: info.parent,
                name: info.name.clone(),
            })
            .collect();
        ready(Ok(entries))
    }

    fn info(&self, _caller: Caller, request: Pid) -> BoxFuture<'_, Result<Info, Failure>> {
        let found = self.lock().running.get(&request.pid).cloned();
        ready(found.ok_or_else(|| Failure::new(Failure::NOT_FOUND, "not running")))
    }

    fn info_env(&self, caller: Caller, request: Named) -> BoxFuture<'_, Result<Info, Failure>> {
        self.info(caller, Pid { pid: request.pid })
    }
}

pub struct BrokenClipboard;

impl Clipboard for BrokenClipboard {
    fn read(&self, _: Caller, _: ClipRead) -> BoxFuture<'_, Result<Current, Failure>> {
        ready(Err(Failure::new("denied", "clipboard unavailable")))
    }

    fn write(&self, _: Caller, _: ClipWrite) -> BoxFuture<'_, Result<(), Failure>> {
        ready(Err(Failure::new("denied", "clipboard locked by another window")))
    }

    fn formats(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<Formats, Failure>> {
        ready(Ok(Formats::default()))
    }

    fn owner(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<Owner, Failure>> {
        ready(Ok(Owner::default()))
    }

    fn borrow(&self, _: Caller, _: Borrow) -> BoxFuture<'_, Result<Borrowed, Failure>> {
        ready(Err(Failure::new("busy", "clipboard busy")))
    }

    fn give_back(&self, _: Caller, _: GiveBack) -> BoxFuture<'_, Result<(), Failure>> {
        ready(Ok(()))
    }
}

pub struct World {
    pub fs: Arc<FakeFs>,
    pub timer: Arc<FakeTimer>,
    pub net: Arc<FakeNet>,
    pub clipboard: Arc<FakeClipboard>,
    pub legacy: Arc<FakeLegacy>,
    pub process: Arc<MockProcess>,
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

impl World {
    pub fn new() -> Self {
        let fs = Arc::new(FakeFs::default());
        fs.set_known(KnownDirs {
            home: Some(HOME_DIR.to_owned()),
            config: Some(CONFIG_DIR.to_owned()),
            local_data: Some(LOCAL_DATA_DIR.to_owned()),
            data: Some("data/test-plugin".to_owned()),
            ..KnownDirs::default()
        });
        Self {
            fs,
            timer: Arc::new(FakeTimer::default()),
            net: Arc::new(FakeNet::default()),
            clipboard: Arc::new(FakeClipboard::default()),
            legacy: Arc::new(FakeLegacy::default()),
            process: Arc::new(MockProcess::default()),
        }
    }

    pub fn put_ssh_config(&self, text: &str) {
        self.fs.put(SSH_CONFIG_PATH, text.as_bytes().to_vec());
    }

    pub fn fake(&self) -> Fake<SshHosts> {
        self.fake_manual_process()
            .serve::<ProcessV1>(Arc::<MockProcess>::clone(&self.process))
    }

    pub fn fake_manual_process(&self) -> Fake<SshHosts> {
        Fake::<SshHosts>::new()
            .manifest(MANIFEST)
            .serve::<FsV1>(Arc::<FakeFs>::clone(&self.fs))
            .serve::<TimerV1>(Arc::<FakeTimer>::clone(&self.timer))
            .serve::<NetV1>(Arc::<FakeNet>::clone(&self.net))
            .serve::<ClipboardV1>(Arc::<FakeClipboard>::clone(&self.clipboard))
            .serve::<LegacyV1>(Arc::<FakeLegacy>::clone(&self.legacy))
    }
}

pub fn answer_process_lists(fake: &mut Fake<SshHosts>) {
    let ids: Vec<u64> = fake
        .calls()
        .iter()
        .filter(|call| call.service == "process/v1" && matches!(call.method.as_str(), "list"))
        .map(|call| call.id)
        .collect();
    for id in ids {
        fake.reply(id, &Vec::<Entry>::new());
    }
}

pub fn render_in_frame(
    state: Option<&Value>,
    locale: &str,
    surface: &Surface,
    frame: Frame,
) -> Node {
    let mut runtime = Runtime::<SshHosts>::default();
    let state_raw = state.map(|saved| raw(saved).expect("raw state"));
    let start = Inbound::Start(Box::new(Start {
        id: 1,
        protocol: PROTOCOL,
        settings: BTreeMap::from([
            ("localProxy".to_owned(), Value::from("auto")),
            ("customPort".to_owned(), Value::from(7897)),
        ]),
        state: state_raw,
        memory: None,
        locale: locale.to_owned(),
        utc_offset_min: 480,
        data_dir: String::new(),
        system: "windows".to_owned(),
    }));
    let wire = serde_json::to_vec(&[
        start,
        Inbound::Render {
            id: 2,
            surface: surface.clone(),
            frame,
        },
    ])
    .expect("inbound batch");
    let out = runtime.turn(read_batch(&wire));
    let body = out
        .into_iter()
        .find_map(|msg| match msg {
            Outbound::Done { id: 2, body } => Some(body),
            _ => None,
        })
        .expect("render reply");
    assert!(
        body.get().len() <= BYTE_LIMIT,
        "rendered JSON {} exceeds BYTE_LIMIT {}",
        body.get().len(),
        BYTE_LIMIT
    );
    let node: Node = serde_json::from_str(body.get()).expect("valid Node JSON");
    check(&node).expect("valid view tree");
    node
}
