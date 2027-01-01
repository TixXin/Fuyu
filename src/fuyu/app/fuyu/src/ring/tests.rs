use std::sync::Mutex;

use app_kernel::Preferences;
use app_kit::{Spec, Theme};
use app_shell_core::arbiter::{
    banner::USUAL_MS,
    desk::{Desk, Switches, Wishes},
    notices::{Demotions, Notices},
};
use app_shell_native::Toast;
use app_shell_ui::Room;
use app_system_base::{
    clock::SystemClock,
    events::Streams,
    timer::Setup,
};
use fuyu_system_base::timer::{Action, After};
use fuyu_system_sound::audio::chime as sounds;
use gpui::{IntoElement, TestAppContext, div};

use super::*;
use crate::toasts::Post;

mod chime;

#[derive(Default)]
struct Heard(Mutex<Vec<String>>);

impl DueSink for Heard {
    fn due(&self, owner: &str, due: &Due, _: &Notice) {
        self.0.lock().unwrap().push(format!("rang {}", key(owner, &due.id)));
    }

    fn dismiss(&self, owner: &str, id: &str) {
        self.0.lock().unwrap().push(format!("over {}", key(owner, id)));
    }
}

fn notice(actions: &[&str], snooze: bool) -> Notice {
    let actions = actions.iter().map(|id| Action::new((*id).to_owned(), id.to_uppercase())).collect();
    Notice::new("tea".into()).with_actions(actions).with_snooze(snooze)
}

#[test]
fn a_ring_with_buttons_stays_until_it_is_answered() {
    let shown = banner("@a/b", "tea 1", &notice(&["later", "done"], true), Lang::En).banner;
    assert_eq!((shown.lane, shown.cause), (Lane::NeedsYou, Cause::Timer));
    assert_eq!(shown.buttons.iter().map(|button| button.action.as_str()).collect::<Vec<_>>(), ["press later", "press done", "later"]);
    assert_eq!(read(&shown.id), Some(("@a/b", "tea 1")));
    let plain = banner("@a/b", "tea", &notice(&[], false), Lang::En).banner;
    assert_eq!((plain.lane, plain.cause), (Lane::Ongoing, Cause::Timer));
    assert_eq!(read("mood"), None);
}

#[test]
fn a_queued_banner_recovers_until_the_island_says_it_was_shown() {
    let folder = tempfile::tempdir().unwrap();
    let (events, mut inbox) = futures::channel::mpsc::unbounded();
    let bells = Arc::new(Bells { events, chime: Arc::new(Chime::new(folder.path().join("sounds"))) });
    let open = || Timer::new(Setup {
        file: Some(folder.path().join("timer.json")),
        clock: Arc::new(SystemClock),
        events: Arc::new(Streams::default()),
        due: bells.clone(),
        threaded: false,
        #[cfg(windows)]
        messages: None,
    });
    let timer = open();
    timer.after("a", After::new("tea".into(), 0).with_notice(Some(notice(&[], false)))).unwrap();
    timer.step();
    let queued = Queued::default();
    let id = key("a", "tea");
    let mut receive = || {
        let Ok(Event::Ring(Ring::Rang { ticket: Some(ticket), .. })) = inbox.try_recv() else {
            panic!("a notice should reach the island");
        };
        queued.offer(id.clone(), Some(ticket), || Reply::Queued { ahead: 1 });
    };
    receive();
    timer.step();
    drop(timer);
    let timer = open();
    timer.step();
    receive();
    queued.shown(&id);
    timer.step();
    drop(timer);
    open().step();
    assert!(inbox.try_recv().is_err());
}

#[test]
fn pressing_a_button_answers_the_timer() {
    let heard = Arc::new(Heard::default());
    let timer = Timer::new(Setup {
        file: None,
        clock: Arc::new(SystemClock),
        events: Arc::new(Streams::default()),
        due: heard.clone(),
        threaded: false,
        #[cfg(windows)]
        messages: None,
    });
    for (action, id) in [("press done", "tea"), (LATER, "egg")] {
        timer.after("@a/b", After::new(id.into(), 1).with_notice(Some(notice(&["done"], true)))).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        timer.step();
        press(&timer, &key("@a/b", id), action);
    }
    assert_eq!(*heard.0.lock().unwrap(), ["rang ring @a/b tea", "over ring @a/b tea", "rang ring @a/b egg", "over ring @a/b egg"]);
    assert!(timer.cancel("@a/b", &fuyu_system_base::timer::Cancel::new("egg".into())).unwrap(), "it rings again later");
}

#[derive(Default)]
struct SilentPost;

impl Post for SilentPost {
    fn show(&self, _: Toast) {}
    fn close(&self, _: &str) {}
    fn sweep(&self) {}
    fn finish(&self, _: std::time::Duration) {}
}

struct NoAnswerToast;

impl Post for NoAnswerToast {
    fn show(&self, _: Toast) { panic!("审批不发系统通知") }
    fn close(&self, _: &str) {}
    fn sweep(&self) {}
    fn finish(&self, _: std::time::Duration) {}
}

pub(crate) fn answer_host(home: &std::path::Path, plugins: Rc<dyn Host>) -> Rc<dyn Host> {
    use crate::tastes::Tastes;
    use futures::channel::mpsc::unbounded;

    let tastes = Tastes::open(home.join("settings.json"), unbounded().0);
    let slips = Slips::with(Box::new(NoAnswerToast), Box::new(|_, _| None), Box::new(|| None), Lang::En, home.join("tray.png"));
    Rc::new(Desktop {
        notices: Arc::new(app_shell_settings::Desk::new(tastes.kept())),
        plugins,
        engine: Default::default(),
        events: unbounded().0,
        card_keys: Arc::new(CardKeys::new(unbounded().0)),
        last_page: tastes.last_page(),
        position: tastes.position(),
        sizes: unbounded().0,
        slips: Arc::new(slips),
        queued: Default::default(),
    })
}

struct SpyHost(Arc<Mutex<Vec<Deed>>>);

impl Host for SpyHost {
    fn page(&self, _: &PageEntry, _: Size<Pixels>, _: &mut Window, _: &mut App) -> AnyElement {
        div().into_any_element()
    }
    fn banner(&self, _: &str, _: &str, _: &mut Window, _: &mut App) -> AnyElement {
        div().into_any_element()
    }
    fn utc_offset_minutes(&self) -> i32 { 0 }
    fn told(&self, deed: Deed, _: &mut App) {
        self.0.lock().unwrap().push(deed);
    }
}

#[gpui::test]
fn timer_rings_respect_plugin_switches_quiet_mode_and_banner_expiry(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
    let (chime_arc, played, stopped) = Chime::test_recorded(folder.path().join("sounds"));
    let (events, mut inbox) = futures::channel::mpsc::unbounded();
    let bells = Arc::new(Bells { events: events.clone(), chime: Arc::clone(&chime_arc) });
    let loud = notice(&[], false)
        .with_sound(Some(sounds::COMPLETE.into()))
        .with_volume(Some(0.35))
        .with_fade_in_ms(20_000)
        .with_repeat(0);
    let timer = Timer::new(Setup {
        file: Some(folder.path().join("timer.json")),
        clock: Arc::new(SystemClock),
        events: Arc::new(Streams::default()),
        due: bells,
        threaded: false,
        #[cfg(windows)]
        messages: None,
    });
    timer.after("@a/muted", After::new("one".into(), 0).with_notice(Some(loud.clone()))).unwrap();
    timer.step();
    assert!(played.lock().unwrap().is_empty());

    let kept = Preferences::open(folder.path().join("settings.json")).0;
    let settings_desk = Arc::new(app_shell_settings::Desk::new(kept.clone()));
    let spy = Arc::new(Mutex::new(Vec::new()));
    let slips = Arc::new(Slips::with(
        Box::new(SilentPost),
        Box::new(|_, _| None),
        Box::new(|| None),
        Lang::En,
        folder.path().join("tray.png"),
    ));
    let queued = Queued::with_chime(Arc::clone(&chime_arc));
    let tastes = crate::tastes::Tastes::open(folder.path().join("other.json"), futures::channel::mpsc::unbounded().0);
    let host = Rc::new(Desktop {
        notices: Arc::clone(&settings_desk),
        plugins: Rc::new(SpyHost(Arc::clone(&spy))),
        engine: Running::default(),
        events,
        card_keys: Arc::new(CardKeys::new(futures::channel::mpsc::unbounded().0)),
        last_page: tastes.last_page(),
        position: tastes.position(),
        sizes: futures::channel::mpsc::unbounded().0,
        slips: Arc::clone(&slips),
        queued: queued.clone(),
    });
    let mut wishes = Wishes::default();
    wishes.switches.insert("@a/muted".into(), Switches { interrupts: false, ..Switches::default() });
    let desk = Desk::new(wishes.clone(), Demotions::default());
    let island = cx.add_window(move |_, _| Island::new(host, Default::default(), desk, Room { width: 1000.0, height: 700.0 }));

    let Some(Ok(Event::Ring(muted_ring))) = Some(inbox.try_recv()) else { panic!("expected muted ring") };
    island.update(cx, |island, window, cx| deliver(&queued, &slips, muted_ring, Lang::En, island, window, cx)).unwrap();
    cx.run_until_parked();
    assert!(played.lock().unwrap().is_empty());
    assert!(island.update(cx, |island, _, _| island.desk().banners().shown().is_none()).unwrap());
    timer.step();
    assert!(inbox.try_recv().is_err());

    island.update(cx, |island, window, cx| {
        island.configure_notices(Notices { paused: true, wishes: wishes.clone(), ..Notices::default() }, Demotions::default(), window, cx);
        let quiet_ring = Ring::Rang { owner: "@a/live".into(), id: "quiet".into(), notice: loud.clone(), ticket: None };
        deliver(&queued, &slips, quiet_ring, Lang::En, island, window, cx);
        island.withdraw(FUYU, &key("@a/live", "quiet"), window, cx);
    }).unwrap();
    cx.run_until_parked();
    assert!(played.lock().unwrap().is_empty());

    island.update(cx, |island, window, cx| {
        island.configure_notices(Notices { paused: false, wishes, ..Notices::default() }, Demotions::default(), window, cx);
        island.show(true, window, cx);
        let open_ring = Ring::Rang { owner: "@a/live".into(), id: "active".into(), notice: loud, ticket: None };
        deliver(&queued, &slips, open_ring, Lang::En, island, window, cx);
    }).unwrap();
    cx.run_until_parked();
    assert_eq!(played.lock().unwrap().len(), 1);
    let request = played.lock().unwrap()[0].clone();
    assert_eq!((request.volume, request.fade_in_ms, request.looping), (0.35, 20_000, true));
    let mark = request.id;
    assert!(stopped.lock().unwrap().is_empty());

    cx.executor().advance_clock(std::time::Duration::from_millis((USUAL_MS as u64) + 200));
    cx.run_until_parked();
    assert_eq!(*stopped.lock().unwrap(), vec![mark]);
    assert!(spy.lock().unwrap().iter().all(|deed| !matches!(deed, Deed::BannerClosed { plugin, .. } if plugin == FUYU)));
}
