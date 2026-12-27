use std::{fs, path::Path, sync::Arc};

use crate::{Hears, Kernel, Launch, Launching, Options, Patience, Runner, lock};

use super::{Busy, Conflict, Provider, Unavailable};

const A: &str = "@north/timer";
const B: &str = "@south/timer";

struct Host;

impl Runner for Host {
    fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
        panic!("不应启动插件")
    }
}

async fn open(home: &Path) -> Kernel {
    let kernel = Kernel::new(Options {
        home: home.join("engine"),
        runner: Arc::new(Host),
        tells: Arc::new(|_| {}),
        locale: "zh-CN".into(),
        utc_offset_min: Box::new(|| 0),
        fallback: Default::default(),
        limits: Default::default(),
        runtime: tokio::runtime::Handle::current(),
    });
    for id in [A, B] {
        let folder = home.join(id);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("plugin.wasm"), "").unwrap();
        fs::write(folder.join("plugin.toml"), format!(r#"
id = "{id}"
version = "1.0"
license = "MIT"
icon = "box"
title = {{ zh = "计时器", en = "Timer" }}
summary = {{ zh = "", en = "" }}
"#)).unwrap();
        kernel.install_off(folder, false, Patience::User).await.unwrap();
    }
    kernel
}

#[tokio::test]
async fn a_busy_provider_keeps_its_background_update_and_releases_the_rest() {
    let home = tempfile::tempdir().unwrap();
    let kernel = open(home.path()).await;
    let (first, second) = {
        let book = lock(&kernel.0.book);
        (book.units[A].gate.clone(), book.units[B].gate.clone())
    };
    let (updating, cancelled) = second.background().await.unwrap();
    for ids in [[A, B], [B, A]] {
        let result = kernel.try_with_installed_providers(ids.into(), || panic!("不能写入"));
        assert_eq!(result, Err(Busy));
        assert!(first.serial.try_lock().is_ok());
        assert!(kernel.0.changes.try_write().is_ok());
    }
    assert!(!cancelled.unwrap().has_changed().unwrap());
    drop(updating);
    let exclusive = kernel.0.changes.try_write().unwrap();
    assert_eq!(kernel.try_with_installed_providers([A].into(), || ()), Err(Busy));
    drop(exclusive);
    kernel.try_with_installed_providers([A, B].into(), || {
        assert!(kernel.0.book.try_lock().is_ok());
        assert!(kernel.0.changes.try_write().is_err());
        assert!(first.serial.try_lock().is_err());
        assert!(second.serial.try_lock().is_err());
    }).unwrap();
    assert!(first.serial.try_lock().is_ok());
    assert!(second.serial.try_lock().is_ok());
    kernel.close().await;
}

#[tokio::test]
async fn a_stale_unit_or_package_cannot_guard_a_replacement() {
    let home = tempfile::tempdir().unwrap();
    let kernel = open(home.path()).await;
    {
        let mut book = lock(&kernel.0.book);
        let captured = Provider::capture(&book, A).unwrap();
        assert_eq!(captured.check(&book), Ok(()));
        let other = book.units[B].clone();
        let slot = book.units.get_mut(A).unwrap();
        let original = std::mem::replace(slot, other);
        assert_eq!(captured.check(&book), Err(Conflict));
        *book.units.get_mut(A).unwrap() = original;
        let package = book.packages.get_mut(A).unwrap();
        *package = Arc::new((**package).clone());
        assert_eq!(captured.check(&book), Err(Conflict));
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let old = std::mem::replace(&mut book.units.get_mut(A).unwrap().tx, tx);
        drop(rx);
        let closed = Provider::capture(&book, A).unwrap();
        assert_eq!(closed.check(&book), Err(Unavailable));
        book.units.get_mut(A).unwrap().tx = old;
    }
    kernel.close().await;
}
