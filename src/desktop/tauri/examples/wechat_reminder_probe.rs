#[cfg(windows)]
#[path = "../src/wechat_reminders/source.rs"]
mod wechat_reminder_source;

#[cfg(windows)]
mod win32 {
    #[allow(unused_imports)]
    pub(crate) use fuyu_platform::win32::{message_window, process, registry, shell_hook, window};
}

#[cfg(windows)]
#[path = "probes/wechat_reminder.rs"]
mod probe;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    probe::main()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("This probe only runs on Windows.");
}
