use std::{collections::BTreeSet, sync::Arc};

use app_kernel::{Hears, Kernel, Launch, Launching, Limits, Options, Runner};

use super::*;

struct NoPlugins;

impl Runner for NoPlugins {
    fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
        unreachable!("no plugin is started here")
    }
}

#[cfg(any(windows, target_os = "macos"))]
type Register = fn(&Kernel) -> Result<(), String>;

#[cfg(windows)]
fn keys(kernel: &Kernel) -> Result<(), String> {
    input(kernel, Arc::new(|_, _, _| {}), None, None).map(drop)
}

#[cfg(target_os = "macos")]
fn keys(kernel: &Kernel) -> Result<(), String> {
    input(kernel, Arc::new(|_| {}), Arc::new(|_, _, _| {}), None, None).map(drop)
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn every_group_registers_once() {
    let home = std::env::temp_dir().join(format!("fuyu-system-all-{}", std::process::id()));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("a runtime");
    let kernel = Kernel::new(Options {
        home,
        runner: Arc::new(NoPlugins),
        tells: Arc::new(|_| {}),
        locale: "zh-CN".into(),
        utc_offset_min: Box::new(|| 480),
        fallback: BTreeSet::new(),
        limits: Limits::default(),
        runtime: runtime.handle().clone(),
    });
    let tones: Register = |kernel| sound(kernel, &Default::default()).map(drop);
    let pasting: Register = |kernel| paste(kernel, Arc::new(|_, _| Box::pin(async { true })), None);
    let granting: Register = |kernel| permission(kernel, permissions(Arc::new(|work| work())));
    let groups: [Register; 7] = [tones, screen, machine, keys, desktop, pasting, granting];
    for register in groups {
        assert_eq!(register(&kernel), Ok(()));
    }
    for register in groups {
        let again = register(&kernel).expect_err("registered twice");
        assert!(again.ends_with("is already there"), "{again}");
    }
}
