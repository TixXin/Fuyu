use std::{
    fs,
    sync::Arc,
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
use base64::{Engine, engine::general_purpose::STANDARD};
use fuyu_system_input::clipboard::{Content, Data, Read, Watch, Write};
use objc2::{
    msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyClass, AnyObject},
};
use objc2_foundation::{NSArray, NSData, NSString};
use serde_json::{Value, json};

use super::super::{
    Clipboard,
    board::{Access, Items, Pasteboard},
    content::{MAC_FILE, MAC_HTML, MAC_PNG, MAC_REMOTE, MAC_TEXT, MAC_TIFF},
    marks, payload, picture,
};
use super::*;

fn setup() -> (TestDir, UniqueBoard, Clipboard, Blobs) {
    let dir = TestDir::new("clipboard-mac");
    let data = dir.join("data");
    let places = Places::new(Arc::new(move |plugin: &str| data.join(plugin)), silent());
    let blobs = Blobs::new(dir.join("spill"), places);
    let unique = UniqueBoard::new();
    let clipboard = Clipboard::new(
        Arc::new(unique.system()),
        dir.join("kept"),
        blobs.clone(),
        Arc::new(SystemClock),
        Poller::default(),
        silent(),
    );
    (dir, unique, clipboard, blobs)
}

fn until<T>(mut ready: impl FnMut() -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        if let Some(value) = ready() {
            return value;
        }
        assert!(started.elapsed() < Duration::from_secs(5), "nothing came");
        thread::sleep(Duration::from_millis(10));
    }
}

fn put_raw(system: &System, items: Items) {
    system
        .with_open(Access::Write, &mut |session| {
            session.replace(&items).expect("replace");
        })
        .expect("open");
}

fn read_raw(system: &System, item: usize, kind: &str) -> Option<Vec<u8>> {
    let mut found = None;
    system
        .with_open(Access::Read, &mut |session| {
            found = session.data(item, kind);
        })
        .expect("open");
    found
}

fn tiff_of_png(png: &[u8]) -> Vec<u8> {
    autoreleasepool(|_| {
        let class = AnyClass::get(c"NSBitmapImageRep").expect("NSBitmapImageRep");
        let rep: Option<Retained<AnyObject>> =
            unsafe { msg_send![class, imageRepWithData: &*NSData::with_bytes(png)] };
        let rep = rep.expect("rep");
        let tiff: Option<Retained<NSData>> = unsafe { msg_send![&*rep, TIFFRepresentation] };
        tiff.expect("tiff").to_vec()
    })
}

fn file_reference_url(path: &str) -> Vec<u8> {
    autoreleasepool(|_| {
        let class = AnyClass::get(c"NSURL").expect("NSURL");
        let url: Retained<AnyObject> =
            unsafe { msg_send![class, fileURLWithPath: &*NSString::from_str(path)] };
        let reference: Option<Retained<AnyObject>> = unsafe { msg_send![&*url, fileReferenceURL] };
        let whole: Option<Retained<NSString>> =
            unsafe { msg_send![&*reference.expect("ref url"), absoluteString] };
        whole.expect("absoluteString").to_string().into_bytes()
    })
}

#[test]
fn write_and_read_text_html_image_and_files_on_unique_pasteboard() {
    let (dir, unique, clipboard, blobs) = setup();
    let png = picture::sample_png(5, 4);
    let file_a = dir.join("copied 文件.txt");
    let file_b = dir.join("second file.txt");
    fs::write(&file_a, b"a").expect("file a");
    fs::write(&file_b, b"b").expect("file b");
    let path_a = app_system_base::path::to_slash(&file_a);
    let path_b = app_system_base::path::to_slash(&file_b);

    let combined = Content {
        text: Some(Data::Inline("浮屿 text".into())),
        html: Some(Data::Inline("<b>浮屿</b>".into())),
        image: Some(Data::Inline(STANDARD.encode(&png))),
        files: vec![path_a.clone()],
    };
    clipboard
        .write(
            "notes",
            Write {
                content: combined.clone(),
                unrecorded: false,
            },
        )
        .expect("write");
    let current = clipboard.read("notes", &Read::default()).expect("read");
    assert_eq!(current.content.text, combined.text);
    assert_eq!(current.content.html, combined.html);
    assert_eq!(current.content.files, vec![path_a.clone()]);
    let Some(Data::Blob(blob)) = current.content.image else {
        panic!("expected image blob");
    };
    assert_eq!(*blobs.bytes("notes", blob).expect("png"), png);
    assert_eq!(current.written_by.as_deref(), Some("notes"));

    clipboard
        .write(
            "notes",
            Write {
                content: Content {
                    image: Some(Data::Inline(STANDARD.encode(&png))),
                    files: vec![path_a.clone(), path_b.clone()],
                    ..Content::default()
                },
                unrecorded: false,
            },
        )
        .expect("write multi files + image");
    let multi = clipboard.read("notes", &Read::default()).expect("read");
    assert_eq!(multi.content.files, vec![path_a, path_b]);
    assert!(matches!(multi.content.image, Some(Data::Blob(_))));
    let _ = unique;
}

#[test]
fn tiff_converts_to_png_and_file_reference_urls_resolve() {
    let (dir, unique, clipboard, blobs) = setup();
    let other = unique.system();
    let png = picture::sample_png(4, 3);
    let tiff = tiff_of_png(&png);
    put_raw(&other, vec![vec![(MAC_TIFF.to_owned(), tiff)]]);
    let current = clipboard.read("p", &Read::default()).expect("read tiff");
    let Some(Data::Blob(blob)) = current.content.image else {
        panic!("expected png from tiff");
    };
    let pixels = |bytes: &[u8]| image::load_from_memory(bytes).expect("png").into_rgba8();
    assert_eq!(pixels(&blobs.bytes("p", blob).expect("png")), pixels(&png));

    put_raw(
        &other,
        vec![vec![(MAC_TIFF.to_owned(), b"corrupt tiff".to_vec())]],
    );
    let bad = clipboard.read("p", &Read::default()).expect("read corrupt");
    assert_eq!(bad.content.image, None);

    let file = dir.join("finder 文件.txt");
    fs::write(&file, b"hi").expect("file");
    let real = fs::canonicalize(&file).expect("canonical");
    let expected = app_system_base::path::to_slash(&real);
    let ref_url = file_reference_url(&expected);
    put_raw(&other, vec![vec![(MAC_FILE.to_owned(), ref_url)]]);
    let resolved_read = clipboard.read("p", &Read::default()).expect("read ref");
    assert_eq!(resolved_read.content.files, vec![expected]);
}

#[test]
fn privacy_marks_universal_clipboard_and_source_bundle_work_on_real_pasteboard() {
    let (_dir, unique, clipboard, _blobs) = setup();
    let other = unique.system();
    let heard = Heard::default();
    let mut flow = clipboard.watch("history", Watch::default(), heard.out());
    assert!(begin(&mut flow).is_pending());
    let mut changes: Vec<Value> = Vec::new();
    let mut next = |count: usize| {
        until(|| {
            changes.extend(heard.take());
            (changes.len() >= count).then(|| changes[count - 1].clone())
        })
    };

    for (index, mark) in marks::PRIVATE_TYPES.iter().enumerate() {
        put_raw(
            &other,
            vec![vec![
                (MAC_TEXT.to_owned(), format!("secret-{index}").into_bytes()),
                ((*mark).to_owned(), Vec::new()),
            ]],
        );
        let change = next(index + 1);
        assert_eq!(change["private"], json!(true), "{mark}");
        assert_eq!(change["text"], Value::Null, "{mark}");
    }

    clipboard
        .write(
            "vault",
            Write {
                content: Content::text("otp-482913"),
                unrecorded: true,
            },
        )
        .expect("write unrecorded");
    let change = next(marks::PRIVATE_TYPES.len() + 1);
    assert_eq!(change["private"], json!(true));
    assert_eq!(change["text"], Value::Null);
    let formats = clipboard.formats().expect("formats");
    assert!(formats.private);
    assert!(formats.names.iter().any(|name| name == marks::CONCEALED));
    assert!(formats.names.iter().any(|name| name == marks::TRANSIENT));
    let included = clipboard
        .read(
            "vault",
            &Read {
                include_private: true,
                ..Read::default()
            },
        )
        .expect("read private");
    assert_eq!(
        included.content.text,
        Some(Data::Inline("otp-482913".into()))
    );

    put_raw(
        &other,
        vec![vec![
            (MAC_TEXT.to_owned(), b"from iphone".to_vec()),
            (MAC_REMOTE.to_owned(), Vec::new()),
            (SOURCE.to_owned(), b"com.apple.finder".to_vec()),
        ]],
    );
    let remote = next(marks::PRIVATE_TYPES.len() + 2);
    assert_eq!(remote["remote"], json!(true));
    assert_eq!(remote["program"], Value::Null);

    put_raw(
        &other,
        vec![vec![
            (MAC_TEXT.to_owned(), b"from finder".to_vec()),
            (SOURCE.to_owned(), b" com.apple.finder ".to_vec()),
        ]],
    );
    let owned = next(marks::PRIVATE_TYPES.len() + 3);
    assert_eq!(owned["remote"], json!(false));
    assert_eq!(owned["program"]["name"], json!("com.apple.finder"));
    assert_eq!(
        owned["program"]["path"],
        json!("/System/Library/CoreServices/Finder.app")
    );
    assert_eq!(owned["program"]["guessed"], json!(false));
    drop(flow);
}

#[test]
fn borrow_restores_multi_item_and_custom_types_silently_and_clear_then_fill_is_watched() {
    let (_dir, unique, clipboard, _blobs) = setup();
    let other = unique.system();
    let heard = Heard::default();
    let mut flow = clipboard.watch("history", Watch::default(), heard.out());
    assert!(begin(&mut flow).is_pending());
    let mut changes: Vec<Value> = Vec::new();
    let mut next = |count: usize| {
        until(|| {
            changes.extend(heard.take());
            (changes.len() >= count).then(|| changes[count - 1].clone())
        })
    };

    let original = vec![
        vec![
            (MAC_TEXT.to_owned(), b"item one".to_vec()),
            (MAC_HTML.to_owned(), b"<i>one</i>".to_vec()),
            ("com.fuyu.test.custom".to_owned(), vec![1, 2, 3, 4]),
        ],
        vec![(MAC_FILE.to_owned(), payload::file_url("/tmp/a.txt").into_bytes())],
    ];
    put_raw(&other, original);
    assert_eq!(next(1)["files"], json!(["/tmp/a.txt"]));

    let loan = clipboard.borrow("paste").expect("borrow");
    loan.write(Write {
        content: Content::text("temporary"),
        unrecorded: false,
    })
    .expect("temp write");
    loan.give_back().expect("give back");
    assert_eq!(
        read_raw(&other, 0, "com.fuyu.test.custom"),
        Some(vec![1, 2, 3, 4])
    );
    assert_eq!(read_raw(&other, 0, MAC_TEXT), Some(b"item one".to_vec()));
    assert_eq!(read_raw(&other, 0, MAC_HTML), Some(b"<i>one</i>".to_vec()));
    assert!(read_raw(&other, 1, MAC_FILE).is_some());

    autoreleasepool(|_| {
        let board = unique.open();
        board.clearContents();
    });
    assert_eq!(next(2)["kinds"], json!([]));

    autoreleasepool(|_| {
        let board = unique.open();
        let item = item_with(&[(MAC_TEXT.to_owned(), b"filled after clear".to_vec())]).unwrap();
        let objects = NSArray::from_retained_slice(&[item]);
        let ok: bool = unsafe { msg_send![&*board, writeObjects: &*objects] };
        assert!(ok);
    });
    assert_eq!(next(3)["text"]["inline"], json!("filled after clear"));
    drop(flow);
}

#[test]
fn concurrent_readers_and_writer_on_unique_pasteboard_do_not_crash() {
    let unique = UniqueBoard::new();
    let system = unique.system();
    let payload_for = |round: usize| -> Items {
        (0..4)
            .map(|index| {
                vec![
                    (MAC_TEXT.to_owned(), format!("{round}-{index}").into_bytes()),
                    (MAC_PNG.to_owned(), vec![0u8; 4096]),
                ]
            })
            .collect()
    };
    put_raw(&system, payload_for(0));
    let ok = thread::scope(|scope| {
        let read_loop = || {
            (0..200).all(|_| {
                let mut count = 0;
                let opened = system.with_open(Access::Read, &mut |session| {
                    count = session.kinds().len();
                    let _ = session.data(0, MAC_TEXT);
                });
                opened.is_ok() && count == 4
            })
        };
        let r1 = scope.spawn(read_loop);
        let r2 = scope.spawn(read_loop);
        let wrote = (1..80).all(|round| {
            let items = payload_for(round);
            system
                .with_open(Access::Write, &mut |session| {
                    session.replace(&items).expect("replace");
                })
                .is_ok()
        });
        r1.join().unwrap_or(false) && r2.join().unwrap_or(false) && wrote
    });
    assert!(ok);
}

#[test]
fn network_path_detection_distinguishes_local_paths_and_unc_shares() {
    let dir = TestDir::new("net-path");
    let local = app_system_base::path::to_slash(&dir.join("missing/file.txt"));
    assert!(!is_network_path(&local));
    assert!(is_network_path("//server/share/file.txt"));
    assert!(is_local_fs_flags(libc::MNT_LOCAL as u32));
    assert!(!is_local_fs_flags(0));
}

#[test]
fn the_real_clipboard_is_left_alone_while_the_interface_pastes() {
    let looks_within = |limit| {
        thread::scope(|scope| {
            scope
                .spawn(|| with_general_gate(limit, || ()).is_some())
                .join()
                .unwrap()
        })
    };
    let turn = take_turn().expect("turn");
    assert!(!looks_within(Duration::from_millis(20)));
    drop(turn);
    assert!(looks_within(Duration::from_secs(5)));
}

#[test]
fn gate_timeout_while_empty_does_not_miss_a_following_write() {
    let (_dir, unique, clipboard, _blobs) = setup();
    autoreleasepool(|_| {
        let board = unique.open();
        board.clearContents();
    });
    let heard = Heard::default();
    let mut flow = clipboard.watch("history", Watch::default(), heard.out());
    assert!(begin(&mut flow).is_pending());
    thread::sleep(Duration::from_millis(60));
    let _ = heard.take();

    let held = unique.gate.enter(Duration::from_secs(1)).expect("gate");
    thread::sleep(GLANCE_WAIT + Duration::from_millis(120));
    drop(held);
    assert!(heard.take().is_empty());

    autoreleasepool(|_| {
        let board = unique.open();
        let item = item_with(&[(MAC_TEXT.to_owned(), b"after busy empty".to_vec())]).unwrap();
        let objects = NSArray::from_retained_slice(&[item]);
        let ok: bool = unsafe { msg_send![&*board, writeObjects: &*objects] };
        assert!(ok);
    });
    let change = until(|| heard.take().into_iter().next());
    assert_eq!(change["text"]["inline"], json!("after busy empty"));
    drop(flow);
}

#[test]
fn a_write_before_the_first_free_look_is_still_told() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let unique = UniqueBoard::new();
    let system = unique.system();
    put_raw(&system, vec![vec![(MAC_TEXT.to_owned(), b"before".to_vec())]]);
    let hits = Arc::new(AtomicUsize::new(0));
    let theirs = Arc::clone(&hits);
    let held = unique.gate.enter(Duration::from_secs(1)).expect("gate");
    let watched = thread::scope(|scope| {
        scope
            .spawn(|| {
                system.watch(Arc::new(move || {
                    theirs.fetch_add(1, Ordering::SeqCst);
                }))
            })
            .join()
            .unwrap()
    })
    .expect("watch");
    put_raw(&system, vec![vec![(MAC_TEXT.to_owned(), b"meanwhile".to_vec())]]);
    drop(held);
    until(|| (hits.load(Ordering::SeqCst) > 0).then_some(()));
    drop(watched);
}
