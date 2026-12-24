use std::{
    collections::BTreeSet,
    sync::{Arc, mpsc},
    time::Duration,
};

use app_kernel::{Allowed, Hears, Kernel, Launch, Launching, Limits, Options, Patience, Runner};
use app_system_base::{test_dir::TestDir, timer::DueSink};
use fuyu_system_base::{
    Caller,
    timer::{After, Due, Notice, TimerV1},
};
use fuyu_system_data::db::{DbV1, Open};
use fuyu_system_net::net::NetV1;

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

fn kernel(dir: &TestDir, runtime: &tokio::runtime::Runtime) -> Kernel {
    Kernel::new(Options {
        home: dir.path().join("home"),
        runner: Arc::new(NoPlugins),
        tells: Arc::new(|_| {}),
        locale: "zh-CN".into(),
        utc_offset_min: Box::new(|| 480),
        fallback: BTreeSet::new(),
        limits: Limits::default(),
        runtime: runtime.handle().clone(),
    })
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
        net(&kernel, "fuyu-test", data_dir.clone())?;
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
    let after = After {
        id: "soon".into(),
        millis: 20,
        notice: None,
    };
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
            Open {
                path: ":memory:".into(),
                reset_if_damaged: false,
            },
        ))
        .expect("opened");
    assert!(opened.db > 0);
    let _ = kernel.service::<NetV1>();
}

#[test]
fn a_plugin_reaches_only_what_it_was_allowed() {
    let dir = TestDir::new("system-all-allowed");
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .expect("a runtime");
    let kernel = kernel(&dir, &runtime);
    let outside = dir.path().join("outside.db");
    std::fs::write(&outside, "").expect("written");
    let manifest = format!(
        "id = \"@a/b\"\nversion = \"1.0.0\"\nlicense = \"MIT\"\nicon = \"i.svg\"\nlocal_network = true\ndatabases = ['{}']\n[title]\nzh = \"b\"\nen = \"b\"\n[summary]\nzh = \"b\"\nen = \"b\"\n",
        outside.display()
    );
    let package = dir.path().join("made");
    std::fs::create_dir_all(&package).expect("made");
    std::fs::write(package.join("plugin.toml"), manifest).expect("written");
    let root = dir.path().join("data");
    let db = data(&kernel, Arc::new(move |plugin: &str| root.join(plugin))).expect("registered");
    let open = Open {
        path: outside.to_string_lossy().replace('\\', "/"),
        reset_if_damaged: false,
    };
    assert!(db.open("@a/b", &open).is_err());
    runtime
        .block_on(kernel.install(package, false, Patience::User))
        .expect("installed");
    assert!(db.open("@a/b", &open).is_ok());
    assert!(db.open("@a/c", &open).is_err());
    let database = Allowed {
        databases: kernel.plugins()[0].allowed.databases.clone(),
        ..Allowed::default()
    };
    runtime
        .block_on(kernel.forbid("@a/b", database))
        .expect("forbidden");
    assert!(db.open("@a/b", &open).is_err());
    assert!(kernel.grants().local_network("@a/b"));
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
