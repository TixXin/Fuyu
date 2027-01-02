use std::{
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use app_system_base::{
    Code, Result,
    blob::Blobs,
    flow::{Heard as Events, begin},
    place::Places,
    subscription::Subscription,
    test_dir::TestDir,
};
use fuyu_system_capture::{
    pick::{Button, Chosen, Fill, Finish, Level, LongShot, Open, Patch, Patching, Redact, SAVE, Shot, Then},
    screen::{Brightness, Display, Rect},
};
use serde_json::{Value, json};

use super::*;
use crate::{
    long::{Phase, Steer},
    screen::{Camera, Changed, Monitors, Reader},
};

const PATIENCE: Duration = Duration::from_secs(10);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect::new(x, y, width, height)
}

fn display(id: &str, bounds: Rect) -> Display {
    Display::new(id.to_owned(), bounds, bounds, 1.5, false)
}

struct Two;

impl Monitors for Two {
    fn displays(&self) -> Result<Vec<Display>> {
        Ok(vec![display("left", rect(-8, 0, 8, 6)), display("main", rect(0, 0, 10, 8))])
    }

    fn open_reader(&self) -> Reader {
        Box::new(|| Ok(Brightness::new(1.0, false)))
    }

    fn set_brightness(&self, _: f32) -> Result<()> {
        Ok(())
    }

    fn watch_displays(&self, _: Changed) -> Result<Subscription> {
        Ok(Subscription::new(|| {}))
    }
}

#[derive(Default)]
struct Glass {
    broken: Mutex<Vec<String>>,
}

impl Camera for Glass {
    fn region(&self, area: Rect) -> Result<Picture> {
        if lock(&self.broken).iter().any(|id| id == "region") {
            return Err(Error::failed("the screen is locked"));
        }
        Ok(picture(area.width, area.height))
    }

    fn display(&self, display: &Display) -> Result<Picture> {
        if lock(&self.broken).contains(&display.id) {
            return Err(Error::failed("the screen is locked"));
        }
        Ok(picture(display.bounds.width, display.bounds.height))
    }

    fn window(&self, window: &str) -> Result<(Rect, Picture)> {
        if window != "70" || !lock(&self.broken).iter().any(|id| id == "alone") {
            return Err(Error::gone("the window is closed"));
        }
        Ok((rect(1, 1, 4, 3), picture(4, 3)))
    }

    fn windows(&self) -> Result<Vec<(String, Rect)>> {
        Ok(vec![("70".to_owned(), rect(1, 1, 4, 3)), ("71".to_owned(), rect(-4, 2, 8, 2))])
    }

    fn parts(&self, window: &str, _: usize) -> Vec<Rect> {
        if window == "70" { vec![rect(2, 2, 1, 1)] } else { Vec::new() }
    }
}

fn picture(width: i32, height: i32) -> Picture {
    Picture { width: width as u32, height: height as u32, rgba: [10u8, 20, 30, 255].repeat((width * height) as usize).into() }
}

fn named(order: &Order) -> &'static str {
    match order {
        Order::Open { .. } => "open",
        Order::Windows { .. } => "windows",
        Order::Mark { .. } => "mark",
        Order::Patch { .. } => "patch",
        Order::GoOn { .. } => "go on",
        Order::Close { .. } => "close",
        Order::Escape { .. } => "escape",
        Order::Long { .. } => "long",
        Order::Progress { .. } => "progress",
    }
}

struct Told(Mutex<mpsc::Sender<Order>>);

impl Stage for Told {
    fn order(&self, order: Order) {
        drop(lock(&self.0).send(order));
    }
}

#[derive(Default, Clone)]
struct Escapes {
    held: Arc<AtomicUsize>,
    pressed: Arc<Mutex<Option<Pressed>>>,
    during_grab: Arc<Mutex<Option<Pressed>>>,
}

impl Keys for Escapes {
    fn hold_escape(&self, pressed: Pressed) -> Result<Subscription> {
        let during = lock(&self.during_grab).take();
        if let Some(during) = during {
            during();
        }
        self.held.fetch_add(1, Ordering::SeqCst);
        *lock(&self.pressed) = Some(pressed);
        let held = Arc::clone(&self.held);
        Ok(Subscription::new(move || {
            held.fetch_sub(1, Ordering::SeqCst);
        }))
    }
}

struct Rig {
    picks: Arc<Picks>,
    camera: Arc<Glass>,
    orders: mpsc::Receiver<Order>,
    events: Events,
    escapes: Escapes,
    ear: Mutex<Option<Ear>>,
    blobs: Blobs,
    _flow: Flow,
    _dir: TestDir,
}

fn rig() -> Rig {
    let camera = Arc::new(Glass::default());
    let screens = Arc::new(Screens::new(Arc::new(Two), Arc::clone(&camera) as _));
    let dir = TestDir::new("pick");
    let home = dir.path().to_path_buf();
    let places = Places::new(Arc::new(move |_| home.clone()), app_system_base::trace::silent());
    let blobs = Blobs::new(dir.path().join("blobs"), places);
    let (give, orders) = mpsc::channel();
    let escapes = Escapes::default();
    let picks = Picks::new(screens, blobs.clone(), Arc::new(Told(Mutex::new(give))), Arc::new(escapes.clone()));
    let events = Events::default();
    let mut flow = picks.listen("@a/b", events.out());
    let _ = begin(&mut flow);
    Rig { picks, camera, orders, events, escapes, ear: Mutex::default(), blobs, _flow: flow, _dir: dir }
}

impl Rig {
    fn order(&self) -> Order {
        self.orders.recv_timeout(PATIENCE).expect("an order")
    }

    fn open(&self, open: Open) -> (u64, Vec<Frozen>) {
        let session = self.picks.open("@a/b", open).expect("opened").session;
        match self.order() {
            Order::Open { session: told, screens, ear, .. } => {
                assert_eq!(told, session);
                *lock(&self.ear) = Some(ear);
                (session, screens)
            }
            other => panic!("{}", named(&other)),
        }
    }

    fn event(&self) -> Value {
        let until = Instant::now() + PATIENCE;
        loop {
            let mut told = self.events.take();
            if !told.is_empty() {
                assert_eq!(told.len(), 1, "{told:?}");
                return told.remove(0);
            }
            assert!(Instant::now() < until, "no event");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn pick(&self, session: u64, button: Option<&str>) {
        let selection = Selection { button: button.map(str::to_owned), screen: 2, area: rect(1, 1, 4, 3), window: Some(0), marked: false, picture: picture(4, 3) };
        self.picks.heard(session, Heard::Picked(Box::new(selection)));
    }
}

fn quiet() -> Open {
    Open::new().with_windows_only(true)
}

#[test]
fn every_screen_is_frozen_with_the_windows_in_its_own_pixels() {
    let rig = rig();
    let (_, screens) = rig.open(quiet().with_chosen(Some(Chosen::Area(rect(-2, 1, 3, 2)))));
    assert_eq!(screens.iter().map(|screen| (screen.screen, screen.display.id.as_str())).collect::<Vec<_>>(), [(1, "left"), (2, "main")]);
    assert_eq!(screens[0].windows.iter().map(|window| (window.id, window.bounds)).collect::<Vec<_>>(), [(1, rect(4, 2, 4, 2))]);
    assert_eq!(screens[1].windows.iter().map(|window| (window.id, window.bounds)).collect::<Vec<_>>(), [(0, rect(1, 1, 4, 3)), (1, rect(0, 2, 4, 2))]);
    assert_eq!((screens[0].chosen, screens[1].chosen), (Some(rect(6, 1, 2, 2)), None));
}

#[test]
fn controls_follow_when_windows_alone_are_not_wanted() {
    let rig = rig();
    let (session, _) = rig.open(Open::default());
    for screen in [1, 2] {
        match rig.order() {
            Order::Windows { session: told, screen: on, windows } => {
                assert_eq!((told, on), (session, screen));
                let inside = windows.iter().find(|window| window.id == 0).map(|window| window.parts.clone());
                assert_eq!(inside, (screen == 2).then(|| vec![rect(2, 2, 1, 1)]));
            }
            other => panic!("{}", named(&other)),
        }
    }
}

#[test]
fn one_cover_at_a_time_and_a_broken_screen_leaves_the_others() {
    let rig = rig();
    lock(&rig.camera.broken).push("left".to_owned());
    let (session, screens) = rig.open(quiet());
    assert_eq!(screens.len(), 1);
    assert_eq!(rig.picks.open("@c/d", quiet()).unwrap_err().code, Code::Busy);
    rig.picks.finish("@c/d", Finish::new(session, Then::Close)).unwrap();
    assert!(rig.picks.open("@c/d", quiet()).is_err(), "only the owner can close it");
    rig.picks.finish("@a/b", Finish::new(session, Then::Close)).unwrap();
    assert!(matches!(rig.order(), Order::Close { .. }));
    lock(&rig.camera.broken).push("main".to_owned());
    assert_eq!(rig.picks.open("@a/b", quiet()).unwrap_err().code, Code::Failed);
    lock(&rig.camera.broken).clear();
    assert!(rig.picks.open("@a/b", quiet()).is_ok(), "a failure does not leave the cover taken");
}

#[test]
fn what_is_picked_arrives_as_a_png_of_the_plugin_at_its_place_on_the_desktop() {
    let rig = rig();
    let (session, _) = rig.open(quiet());
    rig.pick(session, None);
    let event = rig.event();
    let shot = &event["what"]["done"];
    assert_eq!(event["session"], json!(session));
    assert_eq!((&shot["area"], &shot["display"], &shot["window"]), (&json!({"x": 1, "y": 1, "width": 4, "height": 3}), &json!("main"), &json!("70")));
    let png = rig.blobs.bytes("@a/b", shot["blob"].as_u64().unwrap()).unwrap();
    assert!(png.starts_with(b"\x89PNG"));
}

#[test]
fn a_button_pressed_again_before_the_answer_is_dropped() {
    let rig = rig();
    let (session, _) = rig.open(quiet());
    rig.pick(session, Some("save"));
    assert_eq!(rig.event()["what"]["button"]["button"], "save");
    rig.pick(session, Some("save"));
    rig.picks.finish("@a/b", Finish::new(session, Then::GoOn { notice: "no room".into() })).unwrap();
    assert!(matches!(rig.order(), Order::GoOn { notice, .. } if notice == "no room"));
    rig.pick(session, Some("pin"));
    assert_eq!(rig.event()["what"]["button"]["button"], "pin");
}

#[test]
fn areas_to_cover_are_moved_from_the_picture_to_the_screen() {
    let rig = rig();
    let (session, _) = rig.open(quiet());
    let early = rig.picks.redact("@a/b", Redact::new(session, Vec::new()));
    assert_eq!(early.unwrap_err().code, Code::Invalid);
    rig.pick(session, Some("redact"));
    rig.event();
    let areas = vec![rect(1, 1, 10, 10), rect(20, 20, 1, 1)];
    assert_eq!(rig.picks.redact("@c/d", Redact::new(session, areas.clone())).unwrap_err().code, Code::NotFound);
    rig.picks.redact("@a/b", Redact::new(session, areas)).unwrap();
    assert!(matches!(rig.order(), Order::Mark { areas, .. } if areas == [rect(2, 2, 3, 2)]));
    assert!(matches!(rig.order(), Order::GoOn { notice, .. } if notice.is_empty()));
}

#[test]
fn text_to_lay_is_moved_from_the_picture_to_the_screen_and_the_press_is_answered() {
    let rig = rig();
    let (session, _) = rig.open(quiet());
    let patch = |area| Patch::new(area, "你好".to_owned(), 12);
    let asked = |patches, notice: &str| Patching::new(session, patches, notice.to_owned());
    assert_eq!(rig.picks.patch("@a/b", asked(Vec::new(), "")).unwrap_err().code, Code::Invalid);
    rig.pick(session, Some("translate"));
    rig.event();
    let patches = vec![patch(rect(1, 1, 10, 10)), patch(rect(20, 20, 1, 1))];
    assert_eq!(rig.picks.patch("@c/d", asked(patches.clone(), "")).unwrap_err().code, Code::NotFound);
    assert_eq!(rig.picks.patch("@a/b", asked(vec![patch(rect(1, 1, 2, 2)); 513], "")).unwrap_err().code, Code::Invalid);
    rig.picks.patch("@a/b", asked(patches, "有一段没译出来")).unwrap();
    assert!(matches!(rig.order(), Order::Patch { patches, .. } if patches == [patch(rect(2, 2, 3, 2))]));
    assert!(matches!(rig.order(), Order::GoOn { notice, .. } if notice == "有一段没译出来"));
    rig.picks.patch("@a/b", asked(Vec::new(), "")).unwrap();
    assert!(matches!(rig.order(), Order::Patch { patches, .. } if patches.is_empty()));
}

#[test]
fn a_style_chosen_on_the_cover_reaches_the_plugin_that_opened_it() {
    let rig = rig();
    let (session, _) = rig.open(quiet());
    let style = Style::new(0x34C759, Level::Thick, Fill::Soft, true);
    rig.picks.heard(session, Heard::Styled(style));
    assert_eq!(rig.event(), json!({ "session": session, "what": { "styled": { "style": { "color": 3_458_905, "level": "thick", "fill": "soft", "boxed": true } } } }));
}

#[test]
fn esc_is_held_only_while_no_cover_has_the_keyboard() {
    let rig = rig();
    let (session, _) = rig.open(quiet());
    let ear = lock(&rig.ear).clone().unwrap();
    ear(Heard::NeedsEscape(true));
    rig.picks.heard(session, Heard::NeedsEscape(true));
    assert_eq!(rig.escapes.held.load(Ordering::SeqCst), 1);
    let pressed = lock(&rig.escapes.pressed).clone().unwrap();
    pressed();
    assert!(matches!(rig.order(), Order::Escape { .. }));
    rig.picks.heard(session, Heard::NeedsEscape(false));
    assert_eq!(rig.escapes.held.load(Ordering::SeqCst), 0);
    rig.picks.heard(session, Heard::NeedsEscape(true));
    rig.picks.heard(session, Heard::Cancelled);
    assert_eq!(rig.escapes.held.load(Ordering::SeqCst), 0);
    assert_eq!(rig.event()["what"], "cancelled");
    rig.picks.heard(session, Heard::Closed);
    assert!(rig.events.take().is_empty(), "a cover is over once");
    pressed();
    assert!(rig.orders.try_recv().is_err());
}

#[test]
fn a_plugin_that_goes_away_takes_its_cover_with_it() {
    let rig = rig();
    let (session, _) = rig.open(quiet());
    rig.picks.release("@c/d");
    assert!(rig.orders.try_recv().is_err());
    rig.picks.release("@a/b");
    assert!(matches!(rig.order(), Order::Close { session: closed } if closed == session));
    rig.pick(session, None);
    assert!(rig.picks.open("@c/d", quiet()).is_ok());
    assert!(rig.events.take().is_empty());
}

#[test]
fn buttons_need_their_own_ids() {
    let rig = rig();
    let twice = vec![Button::new("a".into(), "pin".into(), "A".into()).with_key(None); 2];
    assert_eq!(rig.picks.open("@a/b", quiet().with_buttons(twice)).unwrap_err().code, Code::Invalid);
    assert!(rig.picks.open("@a/b", quiet()).is_ok());
}

fn started(rig: &Rig) -> u64 {
    let session = rig.picks.long("@a/b", LongShot::new(rect(-12, -8, 32, 24))).expect("started").session;
    assert!(matches!(rig.order(), Order::Long { session: told, area, .. } if told == session && area == rect(-12, -8, 32, 24)));
    match rig.order() {
        Order::Progress { progress, .. } => assert_eq!((progress.length, progress.phase), (24, Phase::Ready)),
        other => panic!("{}", named(&other)),
    }
    session
}

#[test]
fn a_long_picture_released_while_grabbing_escape_never_opens() {
    let rig = rig();
    let picks = Arc::clone(&rig.picks);
    *lock(&rig.escapes.during_grab) = Some(Arc::new(move || picks.release("@a/b")));
    let request = LongShot::new(rect(-12, -8, 32, 24));
    let opened = rig.picks.long("@a/b", request).unwrap();
    assert!(matches!(rig.order(), Order::Close { session } if session == opened.session));
    assert!(rig.orders.try_recv().is_err());
    assert_eq!(rig.escapes.held.load(Ordering::SeqCst), 0);

    rig.picks.long("@a/b", request).unwrap();
    rig.picks.release("@a/b");
    let Order::Long { live, .. } = rig.order() else { panic!("no long order") };
    assert!(live.upgrade().is_none(), "a queued order must expire before it is shown");
    assert!(rig.picks.open("@c/d", quiet()).is_ok());
}

#[test]
fn a_long_picture_arrives_copied_or_to_be_saved_and_ends_the_session() {
    let rig = rig();
    for (steer, what) in [(Steer::Copy, "done"), (Steer::Save, "button")] {
        let session = started(&rig);
        assert_eq!(rig.escapes.held.load(Ordering::SeqCst), 1);
        assert_eq!(rig.picks.long("@c/d", LongShot::new(rect(-12, -8, 32, 24))).unwrap_err().code, Code::Busy);
        rig.picks.heard(session, Heard::Steer(steer));
        assert!(matches!(rig.order(), Order::Close { session: closed } if closed == session));
        let event = rig.event();
        assert_eq!(event["session"], session);
        let shot = if what == "button" {
            assert_eq!(event["what"]["button"]["button"], SAVE);
            &event["what"]["button"]["shot"]
        } else {
            &event["what"]["done"]
        };
        assert_eq!((&shot["area"]["height"], &shot["display"]), (&json!(24), &json!("main")), "{event}");
        assert!(matches!(rig.order(), Order::Close { .. }));
        assert_eq!(rig.escapes.held.load(Ordering::SeqCst), 0);
    }
}

#[test]
fn a_long_picture_is_given_up_with_escape_and_when_the_area_cannot_be_read() {
    let rig = rig();
    started(&rig);
    let pressed = lock(&rig.escapes.pressed).clone().unwrap();
    pressed();
    assert!(matches!(rig.order(), Order::Close { .. }));
    assert_eq!(rig.event()["what"], "cancelled");
    lock(&rig.camera.broken).push("region".to_owned());
    rig.picks.long("@a/b", LongShot::new(rect(-12, -8, 32, 24))).expect("started");
    assert_eq!(rig.event()["what"]["failed"]["open"], false);
    assert!(rig.picks.open("@a/b", quiet()).is_ok(), "the screen is free again");
    assert_eq!(rig.picks.long("@a/b", LongShot::new(rect(0, 0, 4, 4))).unwrap_err().code, Code::Invalid);
}

#[test]
fn a_picked_window_is_taken_alone_only_when_asked_and_the_system_can() {
    for (wanted, works, isolated) in [(true, true, true), (false, true, false), (true, false, false)] {
        let rig = rig();
        if works {
            lock(&rig.camera.broken).push("alone".to_owned());
        }
        let (session, _) = rig.open(quiet().with_isolate_window(wanted));
        rig.pick(session, None);
        let event = rig.event();
        let mut shot = json!({ "blob": 1, "area": { "x": 1, "y": 1, "width": 4, "height": 3 }, "display": "main", "window": "70" });
        if isolated {
            shot["isolated"] = json!(true);
        }
        assert_eq!(event["what"], json!({ "done": shot }), "{event}");
    }
}

#[test]
fn what_old_plugins_send_and_keep_still_reads() {
    let shot: Shot = serde_json::from_value(json!({ "blob": 1, "area": { "x": 1, "y": 1, "width": 4, "height": 3 }, "display": "main" })).expect("an old shot");
    assert!(!shot.isolated);
    let open: Open = serde_json::from_value(json!({ "windowsOnly": true })).expect("an old request");
    assert_eq!(open, quiet());
}

#[test]
fn an_undelivered_pick_closes_the_cover_and_drops_its_blob() {
    let mut cover = rig();
    cover._flow = Box::pin(std::future::pending());
    let (session, _) = cover.open(quiet());
    cover.pick(session, None);
    assert!(matches!(cover.order(), Order::Close { session: closed } if closed == session));
    assert!(cover.blobs.size("@a/b", 1).is_err());
    assert_eq!(cover.escapes.held.load(Ordering::SeqCst), 0);
    assert!(cover.picks.open("@c/d", quiet()).is_ok());

    let mut long = rig();
    long._flow = Box::pin(std::future::pending());
    let session = started(&long);
    long.picks.heard(session, Heard::Steer(Steer::Copy));
    assert!(matches!(long.order(), Order::Close { session: closed } if closed == session));
    assert!(matches!(long.order(), Order::Close { session: closed } if closed == session));
    assert!(long.blobs.size("@a/b", 1).is_err());
    assert_eq!(long.escapes.held.load(Ordering::SeqCst), 0);
    assert!(long.picks.open("@c/d", quiet()).is_ok());
}

#[test]
fn a_late_patch_or_redact_is_refused_once_done_is_delivered() {
    let rig = rig();
    let (session, _) = rig.open(quiet());
    rig.pick(session, Some("translate"));
    rig.event();
    rig.picks
        .finish("@a/b", Finish::new(session, Then::GoOn { notice: String::new() }))
        .unwrap();
    assert!(matches!(rig.order(), Order::GoOn { .. }));
    rig.pick(session, None);
    assert!(rig.event()["what"]["done"].is_object());
    let patch = Patch::new(rect(0, 0, 2, 2), "译".to_owned(), 12);
    assert_eq!(
        rig.picks
            .patch("@a/b", Patching::new(session, vec![patch], String::new()))
            .unwrap_err()
            .code,
        Code::Invalid
    );
    assert_eq!(
        rig.picks
            .redact("@a/b", Redact::new(session, vec![rect(0, 0, 2, 2)]))
            .unwrap_err()
            .code,
        Code::Invalid
    );
    assert!(rig.orders.try_recv().is_err());
}
