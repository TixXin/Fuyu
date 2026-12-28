use super::*;
use app_kernel::{Hears, Launch, Launching, Limits, Options, Runner};
use fuyu_contracts_plugins::notifications::Action;
use crate::words::Lang;

struct Never;

impl Runner for Never {
    fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
        unreachable!()
    }
}

fn kernel(home: PathBuf) -> Kernel {
    Kernel::new(Options {
        home,
        runner: Arc::new(Never),
        tells: Arc::new(|_| {}),
        locale: "en".into(),
        utc_offset_min: Box::new(|| 0),
        fallback: Default::default(),
        limits: Limits::default(),
        runtime: tokio::runtime::Handle::current(),
    })
}

fn desk(kernel: &Kernel, slips: &Arc<Slips>, file: PathBuf) -> Desk {
    Desk {
        kernel: kernel.downgrade(), slips: Arc::downgrade(slips), active: HashMap::new(),
        next: 0, file, pending: Vec::new(), sent: HashSet::new(), streams: Streams::default(),
        veiled: Arc::default(),
    }
}

fn post(desk: &mut Desk, allowed: bool) -> oneshot::Receiver<Result<Delivery, Failure>> {
    let (reply, wait) = oneshot::channel();
    desk.show("tea".into(), Show {
        id: "n".into(), title: "ready".into(), body: "code 1234".into(), replace: true,
        actions: vec![Action { action: "go".into(), label: "Open".into() }],
    }, allowed, reply);
    wait
}

#[tokio::test]
async fn quiet_replaced_closed_and_replayed_presses_are_separate() {
    let cover = Arc::new(std::sync::Mutex::new(Some(super::super::Cover::default())));
    let (slips, sent, folder) = super::super::tests::beneath(Lang::En, cover.clone());
    let slips = Arc::new(slips);
    let kernel = kernel(folder.path().join("home"));
    let mut desk = desk(&kernel, &slips, folder.path().join("pressed.json"));
    assert_eq!(post(&mut desk, false).await.unwrap().unwrap().state, DeliveryState::Unavailable);
    assert!(sent.0.lock().unwrap().is_empty());
    let before = post(&mut desk, true);
    let old = desk.next;
    let after = post(&mut desk, true);
    assert_eq!(before.await.unwrap().unwrap().state, DeliveryState::Unavailable);
    desk.press(old, Some("go".into()));
    assert!(desk.pending.is_empty());
    let seq = desk.next;
    desk.press(seq, Some("go".into()));
    desk.press(seq, Some("go".into()));
    assert_eq!(after.await.unwrap().unwrap().state, DeliveryState::Shown);
    let Loaded::Ready(saved) = store::load::<Vec<(String, Acted)>>(&desk.file) else { panic!() };
    assert_eq!(saved, vec![("tea".into(), Acted { id: "n".into(), seq, action: Some("go".into()) })]);
    let (jobs, inbox) = mpsc::channel();
    assert!(slips.direct.set(Mailbox(jobs, Arc::default())).is_ok());
    desk.pending = saved;
    let heard = app_system_base::flow::Heard::default();
    let mut listening = desk.streams.listen("tea", SERVICE, "acted", heard.out::<Acted>(), || {});
    assert!(app_system_base::flow::begin(&mut listening).is_pending());
    desk.deliver("other");
    assert!(heard.take().is_empty());
    desk.deliver("tea");
    desk.deliver("tea");
    assert_eq!(heard.take(), [serde_json::json!({"id":"n", "action":"go", "seq":seq})]);
    assert!(matches!(inbox.try_recv(), Ok(Job::Received(confirmed)) if confirmed == seq));
    let last = post(&mut desk, true);
    let late = desk.next;
    desk.release("tea");
    desk.press(late, None);
    assert_eq!(last.await.unwrap().unwrap().state, DeliveryState::Unavailable);
    assert!(desk.pending.is_empty());
}

#[tokio::test]
async fn a_locked_or_unreadable_screen_gets_covered_words_until_it_is_known_to_be_open() {
    for locked in [Some(Cover { locked: true, hides: true }), None] {
        let cover = Arc::new(std::sync::Mutex::new(locked));
        let (slips, sent, folder) = super::super::tests::beneath(Lang::En, cover.clone());
        let slips = Arc::new(slips);
        let kernel = kernel(folder.path().join("home"));
        let mut desk = desk(&kernel, &slips, folder.path().join("pressed.json"));
        let wait = post(&mut desk, true);
        let seq = desk.next;
        desk.active.get_mut(&seq).unwrap().answer(seq, DeliveryState::Shown);
        assert_eq!(wait.await.unwrap().unwrap().state, DeliveryState::Shown);
        {
            let shown = sent.0.lock().unwrap();
            assert_eq!((shown[0].body.as_str(), shown[0].buttons.len()), ("1 new reminder", 0));
            assert!(!shown[0].title.contains("ready"));
        }
        desk.press(seq, Some("go".into()));
        desk.lift();
        assert!(desk.pending.is_empty() && desk.veiled.load(Ordering::SeqCst));
        assert_eq!(sent.0.lock().unwrap().len(), 1);
        *cover.lock().unwrap() = Some(Cover::default());
        desk.lift();
        desk.lift();
        {
            let shown = sent.0.lock().unwrap();
            assert_eq!(shown.len(), 2);
            assert_eq!((shown[1].id.as_str(), shown[1].body.as_str(), shown[1].buttons.len()), (shown[0].id.as_str(), "code 1234", 1));
            assert!(shown[1].silent && shown[1].passive);
        }
        *cover.lock().unwrap() = locked;
        desk.press(seq, None);
        assert_eq!(desk.pending, [("tea".into(), Acted { id: "n".into(), action: None, seq })]);
    }
}
