#[cfg(target_os = "macos")]
pub(crate) use crate::macos::{desktop_ax, icon, input, job, keep_awake, memory_processes, network_status, ocr, private_memory, process, process_env, process_times, power, process_tree, session, system_stats, tree_watch, window_frame};
#[cfg(windows)]
pub(crate) use crate::win32::{desktop_ax, icon, input, job, keep_awake, memory_trim as memory_processes, network_status, ocr, private_memory, process, process_env, process_times, power, process_tree, session, system_stats, tree_watch, window_frame};
