use std::{
    ffi::c_void,
    sync::mpsc,
    time::{Duration, Instant},
};

use objc2::{msg_send, runtime::AnyObject, sel};
use tauri::{AppHandle, Manager, Runtime};

use super::apps;

const WAIT: Duration = Duration::from_millis(500);

fn launched_by_another_app() -> bool {
    i32::try_from(std::process::id()).is_ok_and(|pid| apps::responsible_pid(pid) != pid)
}

fn of_view(view: *mut c_void) -> Vec<u32> {
    let Some(view) = (unsafe { view.cast::<AnyObject>().as_ref() }) else {
        return Vec::new();
    };
    let mut pids = Vec::new();
    if unsafe { msg_send![view, respondsToSelector: sel!(_webProcessIdentifier)] } {
        pids.push(unsafe { msg_send![view, _webProcessIdentifier] });
    }
    if unsafe { msg_send![view, respondsToSelector: sel!(_gpuProcessIdentifier)] } {
        pids.push(unsafe { msg_send![view, _gpuProcessIdentifier] });
    }
    if unsafe { msg_send![view, respondsToSelector: sel!(_networkProcessIdentifier)] } {
        pids.push(unsafe { msg_send![view, _networkProcessIdentifier] });
    }
    pids.into_iter().filter_map(|pid: i32| u32::try_from(pid).ok().filter(|pid| *pid > 0)).collect()
}

pub(crate) fn process_ids<R: Runtime>(app: &AppHandle<R>) -> Vec<u32> {
    if !launched_by_another_app() {
        return Vec::new();
    }
    let (sender, receiver) = mpsc::channel();
    let asked = app
        .webview_windows()
        .into_values()
        .filter(|window| {
            let sender = sender.clone();
            window.with_webview(move |platform| {
                let _ = sender.send(of_view(platform.inner()));
            }).is_ok()
        })
        .count();
    let deadline = Instant::now() + WAIT;
    let mut pids: Vec<u32> = (0..asked)
        .map_while(|_| receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())).ok())
        .flatten()
        .collect();
    pids.sort_unstable();
    pids.dedup();
    pids
}
