use std::{sync::Mutex, time::Duration};

use app_kernel::{Hears, Launch, Launching, Options, Preferences, Runner, Which};
use futures::{FutureExt, executor::block_on};
use fuyu_api::BoxFuture;
use fuyu_contracts_plugins::backup::{Backups as Api, FakeBackups};
use tokio::sync::{mpsc, oneshot};

use super::*;
use crate::{
    Desk, Source,
    tests::{lock, source::Told},
};

struct NoPlugins;

impl Runner for NoPlugins {
    fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
        panic!("backups must not start a plugin")
    }
}

struct World {
    desk: Desk,
    kernel: Arc<Kernel>,
    _home: tempfile::TempDir,
}

impl World {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let desk = Desk::new(Preferences::open(home.path().join("settings.json")).0);
        let kernel = Arc::new(Kernel::new(Options {
            home: home.path().join("engine"),
            runner: Arc::new(NoPlugins),
            tells: Arc::new(|_| {}),
            locale: "zh-CN".into(),
            utc_offset_min: Box::new(|| 0),
            fallback: Default::default(),
            limits: Default::default(),
            runtime: tokio::runtime::Handle::current(),
        }));
        Self { desk, kernel, _home: home }
    }

    fn serve(&self, api: Arc<dyn Api>) {
        self.kernel.system("backup", |_| {}, |ctx| {
            ctx.provide::<BackupsV1>(api);
            Ok(())
        }).unwrap();
    }

    fn connect(&self) -> Backups {
        self.desk.ready(self.kernel.clone());
        let source: &dyn Source = &self.desk;
        source.backups().unwrap()
    }
}

#[derive(Default)]
struct Host {
    data: FakeBackups,
    calls: Mutex<Vec<(&'static str, bool)>>,
    list_error: Mutex<Option<Failure>>,
    making: tokio::sync::Mutex<()>,
}

impl Api for Host {
    fn list(&self, caller: Caller, (): ()) -> BoxFuture<'_, Result<Vec<Backup>, Failure>> {
        lock(&self.calls).push(("list", caller.by_user));
        if let Some(error) = lock(&self.list_error).clone() {
            return Box::pin(std::future::ready(Err(error)));
        }
        self.data.list(caller, ())
    }

    fn make(&self, caller: Caller, (): ()) -> BoxFuture<'_, Result<Backup, Failure>> {
        lock(&self.calls).push(("make", caller.by_user));
        Box::pin(async move {
            let _held = self.making.try_lock().map_err(|_| Failure::new("busy", "in progress"))?;
            tokio::task::yield_now().await;
            self.data.make(caller, ()).await
        })
    }

    fn restore(&self, caller: Caller, request: Restore) -> BoxFuture<'_, Result<bool, Failure>> {
        lock(&self.calls).push(("restore", caller.by_user));
        self.data.restore(caller, request)
    }
}

fn saved() -> Backup {
    Backup::new()
        .with_name("one".into())
        .with_version("1.2.3".into())
        .with_made_at(1_800_000_000_123)
        .with_reason(Reason::BeforeRestore)
        .with_files(3)
        .with_bytes(1 << 35)
        .with_left_out(vec!["engine/notes.db".into()])
}

#[test]
fn only_the_ready_host_can_provide_global_backups() {
    let mut service = Service {
        name: SERVICE.into(),
        provider: Some("@example/other".into()),
        phase: ServicePhase::Ready,
    };
    assert!(!provided_by_fuyu(&service));
    service.provider = Some("fuyu".into());
    service.phase = ServicePhase::Starting;
    assert!(!provided_by_fuyu(&service));
    service.phase = ServicePhase::Ready;
    assert!(provided_by_fuyu(&service));
}

#[tokio::test]
async fn unsupported_starting_and_unavailable_are_not_empty_lists() {
    async fn unavailable(session: Backups, error: Error) {
        assert_eq!(session.availability(), Err(error));
        assert_eq!(session.list().await.unwrap_err(), error);
        assert_eq!(session.make().await, Err(error));
        assert_eq!(session.watch().err(), Some(error));
    }

    assert!(Told::default().backups().is_none());
    let world = World::new();
    unavailable(world.desk.backups().unwrap(), Error::KernelNotReady).await;
    unavailable(world.connect(), Error::ServiceUnavailable).await;
    world.serve(Arc::new(FakeBackups::default()));
    let session = world.desk.backups().unwrap();
    assert!(session.list().await.unwrap().entries().is_empty());
    assert_eq!(session.watch().err(), Some(Error::ServiceUnavailable));
}

#[test]
fn settings_can_call_from_outside_the_kernel_runtime_with_no_market_or_plugins() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_time()
        .build()
        .unwrap();
    for which in [Which::All, Which::Nothing] {
        let world = {
            let _here = runtime.enter();
            World::new()
        };
        let host = Arc::new(Host::default());
        world.serve(host.clone());
        runtime.block_on(world.kernel.start(which));
        let session = world.connect();
        assert!(world.kernel.plugins().is_empty());
        assert!(world.desk.facts().shop.is_none());
        assert_eq!(session.availability(), Ok(()));
        assert!(lock(&host.calls).is_empty());
        assert!(block_on(session.list()).unwrap().entries().is_empty());
        let made = block_on(session.make()).unwrap();
        let shown = block_on(session.list()).unwrap();
        assert_eq!(shown.entries(), std::slice::from_ref(&made));

        host.data.set_says_no(true);
        let back = || block_on(session.request_restore(&shown, &made.name));
        assert_eq!(back(), Ok(RestoreReceipt::Cancelled));
        assert!(host.data.restored().is_empty());
        host.data.set_says_no(false);
        assert_eq!(back(), Ok(RestoreReceipt::RestartScheduled));
        assert_eq!(host.data.restored(), [made.name]);
        assert_eq!(*lock(&host.calls), [
            ("list", false), ("make", false), ("list", false),
            ("list", false), ("restore", true),
            ("list", false), ("restore", true),
        ]);
        runtime.block_on(world.kernel.close());
    }
}

#[tokio::test]
async fn stale_or_ambiguous_choices_never_reach_confirmation() {
    let world = World::new();
    let host = Arc::new(Host::default());
    world.serve(host.clone());
    let session = world.connect();
    let one = saved();
    let two = saved().with_name("two".into());
    host.data.set_backups(vec![one.clone()]);
    let shown = session.list().await.unwrap();
    assert_eq!(shown.entries(), std::slice::from_ref(&one));
    let back = |name| session.request_restore(&shown, name);
    host.data.set_backups(vec![two.clone()]);
    assert_eq!(back("two").await, Err(Error::Missing));
    assert_eq!(back("one").await, Err(Error::Missing));
    assert_eq!(back("").await, Err(Error::Missing));
    for replacement in [
        saved().with_version("1.2.4".into()),
        saved().with_made_at(one.made_at + 1),
        saved().with_reason(Reason::Update),
        saved().with_files(4),
        saved().with_bytes(one.bytes + 1),
        saved().with_left_out(Vec::new()),
    ] {
        host.data.set_backups(vec![replacement]);
        assert_eq!(back("one").await, Err(Error::Changed));
    }
    host.data.set_backups(vec![one.clone(), one.clone()]);
    let ambiguous = session.list().await.unwrap();
    assert_eq!(back("one").await, Err(Error::Changed));
    host.data.set_backups(vec![two, one]);
    assert_eq!(session.request_restore(&ambiguous, "one").await, Err(Error::Changed));
    *lock(&host.list_error) = Some(Failure::new("failed", "cannot read"));
    assert_eq!(back("one").await, Err(Error::Failed));
    assert!(lock(&host.calls).iter().all(|call| *call == ("list", false)));
    *lock(&host.list_error) = None;
    assert_eq!(back("one").await, Ok(RestoreReceipt::RestartScheduled));
    assert_eq!(host.data.restored(), ["one"]);
}

#[tokio::test]
async fn identical_entries_from_another_kernel_require_a_new_selection() {
    let first = World::new();
    let second = World::new();
    let data = Arc::new(FakeBackups::default());
    data.set_backups(vec![saved()]);
    first.serve(data.clone());
    second.serve(data.clone());
    let shown = first.connect().list().await.unwrap();
    assert_eq!(second.connect().request_restore(&shown, "one").await, Err(Error::Changed));
    assert!(data.restored().is_empty());
}

#[tokio::test]
async fn a_second_make_reports_the_hosts_busy_result_without_retrying() {
    let world = World::new();
    let host = Arc::new(Host::default());
    world.serve(host.clone());
    let session = world.connect();
    let mut first = std::pin::pin!(session.make());
    assert!(futures::poll!(first.as_mut()).is_pending());
    assert_eq!(session.make().await, Err(Error::Busy));
    let made = first.await.unwrap();
    assert_eq!(session.list().await.unwrap().entries(), &[made]);
    assert_eq!(*lock(&host.calls), [("make", false), ("make", false), ("list", false)]);
}

#[tokio::test]
async fn service_failures_do_not_become_cancellation_or_success() {
    let world = World::new();
    let data = Arc::new(FakeBackups::default());
    data.set_backups(vec![saved()]);
    world.serve(data.clone());
    let session = world.connect();
    let shown = session.list().await.unwrap();
    for (code, error) in [
        ("busy", Error::Busy),
        (Failure::NOT_FOUND, Error::Missing),
        ("no-room", Error::NoRoom),
        ("damaged", Error::Damaged),
        (Failure::NOT_READY, Error::ServiceUnavailable),
        (Failure::TIMEOUT, Error::UnknownOutcome),
        (Failure::PEER_GONE, Error::UnknownOutcome),
        ("failed", Error::Failed),
    ] {
        data.set_refusal(Some(Failure::new(code, "refused")));
        assert_eq!(session.make().await, Err(error));
        assert_eq!(session.request_restore(&shown, "one").await, Err(error));
    }
    assert!(data.restored().is_empty());
}

#[tokio::test]
async fn changes_coalesce_and_dropping_the_page_stops_the_subscription() {
    let world = World::new();
    let data = Arc::new(FakeBackups::default());
    let (opened, mut listening) = mpsc::unbounded_channel();
    world.kernel.system("backup", |_| {}, |ctx| {
        ctx.provide::<BackupsV1>(data).event(BackupsV1::changed(), move |_, (), out| {
            let (held, closed) = oneshot::channel::<()>();
            opened.send((out, closed)).unwrap();
            Box::pin(async move {
                let _held = held;
                std::future::pending().await
            })
        });
        Ok(())
    }).unwrap();
    let session = world.connect();
    let mut changes = session.watch().unwrap();
    let limit = Duration::from_secs(5);
    let (out, closed) = tokio::time::timeout(limit, listening.recv()).await.unwrap().unwrap();
    assert!(session.list().await.unwrap().entries().is_empty());
    let made = session.make().await.unwrap();
    out.send(&()).unwrap();
    out.send(&()).unwrap();
    assert_eq!(changes.changed().now_or_never(), Some(Ok(())));
    assert!(changes.changed().now_or_never().is_none());
    assert_eq!(session.list().await.unwrap().entries(), &[made]);
    out.send(&()).unwrap();
    assert_eq!(changes.changed().now_or_never(), Some(Ok(())));
    drop(changes);
    assert!(tokio::time::timeout(limit, closed).await.unwrap().is_err());
    let mut reopened = session.watch().unwrap();
    let (next, _) = tokio::time::timeout(limit, listening.recv()).await.unwrap().unwrap();
    out.send(&()).unwrap();
    assert!(reopened.changed().now_or_never().is_none());
    next.send(&()).unwrap();
    assert_eq!(reopened.changed().now_or_never(), Some(Ok(())));
}
