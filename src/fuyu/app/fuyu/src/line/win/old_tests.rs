use std::{
    sync::{Arc, mpsc},
    time::Duration,
};

use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT},
    System::DataExchange::COPYDATASTRUCT,
    UI::WindowsAndMessaging::{FindWindowW, SendMessageW, WM_CLOSE, WM_COPYDATA},
};

use super::{
    super::{Old, wait_out_the_old},
    OLD_SPEAKS, claim, is_free, window_of,
};
use crate::start::Asks;

const SOON: Duration = Duration::from_secs(5);

fn name(test: &str) -> String {
    format!("fuyu-test-{test}-{}", std::process::id())
}

fn found(name: &str) -> HWND {
    let (class, title) = window_of(name);
    unsafe { FindWindowW(&class, &title) }.expect("the window must already be listening")
}

fn says(window: HWND, kind: usize, said: &str) -> LRESULT {
    let data = COPYDATASTRUCT { dwData: kind, cbData: said.len() as u32, lpData: said.as_ptr().cast_mut().cast() };
    unsafe { SendMessageW(window, WM_COPYDATA, None, Some(LPARAM(&raw const data as isize))) }
}

#[test]
fn an_old_fuyu_started_later_ends_itself_and_what_it_was_asked_comes_here() {
    let name = name("later");
    let (give, take) = mpsc::channel();
    let ready = wait_out_the_old(&name, Duration::ZERO, Arc::new(move |asks| drop(give.send(asks))));
    assert_eq!(ready.unwrap(), Old::Gone);
    assert!(!is_free(&name).unwrap());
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
    let theirs = claim(&name).unwrap().unwrap();
    assert_eq!(wait_out_the_old(&name, Duration::from_millis(200), Arc::new(|_| {})).unwrap(), Old::StillOpen);
    drop(theirs);
    assert_eq!(wait_out_the_old(&name, SOON, Arc::new(|_| {})).unwrap(), Old::Gone);
}

#[test]
fn a_name_that_cannot_be_checked_is_not_free_even_when_waiting() {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows::{Win32::System::Threading::CreateEventW, core::HSTRING};

    let name = name("occupied");
    let other = HSTRING::from(format!("{name}-sim"));
    let handle = unsafe { CreateEventW(None, false, false, &other) }.unwrap();
    let _held = unsafe { OwnedHandle::from_raw_handle(handle.0) };
    assert!(is_free(&name).is_err());
    assert!(wait_out_the_old(&name, Duration::ZERO, Arc::new(|_| {})).is_err());
}

#[test]
fn a_window_class_too_long_to_register_leaves_the_mutex_free() {
    let name = format!("{:x<254}", name("long"));
    assert!(is_free(&name).unwrap());
    assert!(wait_out_the_old(&name, Duration::ZERO, Arc::new(|_| {})).is_err());
    assert!(is_free(&name).unwrap());
}
