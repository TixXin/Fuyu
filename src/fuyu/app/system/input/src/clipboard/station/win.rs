use base64::{Engine, engine::general_purpose::STANDARD};
use std::{
    env,
    process::Command,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use app_system_base::{
    clock::SystemClock,
    flow::{Heard, begin},
    place::Places,
    test_dir::TestDir,
    trace::silent,
};
use fuyu_system_input::clipboard::{Data, Read};
use serde_json::{Value, json};
use windows::{
    Win32::{
        Foundation::{CloseHandle, GENERIC_ALL, HANDLE, WAIT_OBJECT_0},
        System::{
            Console::{GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE},
            StationsAndDesktops::{
                CreateDesktopW, CreateWindowStationW, DESKTOP_CONTROL_FLAGS,
                GetProcessWindowStation, GetUserObjectInformationW, SetProcessWindowStation,
                UOI_NAME,
            },
            Threading::{
                CreateProcessW, GetExitCodeProcess, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION,
                STARTF_USESTDHANDLES, STARTUPINFOW, TerminateProcess, WaitForSingleObject,
            },
        },
    },
    core::{PWSTR, w},
};

use super::content::{WIN_DIB, WIN_DIBV5, WIN_TEXT};
use super::*;

#[path = "../../../../../tests/desktop/win.rs"]
mod desktop;

const ROLE: &str = "FUYU_CLIPBOARD_STATION_ROLE";
const EXPECTED: &str = "FUYU_CLIPBOARD_STATION";
const PASSED: &str = "station checks passed";
const PATIENCE_MS: u32 = 60_000;
const DESKTOP: &str = "fuyu-clipboard-test";

#[test]
fn the_real_clipboard_code_works_in_a_window_station_of_its_own() {
    match env::var(ROLE).as_deref() {
        Ok("broker") => broker(),
        Ok("inside") => inside(),
        _ => {
            let board = System::default();
            let here = app_system_base::path::to_slash(&env::temp_dir().join("here"));
            assert!(!board.is_network(&here), "{here}");
            assert!(board.is_network("//server/share/a.txt"));
            if !desktop::available("在独立窗口站中读写和监听剪贴板") {
                return;
            }
            let output = Command::new(env::current_exe().expect("this program"))
                .args([test_name().as_str(), "--exact", "--nocapture"])
                .env(ROLE, "broker")
                .output()
                .expect("start the broker");
            let said = String::from_utf8_lossy(&output.stdout);
            let complained = String::from_utf8_lossy(&output.stderr);
            assert!(
                output.status.success() && said.contains(PASSED),
                "{said}\n{complained}"
            );
        }
    }
}

fn test_name() -> String {
    let module = module_path!();
    let inside_crate = module.split_once("::").map_or(module, |(_, rest)| rest);
    format!("{inside_crate}::the_real_clipboard_code_works_in_a_window_station_of_its_own")
}

fn name_of_station(station: HANDLE) -> String {
    let mut name = [0u16; 256];
    unsafe {
        GetUserObjectInformationW(
            station,
            UOI_NAME,
            Some(name.as_mut_ptr().cast()),
            size_of_val(&name) as u32,
            None,
        )
    }
    .expect("the name of the window station");
    let length = name.iter().position(|unit| *unit == 0).unwrap_or(0);
    String::from_utf16_lossy(&name[..length])
}

fn current_station() -> String {
    let station = unsafe { GetProcessWindowStation() }.expect("a window station");
    name_of_station(HANDLE(station.0))
}

fn broker() {
    let station = unsafe { CreateWindowStationW(None, 0, GENERIC_ALL.0, None) }
        .expect("a window station of its own");
    let name = name_of_station(HANDLE(station.0));
    assert!(
        !name.eq_ignore_ascii_case("WinSta0"),
        "got the user's station"
    );
    let previous = unsafe { GetProcessWindowStation() }.expect("the present station");
    unsafe { SetProcessWindowStation(station) }.expect("switch over");
    let desktop = unsafe {
        CreateDesktopW(
            w!("fuyu-clipboard-test"),
            None,
            None,
            DESKTOP_CONTROL_FLAGS(0),
            GENERIC_ALL.0,
            None,
        )
    };
    unsafe { SetProcessWindowStation(previous) }.expect("switch back");
    desktop.expect("a desktop in it");
    unsafe {
        env::set_var(ROLE, "inside");
        env::set_var(EXPECTED, &name);
    }
    let exe = env::current_exe().expect("this program");
    let line = format!("\"{}\" {} --exact --nocapture", exe.display(), test_name());
    let mut line: Vec<u16> = line.encode_utf16().chain([0]).collect();
    let mut place: Vec<u16> = format!("{name}\\{DESKTOP}")
        .encode_utf16()
        .chain([0])
        .collect();
    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        lpDesktop: PWSTR(place.as_mut_ptr()),
        dwFlags: STARTF_USESTDHANDLES,
        hStdOutput: unsafe { GetStdHandle(STD_OUTPUT_HANDLE) }.expect("stdout"),
        hStdError: unsafe { GetStdHandle(STD_ERROR_HANDLE) }.expect("stderr"),
        ..Default::default()
    };
    let mut child = PROCESS_INFORMATION::default();
    unsafe {
        CreateProcessW(
            None,
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            true,
            PROCESS_CREATION_FLAGS(0),
            None,
            None,
            &startup,
            &mut child,
        )
    }
    .expect("start inside the station");
    let waited = unsafe { WaitForSingleObject(child.hProcess, PATIENCE_MS) };
    let mut code = 1;
    if waited == WAIT_OBJECT_0 {
        unsafe { GetExitCodeProcess(child.hProcess, &mut code) }.expect("exit code");
    } else {
        let _ = unsafe { TerminateProcess(child.hProcess, 1) };
    }
    let _ = unsafe { CloseHandle(child.hThread) };
    let _ = unsafe { CloseHandle(child.hProcess) };
    assert_eq!(code, 0, "the checks inside the station failed or hung");
}

fn until<T>(mut ready: impl FnMut() -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        if let Some(value) = ready() {
            return value;
        }
        assert!(started.elapsed() < Duration::from_secs(10), "nothing came");
        thread::sleep(Duration::from_millis(10));
    }
}

fn another_program_puts(other: &System, items: Items) {
    other
        .with_open(Access::Write, &mut |session| {
            session.replace(&items).expect("replace");
        })
        .expect("open");
}

fn another_program_reads(other: &System, kind: &str) -> Option<Vec<u8>> {
    let mut found = None;
    other
        .with_open(Access::Read, &mut |session| {
            found = session.data(0, kind);
        })
        .expect("open");
    found
}

fn item(parts: &[(&str, Vec<u8>)]) -> Items {
    let entry = |(kind, data): &(&str, Vec<u8>)| ((*kind).to_owned(), data.clone());
    vec![parts.iter().map(entry).collect()]
}

fn inside() {
    let expected = env::var(EXPECTED).expect("told which station");
    let actual = current_station();
    assert!(
        !actual.eq_ignore_ascii_case("WinSta0"),
        "this is the user's station"
    );
    assert_eq!(actual, expected);

    let dir = TestDir::new("clipboard-station");
    let data = dir.join("data");
    let places = Places::new(Arc::new(move |plugin: &str| data.join(plugin)), silent());
    let blobs = Blobs::new(dir.join("spill"), places);
    let board = Arc::new(System::default());
    let clipboard = Clipboard::new(
        board,
        dir.join("kept"),
        blobs.clone(),
        Arc::new(SystemClock),
        Poller::default(),
        silent(),
    );
    let other = System::default();

    let png = picture::sample_png(5, 4);
    let content = Content::new()
        .with_text(Some(Data::Inline("浮屿 text".into())))
        .with_html(Some(Data::Inline("<b>浮屿</b>".into())))
        .with_image(Some(Data::Inline(STANDARD.encode(&png))))
        .with_files(Vec::new());
    clipboard
        .write(
            "vault",
            Write::new(content.clone()).with_unrecorded(false),
        )
        .expect("write");
    let current = clipboard.read("vault", &Read::default()).expect("read");
    assert_eq!(
        (current.content.text, current.content.html),
        (content.text, content.html)
    );
    let Some(Data::Blob(blob)) = current.content.image else {
        panic!("no picture");
    };
    assert_eq!(*blobs.bytes("vault", blob).expect("png"), png);
    assert_eq!(current.written_by.as_deref(), Some("vault"));
    println!("write and read back ok");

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
    let own = env::current_exe().expect("this program");
    let own = own
        .file_name()
        .expect("name")
        .to_string_lossy()
        .into_owned();

    clipboard
        .write(
            "notes",
            Write::new(Content::text("by notes")).with_unrecorded(false),
        )
        .expect("write");
    let change = next(1);
    assert_eq!(change["writtenBy"], json!("notes"));
    assert_eq!(change["program"]["name"], json!(own));
    println!("a write is announced with its writer ok");

    another_program_puts(
        &other,
        item(&[(WIN_TEXT, payload::wide_text("from elsewhere"))]),
    );
    let change = next(2);
    assert_eq!(
        (
            change["text"]["inline"].clone(),
            change["writtenBy"].clone()
        ),
        (json!("from elsewhere"), Value::Null)
    );
    println!("the listener hears another writer ok");

    another_program_puts(
        &other,
        item(&[
            (WIN_TEXT, payload::wide_text("hunter2")),
            ("CanIncludeInClipboardHistory", vec![0; 4]),
        ]),
    );
    let change = next(3);
    assert_eq!(
        (change["private"].clone(), change["text"].clone()),
        (json!(true), Value::Null)
    );
    println!("a marked content is announced without content ok");

    let mut dib = Vec::new();
    for value in [40u32, 2, 1] {
        dib.extend(value.to_le_bytes());
    }
    dib.extend(1u16.to_le_bytes());
    dib.extend(24u16.to_le_bytes());
    dib.extend([0; 24]);
    dib.extend([255, 0, 0, 0, 255, 0, 0, 0]);
    another_program_puts(&other, item(&[(WIN_DIB, dib)]));
    let change = next(4);
    let blob = change["image"]["blob"].as_u64().expect("a picture");
    assert!(picture::is_png(&blobs.bytes("history", blob).expect("png")));
    println!("a bitmap arrives as PNG ok");

    let dib = picture::dib_of_png(&png).expect("dib");
    another_program_puts(&other, item(&[(WIN_DIBV5, dib.clone())]));
    let change = next(5);
    let blob = change["image"]["blob"].as_u64().expect("a picture");
    let pixels = |bytes: &[u8]| image::load_from_memory(bytes).expect("png").into_rgba8();
    assert_eq!(
        pixels(&blobs.bytes("history", blob).expect("png")),
        pixels(&png)
    );
    println!("a version 5 bitmap keeps its pixels ok");

    let file = dir.join("copied 文件.txt");
    std::fs::write(&file, b"x").expect("file");
    let file = app_system_base::path::to_slash(&file);
    let files = Content::new().with_files(vec![file.clone()]);
    clipboard
        .write(
            "notes",
            Write::new(files).with_unrecorded(false),
        )
        .expect("write");
    assert_eq!(next(6)["files"], json!([file]));
    println!("files go both ways ok");

    let original = item(&[
        (WIN_TEXT, payload::wide_text("original")),
        ("Fuyu Test Format", vec![1, 2, 3, 4]),
    ]);
    another_program_puts(&other, original);
    assert_eq!(next(7)["text"]["inline"], json!("original"));
    let loan = clipboard.borrow("paste").expect("borrow");
    loan.write(Write::new(Content::text("temporary")).with_unrecorded(false))
    .expect("write");
    loan.give_back().expect("give back");
    assert_eq!(
        another_program_reads(&other, "Fuyu Test Format"),
        Some(vec![1, 2, 3, 4])
    );
    assert_eq!(
        another_program_reads(&other, WIN_TEXT),
        Some(payload::wide_text("original"))
    );
    println!("a loan comes back ok");

    another_program_puts(&other, Items::new());
    let change = next(8);
    assert_eq!(
        change["kinds"],
        json!([]),
        "something between the loan and the clearing: {change}"
    );
    println!("clearing is announced and the loan was silent ok");

    drop(flow);
    another_program_puts(&other, item(&[(WIN_TEXT, payload::wide_text("unheard"))]));
    thread::sleep(Duration::from_millis(300));
    assert!(heard.take().is_empty());
    println!("{PASSED}");
}
