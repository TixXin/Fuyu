use std::collections::{HashMap, HashSet};

use serde::Serialize;
use fuyu_base::user_error::UserError;
use fuyu_platform::platform::{
    memory_processes::{self, RawProcess, WindowProtection},
    process_times, process_tree,
};

pub const DEFAULT_TOP_LIMIT: usize = 5;
const MIN_BULK_TRIM_BYTES: u64 = 20 * 1024 * 1024;

const PLUGIN_ENGINE: &str = "node";
const OWN_HELPERS: &[&str] = &["conhost", "powershell", "nvidia-smi", "cc-connect"];
const SHARED_HOSTS: &[&str] = &["svchost", "dllhost", "services", "launchd"];

const SYSTEM_PROCESS_NAMES: &[&str] = &[
    "system",
    "idle",
    "system idle process",
    "registry",
    "memory compression",
    "smss",
    "csrss",
    "wininit",
    "services",
    "lsass",
    "lsaiso",
    "svchost",
    "winlogon",
    "fontdrvhost",
    "dwm",
    "sihost",
    "taskhostw",
    "ctfmon",
    "explorer",
    "runtimebroker",
    "shellexperiencehost",
    "startmenuexperiencehost",
    "searchhost",
    "searchindexer",
    "textinputhost",
    "conhost",
    "audiodg",
    "spoolsv",
    "msmpeng",
    "nissrv",
    "securityhealthservice",
    "smartscreen",
    "wudfhost",
    "dashost",
    "dllhost",
    "msiexec",
    "trustedinstaller",
    "tiworker",
    "wuauclt",
    "usocoreworker",
    "nvcontainer",
    "nvdisplay.container",
    "igfxem",
    "amdrsserv",
    "vmmem",
    "vmmemwsl",
    "kernel_task",
    "launchd",
    "windowserver",
    "loginwindow",
    "finder",
    "dock",
    "systemuiserver",
    "controlcenter",
    "coreaudiod",
    "mds",
    "mds_stores",
    "cfprefsd",
    "distnoted",
    "usernoted",
    "securityd",
    "trustd",
    "tccd",
    "bluetoothd",
    "airportd",
    "configd",
    "fseventsd",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum ProtectionReason {
    SelfApp,
    System,
    Fullscreen,
    Foreground,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TopMemoryApp {
    pub key: String,
    pub name: String,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub memory_bytes: u64,
    pub process_count: usize,
    pub protected: Option<ProtectionReason>,
    pub can_trim: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TopMemoryAppsSnapshot {
    pub apps: Vec<TopMemoryApp>,
    pub trim_supported: bool,
    pub reclaimable_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MemoryTrimResult {
    pub trimmed_apps: usize,
    pub trimmed_processes: usize,
    pub skipped_protected: usize,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub freed_bytes: u64,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub before_bytes: u64,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub after_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct GroupedApp {
    pub key: String,
    pub name: String,
    pub memory_bytes: u64,
    pub pids: Vec<u32>,
    pub protected: Option<ProtectionReason>,
}

pub fn display_name(raw: &str) -> String {
    let trimmed = raw.trim();
    let base = trimmed
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(trimmed);
    let stripped = base
        .strip_suffix(".exe")
        .or_else(|| base.strip_suffix(".EXE"))
        .unwrap_or(base);
    stripped.trim().to_owned()
}

pub fn app_key(raw: &str) -> String {
    display_name(raw).to_ascii_lowercase()
}

fn is_system_process_name(key: &str) -> bool {
    SYSTEM_PROCESS_NAMES.contains(&key)
}

fn adopt_parents(processes: &mut [RawProcess], parents: &HashMap<u32, u32>) {
    for proc in processes {
        if let Some(&parent) = parents.get(&proc.pid) {
            proc.parent_pid = parent;
        }
    }
}

fn forget_reused_parents(processes: &mut [RawProcess], self_pid: u32, started: impl Fn(u32) -> Option<u64>) {
    let listed: HashSet<u32> = processes.iter().map(|proc| proc.pid).collect();
    let self_key = processes.iter().find(|proc| proc.pid == self_pid).map(|proc| app_key(&proc.name));
    for proc in processes {
        let key = app_key(&proc.name);
        let follows_parent = key == PLUGIN_ENGINE
            || web_runtime(&key).is_some()
            || OWN_HELPERS.contains(&key.as_str())
            || self_key.as_ref() == Some(&key);
        if !follows_parent || !listed.contains(&proc.parent_pid) {
            continue;
        }
        if let (Some(parent), Some(child)) = (started(proc.parent_pid), started(proc.pid)) {
            if parent > child {
                proc.parent_pid = 0;
            }
        }
    }
}

fn web_runtime(key: &str) -> Option<&'static str> {
    if key == "msedgewebview2" {
        Some("WebView2")
    } else if key.starts_with("com.apple.webkit.") {
        Some("WebKit")
    } else {
        None
    }
}

fn children_of(processes: &[RawProcess]) -> HashMap<u32, Vec<&RawProcess>> {
    let mut children: HashMap<u32, Vec<&RawProcess>> = HashMap::new();
    for proc in processes {
        if proc.parent_pid > 0 && proc.parent_pid != proc.pid {
            children.entry(proc.parent_pid).or_default().push(proc);
        }
    }
    children
}

fn own_processes(self_pid: u32, processes: &[RawProcess]) -> HashSet<u32> {
    let children = children_of(processes);
    let self_key = processes.iter().find(|proc| proc.pid == self_pid).map(|proc| app_key(&proc.name));
    let mut own = HashSet::from([self_pid]);
    let mut stack = vec![self_pid];
    while let Some(pid) = stack.pop() {
        for proc in children.get(&pid).map(Vec::as_slice).unwrap_or_default() {
            let key = app_key(&proc.name);
            if key == PLUGIN_ENGINE || web_runtime(&key).is_some() || self_key.as_ref() == Some(&key) {
                if own.insert(proc.pid) {
                    stack.push(proc.pid);
                }
            } else if OWN_HELPERS.contains(&key.as_str()) {
                own.insert(proc.pid);
            }
        }
    }
    own
}

fn web_owner(proc: &RawProcess, by_pid: &HashMap<u32, &RawProcess>) -> Option<String> {
    let mut seen = HashSet::from([proc.pid]);
    let mut current = proc;
    while seen.insert(current.parent_pid) {
        current = by_pid.get(&current.parent_pid)?;
        let name = display_name(&current.name);
        let key = name.to_ascii_lowercase();
        if web_runtime(&key).is_none() {
            return (!name.is_empty() && !SHARED_HOSTS.contains(&key.as_str())).then_some(name);
        }
    }
    None
}

fn descendants_of(root_pid: u32, processes: &[RawProcess]) -> HashSet<u32> {
    let children = children_of(processes);
    let mut tree = HashSet::new();
    let mut stack = vec![root_pid];
    while let Some(pid) = stack.pop() {
        if tree.insert(pid) {
            if let Some(next) = children.get(&pid) {
                stack.extend(next.iter().map(|proc| proc.pid));
            }
        }
    }
    tree
}

fn merge_protection(current: Option<ProtectionReason>, incoming: Option<ProtectionReason>) -> Option<ProtectionReason> {
    match (current, incoming) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

pub fn group_processes(
    processes: &[RawProcess],
    self_pid: u32,
    protection: &WindowProtection,
) -> Vec<GroupedApp> {
    let by_pid: HashMap<u32, &RawProcess> = processes.iter().map(|proc| (proc.pid, proc)).collect();
    let own = own_processes(self_pid, processes);
    let own_name = by_pid.get(&self_pid).map(|proc| display_name(&proc.name)).filter(|name| !name.is_empty()).unwrap_or_else(|| "fuyu".into());
    let own_key = own_name.to_ascii_lowercase();
    let mut fullscreen_tree = HashSet::new();
    for &pid in &protection.fullscreen_pids {
        fullscreen_tree.extend(descendants_of(pid, processes));
    }
    let foreground_tree = protection
        .foreground_pid
        .map(|pid| descendants_of(pid, processes))
        .unwrap_or_default();

    let mut groups: HashMap<String, GroupedApp> = HashMap::new();
    for proc in processes {
        let name = display_name(&proc.name);
        if name.is_empty() || proc.memory_bytes == 0 {
            continue;
        }
        let process_key = name.to_ascii_lowercase();
        let is_own = own.contains(&proc.pid);
        let web = web_runtime(&process_key).and_then(|runtime| Some((runtime, web_owner(proc, &by_pid)?)));
        let system_owner = web.as_ref().is_some_and(|(_, owner)| is_system_process_name(&owner.to_ascii_lowercase()));
        let (key, name) = if is_own {
            (own_key.clone(), own_name.clone())
        } else if let Some((runtime, owner)) = web {
            (format!("{owner}:{runtime}").to_ascii_lowercase(), format!("{owner} ({runtime})"))
        } else if process_key == own_key {
            (format!("{process_key}:other"), name)
        } else {
            (process_key.clone(), name)
        };
        let reason = if is_own {
            Some(ProtectionReason::SelfApp)
        } else if !proc.own_user || system_owner || is_system_process_name(&process_key) {
            Some(ProtectionReason::System)
        } else if fullscreen_tree.contains(&proc.pid) {
            Some(ProtectionReason::Fullscreen)
        } else if foreground_tree.contains(&proc.pid) {
            Some(ProtectionReason::Foreground)
        } else {
            None
        };
        let entry = groups.entry(key.clone()).or_insert_with(|| GroupedApp {
            key,
            name,
            memory_bytes: 0,
            pids: Vec::new(),
            protected: None,
        });
        entry.memory_bytes = entry.memory_bytes.saturating_add(proc.memory_bytes);
        entry.pids.push(proc.pid);
        entry.protected = merge_protection(entry.protected, reason);
    }

    let mut list: Vec<GroupedApp> = groups.into_values().collect();
    list.sort_by(|a, b| b.memory_bytes.cmp(&a.memory_bytes).then_with(|| a.key.cmp(&b.key)));
    list
}

pub fn build_snapshot(
    processes: &[RawProcess],
    self_pid: u32,
    protection: &WindowProtection,
    limit: usize,
    trim_supported: bool,
) -> TopMemoryAppsSnapshot {
    let grouped = group_processes(processes, self_pid, protection);
    let reclaimable_count = if trim_supported {
        grouped
            .iter()
            .filter(|app| app.protected.is_none() && app.memory_bytes >= MIN_BULK_TRIM_BYTES)
            .count()
    } else {
        0
    };
    let apps = grouped
        .into_iter()
        .take(limit)
        .map(|app| TopMemoryApp {
            key: app.key,
            name: app.name,
            memory_bytes: app.memory_bytes,
            process_count: app.pids.len(),
            can_trim: trim_supported && app.protected.is_none(),
            protected: app.protected,
        })
        .collect();
    TopMemoryAppsSnapshot {
        apps,
        trim_supported,
        reclaimable_count,
    }
}

pub fn execute_trim(
    processes: &[RawProcess],
    self_pid: u32,
    protection: &WindowProtection,
    target_key: Option<&str>,
    trim_supported: bool,
    mut trim_pid: impl FnMut(u32) -> Option<(u64, u64)>,
) -> Result<MemoryTrimResult, UserError> {
    if !trim_supported {
        return Err(UserError::new(
            "systemWidgets.trimUnsupported",
            "Memory trimming is only available on Windows.",
        ));
    }
    let grouped = group_processes(processes, self_pid, protection);
    let mut trimmed_apps = 0usize;
    let mut trimmed_processes = 0usize;
    let mut skipped_protected = 0usize;
    let mut before_bytes = 0u64;
    let mut after_bytes = 0u64;

    if let Some(raw_key) = target_key {
        let wanted = app_key(raw_key);
        let Some(app) = grouped.iter().find(|item| item.key == wanted) else {
            return Ok(MemoryTrimResult {
                trimmed_apps: 0,
                trimmed_processes: 0,
                skipped_protected: 0,
                freed_bytes: 0,
                before_bytes: 0,
                after_bytes: 0,
            });
        };
        if app.protected.is_some() {
            return Err(UserError::new(
                "systemWidgets.trimProtected",
                "This app is protected and cannot be trimmed.",
            )
            .arg("name", app.name.clone()));
        }
        for &pid in &app.pids {
            if let Some((before, after)) = trim_pid(pid) {
                trimmed_processes += 1;
                before_bytes = before_bytes.saturating_add(before);
                after_bytes = after_bytes.saturating_add(after);
            }
        }
        if trimmed_processes > 0 {
            trimmed_apps = 1;
        }
    } else {
        for app in &grouped {
            if app.protected.is_some() {
                skipped_protected += 1;
                continue;
            }
            if app.memory_bytes < MIN_BULK_TRIM_BYTES {
                continue;
            }
            let mut count = 0usize;
            for &pid in &app.pids {
                if let Some((before, after)) = trim_pid(pid) {
                    count += 1;
                    trimmed_processes += 1;
                    before_bytes = before_bytes.saturating_add(before);
                    after_bytes = after_bytes.saturating_add(after);
                }
            }
            if count > 0 {
                trimmed_apps += 1;
            }
        }
    }

    Ok(MemoryTrimResult {
        trimmed_apps,
        trimmed_processes,
        skipped_protected,
        freed_bytes: before_bytes.saturating_sub(after_bytes),
        before_bytes,
        after_bytes,
    })
}

pub fn allowed_window_label(label: &str) -> bool {
    matches!(label, "main" | "desktop-widgets" | "settings" | "side-left" | "side-right")
}

pub fn list_processes() -> Vec<RawProcess> {
    let mut processes = memory_processes::list_processes();
    if cfg!(target_os = "macos") {
        adopt_parents(&mut processes, &process_tree::parent_process_ids());
    } else {
        forget_reused_parents(&mut processes, std::process::id(), process_times::start_time);
    }
    processes
}

pub fn snapshot_top_apps(limit: usize) -> TopMemoryAppsSnapshot {
    let self_pid = std::process::id();
    let clamped = limit.clamp(1, 20);
    let processes = list_processes();
    let protection = memory_processes::window_protection(self_pid);
    build_snapshot(&processes, self_pid, &protection, clamped, memory_processes::trim_supported())
}

pub fn trim_background_apps() -> Result<MemoryTrimResult, UserError> {
    let self_pid = std::process::id();
    let processes = list_processes();
    let protection = memory_processes::window_protection(self_pid);
    execute_trim(
        &processes,
        self_pid,
        &protection,
        None,
        memory_processes::trim_supported(),
        memory_processes::trim_process,
    )
}

#[cfg(test)]
#[path = "memory_apps_tests.rs"]
mod tests;
