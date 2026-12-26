use std::{collections::HashMap, time::Duration};

use fuyu_system_machine::sysinfo::ProgramUse;

const TICKS_PER_SEC: f64 = 10_000_000.0;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Task {
    pub pid: u32,
    pub name: String,
    pub started: u64,
    pub spent: u64,
    pub memory: u64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Merged {
    pub(super) program: ProgramUse,
    pub(super) pid: u32,
    largest: u64,
}

pub(super) struct Own {
    pid: u32,
    path: Option<String>,
}

impl Own {
    pub(super) fn of(path: Option<String>) -> Self {
        Self {
            pid: std::process::id(),
            path,
        }
    }

    pub(super) fn is(&self, task: &Task, path_of: impl Fn(u32) -> Option<String>) -> bool {
        if task.pid == self.pid {
            return true;
        }
        let Some(path) = &self.path else { return false };
        path.ends_with(&format!("/{}", task.name)) && path_of(task.pid).as_ref() == Some(path)
    }
}

pub(super) fn merge(
    old: &[Task],
    new: &[Task],
    processor_time: Duration,
    is_own: impl Fn(&Task) -> bool,
) -> Vec<Merged> {
    let before: HashMap<(u32, u64), u64> = old
        .iter()
        .map(|task| ((task.pid, task.started), task.spent))
        .collect();
    let ticks = (processor_time.as_secs_f64() * TICKS_PER_SEC).max(1.0);
    let mut all: HashMap<(String, bool), Merged> = HashMap::new();
    for task in new {
        let earlier = before.get(&(task.pid, task.started)).copied();
        let spent = earlier.map_or(0, |earlier| task.spent.saturating_sub(earlier));
        let is_self = is_own(task);
        let merged = all.entry((task.name.to_lowercase(), is_self)).or_default();
        if merged.program.count == 0 || task.memory > merged.largest {
            merged.pid = task.pid;
            merged.largest = task.memory;
        }
        let program = &mut merged.program;
        if program.count == 0 {
            program.name.clone_from(&task.name);
            program.is_self = is_self;
        }
        program.count += 1;
        program.memory_bytes += task.memory;
        program.cpu_percent = (program.cpu_percent + spent as f64 * 100.0 / ticks).min(100.0);
    }
    all.into_values().collect()
}

pub(super) fn top(mut all: Vec<Merged>, limit: usize) -> Vec<Merged> {
    if all.len() <= limit {
        return all;
    }
    all.sort_by(|a, b| {
        let cpu = b.program.cpu_percent.total_cmp(&a.program.cpu_percent);
        cpu.then_with(|| b.program.memory_bytes.cmp(&a.program.memory_bytes))
    });
    let mut rest = all.split_off(limit);
    let mut by_memory: Vec<u64> = all
        .iter()
        .chain(&rest)
        .map(|merged| merged.program.memory_bytes)
        .collect();
    by_memory.sort_unstable_by(|a, b| b.cmp(a));
    let least = limit
        .checked_sub(1)
        .and_then(|at| by_memory.get(at))
        .copied();
    let Some(least) = least else { return all };
    let missing = by_memory.iter().take(limit).count()
        - all
            .iter()
            .filter(|merged| merged.program.memory_bytes >= least)
            .count()
            .min(limit);
    rest.sort_by_key(|merged| std::cmp::Reverse(merged.program.memory_bytes));
    rest.truncate(missing);
    all.append(&mut rest);
    all
}
