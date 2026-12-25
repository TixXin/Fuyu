use std::{path::Path, thread, time::Duration};

use crate::selection::mac;

use super::{Desk, Window};

const KEY_V: u16 = 9;
const KEY_RETURN: u16 = 36;
const MAC_SETTLE: Duration = Duration::from_millis(120);

const REMOTE_APPS: [&str; 13] = [
    "microsoft remote desktop.app",
    "windows app.app",
    "parallels desktop.app",
    "vmware fusion.app",
    "utm.app",
    "virtualboxvm.app",
    "teamviewer.app",
    "anydesk.app",
    "parsec.app",
    "rustdesk.app",
    "todesk.app",
    "sunloginclient.app",
    "screen sharing.app",
];

fn is_remote_app(path: &str) -> bool {
    let trimmed = path.trim_end_matches('/');
    let name = Path::new(trimmed)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    REMOTE_APPS.contains(&name.as_str())
}

fn settle_duration(duration: Duration) -> Duration {
    duration.max(MAC_SETTLE)
}

pub struct System;

impl Desk for System {
    fn front(&self) -> Option<Window> {
        let process = mac::front_process()?;
        let path = mac::path_of(process).unwrap_or_default();
        Some(Window {
            id: process as isize,
            own: process == std::process::id(),
            elevated: false,
            remote: is_remote_app(&path),
        })
    }

    fn paste(&self) {
        mac::tap(KEY_V, mac::COMMAND);
    }

    fn enter(&self) {
        mac::tap(KEY_RETURN, 0);
    }

    fn may_send_keys(&self) -> bool {
        mac::may_post_events()
    }

    fn pause(&self, duration: Duration) {
        thread::sleep(settle_duration(duration));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_remote_desktop_and_vm_apps_are_recognized() {
        for path in [
            "/Applications/Windows App.app",
            "/Applications/Microsoft Remote Desktop.app/",
            "/Applications/Parallels Desktop.app",
            "/Applications/VMware Fusion.app",
            "/Applications/UTM.app",
            "/Applications/RustDesk.app",
            "/System/Library/CoreServices/Applications/Screen Sharing.app",
        ] {
            assert!(is_remote_app(path), "{path}");
        }
        for path in [
            "/Applications/Safari.app",
            "/System/Applications/Utilities/Terminal.app",
            "/Applications/Visual Studio Code.app",
            "",
        ] {
            assert!(!is_remote_app(path), "{path}");
        }
    }

    #[test]
    fn mac_paste_waits_at_least_mac_settle_while_keeping_remote_delay() {
        assert_eq!(
            settle_duration(Duration::from_millis(70)),
            Duration::from_millis(120)
        );
        assert_eq!(
            settle_duration(Duration::from_millis(350)),
            Duration::from_millis(350)
        );
    }
}
