use std::{
    path::PathBuf,
    sync::{Arc, Mutex, TryLockError},
};

use app_kernel::{Kernel, KernelRef};
use app_market::backup::{Backup, Backups as Kept, Reason, Trouble, copy_live};
use app_system_base::flow::PerPlugin;
use fuyu_contracts_plugins::backup::{self as told, Backups, BackupsV1, Restore};
use fuyu_system_base::{BoxFuture, Caller, Failure};

use super::{VERSION, room};

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

pub struct Doors {
    pub ask: Box<dyn Fn(&Backup) -> bool + Send + Sync>,
    pub reopen: Box<dyn Fn() + Send + Sync>,
}

struct Desk {
    data: PathBuf,
    kernel: KernelRef,
    doors: Doors,
    changed: PerPlugin<()>,
    busy: Mutex<()>,
}

fn tell(backup: Backup) -> told::Backup {
    told::Backup::new()
        .with_name(backup.name)
        .with_version(backup.version)
        .with_made_at(backup.made_ms)
        .with_reason(match backup.reason {
            Reason::Update => told::Reason::Update,
            Reason::Asked => told::Reason::Asked,
            Reason::BeforeRestore => told::Reason::BeforeRestore,
        })
        .with_files(u32::try_from(backup.files).unwrap_or(u32::MAX))
        .with_bytes(backup.bytes)
        .with_left_out(backup.left_out)
}

fn failure(trouble: &Trouble) -> Failure {
    let code = match trouble {
        Trouble::NoRoom { .. } => "no-room",
        Trouble::Damaged(_) | Trouble::Refused(_) => "damaged",
        Trouble::Missing => Failure::NOT_FOUND,
        Trouble::Failed(_) => "failed",
    };
    Failure::new(code, trouble.to_string())
}

impl Desk {
    fn all(&self) -> Vec<Backup> {
        Kept::new(&self.data, &room).list()
    }

    fn alone<T>(&self, act: impl FnOnce() -> Result<T, Failure>) -> Result<T, Failure> {
        let _held = match self.busy.try_lock() {
            Ok(held) => held,
            Err(TryLockError::Poisoned(held)) => held.into_inner(),
            Err(TryLockError::WouldBlock) => return Err(Failure::new("busy", "another backup or restore is not done yet")),
        };
        act()
    }

    fn make(&self) -> Result<told::Backup, Failure> {
        self.alone(|| {
            let begun = std::time::Instant::now();
            let name = Kept::new(&self.data, &room).make(VERSION, Reason::Asked, Some(&copy_live)).map_err(|trouble| {
                log::error!("the data was not backed up: {trouble}");
                failure(&trouble)
            })?;
            log::info!("the data is backed up as {name} in {} ms", begun.elapsed().as_millis());
            self.changed.send("", &());
            self.all().into_iter().find(|backup| backup.name == name).map(tell).ok_or_else(|| failure(&Trouble::Missing))
        })
    }

    fn restore(&self, name: &str) -> Result<bool, Failure> {
        self.alone(|| {
            let known = self.all().into_iter().find(|backup| backup.name == name);
            let backup = known.ok_or_else(|| failure(&Trouble::Missing))?;
            if !(self.doors.ask)(&backup) {
                return Ok(false);
            }
            Kept::new(&self.data, &room).ask_restore(name).map_err(|trouble| failure(&trouble))?;
            log::info!("the user goes back to {name}");
            (self.doors.reopen)();
            Ok(true)
        })
    }
}

async fn aside<T: Send + 'static>(work: impl FnOnce() -> Result<T, Failure> + Send + 'static) -> Result<T, Failure> {
    let done = tokio::task::spawn_blocking(work).await;
    done.unwrap_or_else(|error| Err(Failure::new("failed", error.to_string())))
}

struct Shared(Arc<Desk>);

impl Backups for Shared {
    fn list(&self, _: Caller, (): ()) -> Answer<'_, Vec<told::Backup>> {
        let desk = Arc::clone(&self.0);
        Box::pin(aside(move || Ok(desk.all().into_iter().map(tell).collect())))
    }

    fn make(&self, _: Caller, (): ()) -> Answer<'_, told::Backup> {
        let desk = Arc::clone(&self.0);
        Box::pin(async move {
            let kernel = desk.kernel.upgrade().ok_or_else(|| Failure::new("failed", "Fuyu is closing"))?;
            let held = kernel.prepare_backup().await
                .map_err(|why| Failure::new("failed", why))?
                .ok_or_else(|| Failure::new("busy", "a backup or plugin change is in progress"))?;
            aside(move || {
                let _held = held;
                desk.make()
            }).await
        })
    }

    fn restore(&self, caller: Caller, request: Restore) -> Answer<'_, bool> {
        let desk = Arc::clone(&self.0);
        Box::pin(async move {
            if !caller.by_user {
                return Err(Failure::new("not-allowed", "only the user can go back to a backup"));
            }
            aside(move || desk.restore(&request.name)).await
        })
    }
}

pub fn serve(kernel: &Kernel, data: PathBuf, doors: Doors) -> Result<(), String> {
    let changed = PerPlugin::default();
    let desk = Arc::new(Desk { data, kernel: kernel.downgrade(), doors, changed: changed.clone(), busy: Mutex::default() });
    kernel.system(
        "backup",
        |_| {},
        move |ctx| {
            ctx.provide::<BackupsV1>(Arc::new(Shared(desk))).event(BackupsV1::changed(), move |_, (), out| changed.listen("", out));
            Ok(())
        },
    )
}

#[cfg(test)]
#[path = "../../../kernel/tests/fake/mod.rs"]
mod fake;

#[cfg(test)]
mod tests {
    use std::{
        fs,
        sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    };

    use super::*;

    struct World {
        home: tempfile::TempDir,
        kernel: Kernel,
        yes: Arc<AtomicBool>,
        asked: Arc<AtomicUsize>,
        reopened: Arc<AtomicUsize>,
        shared: Shared,
    }

    fn world() -> World {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir_all(home.path().join("engine")).unwrap();
        fs::write(home.path().join("engine/settings.json"), "{\"a\":1}").unwrap();
        let (yes, asked, reopened) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let (says, count, opens) = (yes.clone(), asked.clone(), reopened.clone());
        let doors = Doors {
            ask: Box::new(move |_| {
                count.fetch_add(1, Ordering::SeqCst);
                says.load(Ordering::SeqCst)
            }),
            reopen: Box::new(move || {
                opens.fetch_add(1, Ordering::SeqCst);
            }),
        };
        let fakes = Arc::new(fake::Fakes::default());
        fakes.script("writes", || fake::plain(&[], |message, out| {
            if matches!(message, fuyu_api::Inbound::Start(_)) {
                out.keep(serde_json::json!(42));
            }
            Ok(())
        }));
        let kernel = Kernel::new(app_kernel::Options {
            home: home.path().join("engine"),
            runner: Arc::new(fake::FakeRunner(fakes)),
            tells: Arc::new(|_| {}),
            locale: "zh-CN".into(),
            utc_offset_min: Box::new(|| 0),
            fallback: Default::default(),
            limits: app_kernel::Limits { save_after: std::time::Duration::from_secs(3600), ..Default::default() },
            runtime: tokio::runtime::Handle::current(),
        });
        let desk = Desk { data: home.path().to_owned(), kernel: kernel.downgrade(), doors, changed: PerPlugin::default(), busy: Mutex::default() };
        World { home, kernel, yes, asked, reopened, shared: Shared(Arc::new(desk)) }
    }

    fn user() -> Caller {
        Caller::new().with_by_user(true)
    }

    #[tokio::test]
    async fn a_backup_is_made_listed_and_put_back_at_the_next_start() {
        let world = world();
        let made = world.shared.make(Caller::default(), ()).await.unwrap();
        assert_eq!((made.reason, made.files, made.version.as_str()), (told::Reason::Asked, 1, VERSION));
        assert_eq!(world.shared.list(Caller::default(), ()).await.unwrap(), std::slice::from_ref(&made));
        let settings = world.home.path().join("engine/settings.json");
        fs::write(&settings, "{\"a\":2}").unwrap();
        world.yes.store(true, Ordering::SeqCst);
        assert!(world.shared.restore(user(), Restore::new(made.name.clone())).await.unwrap());
        assert_eq!(world.reopened.load(Ordering::SeqCst), 1);
        assert_eq!(fs::read_to_string(&settings).unwrap(), "{\"a\":2}", "nothing changes while Fuyu is open");
        let opening = Kept::new(world.home.path(), &room).before_opening(VERSION).unwrap();
        assert_eq!(opening.restored, Some(Ok(made.name)));
        assert_eq!(fs::read_to_string(&settings).unwrap(), "{\"a\":1}");
    }

    #[tokio::test]
    async fn nothing_goes_back_without_the_user() {
        let world = world();
        let made = world.shared.make(Caller::default(), ()).await.unwrap();
        let back = || Restore::new(made.name.clone());
        assert_eq!(world.shared.restore(Caller::default(), back()).await.unwrap_err().code, "not-allowed");
        assert_eq!(world.asked.load(Ordering::SeqCst), 0);
        assert!(!world.shared.restore(user(), back()).await.unwrap());
        for name in ["", "..", "../..", "20270115T080000123Z-1"] {
            assert_eq!(world.shared.restore(user(), Restore::new(name.into())).await.unwrap_err().code, "not-found", "{name}");
        }
        assert_eq!((world.asked.load(Ordering::SeqCst), world.reopened.load(Ordering::SeqCst)), (1, 0));
        assert_eq!(Kept::new(world.home.path(), &room).before_opening(VERSION).unwrap().restored, None);
    }

    #[tokio::test]
    async fn one_at_a_time() {
        let world = world();
        {
            let _held = world.shared.0.busy.lock().unwrap();
            assert_eq!(world.shared.0.make().unwrap_err().code, "busy");
        }
        let held = world.kernel.prepare_backup().await.unwrap().unwrap();
        assert_eq!(world.shared.make(user(), ()).await.unwrap_err().code, "busy");
        drop(held);
        assert!(world.shared.make(user(), ()).await.is_ok());
    }

    #[tokio::test]
    async fn a_manual_backup_waits_for_pending_state_and_reports_write_failures() {
        let world = world();
        let home = world.home.path();
        let package = home.join("incoming");
        fs::create_dir(&package).unwrap();
        fs::write(package.join("plugin.toml"), r#"id = "@a/x"
version = "1.0.0"
license = "MIT"
icon = "i.svg"
title = { zh = "甲", en = "A" }
summary = { zh = "甲", en = "A" }"#).unwrap();
        fs::write(package.join("plugin.wasm"), "writes").unwrap();
        world.kernel.install(package, false, app_kernel::Patience::User).await.unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            while world.kernel.status("@a/x") != Some(app_kernel::Status::Running) {
                tokio::task::yield_now().await;
            }
        }).await.unwrap();
        let state = home.join("engine/kept/@a/x/state.json");
        assert!(!state.exists());
        fs::create_dir_all(&state).unwrap();
        let make = || world.shared.make(Caller::default(), ());
        assert_eq!(make().await.unwrap_err().code, "failed");
        let backups = Kept::new(home, &room);
        assert!(backups.list().is_empty());
        fs::remove_dir(&state).unwrap();
        let made = make().await.unwrap();
        assert_eq!(fs::read(&state).unwrap(), b"42");
        world.kernel.close().await;
        fs::write(&state, "old").unwrap();
        backups.ask_restore(&made.name).unwrap();
        assert_eq!(backups.before_opening(VERSION).unwrap().restored, Some(Ok(made.name)));
        assert_eq!(fs::read(&state).unwrap(), b"42");
    }
}
