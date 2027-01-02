use std::{
    ffi::c_void,
    process::{Command, Stdio},
    time::Duration,
};

use app_system_base::{
    Error, Result,
    main_thread::{MainThread, on_main},
};
use fuyu_system_desktop::permission::{
    ACCESSIBILITY, AUTOMATION, FILES_AND_FOLDERS, MICROPHONE, NOTIFICATIONS, PASTEBOARD,
    SCREEN_RECORDING, State,
};
use objc2::{
    ClassType, MainThreadMarker, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyClass, AnyObject},
    sel,
};
use objc2_app_kit::NSPasteboard;
use objc2_foundation::{NSBundle, NSString};

use super::{Grants, Turn};

const MAIN_THREAD: Duration = Duration::from_secs(1);
const PAGES: [(&str, &str); 7] = [
    (
        ACCESSIBILITY,
        "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
    ),
    (
        SCREEN_RECORDING,
        "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture",
    ),
    (
        AUTOMATION,
        "x-apple.systempreferences:com.apple.preference.security?Privacy_Automation",
    ),
    (
        PASTEBOARD,
        "x-apple.systempreferences:com.apple.preference.security?Privacy_Pasteboard",
    ),
    (
        NOTIFICATIONS,
        "x-apple.systempreferences:com.apple.Notifications-Settings.extension",
    ),
    (
        FILES_AND_FOLDERS,
        "x-apple.systempreferences:com.apple.preference.security?Privacy_FilesAndFolders",
    ),
    (
        MICROPHONE,
        "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone",
    ),
];
const BUNDLE_ID: u32 = u32::from_be_bytes(*b"bund");
const ANY_EVENT: u32 = u32::from_be_bytes(*b"****");
const NOT_PERMITTED: i32 = -1743;
const WOULD_ASK: i32 = -1744;

#[repr(C, packed(2))]
struct AEDesc {
    kind: u32,
    data: *mut c_void,
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
}

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVMediaTypeAudio: *const NSString;
}

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    fn AECreateDesc(kind: u32, data: *const c_void, size: isize, made: *mut AEDesc) -> i16;
    fn AEDisposeDesc(desc: *mut AEDesc) -> i16;
    fn AEDeterminePermissionToAutomateTarget(
        target: *const AEDesc,
        class: u32,
        id: u32,
        ask_user_if_needed: u8,
    ) -> i32;
}

fn allowed(yes: bool) -> State {
    if yes { State::Granted } else { State::Missing }
}

fn of_status(status: i32) -> State {
    match status {
        0 => State::Granted,
        NOT_PERMITTED | WOULD_ASK => State::Missing,
        _ => State::Unknown,
    }
}

fn of_behavior(behavior: isize) -> State {
    match behavior {
        2 => State::Granted,
        0 | 1 | 3 => State::Missing,
        _ => State::Unknown,
    }
}

fn of_microphone(status: isize) -> State {
    match status {
        3 => State::Granted,
        0..=2 => State::Missing,
        _ => State::Unknown,
    }
}

fn has_microphone_reason(bundle: &NSBundle) -> bool {
    let key = NSString::from_str("NSMicrophoneUsageDescription");
    let value: Option<Retained<AnyObject>> =
        unsafe { msg_send![bundle, objectForInfoDictionaryKey: &*key] };
    value
        .and_then(|value| value.downcast::<NSString>().ok())
        .is_some_and(|text| !text.to_string().trim().is_empty())
}

fn microphone() -> State {
    autoreleasepool(|_| {
        if !has_microphone_reason(&NSBundle::mainBundle()) {
            return State::Missing;
        }
        let Some(device) = AnyClass::get(c"AVCaptureDevice") else {
            return State::Unknown;
        };
        let fallback = NSString::from_str("soun");
        let raw = unsafe { AVMediaTypeAudio };
        let media = unsafe { raw.as_ref() }.unwrap_or(&fallback);
        let status: isize = unsafe { msg_send![device, authorizationStatusForMediaType: media] };
        of_microphone(status)
    })
}

fn holding_bundle(path: &str) -> &str {
    match path.rsplit_once("/Contents/MacOS/") {
        Some((bundle, _)) if bundle.to_ascii_lowercase().ends_with(".app") => bundle,
        _ => path,
    }
}

fn bundle_id(target: &str) -> Option<String> {
    if target.is_empty() {
        return None;
    }
    if !target.contains('/') {
        return Some(target.to_owned());
    }
    let bundle = holding_bundle(target);
    autoreleasepool(|_| {
        let bundle = NSBundle::bundleWithPath(&NSString::from_str(bundle))?;
        let id = bundle.bundleIdentifier()?.to_string();
        (!id.is_empty()).then_some(id)
    })
}

fn automation(target: &str) -> State {
    let Some(id) = bundle_id(target) else {
        return State::Unknown;
    };
    let mut address = AEDesc {
        kind: 0,
        data: std::ptr::null_mut(),
    };
    let size = id.len().cast_signed();
    if unsafe { AECreateDesc(BUNDLE_ID, id.as_ptr().cast(), size, &mut address) } != 0 {
        return State::Unknown;
    }
    let status =
        unsafe { AEDeterminePermissionToAutomateTarget(&address, ANY_EVENT, ANY_EVENT, 0) };
    unsafe { AEDisposeDesc(&mut address) };
    of_status(status)
}

fn pasteboard_behavior() -> State {
    autoreleasepool(|_| {
        let board: Option<Retained<NSPasteboard>> =
            unsafe { msg_send![NSPasteboard::class(), generalPasteboard] };
        let Some(board) = board else {
            return State::Unknown;
        };
        let known: bool = unsafe { msg_send![&*board, respondsToSelector: sel!(accessBehavior)] };
        if !known {
            return State::NotNeeded;
        }
        of_behavior(board.accessBehavior().0)
    })
}

pub struct System {
    main: MainThread,
    turn: Turn,
}

impl System {
    pub fn new(main: MainThread, turn: Turn) -> Self {
        Self { main, turn }
    }

    fn pasteboard(&self) -> Option<State> {
        let turn = std::sync::Arc::clone(&self.turn);
        let read = move || {
            let _turn = turn()?;
            Some(pasteboard_behavior())
        };
        if MainThreadMarker::new().is_some() {
            return read();
        }
        on_main(&self.main, MAIN_THREAD, read).ok().flatten()
    }
}

impl Grants for System {
    fn look(&self, name: &str, target: Option<&str>) -> Option<State> {
        match name {
            ACCESSIBILITY => Some(allowed(unsafe { AXIsProcessTrusted() } != 0)),
            SCREEN_RECORDING => Some(allowed(unsafe { CGPreflightScreenCaptureAccess() })),
            MICROPHONE => Some(microphone()),
            AUTOMATION => Some(target.map_or(State::Unknown, automation)),
            PASTEBOARD => self.pasteboard(),
            _ => Some(State::Unknown),
        }
    }

    fn page(&self, name: &str) -> Option<&'static str> {
        PAGES
            .into_iter()
            .find(|(known, _)| *known == name)
            .map(|(_, page)| page)
    }

    fn open(&self, page: &str) -> Result<()> {
        let status = Command::new("/usr/bin/open")
            .arg(page)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|error| Error::failed(error.to_string()))?;
        status
            .success()
            .then_some(())
            .ok_or_else(|| Error::failed("the system settings did not open"))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use fuyu_system_desktop::permission::{KEYCHAIN, NAMES};

    use super::*;

    fn system() -> System {
        System::new(Arc::new(drop), Arc::new(|| None))
    }

    #[test]
    fn every_permission_but_the_keychain_has_its_page() {
        let system = system();
        for name in NAMES {
            let page = system.page(name);
            assert_eq!(page.is_none(), name == KEYCHAIN, "{name}");
            assert!(page.is_none_or(|page| page.starts_with("x-apple.systempreferences:")));
        }
        let screen = system.page(SCREEN_RECORDING).unwrap();
        assert!(screen.ends_with("Privacy_ScreenCapture"), "{screen}");
        let mic = system.page(MICROPHONE).unwrap();
        assert!(mic.ends_with("Privacy_Microphone"), "{mic}");
        assert_eq!(system.page("camera"), None);
    }

    #[test]
    fn what_the_system_says_becomes_one_of_the_four_states() {
        assert_eq!(of_status(0), State::Granted);
        assert_eq!([-1743, -1744].map(of_status), [State::Missing; 2]);
        assert_eq!([-600, -50].map(of_status), [State::Unknown; 2]);
        assert_eq!([0, 1, 2].map(of_microphone), [State::Missing; 3]);
        assert_eq!(of_microphone(3), State::Granted);
        assert_eq!([-1, 9].map(of_microphone), [State::Unknown; 2]);
        assert_eq!([0, 1, 3].map(of_behavior), [State::Missing; 3]);
        assert_eq!(of_behavior(2), State::Granted);
        assert_eq!(of_behavior(9), State::Unknown);
        for name in [NOTIFICATIONS, KEYCHAIN, FILES_AND_FOLDERS] {
            assert_eq!(system().look(name, None), Some(State::Unknown), "{name}");
        }
    }

    #[test]
    fn microphone_without_a_usage_description_is_missing() {
        assert_eq!(system().look(MICROPHONE, None), Some(State::Missing));
        let dir = app_system_base::test_dir::TestDir::new("mic-reason");
        for (folder, extra, expected) in [
            ("NoKey.app", "", false),
            ("Blank.app", "<key>NSMicrophoneUsageDescription</key><string>  </string>", false),
            ("WithReason.app", "<key>NSMicrophoneUsageDescription</key><string>Record audio</string>", true),
        ] {
            let bundle_path = dir.join(folder);
            std::fs::create_dir_all(bundle_path.join("Contents")).unwrap();
            let plist = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>com.example.{folder}</string>{extra}</dict></plist>");
            std::fs::write(bundle_path.join("Contents/Info.plist"), plist).unwrap();
            let bundle = NSBundle::bundleWithPath(&NSString::from_str(&bundle_path.to_string_lossy())).unwrap();
            assert_eq!(has_microphone_reason(&bundle), expected, "{folder}");
        }
    }

    #[test]
    fn a_program_is_named_by_its_bundle_id_or_its_path() {
        assert_eq!(
            bundle_id("com.apple.Music").as_deref(),
            Some("com.apple.Music")
        );
        assert_eq!(
            bundle_id("/System/Applications/Calculator.app").as_deref(),
            Some("com.apple.calculator")
        );
        assert_eq!(
            bundle_id("/System/Applications/Calculator.app/Contents/MacOS/Calculator").as_deref(),
            Some("com.apple.calculator")
        );
        assert_eq!(bundle_id(""), None);
        assert_eq!(bundle_id("/nowhere/at-all.app"), None);
        assert_eq!(automation("/nowhere/at-all.app"), State::Unknown);
    }

    #[test]
    fn a_program_inside_another_program_keeps_its_own_bundle_id() {
        let dir = app_system_base::test_dir::TestDir::new("nested-bundle");
        let outer = dir.join("Outer.app");
        let inner = outer.join("Contents/Applications/Inner.app");
        for (bundle, id) in [(&outer, "com.example.fuyu.outer"), (&inner, "com.example.fuyu.inner")] {
            std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
            let plist = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>{id}</string></dict></plist>"
            );
            std::fs::write(bundle.join("Contents/Info.plist"), plist).unwrap();
        }
        for (target, id) in [
            (inner.clone(), "com.example.fuyu.inner"),
            (inner.join("Contents/MacOS/tool"), "com.example.fuyu.inner"),
            (outer.join("Contents/MacOS/tool"), "com.example.fuyu.outer"),
        ] {
            let target = target.to_string_lossy().into_owned();
            assert_eq!(bundle_id(&target).as_deref(), Some(id), "{target}");
        }
    }

    #[test]
    fn a_program_that_is_not_running_is_unknown_and_nothing_is_asked() {
        assert_eq!(size_of::<AEDesc>(), 12);
        assert_eq!(align_of::<AEDesc>(), 2);
        assert_eq!(std::mem::offset_of!(AEDesc, data), 4);
        assert_eq!(
            automation("com.example.fuyu.not-installed-anywhere"),
            State::Unknown
        );
    }

    #[test]
    fn a_main_thread_that_does_not_answer_is_no_answer() {
        if MainThreadMarker::new().is_none() {
            assert_eq!(system().look(PASTEBOARD, None), None);
        }
    }

    #[test]
    #[ignore = "asks the running macOS; needs someone present to check against System Settings"]
    fn the_real_grants_can_be_looked_at() {
        let system = system();
        for name in [ACCESSIBILITY, SCREEN_RECORDING, MICROPHONE] {
            let state = system.look(name, None);
            assert!(
                matches!(state, Some(State::Granted | State::Missing)),
                "{name}"
            );
        }
    }
}
