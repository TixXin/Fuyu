pub(crate) use fuyu_platform::platform::{
    icon, job, memory_processes, network_status, power, power_actions, private_memory, process, process_env,
    process_times, process_tree, radios, session, sound, system_stats, tree_watch,
};

#[cfg(target_os = "macos")]
pub(crate) use crate::macos::{desktop_ax, input, keep_awake, ocr, window_frame};
#[cfg(windows)]
pub(crate) use crate::win32::{desktop_ax, input, keep_awake, ocr, window_frame};
