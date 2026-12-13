use tauri::{Runtime, Webview};

pub(crate) const FILE_NAME: &str = fuyu_kernel::home_dir::WEBVIEW_CRASH_LOG;

pub(crate) fn attach<R: Runtime>(_webview: &Webview<R>) {
    crate::home_dir::panic_log::install();
}

pub(crate) fn gpu_unstable() -> bool {
    false
}
