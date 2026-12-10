use std::{ffi::c_void, sync::mpsc, time::Duration};

use block2::{DynBlock, RcBlock};
use dispatch2::DispatchQueue;

const WAIT: Duration = Duration::from_secs(1);
const SATISFIED: i32 = 1;
const INTERFACES: [(i32, &str); 3] = [(1, "wifi"), (2, "cellular"), (3, "ethernet")];

#[link(name = "Network", kind = "framework")]
extern "C" {
    fn nw_path_monitor_create() -> *mut c_void;
    fn nw_path_monitor_set_queue(monitor: *mut c_void, queue: &DispatchQueue);
    fn nw_path_monitor_set_update_handler(monitor: *mut c_void, handler: &DynBlock<dyn Fn(*mut c_void)>);
    fn nw_path_monitor_start(monitor: *mut c_void);
    fn nw_path_monitor_cancel(monitor: *mut c_void);
    fn nw_path_get_status(path: *mut c_void) -> i32;
    fn nw_path_uses_interface_type(path: *mut c_void, interface_type: i32) -> bool;
    fn nw_path_is_expensive(path: *mut c_void) -> bool;
    fn nw_path_is_constrained(path: *mut c_void) -> bool;
    fn nw_release(object: *mut c_void);
}

pub(crate) fn status() -> Option<(bool, Option<String>, Option<bool>)> {
    let monitor = unsafe { nw_path_monitor_create() };
    if monitor.is_null() {
        return None;
    }
    let queue = DispatchQueue::new("com.tixxin.fuyu.network-status", None);
    let (sender, receiver) = mpsc::channel();
    let handler = RcBlock::new(move |path: *mut c_void| {
        if path.is_null() {
            return;
        }
        let online = unsafe { nw_path_get_status(path) } == SATISFIED;
        let kind = INTERFACES.iter().find(|(code, _)| unsafe { nw_path_uses_interface_type(path, *code) }).map_or("other", |(_, name)| name);
        let metered = unsafe { nw_path_is_expensive(path) || nw_path_is_constrained(path) };
        let _ = sender.send((online, online.then(|| kind.to_owned()), Some(metered)));
    });
    unsafe {
        nw_path_monitor_set_queue(monitor, &queue);
        nw_path_monitor_set_update_handler(monitor, &handler);
        nw_path_monitor_start(monitor);
    }
    let status = receiver.recv_timeout(WAIT).ok();
    unsafe {
        nw_path_monitor_cancel(monitor);
        nw_release(monitor);
    }
    status
}
