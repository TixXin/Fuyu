use std::sync::mpsc;

use app_sandbox::Options as Room;
use app_shell_ui::CardKeyTarget;
use app_system_base::{poll::Poller, subscription::Subscription};
use app_system_input::hotkey::{Accelerator, Hotkeys, Keyboard, OnCommandPress, OnPress, OnRecorded};

use super::*;
use crate::ring::Bells;

fn setup(folder: &std::path::Path, safe: Option<Level>) -> Setup {
    let sandbox = Sandbox::new(Room { program: PathBuf::from("no-such-program"), args: Vec::new(), reopen: None, note: Arc::new(|_| {}) });
    let chime = Arc::new(Chime::new(folder.join("sounds")));
    Setup {
        places: Places { data: folder.to_owned(), plugins: None },
        lang: Lang::En,
        safe,
        asks: Asks::default(),
        sandbox: Arc::new(sandbox),
        teller: crate::plugins::Bridge::new(false).1,
        slips: None,
        bells: Arc::new(Bells { events: futures::channel::mpsc::unbounded().0, chime: Arc::clone(&chime) }),
        chime,
        card_keys: Arc::new(CardKeys::new(futures::channel::mpsc::unbounded().0)),
        stage: crate::pick::stage(futures::channel::mpsc::unbounded().0),
        pins: crate::pins::wire().0,
        kept: Preferences::open(folder.join("settings.json")).0,
        notes: Default::default(),
        pages: Default::default(),
        changed: Arc::new(|| {}),
        not_free: Arc::new(|_| {}),
        events: futures::channel::mpsc::unbounded().0,
        main: Arc::new(|work| work()),
    }
}

#[test]
fn a_test_copy_moves_the_keys_the_installed_one_uses() {
    assert_eq!(moved("Ctrl+Shift+W"), "Alt+Ctrl+Shift+W");
    assert_eq!(moved("Ctrl+Alt+W"), "Ctrl+Alt+W");
}

struct NoKeyIsFree;

impl Keyboard for NoKeyIsFree {
    fn claim(&self, _: Accelerator, _: bool, _: OnPress) -> app_system_base::Result<Subscription> {
        Err(app_system_base::Error::busy("another program holds that shortcut"))
    }

    fn record(&self, _: OnRecorded) -> app_system_base::Result<Subscription> {
        Ok(Subscription::new(|| {}))
    }
}

#[test]
fn a_key_another_program_holds_is_told_apart_from_one_the_system_refuses() {
    let hotkeys = Arc::new(Hotkeys::new(Arc::new(NoKeyIsFree), Poller::default()));
    let press = OnCommandPress { front: Arc::new(|| None), select: Arc::new(|| unreachable!()), then: Arc::new(|_, _, _| {}) };
    let wanted = |command: &str, key: &str| super::wanted(Shortcut { plugin: "@a/x".into(), command: command.into(), key: key.into(), only_in: Vec::new(), takes_selection: false, win_v: false });
    let unheld = Shortcuts::new(hotkeys, press).sync(&[wanted("one", "Ctrl+Alt+K"), wanted("two", "K")]);
    let told: Vec<_> = unheld.iter().map(refusal).map(|one| (one.plugin, one.command, one.key, one.why)).collect();
    let told_of = |command: &str, key: &str, why| ("@a/x".to_owned(), command.to_owned(), key.to_owned(), why);
    assert_eq!(told, [told_of("one", "Ctrl+Alt+K", NoKeys::Taken), told_of("two", "K", NoKeys::NotAllowed)]);
}

#[test]
fn the_keys_of_the_island_go_to_the_island_and_not_to_a_plugin() {
    let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
    let (events, mut inbox) = futures::channel::mpsc::unbounded();
    let press = pressed(Weak::new(), runtime.handle().clone(), events);
    press(island_keys::OWNER, island_keys::LAYER, None);
    assert!(matches!(inbox.try_recv(), Ok(Event::IslandKey(command)) if command == island_keys::LAYER));
    press("@a/x", island_keys::LAYER, None);
    assert!(inbox.try_recv().is_err());
}

#[derive(Clone, Default)]
struct EveryKeyIsFree(Arc<Mutex<Vec<Accelerator>>>);

impl Keyboard for EveryKeyIsFree {
    fn claim(&self, accelerator: Accelerator, _: bool, _: OnPress) -> app_system_base::Result<Subscription> {
        self.0.lock().unwrap().push(accelerator);
        Ok(Subscription::new(|| {}))
    }

    fn record(&self, _: OnRecorded) -> app_system_base::Result<Subscription> {
        Ok(Subscription::new(|| {}))
    }
}

#[test]
fn a_command_is_registered_with_the_keys_that_are_drawn_for_it() {
    use app_kit::badge::Keys;
    let keyboard = EveryKeyIsFree::default();
    let press = OnCommandPress { front: Arc::new(|| None), select: Arc::new(|| unreachable!()), then: Arc::new(|_, _, _| {}) };
    let shortcuts = Shortcuts::new(Arc::new(Hotkeys::new(Arc::new(keyboard.clone()), Poller::default())), press);
    for key in ["Ctrl+Shift+W", "shift + control + e", "Cmd+Shift+V", "Ctrl+Alt+Cmd+Space", "F8"] {
        let command = Shortcut { plugin: "@a/x".into(), command: "open".into(), key: key.into(), only_in: Vec::new(), takes_selection: false, win_v: false };
        assert!(shortcuts.sync(&[super::wanted(command)]).is_empty());
        let claimed = keyboard.0.lock().unwrap().pop().unwrap();
        assert_eq!(Some(claimed), Accelerator::parse(key));
        assert_eq!(Keys::system_wide(&claimed.label()), Keys::system_wide(key));
    }
}

#[gpui::test]
fn card_keys_do_not_report_plugin_shortcuts_as_taken_and_restore_them_on_release(cx: &mut gpui::TestAppContext) {
    use app_shell_core::arbiter::{attention::Cause, banner::{Banner, Button}, desk::Desk, lane::Lane};
    use app_shell_ui::{Deed, Host, Island, Notice, PageEntry, Room};
    use gpui::{AnyElement, IntoElement, Pixels, Size, Window, div};

    struct Relay(Arc<CardKeys>);
    impl Host for Relay {
        fn page(&self, _: &PageEntry, _: Size<Pixels>, _: &mut Window, _: &mut gpui::App) -> AnyElement { div().into_any_element() }
        fn banner(&self, _: &str, _: &str, _: &mut Window, _: &mut gpui::App) -> AnyElement { div().into_any_element() }
        fn utc_offset_minutes(&self) -> i32 { 0 }
        fn told(&self, _: Deed, _: &mut gpui::App) {}
        fn card_targets(&self, targets: &[CardKeyTarget], _: bool, cx: &mut gpui::App) { self.0.publish(targets, cx); }
    }

    const KEY: &str = "Ctrl+Alt+Y";
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let world = runtime.block_on(async {
        let world = crate::offer::fake::World::new();
        world.fakes.script("cmd", crate::offer::fake::quiet);
        world.install("@a/x", "cmd", r#"commands = [{ id = "act", title = { zh = "做", en = "Act" }, key = "Ctrl+Alt+Y" }]"#).await;
        world
    });
    cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
    let keyboard = EveryKeyIsFree::default();
    let hotkeys = Arc::new(Hotkeys::new(Arc::new(keyboard.clone()), Poller::default()));
    let card_keys = Arc::new(CardKeys::new(futures::channel::mpsc::unbounded().0));
    let (tell, rx) = mpsc::channel();
    let released = Arc::new(Mutex::new(Some(tell.clone())));
    let releasing = Arc::clone(&released);
    card_keys.on_release(move || {
        if let Some(tell) = &*releasing.lock().unwrap() {
            tell.send(Signal::CardKeysReleased).unwrap();
        }
    });
    card_keys.held_by(Arc::clone(&hotkeys));
    let host = std::rc::Rc::new(Relay(Arc::clone(&card_keys)));
    let island = cx.add_window(move |_, _| Island::new(host, Default::default(), Desk::default(), Room { width: 1000.0, height: 700.0 }));
    let banner = Banner {
        plugin: "request".into(), id: "one".into(), revision: 1,
        lane: Lane::NeedsYou, cause: Cause::NeedsAnswer, title: "q".into(),
        buttons: vec![Button { action: "0".into(), label: "0".into(), shortcut: KEY.into(), ..Button::default() }],
        ..Banner::default()
    };
    island.update(cx, |island, window, cx| {
        island.notify_user(Notice { banner, ..Notice::default() }, window, cx);
    }).unwrap();
    cx.run_until_parked();
    assert!(card_keys.holds(KEY));

    let reported = Arc::new(Mutex::new(vec![NotFree { plugin: "stale".into(), command: "old".into(), key: KEY.into(), why: NoKeys::Taken }]));
    let seen = Arc::clone(&reported);
    let press = OnCommandPress { front: Arc::new(|| None), select: Arc::new(|| unreachable!()), then: Arc::new(|_, _, _| {}) };
    let shortcuts = Shortcuts::new(Arc::clone(&hotkeys), press);
    let me = Arc::downgrade(&world.kernel);
    let teller = crate::plugins::Bridge::new(false).1;
    let events = futures::channel::mpsc::unbounded().0;
    let worker = std::thread::spawn(move || {
        follow(&rx, &teller, &me, Some(&shortcuts), &card_keys, (&|| {}, &move |all| *seen.lock().unwrap() = all), &events);
    });
    tell.send(Signal::News(News::Commands)).unwrap();
    let start = std::time::Instant::now();
    while !reported.lock().unwrap().is_empty() && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(reported.lock().unwrap().is_empty());

    keyboard.0.lock().unwrap().clear();
    island.update(cx, |island, window, cx| island.withdraw("request", "one", window, cx)).unwrap();
    cx.run_until_parked();
    let start = std::time::Instant::now();
    while keyboard.0.lock().unwrap().is_empty() && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(*keyboard.0.lock().unwrap(), [Accelerator::parse(KEY).unwrap()]);
    assert!(reported.lock().unwrap().is_empty());
    drop(released.lock().unwrap().take());
    drop(tell);
    worker.join().unwrap();
    runtime.block_on(world.kernel.close());
}

#[test]
fn each_level_of_safe_mode_starts_what_it_says() {
    assert_eq!(started_with(None), Which::All);
    assert_eq!(started_with(Some(Level::Official)), Which::Official);
    assert_eq!(started_with(Some(Level::Nothing)), Which::Nothing);
}

#[test]
fn it_opens_in_an_empty_folder_and_closes_twice() {
    let folder = tempfile::tempdir().unwrap();
    for safe in [None, Some(Level::Official), Some(Level::Nothing)] {
        let engine = Engine::start(setup(folder.path(), safe)).unwrap();
        assert!(engine.kernel.plugins().is_empty());
        engine.close();
        engine.close();
    }
}

struct NoToasts;

impl crate::toasts::Post for NoToasts {
    fn show(&self, _: app_shell_native::Toast) {}
    fn close(&self, _: &str) {}
    fn sweep(&self) {}
    fn finish(&self, _: Duration) {}
}

#[test]
fn the_market_knows_every_name_the_main_program_offers() {
    #[derive(serde::Deserialize)]
    struct Listed {
        everywhere: BTreeSet<String>,
        windows: BTreeSet<String>,
        macos: BTreeSet<String>,
    }
    let listed: Listed = serde_json::from_str(include_str!("../../../packaging/offers.json")).unwrap();
    let here = if cfg!(windows) { listed.windows } else { listed.macos };
    let listed: BTreeSet<String> = listed.everywhere.into_iter().chain(here).collect();
    let folder = tempfile::tempdir().unwrap();
    let mut setup = setup(folder.path(), Some(Level::Nothing));
    let slips = crate::toasts::Slips::with(Box::new(NoToasts), Box::new(|_, _| None), Box::new(|| None), Lang::En, folder.path().join("tray.png"));
    setup.slips = Some(Arc::new(slips));
    let engine = Engine::start(setup).unwrap();
    let offered = engine.kernel.offered();
    engine.close();
    let missing: Vec<_> = offered.difference(&listed).collect();
    let extra: Vec<_> = listed.difference(&offered).collect();
    assert!(missing.is_empty() && extra.is_empty(), "app/packaging/offers.json is out of date\nmissing from it: {missing:?}\nno longer offered: {extra:?}");
}

#[test]
fn a_release_takes_local_plugins_only_in_developer_mode() {
    let folder = tempfile::tempdir().unwrap();
    let (kept, _) = Preferences::open(folder.path().join("settings.json"));
    let developer = Developer::new(None, kept.clone(), Notes::default());
    assert!(takes_local(true, &developer) && !takes_local(false, &developer));
    kept.set("developer_mode", &true).unwrap();
    assert!(takes_local(false, &developer));
}

#[test]
fn a_failed_build_names_its_plugin_first() {
    let folder = tempfile::tempdir().unwrap();
    let note = folder.path().join("note.txt");
    std::fs::write(&note, "@me/clock\nerror: one\nerror: two").unwrap();
    assert_eq!(failure_in(&note).unwrap(), Some(("@me/clock".into(), "error: one\nerror: two".into())));
    std::fs::write(&note, "nothing").unwrap();
    assert_eq!(failure_in(&note).unwrap(), None);
}
