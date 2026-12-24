use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{Arc, mpsc},
    time::Duration,
};

use app_kernel::{Hears, Kernel, Launch, Launching, Limits, Options, Runner};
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

#[test]
fn the_base_groups_register_once_and_answer_through_the_kernel() {
    let dir = TestDir::new("system-all-base");
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .expect("a runtime");
    let kernel = Kernel::new(Options {
        home: dir.path().join("home"),
        runner: Arc::new(NoPlugins),
        tells: Arc::new(|_| {}),
        locale: "zh-CN".into(),
        utc_offset_min: Box::new(|| 480),
        fallback: BTreeSet::new(),
        limits: Limits::default(),
        runtime: runtime.handle().clone(),
    });
    let root = dir.path().join("data");
    let folder = root.clone();
    let data_dir = Arc::new(move |plugin: &str| folder.join(plugin));
    let nothing = |_: &str| Vec::<PathBuf>::new();
    let register = || -> Result<(), String> {
        timer(&kernel, root.join("timers.json"), Arc::new(NoNotices))?;
        data(&kernel, data_dir.clone(), Arc::new(nothing))?;
        net(&kernel, "fuyu-test", data_dir.clone())?;
        integration(&kernel, root.clone(), Arc::new(|_| Vec::new()))?;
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
