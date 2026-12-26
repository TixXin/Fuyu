use std::sync::mpsc;
use std::time::Duration;

use windows::Win32::{
    Foundation::{LPARAM, LRESULT, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::WindowsAndMessaging::{IsWindow, IsWindowVisible, SendMessageW, WM_APP, WM_CLOSE},
};

use super::*;
use crate::Code;

const PING: u32 = WM_APP + 1;

#[test]
fn a_timed_out_registration_cannot_keep_a_shortcut() {
    use std::sync::{Arc, atomic::{AtomicBool, Ordering}};

    let window = Messages::default().open().unwrap();
    let held = Arc::new(AtomicBool::new(false));
    let key = held.clone();
    let (resume, paused) = mpsc::channel();
    let late = window.register_for(
        Duration::from_millis(100),
        move |_| {
            paused.recv().unwrap();
            key.store(true, Ordering::SeqCst);
            Ok(key)
        },
        |_, key| key.store(false, Ordering::SeqCst),
    );
    assert_eq!(late.err().unwrap().code, Code::Timeout);
    let _ = resume.send(());
    window.run(|_| ()).unwrap();
    assert!(!held.load(Ordering::SeqCst));
}

#[test]
fn work_runs_on_the_window_thread_and_messages_reach_listeners() {
    let messages = Messages::default();
    assert!(!messages.is_running());
    let window = messages.open().unwrap();
    let handle = window.handle();
    assert!(!unsafe { IsWindowVisible(handle) }.as_bool());
    let there = window.run(|_| unsafe { GetCurrentThreadId() }).unwrap();
    assert_ne!(there, unsafe { GetCurrentThreadId() });
    let nested = {
        let inner = window.clone();
        window.run(move |_| inner.run(|_| 5).unwrap()).unwrap()
    };
    assert_eq!(nested, 5);

    let (give, take) = mpsc::channel();
    let heard = window.listen(PING, move |message| {
        give.send(message.wparam.0).unwrap();
        Some(LRESULT(9))
    });
    let answer = unsafe { SendMessageW(handle, PING, Some(WPARAM(4)), Some(LPARAM(0))) };
    assert_eq!(answer.0, 9);
    assert_eq!(take.recv_timeout(Duration::from_secs(5)).unwrap(), 4);
    drop(heard);
    let answer = unsafe { SendMessageW(handle, PING, Some(WPARAM(4)), Some(LPARAM(0))) };
    assert_eq!(answer.0, 0);

    unsafe { SendMessageW(handle, WM_CLOSE, None, None) };
    assert!(unsafe { IsWindow(Some(handle)) }.as_bool());
    drop(window);
    assert!(!messages.is_running());
    assert!(!unsafe { IsWindow(Some(handle)) }.as_bool());
}

#[test]
fn panics_stay_inside_and_the_last_listener_keeps_the_thread_alive() {
    let messages = Messages::default();
    let window = messages.open().unwrap();
    let error = window.run(|_| -> u8 { panic!("broken work") }).unwrap_err();
    assert_eq!(error.code, Code::Failed);
    let broken = window.listen(PING, |_| panic!("broken listener"));
    unsafe { SendMessageW(window.handle(), PING, None, None) };
    assert_eq!(window.run(|_| 1).unwrap(), 1);
    drop(window);
    assert!(messages.is_running());
    drop(broken);
    assert!(!messages.is_running());
    assert_eq!(messages.open().unwrap().run(|_| 2).unwrap(), 2);
}
