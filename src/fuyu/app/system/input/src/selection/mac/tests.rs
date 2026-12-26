use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use app_system_base::{
    blob::Blobs,
    clock::SystemClock,
    flow::{Heard, begin},
    place::Places,
    poll::Poller,
    test_dir::TestDir,
    trace::silent,
};
use fuyu_system_input::clipboard::Watch;
use objc2::{
    msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyClass, AnyObject},
};
use objc2_app_kit::{NSPasteboard, NSPasteboardContentsOptions};
use objc2_foundation::{NSArray, NSData, NSString};

use crate::clipboard::{
    Access, Clipboard, Items, Pasteboard, System as MacClipboard,
};

use super::super::{
    copy::copy_through,
    port::{ClipboardPort, Clock, Copied, CopiedSelection},
};
use super::*;

const HTML: &str = "public.html";
const FILE: &str = "public.file-url";
const CONCEALED: &str = "org.nspasteboard.ConcealedType";

struct TestBoard {
    name: String,
    gate: Arc<PasteboardGate>,
}

impl TestBoard {
    fn new() -> Self {
        Self {
            name: name_for_a_test(),
            gate: Arc::new(PasteboardGate::new()),
        }
    }

    fn board(&self) -> Board {
        Board::named(self.name.clone(), Arc::clone(&self.gate))
    }

    fn system(&self) -> MacClipboard {
        MacClipboard::for_unique(self.name.clone(), Arc::clone(&self.gate))
    }

    fn open(&self) -> Retained<NSPasteboard> {
        NSPasteboard::pasteboardWithName(&NSString::from_str(&self.name))
    }

    fn fill(&self, items: &Items) {
        self.system()
            .with_open(Access::Write, &mut |session| {
                session.replace(items).expect("replace");
            })
            .expect("open");
    }

    fn dump(&self) -> Items {
        let mut out = Items::new();
        self.system()
            .with_open(Access::Read, &mut |session| {
                for (index, kinds) in session.kinds().into_iter().enumerate() {
                    let entries = kinds
                        .into_iter()
                        .filter_map(|kind| session.data(index, &kind).map(|data| (kind, data)))
                        .collect();
                    out.push(entries);
                }
            })
            .expect("open");
        out
    }
}

impl Drop for TestBoard {
    fn drop(&mut self) {
        autoreleasepool(|_| {
            let board = self.open();
            let _: () = unsafe { msg_send![&*board, releaseGlobally] };
        });
    }
}

#[derive(Default)]
struct Steps(Duration);

impl Clock for Steps {
    fn now(&self) -> Duration {
        self.0
    }

    fn pause(&mut self, duration: Duration) {
        self.0 += duration;
    }
}

fn items(entries: &[&[(&str, &[u8])]]) -> Items {
    entries
        .iter()
        .map(|item| {
            item.iter()
                .map(|(kind, data)| ((*kind).to_owned(), data.to_vec()))
                .collect()
        })
        .collect()
}

fn make_clipboard(dir: &TestDir, board: &TestBoard) -> Clipboard {
    let data = dir.join("data");
    let places = Places::new(Arc::new(move |plugin: &str| data.join(plugin)), silent());
    let blobs = Blobs::new(dir.join("spill"), places);
    Clipboard::new(
        Arc::new(board.system()),
        dir.join("kept"),
        blobs,
        Arc::new(SystemClock),
        Poller::default(),
        silent(),
    )
}

fn copy_from(old: &Items, copied: Option<&Items>, refused: Option<Copied>) -> (Copied, bool, Items, usize) {
    let dir = TestDir::new("selection-mac");
    let board = TestBoard::new();
    let clipboard = make_clipboard(&dir, &board);
    board.fill(old);
    let heard = Heard::default();
    let mut flow = clipboard.watch("history", Watch::default(), heard.out());
    assert!(begin(&mut flow).is_pending());
    thread::sleep(Duration::from_millis(60));
    let _ = heard.take();

    let mut port = SystemClipboard::for_board(board.board(), clipboard.clone());
    let mut is_sent = false;
    let send = || {
        is_sent = true;
        if let Some(copied) = copied {
            board.fill(copied);
        }
    };
    let poll = Duration::from_millis(40);
    let (answer, _) = copy_through(
        &mut port,
        &mut Steps::default(),
        None,
        |_| refused,
        send,
        poll * 11,
        poll,
    );
    let left = board.dump();
    thread::sleep(Duration::from_millis(60));
    let announced = heard.take().len();
    drop(flow);
    (answer, is_sent, left, announced)
}

fn assert_holds(left: &Items, expected: &Items) {
    assert_eq!(left.len(), expected.len(), "{left:?}");
    for (left, expected) in left.iter().zip(expected) {
        let kept: Vec<_> = left
            .iter()
            .filter(|entry| expected.iter().any(|(kind, _)| *kind == entry.0))
            .cloned()
            .collect();
        assert_eq!(&kept, expected);
    }
}

fn done(original: Option<&str>, original_private: bool, copied: Option<&str>) -> Copied {
    Copied::Done(CopiedSelection {
        original: original.map(str::to_owned),
        original_private,
        copied: copied.map(str::to_owned),
    })
}

#[test]
fn bundle_or_path_picks_outermost_app_bundle() {
    assert_eq!(
        bundle_or_path(
            "/Applications/Google Chrome.app/Contents/Frameworks/Google Chrome Framework.framework/Helpers/Google Chrome Helper.app/Contents/MacOS/Google Chrome Helper"
        ),
        "/Applications/Google Chrome.app"
    );
    assert_eq!(
        bundle_or_path("/Applications/1Password.app/Contents/MacOS/1Password"),
        "/Applications/1Password.app"
    );
    assert_eq!(bundle_or_path("/usr/bin/env"), "/usr/bin/env");
}

#[test]
fn copied_files_and_formatted_text_come_back_whole_without_history_noise() {
    let picked = items(&[&[(TEXT_TYPE, b"picked")]]);
    let files = items(&[
        &[(FILE, b"file:///tmp/a.txt"), (TEXT_TYPE, b"a.txt")],
        &[(FILE, b"file:///tmp/b.txt"), (TEXT_TYPE, b"b.txt")],
    ]);
    let formatted = items(&[&[
        (HTML, b"<b>kept</b>"),
        ("public.rtf", b"{\\rtf1 kept}"),
        (TEXT_TYPE, b"kept"),
    ]]);
    for (old, original) in [
        (files, Some("a.txt")),
        (formatted, Some("kept")),
        (Items::new(), None),
    ] {
        let (answer, is_sent, left, announced) = copy_from(&old, Some(&picked), None);
        assert!(is_sent);
        assert_eq!(answer, done(original, false, Some("picked")));
        assert_holds(&left, &old);
        assert_eq!(announced, 0);
    }
}

#[test]
fn copying_the_same_text_is_noticed_and_rich_formats_return() {
    let old = items(&[&[(HTML, b"<b>same</b>"), (TEXT_TYPE, b"same")]]);
    let (answer, _, left, announced) = copy_from(&old, Some(&items(&[&[(TEXT_TYPE, b"same")]])), None);
    assert_eq!(answer, done(Some("same"), false, Some("same")));
    assert_holds(&left, &old);
    assert_eq!(announced, 0);
}

#[test]
fn private_clipboard_rules_hold_on_real_unique_pasteboard() {
    let old_private = items(&[&[(TEXT_TYPE, b"482913"), (CONCEALED, b"")]]);
    let (answer, _, left, _) = copy_from(&old_private, Some(&items(&[&[(TEXT_TYPE, b"picked")]])), None);
    assert_eq!(answer, done(Some("482913"), true, Some("picked")));
    assert_holds(&left, &old_private);

    let old_plain = items(&[&[(TEXT_TYPE, b"kept")]]);
    let (answer, _, left, _) = copy_from(
        &old_plain,
        Some(&items(&[&[(TEXT_TYPE, b"hunter2"), (CONCEALED, b"")]])),
        None,
    );
    assert_eq!(answer, Copied::Done(CopiedSelection::default()));
    assert_holds(&left, &old_plain);

    let (answer, _, left, _) = copy_from(&old_private, Some(&Items::new()), None);
    assert_eq!(answer, Copied::Done(CopiedSelection::default()));
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn clearing_and_filling_have_distinct_versions_and_retake_checks_version() {
    let dir = TestDir::new("selection-mac-version");
    let test_board = TestBoard::new();
    let clipboard = make_clipboard(&dir, &test_board);
    let mut port = SystemClipboard::for_board(test_board.board(), clipboard);

    autoreleasepool(|_| {
        let board = test_board.open();
        board.prepareForNewContentsWithOptions(NSPasteboardContentsOptions::empty());
    });
    let cleared = port.version().expect("cleared version");
    assert_eq!(cleared & 1, 0);
    assert_eq!(port.source(), Source::Cleared);

    autoreleasepool(|_| {
        let board = test_board.open();
        let class = AnyClass::get(c"NSPasteboardItem").unwrap();
        let item: Retained<AnyObject> = unsafe { msg_send![class, new] };
        let ok: bool = unsafe {
            msg_send![&*item, setData: &*NSData::with_bytes(b"first"), forType: &*NSString::from_str(TEXT_TYPE)]
        };
        assert!(ok);
        let objects = NSArray::from_retained_slice(&[item]);
        let written: bool = unsafe { msg_send![&*board, writeObjects: &*objects] };
        assert!(written);
    });
    let filled = port.version().expect("filled version");
    assert_eq!(filled, cleared + 1);
    assert_eq!(port.source(), Source::Unknown);

    let before = port.before();
    let saved = before.saved.expect("saved");
    test_board.fill(&items(&[&[(TEXT_TYPE, b"theirs")]]));
    let theirs_version = port.version().expect("theirs version");
    assert!(port.before_again(&saved, theirs_version - 1).is_none());
    let retaken = port.before_again(&saved, theirs_version).expect("retaken");
    assert_eq!(retaken.original.as_deref(), Some("theirs"));
    test_board.fill(&items(&[&[(TEXT_TYPE, b"temp")]]));
    let temp_version = port.version().expect("temp version");
    assert_eq!(port.put_back_over(&saved, Some(temp_version - 1)), Ok(false));
    assert_eq!(port.put_back_over(&saved, Some(temp_version)), Ok(true));
    assert_eq!(port.text().as_deref(), Some("theirs"));
}

#[test]
fn pasteboard_gate_serializes_reenters_times_out_and_recovers_from_panic() {
    const LONG: Duration = Duration::from_secs(5);
    const SHORT: Duration = Duration::from_millis(30);

    let gate = PasteboardGate::new();
    let inside = AtomicUsize::new(0);
    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                for _ in 0..200 {
                    let ran = gate.run(LONG, || {
                        assert_eq!(inside.fetch_add(1, Ordering::SeqCst), 0);
                        thread::yield_now();
                        inside.fetch_sub(1, Ordering::SeqCst);
                    });
                    assert!(ran.is_some());
                }
            });
        }
    });

    let outer = gate.enter(SHORT);
    let inner = gate.enter(SHORT);
    assert!(outer.is_some() && inner.is_some());
    let waited = thread::scope(|scope| {
        scope
            .spawn(|| {
                let started = Instant::now();
                assert!(gate.enter(SHORT).is_none());
                started.elapsed()
            })
            .join()
            .unwrap()
    });
    assert!(waited >= SHORT && waited < LONG);
    drop(inner);
    drop(outer);

    let failed = thread::scope(|scope| {
        scope
            .spawn(|| {
                let _pass = gate.enter(LONG);
                panic!("inside");
            })
            .join()
    });
    assert!(failed.is_err());
    assert!(gate.enter(SHORT).is_some());
}

#[test]
fn an_app_whose_files_were_replaced_is_still_known_by_the_list_of_running_apps() {
    let listed = path_from(None, || Some("/Applications/KeePassXC.app/".into()));
    assert!(
        Program {
            path: listed.unwrap_or_default(),
            class: String::new(),
        }
        .keeps_secrets()
    );
    let read = path_from(Some("/Applications/A.app/Contents/MacOS/A".into()), || {
        panic!("the list is only asked when the path cannot be read")
    });
    assert_eq!(read.as_deref(), Some("/Applications/A.app"));
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementCreateApplication(process: c_int) -> *const c_void;
}

#[test]
fn an_element_of_this_program_is_told_from_one_of_another() {
    let element = |process: u32| {
        Held(unsafe { AXUIElementCreateApplication(c_int::try_from(process).unwrap()) })
    };
    assert!(is_ours(&element(std::process::id())));
    assert!(!is_ours(&element(std::os::unix::process::parent_id())));
}
