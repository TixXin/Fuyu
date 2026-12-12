use serde::Serialize;
use std::collections::{HashMap, HashSet, VecDeque};
use tauri::AppHandle;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ProcessKind {
    Main,
    Webview,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessUsage {
    pid: u32,
    kind: ProcessKind,
    cpu_ms: Option<u64>,
    memory_bytes: Option<u64>,
}

const WEBVIEW_PROCESSES: [&str; 1] = ["msedgewebview2.exe"];
const WEBKIT_PREFIX: &str = "com.apple.webkit.";

pub(crate) fn descendants(root: u32, parents: &HashMap<u32, u32>) -> Vec<u32> {
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for (&child, &parent) in parents {
        if child != parent {
            children.entry(parent).or_default().push(child);
        }
    }
    let mut seen = HashSet::from([root]);
    let mut found = vec![root];
    let mut queue = VecDeque::from([root]);
    while let Some(pid) = queue.pop_front() {
        for &child in children.get(&pid).map(Vec::as_slice).unwrap_or_default() {
            if seen.insert(child) {
                found.push(child);
                queue.push_back(child);
            }
        }
    }
    found
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

pub(crate) fn kind_of(pid: u32, root: u32, image: Option<&str>) -> ProcessKind {
    if pid == root {
        return ProcessKind::Main;
    }
    let name = image.map(file_name).unwrap_or_default().to_ascii_lowercase();
    if WEBVIEW_PROCESSES.contains(&name.as_str()) || name.starts_with(WEBKIT_PREFIX) {
        ProcessKind::Webview
    } else {
        ProcessKind::Other
    }
}

fn adopt(parents: &mut HashMap<u32, u32>, root: u32, webviews: &[u32]) {
    for &pid in webviews {
        if pid != root {
            parents.insert(pid, root);
        }
    }
}

fn read(webviews: &[u32]) -> Vec<ProcessUsage> {
    let root = std::process::id();
    let mut parents = crate::platform::process_tree::parent_process_ids();
    adopt(&mut parents, root, webviews);
    descendants(root, &parents)
        .into_iter()
        .map(|pid| ProcessUsage {
            pid,
            kind: kind_of(pid, root, crate::platform::process::image_path(pid).as_deref()),
            cpu_ms: crate::platform::process_times::cpu_time_ms(pid),
            memory_bytes: crate::platform::private_memory::private_bytes(pid),
        })
        .collect()
}

#[tauri::command]
pub async fn get_app_usage(app: AppHandle) -> Vec<ProcessUsage> {
    tauri::async_runtime::spawn_blocking(move || read(&webview_processes(&app))).await.unwrap_or_default()
}

#[cfg(target_os = "macos")]
fn webview_processes(app: &AppHandle) -> Vec<u32> {
    crate::macos::webview_processes::process_ids(app)
}

#[cfg(not(target_os = "macos"))]
fn webview_processes(_app: &AppHandle) -> Vec<u32> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descendants_follow_the_whole_tree_once_and_skip_strangers() {
        let parents = HashMap::from([(10, 1), (20, 10), (21, 10), (30, 20), (60, 30), (40, 2), (50, 50), (80, 81), (81, 80)]);
        let mut found = descendants(10, &parents);
        found.sort_unstable();
        assert_eq!(found, [10, 20, 21, 30, 60]);
        assert_eq!(descendants(99, &parents), [99]);
    }

    #[test]
    fn webview_processes_outside_the_tree_are_adopted_by_the_main_process() {
        let mut parents = HashMap::from([(10, 1), (20, 10), (70, 1), (71, 1), (72, 1)]);
        adopt(&mut parents, 10, &[10, 70, 71]);
        let mut found = descendants(10, &parents);
        found.sort_unstable();
        assert_eq!(found, [10, 20, 70, 71]);
        assert_eq!(parents[&10], 1);
    }

    #[test]
    fn webviews_are_told_apart_by_their_program() {
        assert_eq!(kind_of(7, 7, Some("C:\\Program Files\\Fuyu\\fuyu.exe")), ProcessKind::Main);
        assert_eq!(kind_of(8, 7, Some("C:\\Program Files (x86)\\Microsoft\\EdgeWebView\\Application\\131.0\\msedgewebview2.exe")), ProcessKind::Webview);
        assert_eq!(kind_of(9, 7, Some("/System/Library/Frameworks/WebKit.framework/Versions/A/XPCServices/com.apple.WebKit.WebContent.xpc/Contents/MacOS/com.apple.WebKit.WebContent")), ProcessKind::Webview);
        assert_eq!(kind_of(10, 7, Some("C:\\Program Files\\nodejs\\node.exe")), ProcessKind::Other);
        assert_eq!(kind_of(11, 7, None), ProcessKind::Other);
    }

    #[test]
    fn the_running_test_reads_its_own_usage() {
        let usage = read(&[]);
        let own = usage.iter().find(|process| process.kind == ProcessKind::Main);
        assert!(own.is_some_and(|process| process.pid == std::process::id() && process.memory_bytes.is_some_and(|bytes| bytes > 0)));
    }
}
