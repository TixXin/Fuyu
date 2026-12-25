use std::{
    path::PathBuf,
    sync::{Arc, Mutex, TryLockError},
};

use app_kernel::Kernel;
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
    doors: Doors,
    changed: PerPlugin<()>,
    busy: Mutex<()>,
}

fn tell(backup: Backup) -> told::Backup {
    told::Backup {
        name: backup.name,
        version: backup.version,
        made_at: backup.made_ms,
        reason: match backup.reason {
            Reason::Update => told::Reason::Update,
            Reason::Asked => told::Reason::Asked,
            Reason::BeforeRestore => told::Reason::BeforeRestore,
        },
        files: u32::try_from(backup.files).unwrap_or(u32::MAX),
        bytes: backup.bytes,
        left_out: backup.left_out,
    }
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
        Box::pin(aside(move || desk.make()))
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
    let desk = Arc::new(Desk { data, doors, changed: changed.clone(), busy: Mutex::default() });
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
mod tests {
    use std::{
        fs,
        sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    };

    use super::*;

    struct World {
        home: tempfile::TempDir,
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
        let desk = Desk { data: home.path().to_owned(), doors, changed: PerPlugin::default(), busy: Mutex::default() };
        World { home, yes, asked, reopened, shared: Shared(Arc::new(desk)) }
    }

    fn user() -> Caller {
        Caller { by_user: true, ..Caller::default() }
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
        assert!(world.shared.restore(user(), Restore { name: made.name.clone() }).await.unwrap());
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
        let back = || Restore { name: made.name.clone() };
        assert_eq!(world.shared.restore(Caller::default(), back()).await.unwrap_err().code, "not-allowed");
        assert_eq!(world.asked.load(Ordering::SeqCst), 0);
        assert!(!world.shared.restore(user(), back()).await.unwrap());
        for name in ["", "..", "../..", "20270115T080000123Z-1"] {
            assert_eq!(world.shared.restore(user(), Restore { name: name.into() }).await.unwrap_err().code, "not-found", "{name}");
        }
        assert_eq!((world.asked.load(Ordering::SeqCst), world.reopened.load(Ordering::SeqCst)), (1, 0));
        assert_eq!(Kept::new(world.home.path(), &room).before_opening(VERSION).unwrap().restored, None);
    }

    #[tokio::test]
    async fn one_at_a_time() {
        let world = world();
        let held = world.shared.0.busy.lock().unwrap();
        assert_eq!(world.shared.0.make().unwrap_err().code, "busy");
        drop(held);
        assert!(world.shared.0.make().is_ok());
    }
}
