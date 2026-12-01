use std::path::Path;

use serde::Serialize;

use crate::rename_migration::NEW_IDENTIFIER;

const LANE_INFIX: &str = ".lane-";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum OtherFuyu {
    Release,
    Development,
}

fn lane_of(name: &str) -> Option<u32> {
    name.strip_prefix(NEW_IDENTIFIER)?.strip_prefix(LANE_INFIX)?.parse().ok().filter(|lane| (1..=999).contains(lane))
}

fn candidates(own: Option<u32>, lanes: impl IntoIterator<Item = u32>) -> Vec<(String, OtherFuyu)> {
    let mut lanes: Vec<u32> = lanes.into_iter().filter(|lane| Some(*lane) != own).collect();
    lanes.sort_unstable();
    lanes.dedup();
    own.map(|_| (NEW_IDENTIFIER.to_string(), OtherFuyu::Release))
        .into_iter()
        .chain(lanes.into_iter().map(|lane| (crate::dev_lane::identifier(lane), OtherFuyu::Development)))
        .collect()
}

fn lanes_on_disk() -> Vec<u32> {
    crate::home_dir::app_data_dir(NEW_IDENTIFIER)
        .and_then(|dir| dir.parent().map(Path::to_path_buf))
        .and_then(|parent| std::fs::read_dir(parent).ok())
        .map(|entries| entries.flatten().filter_map(|entry| lane_of(&entry.file_name().to_string_lossy())).collect())
        .unwrap_or_default()
}

#[cfg(any(target_os = "macos", test))]
fn socket_of(identifier: &str) -> String {
    format!("/tmp/{}_si.sock", identifier.replace(['.', '-'], "_"))
}

#[cfg(windows)]
fn running(identifier: &str) -> bool {
    crate::win32::named_mutex::exists(&format!("{identifier}-sim"))
}

#[cfg(target_os = "macos")]
fn running(identifier: &str) -> bool {
    Path::new(&socket_of(identifier)).exists() && another_fuyu_process()
}

#[cfg(target_os = "macos")]
fn another_fuyu_process() -> bool {
    let own = std::process::id();
    let own_exe = std::env::current_exe().ok();
    crate::platform::process::pids_matching_name("fuyu")
        .into_iter()
        .filter(|pid| *pid != own)
        .filter_map(crate::platform::process::image_path)
        .any(|path| own_exe.as_deref() != Some(Path::new(&path)))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn running(_identifier: &str) -> bool {
    false
}

#[tauri::command]
pub fn get_other_fuyu() -> Option<OtherFuyu> {
    candidates(crate::dev_lane::lane(), lanes_on_disk())
        .into_iter()
        .find(|(identifier, _)| running(identifier))
        .map(|(_, other)| other)
}

#[cfg(test)]
mod tests {
    use super::{candidates, lane_of, socket_of, OtherFuyu};

    #[test]
    fn only_numbered_lane_folders_count_as_development_builds() {
        assert_eq!(lane_of("com.tixxin.fuyu.lane-1"), Some(1));
        assert_eq!(lane_of("com.tixxin.fuyu.lane-42"), Some(42));
        for other in ["com.tixxin.fuyu", "com.tixxin.fuyu.lane-", "com.tixxin.fuyu.lane-0", "com.tixxin.fuyu.lane-1000", "com.tixxin.fuyu.lane-x", "com.tixxin.focusd.lane-1"] {
            assert_eq!(lane_of(other), None, "{other}");
        }
    }

    #[test]
    fn the_release_looks_for_every_lane_and_a_lane_looks_for_the_release_and_the_other_lanes() {
        assert_eq!(
            candidates(None, [3, 1, 3]),
            vec![("com.tixxin.fuyu.lane-1".to_string(), OtherFuyu::Development), ("com.tixxin.fuyu.lane-3".to_string(), OtherFuyu::Development)]
        );
        assert_eq!(
            candidates(Some(1), [1, 2]),
            vec![("com.tixxin.fuyu".to_string(), OtherFuyu::Release), ("com.tixxin.fuyu.lane-2".to_string(), OtherFuyu::Development)]
        );
        assert_eq!(candidates(None, []), Vec::new());
    }

    #[test]
    fn the_mac_socket_follows_the_single_instance_plugin() {
        assert_eq!(socket_of("com.tixxin.fuyu"), "/tmp/com_tixxin_fuyu_si.sock");
        assert_eq!(socket_of("com.tixxin.fuyu.lane-1"), "/tmp/com_tixxin_fuyu_lane_1_si.sock");
    }

    #[test]
    fn the_answer_reaches_the_window_in_camel_case() {
        assert_eq!(serde_json::to_string(&OtherFuyu::Release).ok().as_deref(), Some("\"release\""));
        assert_eq!(serde_json::to_string(&OtherFuyu::Development).ok().as_deref(), Some("\"development\""));
    }
}
