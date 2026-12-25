#![allow(dead_code)]

pub mod fs;

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll, Waker};

use external_storage::ExternalStorage;
use external_storage::page::{LIST_ID, PAGE_ID};
use external_storage::services::Timer as SlimTimer;
use fuyu_contracts_clipboard::shelf::{Add, Added, Entry as ShelfEntry, FileShelf, FileShelfV1};
use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::{Failure, Surface};
use fuyu_system_base::timer::{After, Cancel, Every, FakeTimer, Timer as WholeTimer, TimerV1, Wait};
use fuyu_system_data::fs::FsV1;
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_machine::process::{Entry as ProcEntry, Info, Named, Output, Pid, Process, ProcessV1, Run, Which};
use serde_json::{Value, json};

pub use self::fs::MockFs;

pub const CARGO: &str = include_str!("../../Cargo.toml");

pub fn page() -> Surface {
    Surface::page(PAGE_ID)
}

pub fn run_now<T>(future: impl Future<Output = T>) -> T {
    let waker = Waker::noop();
    let mut cx = Context::from_waker(waker);
    let mut pinned = Box::pin(future);
    match Pin::as_mut(&mut pinned).poll(&mut cx) {
        Poll::Ready(val) => val,
        Poll::Pending => panic!("fake future must resolve immediately"),
    }
}

pub fn win_drive_json(letter: &str, label: &str, serial: &str, total: u64, free: u64) -> Value {
    json!({
        "letter": letter,
        "root": format!("{letter}:\\"),
        "label": label,
        "driveType": 2,
        "busType": "Removable",
        "fileSystem": "exFAT",
        "totalBytes": total,
        "freeBytes": free,
        "serial": serial,
    })
}

pub fn mac_plist(name: &str, mount: &str, uuid: &str, total: u64, free: u64) -> String {
    format!(
        "<plist><dict>\
         <key>VolumeName</key><string>{name}</string>\
         <key>MountPoint</key><string>{mount}</string>\
         <key>VolumeUUID</key><string>{uuid}</string>\
         <key>Internal</key><false/>\
         <key>RemovableMediaOrExternalDevice</key><true/>\
         <key>BusProtocol</key><string>USB</string>\
         <key>TotalSize</key><integer>{total}</integer>\
         <key>FreeSpace</key><integer>{free}</integer>\
         </dict></plist>"
    )
}

#[derive(Default)]
pub struct SlimFakeTimer(pub FakeTimer);

impl SlimFakeTimer {
    pub fn waits(&self) -> Vec<u64> {
        self.0.waits()
    }
}

impl SlimTimer for SlimFakeTimer {
    fn after(&self, caller: Caller, request: After) -> BoxFuture<'_, Result<(), Failure>> {
        self.0.after(caller, request)
    }

    fn every(&self, caller: Caller, request: Every) -> BoxFuture<'_, Result<(), Failure>> {
        self.0.every(caller, request)
    }

    fn cancel(&self, caller: Caller, request: Cancel) -> BoxFuture<'_, Result<bool, Failure>> {
        self.0.cancel(caller, request)
    }

    fn wait(&self, caller: Caller, request: Wait) -> BoxFuture<'_, Result<(), Failure>> {
        self.0.wait(caller, request)
    }
}

#[derive(Default)]
struct ProcState {
    win_list: Option<Output>,
    win_verify: Option<Output>,
    mac_plists: BTreeMap<String, Output>,
    eject: Option<Output>,
    runs: Vec<Run>,
}

#[derive(Default)]
pub struct ScriptProcess {
    state: Mutex<ProcState>,
}

impl ScriptProcess {
    fn lock(&self) -> std::sync::MutexGuard<'_, ProcState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn set_win_drives(&self, drives: &[Value]) {
        let stdout = serde_json::to_string(drives).unwrap();
        self.lock().win_list = Some(Output { code: Some(0), stdout, stderr: String::new(), truncated: false });
    }

    pub fn set_win_verify_raw(&self, output: Option<Output>) {
        self.lock().win_verify = output;
    }

    pub fn set_mac_plist(&self, mount: &str, output: Output) {
        self.lock().mac_plists.insert(mount.to_owned(), output);
    }

    pub fn set_eject(&self, output: Output) {
        self.lock().eject = Some(output);
    }

    pub fn runs(&self) -> Vec<Run> {
        self.lock().runs.clone()
    }

    pub fn clear_runs(&self) {
        self.lock().runs.clear();
    }
}

impl Process for ScriptProcess {
    fn run(&self, _caller: Caller, request: Run) -> BoxFuture<'_, Result<Output, Failure>> {
        let mut state = self.lock();
        state.runs.push(request.clone());
        let answer = if request.program == "powershell.exe" {
            let script = request.args.last().map(String::as_str).unwrap_or("");
            if script.contains("InvokeVerb('Eject')") {
                state.eject.clone().unwrap_or(Output {
                    code: Some(0),
                    stdout: "OK".to_owned(),
                    stderr: String::new(),
                    truncated: false,
                })
            } else if script.contains("-Filter \"DeviceID=") {
                state
                    .win_verify
                    .clone()
                    .or_else(|| state.win_list.clone())
                    .unwrap_or(Output { code: Some(0), stdout: "[]".to_owned(), stderr: String::new(), truncated: false })
            } else {
                state.win_list.clone().unwrap_or(Output {
                    code: Some(0),
                    stdout: "[]".to_owned(),
                    stderr: String::new(),
                    truncated: false,
                })
            }
        } else if request.program == "diskutil" {
            if request.args.first().map(String::as_str) == Some("eject") {
                state.eject.clone().unwrap_or(Output {
                    code: Some(0),
                    stdout: String::new(),
                    stderr: String::new(),
                    truncated: false,
                })
            } else {
                let mount = request.args.last().cloned().unwrap_or_default();
                state.mac_plists.get(&mount).cloned().unwrap_or(Output {
                    code: Some(1),
                    stdout: String::new(),
                    stderr: "not found".to_owned(),
                    truncated: false,
                })
            }
        } else {
            return Box::pin(async { Err(Failure::new(Failure::NOT_FOUND, "unknown program")) });
        };
        Box::pin(async move { Ok(answer) })
    }

    fn which(&self, _caller: Caller, request: Which) -> BoxFuture<'_, Result<Option<String>, Failure>> {
        Box::pin(async move { Ok(Some(request.name)) })
    }

    fn login_env(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<BTreeMap<String, String>, Failure>> {
        Box::pin(async { Ok(BTreeMap::new()) })
    }

    fn list(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Vec<ProcEntry>, Failure>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn info(&self, _caller: Caller, _request: Pid) -> BoxFuture<'_, Result<Info, Failure>> {
        Box::pin(async { Err(Failure::new(Failure::NOT_FOUND, "none")) })
    }

    fn info_env(&self, _caller: Caller, _request: Named) -> BoxFuture<'_, Result<Info, Failure>> {
        Box::pin(async { Err(Failure::new(Failure::NOT_FOUND, "none")) })
    }
}

#[derive(Default)]
pub struct MockShelf {
    added: Mutex<Vec<Vec<String>>>,
    unavailable: Mutex<bool>,
}

impl MockShelf {
    pub fn set_unavailable(&self, off: bool) {
        *self.unavailable.lock().unwrap_or_else(PoisonError::into_inner) = off;
    }

    pub fn added(&self) -> Vec<Vec<String>> {
        self.added.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

impl FileShelf for MockShelf {
    fn list(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Vec<ShelfEntry>, Failure>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn add(&self, _caller: Caller, request: Add) -> BoxFuture<'_, Result<Added, Failure>> {
        let off = *self.unavailable.lock().unwrap_or_else(PoisonError::into_inner);
        if off {
            return Box::pin(async { Err(Failure::new(Failure::NOT_READY, "service off")) });
        }
        self.added
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(request.paths.clone());
        let ids = request.paths.iter().enumerate().map(|(i, _)| format!("s{i}")).collect();
        Box::pin(async move { Ok(Added { ids, refused: Vec::new() }) })
    }
}

pub struct World {
    pub fs: Arc<MockFs>,
    pub process: Arc<ScriptProcess>,
    pub timer: Arc<FakeTimer>,
    pub shell: Arc<FakeShellIntegration>,
    pub island: Arc<FakeIsland>,
    pub legacy: Arc<FakeLegacy>,
    pub shelf: Arc<MockShelf>,
}

impl Default for World {
    fn default() -> Self {
        Self {
            fs: Arc::new(MockFs::default()),
            process: Arc::new(ScriptProcess::default()),
            timer: Arc::new(FakeTimer::default()),
            shell: Arc::new(FakeShellIntegration::default()),
            island: Arc::new(FakeIsland::default()),
            legacy: Arc::new(FakeLegacy::default()),
            shelf: Arc::new(MockShelf::default()),
        }
    }
}

impl World {
    pub fn fake(&self) -> Fake<ExternalStorage> {
        Fake::<ExternalStorage>::new()
            .manifest(CARGO)
            .serve::<FsV1>(self.fs.clone())
            .serve::<ProcessV1>(self.process.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<ShellIntegrationV1>(self.shell.clone())
            .serve::<IslandV1>(self.island.clone())
            .serve::<LegacyV1>(self.legacy.clone())
            .serve::<FileShelfV1>(self.shelf.clone())
    }

    pub fn fake_without_process(&self) -> Fake<ExternalStorage> {
        Fake::<ExternalStorage>::new()
            .manifest(CARGO)
            .serve::<FsV1>(self.fs.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<ShellIntegrationV1>(self.shell.clone())
            .serve::<IslandV1>(self.island.clone())
            .serve::<LegacyV1>(self.legacy.clone())
            .serve::<FileShelfV1>(self.shelf.clone())
    }
}

pub fn row_titles(fake: &mut Fake<ExternalStorage>) -> Vec<String> {
    fake.rows(&page(), LIST_ID, 0, 60)
        .into_iter()
        .map(|row| row.title.iter().map(|span| span.text.as_str()).collect())
        .collect()
}

pub fn says(fake: &mut Fake<ExternalStorage>, needle: &str) {
    let texts = fake.texts(&page());
    assert!(
        texts.iter().any(|line| line.contains(needle)),
        "expected {needle:?} in {texts:?}"
    );
}
