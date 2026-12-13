use fuyu_platform::platform::memory_processes;
use serde_json::Value;

use crate::commands::CommandTable;

use super::{
    memory_apps::{build_snapshot, TopMemoryAppsSnapshot, DEFAULT_TOP_LIMIT},
    read_stats,
};

pub fn empty_top_memory_apps() -> TopMemoryAppsSnapshot {
    TopMemoryAppsSnapshot { apps: Vec::new(), trim_supported: memory_processes::trim_supported(), reclaimable_count: 0 }
}

pub fn register(table: &mut CommandTable) -> Result<(), String> {
    table.register_typed("get_system_stats", |_: Value, _| Ok(read_stats()))?;
    table.register_typed("get_top_memory_apps", |_: Value, _| {
        let self_pid = std::process::id();
        let processes = memory_processes::list_processes();
        let protection = memory_processes::window_protection(self_pid);
        Ok(build_snapshot(&processes, self_pid, &protection, DEFAULT_TOP_LIMIT, memory_processes::trim_supported()))
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stats_commands_are_registered_once() {
        let mut table = CommandTable::new();
        register(&mut table).unwrap();
        assert!(table.has("get_system_stats") && table.has("get_top_memory_apps"));
        assert!(register(&mut table).is_err());
        assert!(table.call("get_system_stats", Value::Null).unwrap().get("cpu").is_some());
    }
}
