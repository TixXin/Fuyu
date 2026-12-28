pub mod commands;
pub mod crash_notice;
pub mod credits_log;
pub mod data_home;
pub mod diagnostics;
pub mod frontend_log;
pub mod migration;
pub mod panic_log;
pub mod privacy;
pub mod visibility_log;
pub mod zorder_log;

pub const WEBVIEW_CRASH_LOG: &str = "webview-crashes.log";
pub const PLUGIN_HOST_LOG: &str = "plugin-host-errors.log";
pub const WEBVIEW_GPU_FILE: &str = "webview-gpu.json";
pub const CREDITS_FILE: &str = "workbuddy-credits.json";
