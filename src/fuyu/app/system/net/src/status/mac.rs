use std::{
    ffi::{c_char, c_void},
    sync::Arc,
};

use app_system_base::{Error, Result, flow::Latest, subscription::Subscription};
use block2::{DynBlock, RcBlock};
use fuyu_system_net::net::Status;

type Handle = *mut c_void;

unsafe extern "C" {
    fn dispatch_queue_create(label: *const c_char, attributes: Handle) -> Handle;
    fn dispatch_release(queue: Handle);
}

#[link(name = "Network", kind = "framework")]
unsafe extern "C" {
    fn nw_path_monitor_create() -> Handle;
    fn nw_path_monitor_set_queue(monitor: Handle, queue: Handle);
    fn nw_path_monitor_set_update_handler(monitor: Handle, handler: &DynBlock<dyn Fn(Handle)>);
    fn nw_path_monitor_start(monitor: Handle);
    fn nw_path_monitor_cancel(monitor: Handle);
    fn nw_path_get_status(path: Handle) -> i32;
    fn nw_path_is_expensive(path: Handle) -> bool;
    fn nw_path_is_constrained(path: Handle) -> bool;
    fn nw_release(object: Handle);
}

pub(super) fn watch(latest: Arc<Latest<Status>>) -> Result<Subscription> {
    let handler = RcBlock::new(move |path: Handle| {
        if path.is_null() {
            return;
        }
        let online = unsafe { nw_path_get_status(path) } == 1;
        let metered =
            online.then(|| unsafe { nw_path_is_expensive(path) || nw_path_is_constrained(path) });
        latest.publish(Status { online, metered });
    });
    let monitor = unsafe { nw_path_monitor_create() };
    if monitor.is_null() {
        return Err(Error::failed("cannot create a network monitor"));
    }
    let queue =
        unsafe { dispatch_queue_create(c"com.tixxin.fuyu.net".as_ptr(), std::ptr::null_mut()) };
    if queue.is_null() {
        unsafe { nw_release(monitor) };
        return Err(Error::failed("cannot create a network queue"));
    }
    unsafe {
        nw_path_monitor_set_queue(monitor, queue);
        nw_path_monitor_set_update_handler(monitor, &handler);
        nw_path_monitor_start(monitor);
        dispatch_release(queue);
    }
    let monitor = monitor as usize;
    Ok(Subscription::new(move || unsafe {
        nw_path_monitor_cancel(monitor as Handle);
        nw_release(monitor as Handle);
    }))
}
