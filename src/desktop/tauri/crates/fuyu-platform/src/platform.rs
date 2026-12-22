#[cfg(target_os = "macos")]
pub use crate::macos::{
    clocks, icon, job, keep_awake, memory_processes, network_status, power, power_actions, private_memory, process, process_env,
    process_times, process_tree, radios, session, sound, system_stats, tree_watch,
};
#[cfg(windows)]
pub use crate::win32::{
    clocks, icon, job, keep_awake, memory_trim as memory_processes, network_status, power, power_actions, private_memory, process,
    process_env, process_times, process_tree, radios, session, sound, system_stats, tree_watch,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeepAwakeLevel {
    Off,
    System,
    Display,
}
