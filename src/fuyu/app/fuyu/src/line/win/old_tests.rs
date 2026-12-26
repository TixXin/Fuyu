use std::{
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT},
    System::DataExchange::COPYDATASTRUCT,
    UI::WindowsAndMessaging::{FindWindowW, SendMessageW, WM_CLOSE, WM_COPYDATA},
};

use super::{
    super::{Old, wait_out_the_old},
    OLD_SPEAKS, hear_the_old, window_of,
};
use crate::start::Asks;

const SOON: Duration = Duration::from_secs(5);

fn name(test: &str) -> String {
    format!("fuyu-test-{test}-{}", std::process::id())
}

fn found(name: &str) -> HWND {
    let (class, title) = window_of(name);
    let begun = Instant::now();
    loop {
        match unsafe { FindWindowW(&class, &title) } {
            Ok(window) => return window,
            Err(error) => assert!(begun.elapsed() < SOON, "no window to speak to: {error}"),
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn says(window: HWND, kind: usize, said: &str) -> LRESULT {
    let data = COPYDATASTRUCT { dwData: kind, cbData: said.len() as u32, lpData: said.as_ptr().cast_mut().cast() };
    unsafe { SendMessageW(window, WM_COPYDATA, None, Some(LPARAM(&raw const data as isize))) }
}

#[test]
fn an_old_fuyu_started_later_ends_itself_and_what_it_was_asked_comes_here() {
    let name = name("later");
    let Old::Gone(Some(kept)) = wait_out_the_old(&name, Duration::ZERO) else { panic!("the name was not taken") };
    let (give, take) = mpsc::channel();
    hear_the_old(kept, Arc::new(move |asks| drop(give.send(asks)))).unwrap();
    let window = found(&name);
    assert_eq!(says(window, OLD_SPEAKS, "C:\\somewhere|C:\\Fuyu\\fuyu.exe\0"), LRESULT(1));
    assert_eq!(take.recv_timeout(SOON).unwrap(), Asks::default());
    assert_eq!(says(window, OLD_SPEAKS, "C:\\somewhere|fuyu.exe|fuyu://action/install/a/b|a.fuyu\0"), LRESULT(1));
    let asks = take.recv_timeout(SOON).unwrap();
    assert_eq!((asks.links, asks.files), (vec!["fuyu://action/install/a/b".to_owned()], vec!["C:\\somewhere\\a.fuyu".to_owned()]));
    says(window, OLD_SPEAKS, "C:\\somewhere|fuyu.exe|--autostart\0");
    says(window, OLD_SPEAKS + 1, "C:\\somewhere|fuyu.exe\0");
    says(window, OLD_SPEAKS, "");
    unsafe { SendMessageW(window, WM_CLOSE, None, None) };
    take.recv_timeout(Duration::from_millis(300)).unwrap_err();
    assert_eq!(found(&name), window);
}

#[test]
fn an_old_fuyu_that_stays_open_is_waited_for_and_one_that_leaves_makes_room() {
    let name = name("stays");
    let Old::Gone(Some(theirs)) = wait_out_the_old(&name, Duration::ZERO) else { panic!("the name was not taken") };
    assert!(matches!(wait_out_the_old(&name, Duration::from_millis(200)), Old::StillOpen));
    drop(theirs);
    assert!(matches!(wait_out_the_old(&name, SOON), Old::Gone(Some(_))));
}
