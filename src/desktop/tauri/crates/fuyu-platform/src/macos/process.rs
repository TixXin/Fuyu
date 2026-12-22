use std::path::Path;

use super::{apps, proc_info};

pub fn user_id() -> u32 {
    unsafe { libc::geteuid() }
}

pub fn image_path(process_id: u32) -> Option<String> {
    proc_info::executable_path(process_id)
}

pub fn is_alive(process_id: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(process_id) else {
        return false;
    };
    if pid <= 0 {
        return false;
    }
    if let Some(info) = proc_info::bsd_info(process_id) {
        return info.pbi_status != libc::SZOMB;
    }
    unsafe { libc::kill(pid, 0) == 0 || *libc::__error() == libc::EPERM }
}

pub fn running_executable(file_names: &[&str]) -> Option<String> {
    proc_info::all_pids().into_iter().filter_map(proc_info::executable_path).find(|path| {
        Path::new(path).file_name().and_then(|name| name.to_str()).is_some_and(|name| file_names.iter().any(|wanted| wanted.eq_ignore_ascii_case(name)))
    })
}

pub fn pids_matching_name(needle: &str) -> Vec<u32> {
    let needle = needle.to_ascii_lowercase();
    proc_info::all_pids()
        .into_iter()
        .filter(|&pid| {
            proc_info::executable_path(pid)
                .and_then(|path| Path::new(&path).file_name()?.to_str().map(|name| name.to_ascii_lowercase()))
                .is_some_and(|name| name.contains(&needle))
        })
        .collect()
}

pub fn app_bundle_running(bundle_id: &str) -> bool {
    let Some(bundle) = apps::path_for_bundle_id(bundle_id) else {
        return false;
    };
    let executables = format!("{}/Contents/MacOS/", bundle.trim_end_matches('/'));
    proc_info::all_pids().into_iter().filter_map(proc_info::executable_path).any(|path| path.starts_with(&executables))
}

#[cfg(test)]
mod tests {
    use super::{app_bundle_running, is_alive};

    #[test]
    fn an_app_that_is_not_installed_is_not_running() {
        assert!(!app_bundle_running("com.example.not-installed-anywhere"));
        assert!(is_alive(std::process::id()));
        assert!(!is_alive(0));
        assert!(!is_alive(u32::MAX));
    }
}
