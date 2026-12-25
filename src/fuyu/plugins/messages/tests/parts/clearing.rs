use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::task::{Context, Poll, Waker};

use fuyu_plugin::Failure;
use fuyu_plugin::api::{BoxFuture, Caller, UserAct};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::Action;
use fuyu_system_desktop::apps::{App, Apps, AppsV1, FakeApps, Installed, Launch, Source};
use fuyu_system_desktop::windows::Windows;
use fuyu_system_machine::process::Info;
use messages::{Act, MessagesPlugin, NEW, SAID};

use super::rig::{CARGO, DISCORD, QQ, START, System, app, build, notice, page, quiet_rig, window};

fn ready<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(done) => done,
        Poll::Pending => panic!("a fake did not answer at once"),
    }
}

fn first_id(rig: &super::rig::Rig) -> String {
    rig.ids().first().cloned().expect("a message")
}

#[test]
fn switching_to_the_program_clears_what_came_before() {
    let mut rig = quiet_rig();
    rig.set("discord", true);
    rig.there(&[]);
    rig.there(&[
        notice(1, QQ, START, &["小林", "一"]),
        notice(2, DISCORD, START, &["阿远", "二"]),
    ]);
    rig.front("Notepad.exe");
    assert_eq!(rig.bodies().len(), 2, "another program is not a look");
    rig.front("QQ.exe");
    assert_eq!(rig.bodies(), ["二"]);
    rig.fake.pass(1_000);
    rig.there(&[
        notice(3, QQ, START + 1_000, &["小林", "后来的"]),
        notice(2, DISCORD, START, &["阿远", "二"]),
    ]);
    rig.front("QQ.exe");
    assert_eq!(rig.bodies(), ["后来的", "二"], "it was in front all along");
    rig.front("Notepad.exe");
    rig.front("QQ.exe");
    assert_eq!(rig.bodies(), ["二"]);
}

#[test]
fn it_only_watches_the_front_while_there_is_something_to_clear() {
    let mut rig = quiet_rig();
    assert_eq!(rig.front("QQ.exe"), 0);
    rig.there(&[notice(1, QQ, START, &["小林", "一"])]);
    assert_eq!(rig.front("Notepad.exe"), 1);
    rig.set("autoClear", false);
    assert_eq!(rig.front("QQ.exe"), 0);
    assert_eq!(rig.bodies(), ["一"], "the user wants to keep them");
}

#[test]
fn opening_goes_to_the_window_that_is_there() {
    let mut rig = quiet_rig();
    rig.system
        .windows
        .set_windows(vec![window(1, "Notepad.exe"), window(2, "QQ.exe")]);
    rig.there(&[notice(1, QQ, START, &["小林", "一"])]);
    let id = first_id(&rig);
    rig.act(&Act::Open("qq".into(), id));
    assert!(rig.system.apps.launched().is_empty());
    assert!(rig.bodies().is_empty(), "opened is looked at");
    assert!(rig.fake.banner(NEW).is_none());
}

#[test]
fn opening_reaches_a_window_out_of_sight_and_takes_one_in_sight_first() {
    let out_of_sight = |id| {
        let mut away = window(id, "QQ.exe");
        away.minimized = true;
        away
    };
    for (windows, reached) in [
        (vec![window(1, "Notepad.exe"), out_of_sight(2)], 2),
        (vec![window(3, "QQ.exe"), out_of_sight(2)], 3),
    ] {
        let mut rig = quiet_rig();
        rig.system.windows.set_windows(windows);
        rig.there(&[notice(1, QQ, START, &["小林", "一"])]);
        let id = first_id(&rig);
        rig.act(&Act::Open("qq".into(), id));
        assert!(rig.system.apps.launched().is_empty());
        let front = ready(rig.system.windows.front(Caller::default(), ()));
        let front = front.ok().flatten().expect("a window");
        assert_eq!((front.id, front.minimized), (reached, false));
    }
}

#[test]
fn opening_starts_the_program_when_it_does_not_run() {
    let mut rig = quiet_rig();
    let path = "C:/Start/QQ.lnk".to_owned();
    rig.system.apps.set_installed(vec![Installed {
        name: "QQ".into(),
        path: path.clone(),
        folder: String::new(),
        source: Source::StartMenu,
        aliases: Vec::new(),
    }]);
    rig.set("autoClear", false);
    rig.there(&[notice(1, QQ, START, &["小林", "一"])]);
    let id = first_id(&rig);
    rig.act(&Act::Open("qq".into(), id));
    assert_eq!(rig.system.apps.launched(), [path]);
    assert_eq!(
        (rig.bodies().len(), rig.source("qq").unread),
        (1, 0),
        "it stays, but it is read"
    );
}

#[test]
fn a_program_in_the_tray_is_not_started_a_second_time() {
    let mut rig = quiet_rig();
    rig.system.apps.set_installed(vec![Installed {
        name: "QQ".into(),
        path: "C:/Start/QQ.lnk".into(),
        folder: String::new(),
        source: Source::StartMenu,
        aliases: Vec::new(),
    }]);
    rig.system.process.add_process(Info {
        pid: 5,
        name: "QQ.exe".into(),
        ..blank()
    });
    rig.there(&[notice(1, QQ, START, &["小林", "一"])]);
    let id = first_id(&rig);
    rig.act(&Act::Open("qq".into(), id));
    assert!(rig.system.apps.launched().is_empty());
    assert_eq!(
        rig.fake.banner(SAID).unwrap().title,
        "QQ收在托盘里，请从托盘图标打开"
    );
    assert_eq!(rig.bodies(), ["一"], "nobody looked yet");
}

fn blank() -> Info {
    serde_json::from_value(
        serde_json::json!({ "pid": 0, "parent": 0, "name": "", "args": [], "env": {} }),
    )
    .expect("a process")
}

#[test]
fn the_last_way_is_the_address_of_the_program() {
    let mut rig = quiet_rig();
    rig.set("discord", true);
    rig.there(&[]);
    rig.there(&[notice(1, DISCORD, START, &["阿远", "二"])]);
    let id = first_id(&rig);
    rig.act(&Act::Open("discord".into(), id));
    assert_eq!(rig.system.shell.opened(), ["discord://"]);
}

#[test]
fn reading_marks_a_whole_chat_and_clearing_empties_it() {
    let mut rig = quiet_rig();
    rig.there(&[
        notice(1, QQ, START, &["小林", "一"]),
        notice(2, QQ, START, &["小林", "二"]),
        notice(3, QQ, START, &["阿远", "三"]),
    ]);
    assert_eq!(rig.source("qq").unread, 3);
    let id = format!("n2-{START}");
    rig.act(&Act::Choose("qq".into(), id));
    assert_eq!(rig.source("qq").unread, 1);
    rig.act(&Act::See(None));
    assert_eq!((rig.source("qq").unread, rig.bodies().len()), (0, 3));
    rig.act(&Act::Clear(None));
    assert!(rig.bodies().is_empty());
}

#[test]
fn wechat_is_told_once_until_it_was_quiet_and_goes_when_it_is_in_front() {
    let mut rig = quiet_rig();
    rig.flash("Weixin.exe");
    let banner = rig.fake.banner(NEW).unwrap();
    assert_eq!(
        (banner.title.as_str(), banner.body.as_str()),
        ("微信 · 有新消息", "")
    );
    assert_eq!(
        (rig.source("wechat").unread, rig.source("wechat").pending),
        (0, true)
    );
    rig.fake.close_banner(NEW, fuyu_plugin::Closed::Expired);
    let first = rig.source("wechat").latest_ms;
    for _ in 0..30 {
        rig.fake.pass(1_000);
        rig.flash("Weixin.exe");
    }
    assert_eq!(rig.source("wechat").latest_ms, first, "one steady flash");
    rig.fake.pass(10_000);
    rig.flash("Weixin.exe");
    assert!(rig.source("wechat").latest_ms > first);
    assert_eq!(rig.ids(), ["hint"], "still one line");
    rig.front("Notepad.exe");
    rig.front("Weixin.exe");
    assert!(!rig.source("wechat").pending);
    rig.fake.pass(1_000);
    rig.flash("Weixin.exe");
    assert!(rig.source("wechat").pending, "looking at it starts over");
}

#[test]
fn a_flash_of_the_program_in_front_is_nothing() {
    let mut rig = quiet_rig();
    rig.system.apps.set_front(Some(app("Weixin.exe")));
    rig.flash("Weixin.exe");
    rig.flash("Notepad.exe");
    assert!(rig.ids().is_empty());
}

#[test]
fn a_flash_and_the_words_that_follow_are_one_message() {
    let mut rig = quiet_rig();
    rig.set("discord", true);
    rig.there(&[]);
    rig.flash("Discord.exe");
    assert_eq!(rig.ids(), ["hint"]);
    rig.fake.pass(1_500);
    let words = notice(1, DISCORD, START + 1_400, &["阿远", "开会了"]);
    rig.there(std::slice::from_ref(&words));
    assert_eq!(rig.bodies(), ["开会了"]);
    rig.fake.pass(1_000);
    rig.flash("Discord.exe");
    assert_eq!(rig.bodies(), ["开会了"]);
    rig.fake.pass(5_000);
    rig.flash("Discord.exe");
    assert_eq!(rig.ids().len(), 2);
}

#[test]
fn the_island_stays_out_while_something_is_unread() {
    let mut rig = quiet_rig();
    assert!(rig.system.island.stays().is_empty());
    rig.there(&[notice(1, QQ, START, &["小林", "一"])]);
    rig.there(&[
        notice(1, QQ, START, &["小林", "一"]),
        notice(2, QQ, START, &["小林", "二"]),
    ]);
    assert_eq!(rig.system.island.stays(), [true]);
    rig.act(&Act::See(None));
    assert_eq!(rig.system.island.stays(), [true, false]);
    rig.flash("Weixin.exe");
    rig.set("autoTuckHoldMessages", false);
    assert_eq!(rig.system.island.stays(), [true, false, true, false]);
}

#[derive(Default)]
struct Counting {
    apps: Arc<FakeApps>,
    asked: AtomicUsize,
    refuses: AtomicBool,
    tried: AtomicUsize,
}

impl Apps for Counting {
    fn front(&self, caller: Caller, request: ()) -> BoxFuture<'_, Result<Option<App>, Failure>> {
        self.apps.front(caller, request)
    }

    fn installed(
        &self,
        caller: Caller,
        request: (),
    ) -> BoxFuture<'_, Result<Vec<Installed>, Failure>> {
        self.asked.fetch_add(1, Ordering::Relaxed);
        self.apps.installed(caller, request)
    }

    fn launch(&self, caller: Caller, request: Launch) -> BoxFuture<'_, Result<(), Failure>> {
        self.tried.fetch_add(1, Ordering::Relaxed);
        if self.refuses.load(Ordering::Relaxed) {
            return Box::pin(async { Err(Failure::new("failed", "refused")) });
        }
        self.apps.launch(caller, request)
    }
}

fn program(path: &str) -> Installed {
    Installed {
        name: "QQ".into(),
        path: path.into(),
        folder: String::new(),
        source: Source::StartMenu,
        aliases: Vec::new(),
    }
}

#[test]
fn the_installed_programs_are_asked_for_again_only_after_they_changed() {
    for on in ["windows", "macos"] {
        let counting = Arc::new(Counting::default());
        let mut rig = build(System::default(), |fake| {
            fake.system(on).serve::<AppsV1>(counting.clone())
        });
        counting.apps.set_installed(vec![program("C:/Start/QQ.lnk")]);
        let open = Act::Open("qq".into(), "gone".into());
        rig.act(&open);
        rig.act(&open);
        assert_eq!(counting.asked.load(Ordering::Relaxed), 1, "{on}");
        assert_eq!(counting.apps.launched().len(), 2, "{on}");
        counting.apps.set_installed(vec![program("D:/QQ/QQ.lnk")]);
        assert_eq!(rig.fake.emit(AppsV1::changed(), &()), 1, "{on}");
        rig.act(&open);
        rig.act(&open);
        assert_eq!(counting.asked.load(Ordering::Relaxed), 2, "{on}");
        assert_eq!(
            counting.apps.launched().last().map(String::as_str),
            Some("D:/QQ/QQ.lnk"),
            "{on}"
        );
        let kept = rig.fake.stop().to_string();
        assert!(!kept.contains("QQ.lnk"), "{kept}");
    }
}

fn pending(fake: &Fake<MessagesPlugin>, service: &str, method: &str) -> Option<u64> {
    fake.calls()
        .iter()
        .find(|call| call.service == service && call.method == method)
        .map(|call| call.id)
}

#[test]
fn a_list_that_changed_while_it_was_asked_for_is_not_kept() {
    let mut fake: Fake<MessagesPlugin> = Fake::new()
        .manifest(CARGO)
        .system("windows")
        .at(START)
        .start();
    let press = |fake: &mut Fake<MessagesPlugin>| {
        let action = Action::of(&Act::Open("qq".into(), "gone".into()));
        fake.act(
            &page(),
            UserAct {
                action,
                ..UserAct::default()
            },
        );
        for service in ["windows/v1", "process/v1"] {
            let call = pending(fake, service, "list").expect(service);
            fake.reply(call, &Vec::<u8>::new());
        }
    };
    press(&mut fake);
    let asked = pending(&fake, "apps/v1", "installed").expect("asked");
    assert_eq!(fake.emit(AppsV1::changed(), &()), 1, "it listens before it asks");
    fake.reply(asked, &vec![program("C:/Start/QQ.lnk")]);
    let started = pending(&fake, "apps/v1", "launch").expect("started");
    fake.reply(started, &());
    press(&mut fake);
    assert!(pending(&fake, "apps/v1", "installed").is_some());
}

#[test]
fn a_program_installed_or_moved_a_moment_ago_is_found_before_the_system_tells() {
    for on in ["windows", "macos"] {
        let counting = Arc::new(Counting::default());
        let mut rig = build(System::default(), |fake| {
            fake.system(on).serve::<AppsV1>(counting.clone())
        });
        let open = Act::Open("qq".into(), "gone".into());
        rig.act(&open);
        assert!(rig.fake.banner(SAID).is_some(), "{on}: not installed yet");
        for path in ["C:/Start/QQ.lnk", "D:/QQ/QQ.lnk"] {
            counting.apps.set_installed(vec![program(path)]);
            rig.act(&open);
            assert_eq!(
                counting.apps.launched().last().map(String::as_str),
                Some(path),
                "{on}"
            );
        }
        assert_eq!(counting.asked.load(Ordering::Relaxed), 3, "{on}");
    }
}

#[test]
fn a_program_that_refuses_to_start_is_not_started_twice() {
    let counting = Arc::new(Counting::default());
    let mut rig = build(System::default(), |fake| {
        fake.serve::<AppsV1>(counting.clone())
    });
    counting.apps.set_installed(vec![program("C:/Start/QQ.lnk")]);
    let open = Act::Open("qq".into(), "gone".into());
    rig.act(&open);
    counting.refuses.store(true, Ordering::Relaxed);
    rig.act(&open);
    assert_eq!(counting.tried.load(Ordering::Relaxed), 2);
    assert_eq!(counting.asked.load(Ordering::Relaxed), 1);
    assert!(rig.fake.banner(SAID).is_some());
}
