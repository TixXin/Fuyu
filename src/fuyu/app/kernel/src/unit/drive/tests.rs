use std::{sync::Mutex, task::{Context, Waker}, time::Duration};

use fuyu_api::{
    Caller, Closed, Command, Outbound, PluginRuntime::{self, Node, Rust}, PointEntry, Setting, SettingKind, SettingsQuery, raw,
    view::{Line, Span},
};
use tokio::sync::{mpsc, oneshot};

use super::*;
use crate::{BATCH_LIMIT, PluginRecord, Running, Why, unit::{Phase, pump::tests::setup_with_capacity}};

#[derive(Default)]
struct Recorder(Mutex<Vec<Inbound>>);

impl Running for Recorder {
    fn stop(&self) {}

    fn turn(&self, count: u32, batch: Vec<u8>) {
        assert!(batch.len() <= BATCH_LIMIT);
        let messages: Vec<Inbound> = serde_json::from_slice(&batch).unwrap();
        assert_eq!(messages.len(), count as usize);
        lock(&self.0).extend(messages);
    }
}

fn start(unit: &mut Unit) -> Arc<Recorder> {
    let run = Run::new(unit.package.clone().unwrap(), &unit.status, unit.run);
    lock(&unit.shared.launched).insert(unit.id.clone(), Arc::new(run));
    let recorder = Arc::new(Recorder::default());
    unit.copy = Some(recorder.clone());
    unit.phase = Phase::Running;
    unit.show(Status::Running);
    recorder
}

fn setup(runtime: PluginRuntime) -> (Kernel, Unit, mpsc::UnboundedReceiver<Msg>, Arc<Recorder>) {
    let (kernel, mut unit, mail) = setup_with_capacity(runtime, 16);
    let mut package = unit.package.as_deref().unwrap().clone();
    let manifest = Arc::make_mut(&mut package.manifest);
    manifest.points = [(Point::Window, "dock"), (Point::IslandPage, "main"), (Point::Widget, "card")]
        .map(|(point, id)| PointEntry::new(point, id.into(), Default::default())).into();
    let mut command = Command::new("receive".into(), Default::default());
    command.accepts.push("text".into());
    manifest.commands.push(command);
    let layout = Setting::new("layout".into(), SettingKind::Select, Default::default())
        .with_extra([("options_from".into(), serde_json::json!("layouts"))].into());
    manifest.settings.push(layout);
    let package = Arc::new(package);
    lock(&kernel.0.book).packages.insert(unit.id.clone(), package.clone());
    unit.package = Some(package);
    let recorder = start(&mut unit);
    (kernel, unit, mail, recorder)
}

fn bind(k: &Kernel, u: &Unit, surface: Surface, instance: Option<&Arc<()>>) -> Arc<DriveSource> {
    let Some(PluginRecord::Installed(owner)) = k.plugin_states().remove(&*u.id) else { panic!() };
    k.bind_drive(&u.id, &owner, surface, instance.map(Arc::downgrade)).unwrap()
}

fn writer(page: &Arc<DriveSource>) -> Arc<DriveWriter> {
    page.writer("position".into()).unwrap()
}

fn drive(message: &Inbound, expected: f64, finished: bool) -> bool {
    matches!(message, Inbound::Drive { name, value, final_value }
        if name == "position" && *value == expected && *final_value == finished)
}

#[tokio::test(start_paused = true)]
async fn a_drive_never_wakes_or_renews_user_time_and_a_sent_batch_is_not_replayed() {
    for runtime in [Rust, Node] {
        let (k, mut u, mut mail, first) = setup(runtime);
        let page = bind(&k, &u, Surface::new(Point::Window, "dock#left"), None);
        for name in ["", "audio.volume", "screen.brightness", &"x".repeat(257)] {
            assert!(page.writer(name.into()).is_none());
        }
        let control = writer(&page);
        let at = Instant::now();
        assert!(!k.drive_checked(&control, at, f64::NAN, true));
        assert!(!k.drive_checked(&control, at - Duration::from_secs(2), 0.5, true));
        for (value, finished) in [(0.3, false), (0.6, true)] {
            assert!(k.drive_checked(&control, at, value, finished));
            u.hear(mail.try_recv().unwrap()).await;
        }
        assert!(!u.wants_to_run());
        u.pump();
        assert!(matches!(&lock(&first.0)[..], [a, b] if drive(a, 0.3, false) && drive(b, 0.6, true)));
        assert_eq!((u.next, u.user_at, u.unopened), (0, None, true));
        u.end_run(true).await;
        let second = start(&mut u);
        assert!(!k.drive_checked(&control, Instant::now(), 0.8, true));
        u.pump();
        assert!(mail.is_empty() && u.calm() && lock(&second.0).is_empty());
    }
}

#[derive(Debug, Clone, Copy)]
enum Lost { Off, Rest, Trial, Closing, Stopping, Timeout, Package, Run, Channel, Updating, Control }

#[tokio::test(start_paused = true)]
async fn changes_before_receipt_or_before_delivery_discard_only_the_original_drive() {
    for runtime in [Rust, Node] {
        for queued in [false, true] {
            for lost in [
                Lost::Off, Lost::Rest, Lost::Trial, Lost::Closing, Lost::Stopping, Lost::Timeout,
                Lost::Package, Lost::Run, Lost::Channel, Lost::Updating, Lost::Control,
            ] {
                let (k, mut u, mut mail, recorder) = setup(runtime);
                let page = bind(&k, &u, Surface::page("main"), None);
                let control = writer(&page);
                let at = Instant::now();
                assert!(k.drive_checked(&control, at, 0.5, true));
                if queued {
                    u.hear(mail.try_recv().unwrap()).await;
                    assert!(matches!(u.queue.front(), Some(Queued::CheckedDrive(_))));
                }
                let (tx, other) = mpsc::unbounded_channel();
                match lost {
                    Lost::Off => lock(&k.0.book).roster.plugins.get_mut(&*u.id).unwrap().off = Some(Why::User),
                    Lost::Rest => u.rest(None, oneshot::channel().0),
                    Lost::Trial => {
                        u.trial = Some(oneshot::channel().0);
                        u.held = Some(Default::default());
                        u.show(Status::Updating);
                    }
                    Lost::Closing => k.0.closing.store(true, Ordering::SeqCst),
                    Lost::Stopping => lock(&k.0.launched)[&u.id].stopping.store(true, Ordering::SeqCst),
                    Lost::Timeout => tokio::time::advance(Duration::from_secs(2)).await,
                    Lost::Package => {
                        let new = Arc::new(u.package.as_deref().unwrap().clone());
                        lock(&k.0.book).packages.insert(u.id.clone(), new);
                    }
                    Lost::Run => {
                        let next = Run::new(u.package.clone().unwrap(), &u.status, u.run);
                        lock(&k.0.launched).insert(u.id.clone(), Arc::new(next));
                    }
                    Lost::Channel => lock(&k.0.book).units.get_mut(&u.id).unwrap().tx = tx,
                    Lost::Updating => lock(&k.0.book).roster.plugins.get_mut(&*u.id).unwrap().updating = Some("b".into()),
                    Lost::Control => {}
                }
                if !matches!(lost, Lost::Control | Lost::Rest) {
                    assert!(!k.drive_checked(&control, at, 0.9, true), "{lost:?}");
                }
                if matches!(lost, Lost::Control) { drop(control); }
                if !queued {
                    u.hear(mail.try_recv().unwrap()).await;
                    assert!(u.queue.is_empty(), "{lost:?}");
                }
                u.say(&Inbound::Cancel { id: 42 });
                u.pump();
                assert!(matches!(&lock(&recorder.0)[..], [Inbound::Cancel { id: 42 }]), "{lost:?}");
                assert!(mail.is_empty() && other.is_empty() && u.queue.is_empty());
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn full_batches_keep_the_original_writer_and_run_until_delivery() {
    for runtime in [Rust, Node] {
        for replace in [false, true] {
            let (k, mut u, mut mail, recorder) = setup(runtime);
            let page = bind(&k, &u, Surface::page("main"), None);
            let control = writer(&page);
            for id in 0..256 { u.say(&Inbound::Cancel { id }); }
            assert!(k.drive_checked(&control, Instant::now(), 0.3, false));
            u.hear(mail.try_recv().unwrap()).await;
            u.pump();
            assert_eq!(lock(&recorder.0).len(), 256);
            assert!(matches!(u.queue.front(), Some(Queued::CheckedDrive(_))));
            u.heard(b"[]", true).await;
            let next = if replace { start(&mut u) } else { recorder.clone() };
            u.pump();
            if replace {
                assert!(lock(&next.0).is_empty());
            } else {
                assert!(drive(&lock(&next.0)[256], 0.3, false));
            }
            assert!(u.queue.is_empty());
        }
    }
}

#[tokio::test(start_paused = true)]
async fn retiring_one_card_after_encoding_keeps_the_other_card_line_and_command() {
    for runtime in [Rust, Node] {
        let (k, mut u, mut mail, recorder) = setup(runtime);
        let (left, right) = (Arc::new(()), Arc::new(()));
        let card = |id: &str| Surface::new(Point::Widget, "card").with_instance(Some(format!("desktop/{id}")));
        let a = bind(&k, &u, card("1"), Some(&left));
        let b = bind(&k, &u, card("2"), Some(&right));
        let (one, two) = (writer(&a), writer(&b));
        assert!(k.drive_checked(&one, Instant::now(), 0.25, true));
        let surface = Surface::new(Point::Line, "progress");
        let content = raw(&Line::new().with_spans(vec![Span::new("等待")]).with_ttl_ms(8000)).unwrap();
        u.obey(Outbound::Put { surface: surface.clone(), content });
        let revision = k.placed(Point::Line)[0].revision;
        assert!(k.close_line(&u.id, surface, revision, Closed::Expired));
        assert!(k.drive_checked(&two, Instant::now(), 0.75, true));
        let package = u.package.clone().unwrap();
        let query = SettingsQuery {
            key: "layout".into(), options_from: "layouts".into(), query: String::new(), values: Default::default(),
        };
        let mut options = k.settings_options_for(package.manifest.clone(), query);
        assert!(options.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending());
        let id = u.id.clone();
        let left = Mutex::new(Some(left));
        let mut transfer = Box::pin(k.dispatch(
            (&id, Arc::downgrade(&package)), "receive", "text", serde_json::json!({"text":"sample"}),
            (Caller::new(), None), move || {
                lock(&left).take();
                Ok(())
            },
        ));
        assert!(transfer.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending());
        for _ in 0..5 { u.hear(mail.try_recv().unwrap()).await; }
        u.pump();
        assert!(matches!(&lock(&recorder.0)[..], [
            Inbound::Closed { why: Closed::Expired, .. }, message,
            Inbound::Call { id: 1, method, .. }, Inbound::Command { id: 2, .. }
        ] if drive(message, 0.75, true) && method == Inbound::SETTINGS_OPTIONS));
        u.heard(br#"[{"done":{"id":1,"body":{"key":"layout","items":["a"]}}},{"done":{"id":2,"body":null}}]"#, true).await;
        assert_eq!(options.await.unwrap().key, "layout");
        transfer.await.unwrap();
        assert!(u.calm() && mail.is_empty());
    }
}

#[tokio::test(start_paused = true)]
async fn the_candidate_first_look_and_restored_copy_cannot_receive_the_old_release() {
    for (before, after) in [(Rust, Rust), (Rust, Node), (Node, Rust), (Node, Node)] {
        let (k, mut u, mut mail, first) = setup(before);
        let original = u.package.clone().unwrap();
        let page = bind(&k, &u, Surface::page("main"), None);
        let old = writer(&page);
        assert!(k.drive_checked(&old, Instant::now(), 0.8, false));
        u.hear(mail.try_recv().unwrap()).await;
        u.end_run(false).await;
        let mut candidate = (*original).clone();
        Arc::make_mut(&mut candidate.manifest).runtime = after;
        u.package = Some(Arc::new(candidate));
        let trial = start(&mut u);
        u.trial = Some(oneshot::channel().0);
        u.held = Some(Default::default());
        u.show(Status::Updating);
        assert!(!k.drive_checked(&old, Instant::now(), 0.9, true));
        assert!(mail.is_empty());
        u.say(&Inbound::Render { id: 1, surface: Surface::page("main"), frame: Default::default() });
        u.pump();
        assert!(matches!(&lock(&trial.0)[..], [Inbound::Render { .. }]));
        u.trial.take();
        u.end_run(false).await;
        u.package = Some(original);
        let restored = start(&mut u);
        assert!(!k.drive_checked(&old, Instant::now(), 0.9, true));
        let current = bind(&k, &u, Surface::page("main"), None);
        let new = writer(&current);
        assert!(k.drive_checked(&new, Instant::now(), 0.5, true));
        u.hear(mail.try_recv().unwrap()).await;
        u.pump();
        assert!(matches!(&lock(&restored.0)[..], [only] if drive(only, 0.5, true)));
        assert!(lock(&first.0).is_empty() && mail.is_empty());
    }
}
