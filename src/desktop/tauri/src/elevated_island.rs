use std::{
    thread,
    time::{Duration, Instant},
};

use fuyu_kernel::system::startup_command::launched_at_startup;

use crate::win32::{message_box, named_mutex};

const QUIT_WAIT: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_millis(100);

const MESSAGE: &str = "浮屿已经以管理员身份在运行，这次不再打开第二个，免得两个浮屿同时改同一份数据。\n想用普通身份打开，请先从托盘图标退出它。\n\nFuyu is already running as administrator, so a second one will not open: two at once would overwrite each other's data. To run it normally, quit it from its tray icon first.";

pub(crate) fn stop_if_running(identifier: &str) {
    let mutex = format!("{identifier}-sim");
    let until = Instant::now() + QUIT_WAIT;
    while named_mutex::out_of_reach(&mutex) {
        if Instant::now() >= until {
            if !launched_at_startup() {
                message_box::show_warning("浮屿 Fuyu", MESSAGE);
            }
            std::process::exit(0);
        }
        thread::sleep(POLL);
    }
}
