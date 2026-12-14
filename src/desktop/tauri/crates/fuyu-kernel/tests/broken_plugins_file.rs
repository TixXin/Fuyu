use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
};

use fuyu_kernel::builtins::{
    recovery::{read, FoundSwitch, Reading},
    Background, BuiltinRegistry,
};

#[derive(Default)]
struct Listener(AtomicBool);

impl Background for Listener {
    fn start(&self) -> Result<(), String> {
        self.0.store(true, Ordering::SeqCst);
        Ok(())
    }

    fn stop(&self) {
        self.0.store(false, Ordering::SeqCst);
    }

    fn running(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

const GOOD: &str = "- id: clipboard\n  disabled: true\n- id: music\n  disabled: true\n";
const TAIL: &str = "\n- id: [broken\n   : : {{{\n\tx";

struct App {
    file: PathBuf,
}

impl App {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fuyu-broken-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(std::fs::create_dir_all(&dir).is_ok());
        Self { file: dir.join("plugins.yml") }
    }

    fn start(&self, text: &str) -> (BuiltinRegistry, Arc<Listener>) {
        assert!(std::fs::write(&self.file, text).is_ok());
        let registry = BuiltinRegistry::uninitialized();
        let listener = Arc::new(Listener::default());
        assert!(registry.register("clipboard", "listener", listener.clone()).is_ok());
        registry.init_from_file(Some(self.file.clone()), None);
        (registry, listener)
    }
}

impl Drop for App {
    fn drop(&mut self) {
        if let Some(dir) = self.file.parent() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

#[test]
fn a_clipboard_listener_switched_off_stays_off_when_the_file_breaks() {
    let app = App::new("tail");
    let (registry, listener) = app.start(&format!("{GOOD}{TAIL}"));
    assert!(!listener.running());
    assert!(!registry.is_enabled("clipboard") && !registry.is_enabled("music"));
    assert!(registry.is_enabled("timer"));
}

#[test]
fn an_unreadable_file_brings_back_the_switches_of_the_last_good_start() {
    let app = App::new("known");
    let (_, listener) = app.start(GOOD);
    assert!(!listener.running());
    let (registry, listener) = app.start("foo: [unclosed\nbar: :\n");
    assert!(!listener.running());
    assert!(!registry.is_enabled("music") && registry.is_enabled("screenshot"));
}

#[test]
fn an_unreadable_file_with_nothing_to_go_by_keeps_private_plugins_off() {
    let app = App::new("nothing");
    let (registry, listener) = app.start("foo: [unclosed\nbar: :\n");
    assert!(!listener.running());
    for id in ["clipboard", "agents", "local-api", "caps-lock", "screenshot", "voice-input", "messages"] {
        assert!(!registry.is_enabled(id), "{id}");
    }
    for id in ["todos", "timer", "calendar", "music", "search", "updater"] {
        assert!(registry.is_enabled(id), "{id}");
    }
}

#[test]
fn good_missing_and_empty_files_start_as_before() {
    let app = App::new("good");
    for text in ["", "[]\n", "- id: timer\n  disabled: true\n"] {
        let (registry, listener) = app.start(text);
        assert!(listener.running(), "{text}");
        assert_eq!(registry.is_enabled("timer"), !text.contains("timer"), "{text}");
    }
    std::fs::remove_file(&app.file).unwrap();
    let registry = BuiltinRegistry::uninitialized();
    registry.init_from_file(Some(app.file.clone()), None);
    assert!(registry.is_enabled("clipboard"));
}

#[test]
fn fixing_the_file_brings_everything_back_without_a_restart() {
    let app = App::new("fixed");
    let (registry, listener) = app.start("foo: [unclosed\n");
    assert!(!listener.running() && registry.snapshot_switches().is_none());

    let fixed = "- id: music\n  disabled: true\n";
    std::fs::write(&app.file, fixed).unwrap();
    assert!(registry.follow("something older", read("something older")).stale);
    assert!(!listener.running());
    let followed = registry.follow(fixed, read(fixed));
    assert!(!followed.stale && followed.switches["clipboard"].enabled && !followed.switches["music"].enabled);
    assert!(listener.running());
    assert!(registry.snapshot_switches().is_some());

    let broken = "foo: [unclosed\n";
    std::fs::write(&app.file, broken).unwrap();
    let followed = registry.follow(broken, read(broken));
    assert!(followed.switches["clipboard"].enabled && !followed.switches["music"].enabled, "the last good switches hold while the app runs");
    assert!(listener.running());
}

#[test]
fn the_plugin_host_has_the_last_word_on_what_the_file_says() {
    let app = App::new("host");
    let flow = "[{ id: clipboard, disabled: true }, { id: timer, config: { sound: false } }]\n";
    let (registry, listener) = app.start(flow);
    assert!(!registry.is_enabled("messages"));
    let found = BTreeMap::from([
        ("clipboard".to_owned(), FoundSwitch { enabled: Some(false), config: Some(BTreeMap::new()) }),
        ("timer".to_owned(), FoundSwitch { enabled: Some(true), config: Some(BTreeMap::from([("sound".to_owned(), false.into())])) }),
    ]);
    registry.follow(flow, Reading { intact: true, certain: true, found });
    assert!(!listener.running() && registry.is_enabled("messages"));
    assert_eq!(registry.config("timer")["sound"], false);

    let sneaky = "- id: timer\n";
    std::fs::write(&app.file, sneaky).unwrap();
    let followed = registry.follow(sneaky, Reading::default());
    assert!(!followed.switches["clipboard"].enabled, "a file the host calls broken does not switch anything on");
}

#[test]
fn a_switch_flipped_while_the_file_is_broken_is_written_out_and_remembered() {
    let app = App::new("flipped");
    let (registry, listener) = app.start(&format!("{GOOD}- id: notes\n  config: [unclosed\n"));
    registry.switch("clipboard", true).unwrap();
    assert!(listener.running());
    let text = std::fs::read_to_string(&app.file).unwrap();
    assert!(text.contains("- id: clipboard\n  disabled: false\n"), "{text}");
    assert_eq!(read(&text).found["clipboard"].enabled, Some(true));
    let (registry, listener) = app.start("foo: [unclosed\n");
    assert!(listener.running() && registry.is_enabled("clipboard"));
}

#[test]
fn listeners_hear_about_a_change_made_by_hand_once() {
    let app = App::new("heard");
    std::fs::write(&app.file, "[]\n").unwrap();
    let heard = Arc::new(AtomicUsize::new(0));
    let count = heard.clone();
    let registry = BuiltinRegistry::uninitialized();
    registry.init_from_file(Some(app.file.clone()), Some(Arc::new(move |_| {
        count.fetch_add(1, Ordering::SeqCst);
    })));
    registry.follow("[]\n", read("[]\n"));
    assert_eq!(heard.load(Ordering::SeqCst), 0);
    std::fs::write(&app.file, GOOD).unwrap();
    registry.follow(GOOD, read(GOOD));
    registry.follow(GOOD, read(GOOD));
    assert_eq!(heard.load(Ordering::SeqCst), 1);
}
