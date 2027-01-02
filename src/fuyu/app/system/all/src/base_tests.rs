use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

use app_kernel::{
    Did, Ending, Hears, Kernel, Launch, Launching, Limits, Options, Patience, Runner, Running,
};
use app_system_base::{
    Code,
    blob::Blobs,
    path::to_slash,
    place::{DataDir, Places},
    test_dir::TestDir,
    timer::DueSink,
    trace::{What, record, silent},
};
use fuyu_system_base::{
    Caller,
    timer::{After, Due, Notice, TimerV1},
};
use fuyu_system_data::{
    db::{DbV1, Open},
    fs::{Edit, FsV1, Step},
};
use fuyu_system_net::{
    charset::CharsetV1,
    net::{NetV1, Request},
    tls::TlsV1,
};

use super::*;

struct NoPlugins;

impl Runner for NoPlugins {
    fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
        unreachable!("no plugin is started here")
    }
}

struct NoNotices;

impl DueSink for NoNotices {
    fn due(&self, _: &str, _: &Due, _: &Notice) {}
    fn dismiss(&self, _: &str, _: &str) {}
}

pub(crate) fn kernel(dir: &TestDir, runtime: &tokio::runtime::Runtime) -> Kernel {
    kernel_with(dir, runtime, Arc::new(NoPlugins))
}

pub(crate) fn kernel_with(
    dir: &TestDir,
    runtime: &tokio::runtime::Runtime,
    runner: Arc<dyn Runner>,
) -> Kernel {
    Kernel::new(Options {
        home: dir.path().join("home"),
        runner,
        tells: Arc::new(|_| {}),
        locale: "zh-CN".into(),
        utc_offset_min: Box::new(|| 480),
        fallback: BTreeSet::new(),
        limits: Limits::default(),
        runtime: runtime.handle().clone(),
    })
}

struct QuietRunning {
    hears: Arc<dyn Hears>,
}

impl Running for QuietRunning {
    fn turn(&self, _messages: u32, batch: Vec<u8>) {
        let Ok(items) = serde_json::from_slice::<Vec<serde_json::Value>>(&batch) else {
            return;
        };
        let mut replies = Vec::new();
        for item in items {
            if let Some(id) = item.get("start").and_then(|v| v.get("id")).and_then(|v| v.as_u64()) {
                replies.push(serde_json::json!({ "done": { "id": id, "body": { "serves": [] } } }));
            } else if let Some(id) = item.get("stop").and_then(|v| v.get("id")).and_then(|v| v.as_u64()) {
                replies.push(serde_json::json!({ "done": { "id": id, "body": null } }));
            }
        }
        if !replies.is_empty() {
            let bytes = serde_json::to_vec(&replies).unwrap();
            self.hears.answer(bytes, true);
        }
    }

    fn stop(&self) {}
}

#[derive(Default)]
pub(crate) struct QuietRunner {
    hears: Mutex<Option<Arc<dyn Hears>>>,
}

impl QuietRunner {
    pub(crate) fn lose_process(&self) {
        let until = Instant::now() + Duration::from_secs(10);
        let hears = loop {
            if let Some(hears) = self.hears.lock().unwrap().clone() {
                break hears;
            }
            assert!(Instant::now() < until, "plugin launched");
            std::thread::sleep(Duration::from_millis(10));
        };
        hears.ended(Ending::ProcessLost {
            running: false,
            alone: false,
        });
    }
}

impl Runner for QuietRunner {
    fn launch(&self, _launch: Launch, hears: Arc<dyn Hears>) -> Launching<'_> {
        *self.hears.lock().unwrap() = Some(Arc::clone(&hears));
        Box::pin(async move { Ok(Arc::new(QuietRunning { hears }) as Arc<dyn Running>) })
    }
}

pub(crate) fn install_quiet(
    dir: &TestDir,
    runtime: &tokio::runtime::Runtime,
    kernel: &Kernel,
    id: &str,
) {
    let folder = dir.path().join("pkg").join(id.replace('/', "_"));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("plugin.wasm"), "").unwrap();
    let manifest = format!(
        "id = \"{id}\"\nruntime = \"rust\"\nversion = \"1.0.0\"\nlicense = \"MIT\"\nicon = \"box\"\ntitle = {{ zh = \"测\", en = \"Test\" }}\nsummary = {{ zh = \"\", en = \"\" }}\n"
    );
    std::fs::write(folder.join("plugin.toml"), manifest).unwrap();
    runtime
        .block_on(kernel.install(folder, true, Patience::User))
        .unwrap();
}

#[test]
fn the_base_groups_register_once_and_answer_through_the_kernel() {
    let dir = TestDir::new("system-all-base");
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .expect("a runtime");
    let kernel = kernel(&dir, &runtime);
    let root = dir.path().join("data");
    let folder = root.clone();
    let data_dir = Arc::new(move |plugin: &str| folder.join(plugin));
    let register = || -> Result<(), String> {
        timer(&kernel, root.join("timers.json"), Arc::new(NoNotices))?;
        data(&kernel, data_dir.clone())?;
        net(&kernel, "fuyu-test", data_dir.clone(), None, None)?;
        integration(&kernel, root.clone())?;
        Ok(())
    };
    register().expect("registered");
    let again = register().expect_err("registered twice");
    assert!(again.ends_with("is already there"), "{again}");

    let (rang, rings) = mpsc::channel();
    let _listening = kernel
        .listen(TimerV1::due(), &(), move |due: Due| {
            let _ = rang.send(due.id);
        })
        .expect("listening");
    let timers = kernel.service::<TimerV1>();
    let after = After::new("soon".into(), 20);
    runtime
        .block_on(timers.after(Caller::default(), after))
        .expect("set");
    assert_eq!(
        rings.recv_timeout(Duration::from_secs(10)).as_deref(),
        Ok("soon")
    );

    let opened = runtime
        .block_on(kernel.service::<DbV1>().open(
            Caller::default(),
            Open::new(":memory:".into()),
        ))
        .expect("opened");
    assert!(opened.db > 0);
    let _ = kernel.service::<NetV1>();
    let _ = kernel.service::<TlsV1>();
    let _ = kernel.service::<CharsetV1>();
}

#[test]
fn what_a_plugin_touches_is_noted_and_never_refused() {
    let dir = TestDir::new("system-all-noted");
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .expect("a runtime");
    let kernel = kernel(&dir, &runtime);
    let root = dir.path().join("data");
    let data_dir = Arc::new(move |plugin: &str| root.join(plugin));
    let db = data(&kernel, data_dir.clone()).expect("registered");
    let net = net(&kernel, "fuyu-test", data_dir, None, None).expect("registered");
    let open = Open::new(to_slash(&dir.path().join("outside.db")));
    db.open("@a/b", &open).expect("opened");
    let closed = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("a port");
    let request = Request::new(format!("http://{closed}/x"));
    let failed = runtime.block_on(net.request("@a/b", request, |_| Ok(())));
    assert_eq!(failed.map_err(|error| error.code), Err(Code::Unreachable));
    let note = crate::trace::tracer(&kernel);
    record(&note, "@a/b", What::Program, "https://example.com");
    record(&note, "@a/b", What::OtherSecret, "@a/c/token");
    record(&note, "@a/b", What::Lent, "@a/c");
    record(&note, "@a/b", What::Notifications, "Chat, Mail.*");
    let traces = kernel.traces("@a/b");
    let seen = |did: Did, what: &str| {
        traces
            .iter()
            .any(|trace| trace.did == did && trace.what.ends_with(what))
    };
    assert!(seen(Did::OutsideWrite, "/outside.db"));
    assert!(seen(Did::Domain, &closed.to_string()));
    assert!(seen(Did::Program, "https://example.com"));
    assert!(seen(Did::OtherSecret, "@a/c/token"));
    assert!(seen(Did::Lent, "@a/c"));
    assert!(seen(Did::Notifications, "Chat, Mail.*"));
    assert_eq!(traces.len(), 6);
}

#[test]
fn large_data_files_secrets_and_clipboard_register_once() {
    let dir = TestDir::new("system-all-files");
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .expect("a runtime");
    let kernel = kernel(&dir, &runtime);
    let root = dir.path().join("data");
    let folder = root.clone();
    let data_dir: app_system_base::place::DataDir =
        Arc::new(move |plugin: &str| folder.join(plugin));
    let register = || -> Result<(), String> {
        let blobs = blob(&kernel, root.join("blobs"), data_dir.clone())?;
        fs(&kernel, data_dir.clone(), blobs.clone())?;
        clipboard(&kernel, root.join("clipboard"), blobs)?;
        secrets(&kernel, &root, "com.tixxin.fuyu-next.test.")?;
        Ok(())
    };
    register().expect("registered");
    assert!(register().is_err());
}

#[test]
fn an_edited_file_is_put_back_without_the_plugin() {
    let dir = TestDir::new("system-all-undo");
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .expect("a runtime");
    let root = dir.path().join("data");
    let start = || {
        let root = root.clone();
        let data_dir: DataDir = Arc::new(move |plugin: &str| root.join(plugin));
        let kernel = kernel(&dir, &runtime);
        let blobs = Blobs::new(
            dir.path().join("spill"),
            Places::new(data_dir.clone(), silent()),
        );
        fs(&kernel, data_dir, blobs).expect("registered");
        kernel
    };
    let file = dir.path().join("settings.json");
    let before = "{ \"mine\": 1 } // yes\n";
    std::fs::write(&file, before).expect("written");
    let edit = Edit::new(to_slash(&file), "{ \"mine\": 1, \"hooks\": [{ \"run\": \"/h/fuyu x\" }] } // yes\n".into(), vec![Step::CutItems {
            under: vec!["hooks".into()],
            words: "/h/fuyu".into(),
        }]);
    let kernel = start();
    let files = kernel.service::<FsV1>();
    let caller = Caller::of(&Arc::from("@a/b"));
    runtime.block_on(files.edit(caller, edit)).expect("edited");
    let now = || std::fs::read_to_string(&file).expect("read");
    runtime.block_on(kernel.close());
    assert!(now().contains("/h/fuyu"), "quitting leaves it");
    drop((files, kernel));
    runtime.block_on(start().put_everything_back());
    assert_eq!(now().replace(' ', ""), before.replace(' ', ""));
}
