use app_shell_core::{
    open::{apps::{AppAction, AppRule}, scenes::Front},
    settings::IslandSettings,
};
use app_system_base::{clock::ManualClock, timer::TimerService};
use futures::{FutureExt, channel::mpsc::UnboundedReceiver};
use fuyu_system_base::{Caller, Contract, Parts, Wire, timer::{Cancel, TimerV1}};
use fuyu_system_sound::audio::Play;
use gpui::WindowHandle;

use super::*;

struct Rig {
    _folder: tempfile::TempDir,
    clock: Arc<ManualClock>,
    timer: Arc<Timer>,
    wire: Arc<dyn Wire>,
    inbox: UnboundedReceiver<Event>,
    queued: Queued,
    slips: Slips,
    island: WindowHandle<Island>,
    played: Arc<Mutex<Vec<Play>>>,
    stopped: Arc<Mutex<Vec<String>>>,
}

impl Rig {
    fn open(cx: &mut TestAppContext) -> Self {
        cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
        let folder = tempfile::tempdir().unwrap();
        let (chime, played, stopped) = Chime::test_recorded(folder.path().join("sounds"));
        let (events, inbox) = futures::channel::mpsc::unbounded();
        let clock = Arc::new(ManualClock::starting_at(1_800_000_000_000));
        let streams = Streams::default();
        let timer = Arc::new(Timer::new(Setup {
            file: Some(folder.path().join("timers.json")),
            clock: clock.clone(),
            events: Arc::new(streams.clone()),
            due: Arc::new(Bells { events, chime: chime.clone() }),
            threaded: false,
            #[cfg(windows)]
            messages: None,
        }));
        let wire = TimerV1::serve(Arc::new(TimerService {
            timer: timer.clone(),
            streams,
            sleep: Arc::new(|_| Box::pin(std::future::ready(()))),
        }));
        let slips = Slips::with(
            Box::new(SilentPost), Box::new(|_, _| None), Box::new(|| None),
            Lang::En, folder.path().join("tray.png"),
        );
        let mut settings = IslandSettings::default();
        settings.scenes.apps.push(AppRule {
            process: "game".into(), action: AppAction::Quiet, ..Default::default()
        });
        let host = Rc::new(SpyHost(Default::default()));
        let island = cx.add_window(move |_, _| {
            Island::new(host, settings, Desk::default(), Room { width: 1000.0, height: 700.0 })
        });
        island.update(cx, |island, window, cx| island.show(true, window, cx)).unwrap();
        Self {
            _folder: folder, clock, timer, wire, inbox, queued: Queued::with_chime(chime),
            slips, island, played, stopped,
        }
    }

    fn next(&mut self) -> Ring {
        let Ok(Event::Ring(ring)) = self.inbox.try_recv() else { panic!("missing timer event") };
        ring
    }

    fn deliver(&self, ring: Ring, cx: &mut TestAppContext) {
        self.island.update(cx, |island, window, cx| {
            deliver(&self.queued, &self.slips, ring, Lang::En, island, window, cx);
        }).unwrap();
        cx.run_until_parked();
    }

    fn step(&mut self, cx: &mut TestAppContext) {
        self.timer.step();
        let ring = self.next();
        self.deliver(ring, cx);
    }

    fn rust(&self, owner: &str, notice: Notice) {
        let request = After::new("tea".into(), 0).with_notice(Some(notice));
        TimerV1::proxy(self.wire.clone()).after(Caller::of(&Arc::from(owner)), request)
            .now_or_never().unwrap().unwrap();
    }

    fn node(&self, body: &[u8]) {
        let caller = Caller::of(&Arc::from("@a/node"));
        self.wire.call(caller, "after", body.to_vec(), Parts::default()).now_or_never().unwrap().unwrap();
    }

    fn plays(&self) -> Vec<Play> {
        self.played.lock().unwrap().clone()
    }
}

fn rising() -> Notice {
    notice(&["done"], true)
        .with_sound(Some(sounds::COMPLETE.into()))
        .with_volume(Some(0.35))
        .with_fade_in_ms(20_000)
        .with_repeat(0)
}

#[gpui::test]
fn rust_and_node_reach_the_player_when_shown_and_queued(cx: &mut TestAppContext) {
    let mut rig = Rig::open(cx);
    rig.rust("@a/rust", rising());
    rig.step(cx);
    assert_eq!(rig.plays().len(), 1);
    assert!(rig.island.update(cx, |island, _, _| {
        island.desk().banners().shown().is_some_and(|shown| shown.id == key("@a/rust", "tea"))
    }).unwrap());
    rig.node(br#"{"id":"tea","millis":0,"notice":{"title":"node","sound":"complete","volume":0.35,"fadeInMs":20000,"repeat":0,"expiresAfterMs":1000}}"#);
    rig.step(cx);
    let node = key("@a/node", "tea");
    assert!(rig.queued.presentations.borrow()[&node].first);
    let plays = rig.plays();
    assert_eq!(plays.len(), 2);
    assert_ne!(plays[0].id, plays[1].id);
    for play in &plays {
        assert_eq!((play.volume, play.fade_in_ms, play.looping), (0.35, 20_000, true));
        assert!(play.path.ends_with("/complete.wav"));
    }

    rig.queued.forget(&node);
    rig.step(cx);
    assert!(!rig.queued.presentations.borrow()[&node].first);
    assert_eq!(rig.plays().len(), 2);
    assert!(rig.stopped.lock().unwrap().is_empty());
    rig.clock.pass(1_001);
    rig.step(cx);
    assert!(!rig.queued.presentations.borrow().contains_key(&node));
    assert_eq!(*rig.stopped.lock().unwrap(), [plays[1].id.clone()]);
    rig.queued.hush_all(&rig.slips);
    assert_eq!(*rig.stopped.lock().unwrap(), [plays[1].id.clone(), plays[0].id.clone()]);
}

#[gpui::test]
fn automatic_quiet_stops_an_active_fade_and_blocks_new_ones(cx: &mut TestAppContext) {
    let mut rig = Rig::open(cx);
    rig.rust("@a/rust", rising());
    rig.step(cx);
    let mark = rig.plays()[0].id.clone();
    rig.island.update(cx, |island, window, cx| {
        let game = Front { process: "game".into(), here: true, ..Default::default() };
        island.look_around(Some(&game), window, cx);
        assert!(island.desk().is_quiet());
        refresh_notices(&rig.queued, &rig.slips, island, window, cx);
    }).unwrap();
    assert_eq!(*rig.stopped.lock().unwrap(), [mark]);
    rig.rust("@a/quiet", rising());
    rig.step(cx);
    rig.island.update(cx, |island, window, cx| {
        island.look_around(None, window, cx);
        assert!(!island.desk().is_quiet());
    }).unwrap();
    cx.run_until_parked();
    assert_eq!(rig.plays().len(), 1);
}

#[gpui::test]
fn refusing_a_source_or_dismissing_before_start_does_not_play(cx: &mut TestAppContext) {
    let mut rig = Rig::open(cx);
    rig.island.update(cx, |island, _, _| {
        let mut wishes = Wishes::default();
        wishes.sources_off.insert((FUYU.into(), key("@a/refused", "tea")));
        island.set_wishes(wishes);
    }).unwrap();
    rig.rust("@a/refused", rising());
    rig.step(cx);
    assert!(rig.plays().is_empty());
    rig.rust("@a/rust", rising());
    rig.timer.step();
    let ring = rig.next();
    rig.island.update(cx, |island, window, cx| {
        deliver(&rig.queued, &rig.slips, ring, Lang::En, island, window, cx);
        rig.queued.hush_all(&rig.slips);
    }).unwrap();
    cx.run_until_parked();
    assert!(rig.plays().is_empty());
}

#[gpui::test]
fn a_new_silent_timer_hushes_an_unheard_ring_with_the_same_key(cx: &mut TestAppContext) {
    let mut rig = Rig::open(cx);
    rig.rust("@a/rust", rising());
    rig.step(cx);
    let first = rig.plays()[0].id.clone();
    rig.rust("@a/rust", rising().with_sound(None));
    rig.step(cx);
    assert_eq!(rig.plays().len(), 1);
    assert_eq!(*rig.stopped.lock().unwrap(), [first]);
}

#[gpui::test]
fn a_revoked_ticket_cannot_replace_a_new_ring_and_zero_is_not_a_default(cx: &mut TestAppContext) {
    let mut rig = Rig::open(cx);
    rig.rust("@a/rust", rising());
    rig.timer.step();
    let old = rig.next();
    rig.timer.cancel("@a/rust", &Cancel::new("tea".into())).unwrap();
    rig.step(cx);
    rig.rust("@a/rust", rising().with_volume(Some(0.0)).with_fade_in_ms(0).with_repeat(1));
    rig.step(cx);
    rig.deliver(old, cx);
    let plays = rig.plays();
    assert_eq!(plays.len(), 1);
    assert_eq!((plays[0].volume, plays[0].fade_in_ms, plays[0].looping), (0.0, 0, false));
    assert!(rig.stopped.lock().unwrap().is_empty());
    rig.rust("@a/silent", rising().with_sound(None));
    rig.step(cx);
    assert_eq!(rig.plays().len(), 1);
    rig.node(br#"{"id":"tea","millis":0,"notice":{"title":"legacy","sound":"unknown","repeat":1}}"#);
    rig.step(cx);
    let legacy = rig.plays().pop().unwrap();
    assert!(legacy.path.ends_with("/complete.wav"));
    assert_eq!((legacy.volume, legacy.fade_in_ms, legacy.looping), (1.0, 0, false));
}
