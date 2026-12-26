use std::{path::Path, thread, time::Duration};

use crate::selection::mac;

use super::{Desk, Window};

const KEY_V: u16 = 9;
const KEY_RETURN: u16 = 36;
const MAC_SETTLE: Duration = Duration::from_millis(120);
const LOOKS_AGAIN: usize = 5;
const LOOKS_AGAIN_AFTER: Duration = Duration::from_millis(20);

const REMOTE_APPS: [&str; 14] = [
    "microsoft remote desktop.app",
    "windows app.app",
    "parallels desktop.app",
    "vmware fusion.app",
    "utm.app",
    "virtualbox.app",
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

fn other_in_front(
    own: u32,
    mut front: impl FnMut() -> Option<u32>,
    mut rest: impl FnMut(),
) -> Option<u32> {
    for _ in 0..LOOKS_AGAIN {
        let seen = front();
        if seen.is_some_and(|process| process != own) {
            return seen;
        }
        rest();
    }
    front()
}

pub struct System;

fn target(own: u32, process: u32, path: &str, number: Option<u32>) -> Option<Window> {
    Some(Window {
        id: number? as isize,
        own: process == own,
        elevated: false,
        remote: is_remote_app(path),
    })
}

impl Desk for System {
    fn unlocked(&self) -> bool {
        matches!(app_system_machine::power::is_locked(), Ok(false))
    }

    fn front(&self) -> Option<Window> {
        let own = std::process::id();
        let rest = || thread::sleep(LOOKS_AGAIN_AFTER);
        let process = other_in_front(own, mac::front_process, rest)?;
        let path = mac::path_of(process).unwrap_or_default();
        target(own, process, &path, mac::focused_window(process))
    }

    fn paste(&self) {
        mac::tap(KEY_V, mac::COMMAND);
    }

    fn enter(&self) {
        mac::tap(KEY_RETURN, 0);
    }

    fn may_send_keys(&self) -> bool {
        mac::may_post_events() && mac::can_read_focus()
    }

    fn pause(&self, duration: Duration) {
        thread::sleep(settle_duration(duration));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_windows_of_the_same_process_are_different_targets() {
        let window = |number| target(7, 42, "/Applications/Editor.app", number);
        assert_ne!(window(Some(17)), window(Some(18)));
        assert_eq!(window(None), None);
    }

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
            &mac::bundle_or_path(
                "/Applications/VirtualBox.app/Contents/Resources/VirtualBoxVM.app/Contents/MacOS/VirtualBoxVM",
            ),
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
    fn a_program_that_comes_back_a_moment_later_still_gets_the_paste() {
        const OWN: u32 = 7;
        let look = |answers: &[Option<u32>]| {
            let (mut looks, mut rests) = (0, 0);
            let front = || {
                looks += 1;
                answers[(looks - 1).min(answers.len() - 1)]
            };
            let seen = other_in_front(OWN, front, || rests += 1);
            (seen, rests)
        };
        assert_eq!(look(&[Some(42)]), (Some(42), 0));
        assert_eq!(look(&[Some(OWN), None, Some(42)]), (Some(42), 2));
        assert_eq!(look(&[Some(OWN)]), (Some(OWN), LOOKS_AGAIN));
        assert_eq!(look(&[None]), (None, LOOKS_AGAIN));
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
